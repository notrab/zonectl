use super::{Rec, RecordApi, domain_names, items};
use crate::http::{Api, Auth};
use crate::rrset::{Parts, host, relative};
use anyhow::{Result, bail};
use reqwest::Method;
use serde_json::{Value, json};

pub struct Vercel(Api);

impl Vercel {
    pub fn new(token: String, team: Option<String>) -> Self {
        Vercel(
            Api::new("vercel", "https://api.vercel.com", Auth::Bearer(token))
                .with_query("teamId", team),
        )
    }

    /// Every item under `key`, following Vercel's `until` cursor.
    fn all(&self, path: &str, key: &str) -> Result<Vec<Value>> {
        let mut out = vec![];
        let mut until: Option<u64> = None;
        loop {
            let mut q = vec![("limit", "100".to_string())];
            if let Some(u) = until {
                q.push(("until", u.to_string()));
            }
            let res = self.0.get_with(path, &q)?;
            out.extend_from_slice(items(&res[key]));
            until = res["pagination"]["next"].as_u64();
            if until.is_none() {
                return Ok(out);
            }
        }
    }

    fn body(name: &str, rtype: &str, ttl: u32, value: &str) -> Result<Value> {
        let name = if name == "@" { "" } else { name };
        let mut b = json!({ "type": rtype, "name": name, "ttl": ttl });
        match (rtype, Parts::parse(rtype, value)) {
            ("A" | "AAAA" | "CNAME" | "ALIAS" | "NS" | "TXT" | "CAA", _) => {
                b["value"] = json!(value)
            }
            (_, Parts::Mx { priority, host }) => {
                b["value"] = json!(host);
                b["mxPriority"] = json!(priority);
            }
            (
                _,
                Parts::Srv {
                    priority,
                    weight,
                    port,
                    target,
                },
            ) => {
                b["srv"] = json!({ "priority": priority, "weight": weight, "port": port, "target": target })
            }
            _ => bail!("vercel doesn't support {rtype} records"),
        }
        Ok(b)
    }
}

impl RecordApi for Vercel {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(domain_names(&self.all("/v5/domains", "domains")?, "name"))
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        Ok(self
            .all(&format!("/v5/domains/{zone}/records"), "records")?
            .iter()
            .map(|r| {
                let rtype = r["type"].as_str().unwrap_or("").to_uppercase();
                let v = r["value"].as_str().unwrap_or("");
                let prio = r["mxPriority"]
                    .as_u64()
                    .or(r["priority"].as_u64())
                    .unwrap_or(0);
                let value = match rtype.as_str() {
                    "CNAME" | "ALIAS" | "NS" => host(v),
                    "MX" => format!("{prio} {}", host(v)),
                    "SRV" if v.split_whitespace().count() == 3 => format!("{prio} {v}"),
                    _ => v.to_string(),
                };
                let name = relative(r["name"].as_str().unwrap_or(""), zone);
                Rec {
                    id: r["id"].as_str().unwrap_or("").into(),
                    readonly: rtype == "NS" && name == "@",
                    name,
                    rtype,
                    ttl: r["ttl"].as_u64().unwrap_or(60) as u32,
                    value,
                }
            })
            .collect())
    }

    fn create(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(name, rtype, ttl, value)?;
        self.0
            .send(Method::POST, &format!("/v2/domains/{zone}/records"), &body)
    }

    fn update(&self, _zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(&rec.name, &rec.rtype, ttl, value)?;
        self.0.send(
            Method::PATCH,
            &format!("/v1/domains/records/{}", rec.id),
            &body,
        )
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        self.0
            .delete(&format!("/v2/domains/{zone}/records/{}", rec.id))
    }

    fn default_ttl(&self) -> u32 {
        60
    }

    fn min_ttl(&self) -> u32 {
        60
    }
}
