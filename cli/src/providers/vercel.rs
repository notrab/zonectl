use super::{Rec, RecordApi, split_value};
use crate::http::{base, client, json};
use crate::rrset::{host, relative};
use anyhow::{Result, bail};
use reqwest::Method;
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{Value, json};

pub struct Vercel {
    token: String,
    team: Option<String>,
    url: String,
    http: Client,
}

impl Vercel {
    pub fn new(token: String, team: Option<String>) -> Self {
        Vercel {
            token,
            team,
            url: base("vercel", "https://api.vercel.com"),
            http: client(),
        }
    }

    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        let r = self
            .http
            .request(method, format!("{}{path}", self.url))
            .bearer_auth(&self.token);
        match &self.team {
            Some(t) => r.query(&[("teamId", t)]),
            None => r,
        }
    }

    fn all(&self, path: &str, key: &str) -> Result<Vec<Value>> {
        let mut out = vec![];
        let mut until: Option<u64> = None;
        loop {
            let mut req = self.req(Method::GET, path).query(&[("limit", "100")]);
            if let Some(u) = until {
                req = req.query(&[("until", u)]);
            }
            let res = json("vercel", req)?;
            out.extend(res[key].as_array().cloned().unwrap_or_default());
            until = res["pagination"]["next"].as_u64();
            if until.is_none() {
                return Ok(out);
            }
        }
    }

    fn body(name: &str, rtype: &str, ttl: u32, value: &str) -> Result<Value> {
        let name = if name == "@" { "" } else { name };
        let mut b = json!({ "type": rtype, "name": name, "ttl": ttl.max(60) });
        let (prio, rest) = split_value(rtype, value);
        match rtype {
            "A" | "AAAA" | "CNAME" | "ALIAS" | "NS" | "TXT" | "CAA" => b["value"] = json!(value),
            "MX" => {
                b["value"] = json!(rest);
                b["mxPriority"] = json!(prio);
            }
            "SRV" => {
                let p: Vec<&str> = rest.split_whitespace().collect();
                b["srv"] = json!({ "priority": prio, "weight": p[0].parse::<u16>()?, "port": p[1].parse::<u16>()?, "target": p[2] });
            }
            _ => bail!("vercel doesn't support {rtype} records"),
        }
        Ok(b)
    }
}

impl RecordApi for Vercel {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(self
            .all("/v5/domains", "domains")?
            .iter()
            .filter_map(|d| d["name"].as_str().map(str::to_lowercase))
            .collect())
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        Ok(self
            .all(&format!("/v4/domains/{zone}/records"), "records")?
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
        let path = format!("/v2/domains/{zone}/records");
        json("vercel", self.req(Method::POST, &path).json(&body)).map(|_| ())
    }

    fn update(&self, _zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(&rec.name, &rec.rtype, ttl, value)?;
        let path = format!("/v1/domains/records/{}", rec.id);
        json("vercel", self.req(Method::PATCH, &path).json(&body)).map(|_| ())
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        let path = format!("/v2/domains/{zone}/records/{}", rec.id);
        json("vercel", self.req(Method::DELETE, &path)).map(|_| ())
    }

    fn default_ttl(&self) -> u32 {
        60
    }

    fn min_ttl(&self) -> u32 {
        60
    }
}
