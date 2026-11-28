use super::{Rec, RecordApi, split_value, unquote};
use crate::http::{base, client, json};
use crate::providers::route53::txt_encode;
use crate::rrset::{host, relative};
use anyhow::{Result, bail};
use reqwest::Method;
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{Value, json};
use std::sync::OnceLock;

pub struct Dnsimple {
    token: String,
    account: OnceLock<String>,
    url: String,
    http: Client,
}

impl Dnsimple {
    pub fn new(token: String, account: Option<String>) -> Self {
        let cell = OnceLock::new();
        if let Some(a) = account {
            let _ = cell.set(a);
        }
        Dnsimple {
            token,
            account: cell,
            url: base("dnsimple", "https://api.dnsimple.com/v2"),
            http: client(),
        }
    }

    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.url))
            .bearer_auth(&self.token)
    }

    fn account(&self) -> Result<String> {
        if let Some(a) = self.account.get() {
            return Ok(a.clone());
        }
        let who = json("dnsimple", self.req(Method::GET, "/whoami"))?;
        let Some(id) = who["data"]["account"]["id"].as_u64() else {
            bail!(
                "dnsimple user tokens need --option account_id=<id>; an account token works without it"
            );
        };
        Ok(self.account.get_or_init(|| id.to_string()).clone())
    }

    fn all(&self, path: &str) -> Result<Vec<Value>> {
        let account = self.account()?;
        let mut out = vec![];
        for page in 1.. {
            let q = [("page", page.to_string()), ("per_page", "100".into())];
            let res = json(
                "dnsimple",
                self.req(Method::GET, &format!("/{account}{path}"))
                    .query(&q),
            )?;
            out.extend(res["data"].as_array().cloned().unwrap_or_default());
            if page >= res["pagination"]["total_pages"].as_u64().unwrap_or(1) {
                break;
            }
        }
        Ok(out)
    }

    fn body(name: &str, rtype: &str, ttl: u32, value: &str) -> Value {
        let (prio, rest) = split_value(rtype, value);
        let content = match rtype {
            "TXT" if value.len() > 255 => txt_encode(value),
            _ => rest,
        };
        let mut b = json!({
            "type": rtype,
            "name": if name == "@" { "" } else { name },
            "content": content,
            "ttl": ttl.max(60),
        });
        if let Some(p) = prio {
            b["priority"] = json!(p);
        }
        b
    }
}

impl RecordApi for Dnsimple {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(self
            .all("/zones")?
            .iter()
            .filter_map(|z| z["name"].as_str().map(str::to_lowercase))
            .collect())
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        Ok(self
            .all(&format!("/zones/{zone}/records"))?
            .iter()
            .map(|r| {
                let rtype = r["type"].as_str().unwrap_or("").to_uppercase();
                let c = r["content"].as_str().unwrap_or("");
                let prio = r["priority"].as_u64().unwrap_or(0);
                let value = match rtype.as_str() {
                    "CNAME" | "ALIAS" | "NS" | "PTR" => host(c),
                    "MX" => format!("{prio} {}", host(c)),
                    "SRV" => format!("{prio} {c}"),
                    "TXT" if c.starts_with('"') => unquote(c),
                    _ => c.to_string(),
                };
                Rec {
                    id: r["id"].to_string(),
                    name: relative(r["name"].as_str().unwrap_or(""), zone),
                    readonly: r["system_record"].as_bool().unwrap_or(false)
                        || matches!(rtype.as_str(), "URL" | "POOL" | "SOA"),
                    rtype,
                    ttl: r["ttl"].as_u64().unwrap_or(3600) as u32,
                    value,
                }
            })
            .collect())
    }

    fn create(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<()> {
        let path = format!("/{}/zones/{zone}/records", self.account()?);
        let body = Self::body(name, rtype, ttl, value);
        json("dnsimple", self.req(Method::POST, &path).json(&body)).map(|_| ())
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let path = format!("/{}/zones/{zone}/records/{}", self.account()?, rec.id);
        let mut body = Self::body(&rec.name, &rec.rtype, ttl, value);
        body.as_object_mut().map(|o| o.remove("type"));
        json("dnsimple", self.req(Method::PATCH, &path).json(&body)).map(|_| ())
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        let path = format!("/{}/zones/{zone}/records/{}", self.account()?, rec.id);
        json("dnsimple", self.req(Method::DELETE, &path)).map(|_| ())
    }

    fn default_ttl(&self) -> u32 {
        3600
    }

    fn min_ttl(&self) -> u32 {
        60
    }
}
