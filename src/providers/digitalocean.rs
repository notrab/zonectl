use super::{Rec, RecordApi};
use crate::http::{base, client, json};
use crate::rrset::{host, relative};
use anyhow::{Result, bail};
use reqwest::Method;
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{Value, json};

pub struct DigitalOcean {
    token: String,
    url: String,
    http: Client,
}

fn dotted(v: &str) -> String {
    format!("{}.", host(v))
}

impl DigitalOcean {
    pub fn new(token: String) -> Self {
        DigitalOcean {
            token,
            url: base("digitalocean", "https://api.digitalocean.com/v2"),
            http: client(),
        }
    }

    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.url))
            .bearer_auth(&self.token)
    }

    fn all(&self, path: &str, key: &str) -> Result<Vec<Value>> {
        let mut out = vec![];
        for page in 1.. {
            let q = [("page", page.to_string()), ("per_page", "200".into())];
            let res = json("digitalocean", self.req(Method::GET, path).query(&q))?;
            out.extend(res[key].as_array().cloned().unwrap_or_default());
            if res["links"]["pages"]["next"].is_null() {
                break;
            }
        }
        Ok(out)
    }

    fn body(name: &str, rtype: &str, ttl: u32, value: &str) -> Result<Value> {
        let p: Vec<&str> = value.split_whitespace().collect();
        let mut b = json!({ "type": rtype, "name": name, "ttl": ttl.max(30) });
        match rtype {
            "A" | "AAAA" | "TXT" => b["data"] = json!(value),
            "CNAME" | "NS" => b["data"] = json!(dotted(value)),
            "MX" => {
                b["priority"] = json!(p[0].parse::<u16>()?);
                b["data"] = json!(dotted(p[1]));
            }
            "SRV" => {
                b["priority"] = json!(p[0].parse::<u16>()?);
                b["weight"] = json!(p[1].parse::<u16>()?);
                b["port"] = json!(p[2].parse::<u16>()?);
                b["data"] = json!(dotted(p[3]));
            }
            "CAA" => {
                b["flags"] = json!(p[0].parse::<u8>()?);
                b["tag"] = json!(p[1]);
                b["data"] = json!(p[2..].join(" ").trim_matches('"'));
            }
            _ => bail!("digitalocean doesn't support {rtype} records"),
        }
        Ok(b)
    }
}

impl RecordApi for DigitalOcean {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(self
            .all("/domains", "domains")?
            .iter()
            .filter_map(|d| d["name"].as_str().map(str::to_lowercase))
            .collect())
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let target = |v: &str| if v == "@" { zone.to_string() } else { host(v) };
        Ok(self
            .all(&format!("/domains/{zone}/records"), "domain_records")?
            .iter()
            .map(|r| {
                let rtype = r["type"].as_str().unwrap_or("").to_uppercase();
                let d = r["data"].as_str().unwrap_or("");
                let value = match rtype.as_str() {
                    "CNAME" | "NS" => target(d),
                    "MX" => format!("{} {}", r["priority"].as_u64().unwrap_or(0), target(d)),
                    "SRV" => format!(
                        "{} {} {} {}",
                        r["priority"].as_u64().unwrap_or(0),
                        r["weight"].as_u64().unwrap_or(0),
                        r["port"].as_u64().unwrap_or(0),
                        target(d)
                    ),
                    "CAA" => format!(
                        "{} {} \"{d}\"",
                        r["flags"].as_u64().unwrap_or(0),
                        r["tag"].as_str().unwrap_or("")
                    ),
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
        let path = format!("/domains/{zone}/records");
        json("digitalocean", self.req(Method::POST, &path).json(&body)).map(|_| ())
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(&rec.name, &rec.rtype, ttl, value)?;
        let path = format!("/domains/{zone}/records/{}", rec.id);
        json("digitalocean", self.req(Method::PUT, &path).json(&body)).map(|_| ())
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        let path = format!("/domains/{zone}/records/{}", rec.id);
        json("digitalocean", self.req(Method::DELETE, &path)).map(|_| ())
    }

    fn default_ttl(&self) -> u32 {
        1800
    }

    fn min_ttl(&self) -> u32 {
        30
    }
}
