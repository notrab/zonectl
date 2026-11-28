use super::{Rec, RecordApi, domain_names, items, num};
use crate::http::{Api, Auth, pages};
use crate::rrset::{Parts, host, relative};
use anyhow::{Result, bail};
use reqwest::Method;
use serde_json::{Value, json};

pub struct DigitalOcean(Api);

fn dotted(v: &str) -> String {
    format!("{}.", host(v))
}

impl DigitalOcean {
    pub fn new(token: String) -> Self {
        DigitalOcean(Api::new(
            "digitalocean",
            "https://api.digitalocean.com/v2",
            Auth::Bearer(token),
        ))
    }

    fn all(&self, path: &str, key: &str) -> Result<Vec<Value>> {
        pages(|page| {
            let q = [("page", page.to_string()), ("per_page", "200".into())];
            let res = self.0.get_with(path, &q)?;
            Ok((
                items(&res[key]).to_vec(),
                !res["links"]["pages"]["next"].is_null(),
            ))
        })
    }

    fn body(name: &str, rtype: &str, ttl: u32, value: &str) -> Result<Value> {
        let mut b = json!({ "type": rtype, "name": name, "ttl": ttl });
        match (rtype, Parts::parse(rtype, value)) {
            ("A" | "AAAA" | "TXT", _) => b["data"] = json!(value),
            ("CNAME" | "NS", _) => b["data"] = json!(dotted(value)),
            (_, Parts::Mx { priority, host }) => {
                b["priority"] = json!(priority);
                b["data"] = json!(dotted(host));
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
                b["priority"] = json!(priority);
                b["weight"] = json!(weight);
                b["port"] = json!(port);
                b["data"] = json!(dotted(target));
            }
            (_, Parts::Caa { flags, tag, value }) => {
                b["flags"] = json!(flags);
                b["tag"] = json!(tag);
                b["data"] = json!(value);
            }
            _ => bail!("digitalocean doesn't support {rtype} records"),
        }
        Ok(b)
    }
}

impl RecordApi for DigitalOcean {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(domain_names(&self.all("/domains", "domains")?, "name"))
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let target = |v: &str| if v == "@" { zone.to_string() } else { host(v) };
        Ok(self
            .all(&format!("/domains/{zone}/records"), "domain_records")?
            .iter()
            .map(|r| {
                let rtype = r["type"].as_str().unwrap_or("").to_uppercase();
                let d = r["data"].as_str().unwrap_or("");
                let t = target(d);
                let value = match rtype.as_str() {
                    "CNAME" | "NS" => t,
                    "MX" => Parts::Mx {
                        priority: num(&r["priority"]),
                        host: &t,
                    }
                    .to_string(),
                    "SRV" => Parts::Srv {
                        priority: num(&r["priority"]),
                        weight: num(&r["weight"]),
                        port: num(&r["port"]),
                        target: &t,
                    }
                    .to_string(),
                    "CAA" => Parts::Caa {
                        flags: num(&r["flags"]),
                        tag: r["tag"].as_str().unwrap_or(""),
                        value: d,
                    }
                    .to_string(),
                    _ => d.to_string(),
                };
                Rec {
                    id: r["id"].to_string(),
                    name: relative(r["name"].as_str().unwrap_or("@"), zone),
                    readonly: false,
                    rtype,
                    ttl: r["ttl"].as_u64().unwrap_or(1800) as u32,
                    value,
                }
            })
            .collect())
    }

    fn create(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(name, rtype, ttl, value)?;
        self.0
            .send(Method::POST, &format!("/domains/{zone}/records"), &body)
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(&rec.name, &rec.rtype, ttl, value)?;
        let path = format!("/domains/{zone}/records/{}", rec.id);
        self.0.send(Method::PUT, &path, &body)
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        self.0
            .delete(&format!("/domains/{zone}/records/{}", rec.id))
    }

    fn default_ttl(&self) -> u32 {
        1800
    }

    fn min_ttl(&self) -> u32 {
        30
    }
}
