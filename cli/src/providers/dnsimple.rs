use super::{Rec, RecordApi, domain_names, items, unquote};
use crate::http::{Api, Auth, pages};
use crate::providers::route53::txt_encode;
use crate::rrset::{host, relative, split_priority};
use anyhow::{Result, bail};
use reqwest::Method;
use serde_json::{Value, json};
use std::sync::OnceLock;

pub struct Dnsimple {
    api: Api,
    account: OnceLock<String>,
}

impl Dnsimple {
    pub fn new(token: String, account: Option<String>) -> Self {
        let cell = OnceLock::new();
        if let Some(a) = account {
            let _ = cell.set(a);
        }
        Dnsimple {
            api: Api::new(
                "dnsimple",
                "https://api.dnsimple.com/v2",
                Auth::Bearer(token),
            ),
            account: cell,
        }
    }

    fn account(&self) -> Result<String> {
        if let Some(a) = self.account.get() {
            return Ok(a.clone());
        }
        // An account token names its account. A user token doesn't, but works
        // when the user has only one account.
        let who = self.api.get("/whoami")?;
        let id = match who["data"]["account"]["id"].as_u64() {
            Some(id) => id,
            None => match items(&self.api.get("/accounts")?["data"]) {
                [only] if only["id"].is_u64() => only["id"].as_u64().unwrap_or_default(),
                _ => bail!(
                    "this dnsimple user token can see several accounts; pick one with --option account_id=<id>"
                ),
            },
        };
        Ok(self.account.get_or_init(|| id.to_string()).clone())
    }

    fn all(&self, path: &str) -> Result<Vec<Value>> {
        let path = format!("/{}{path}", self.account()?);
        pages(|page| {
            let q = [("page", page.to_string()), ("per_page", "100".into())];
            let res = self.api.get_with(&path, &q)?;
            let more = u64::from(page) < res["pagination"]["total_pages"].as_u64().unwrap_or(1);
            Ok((items(&res["data"]).to_vec(), more))
        })
    }

    fn body(name: &str, rtype: &str, ttl: u32, value: &str) -> Value {
        let (prio, rest) = split_priority(rtype, value);
        let content = match rtype {
            "TXT" if value.len() > 255 => txt_encode(value),
            _ => rest,
        };
        let mut b = json!({
            "type": rtype,
            "name": if name == "@" { "" } else { name },
            "content": content,
            "ttl": ttl,
        });
        if let Some(p) = prio {
            b["priority"] = json!(p);
        }
        b
    }
}

impl RecordApi for Dnsimple {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(domain_names(&self.all("/zones")?, "name"))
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
        self.api.send(Method::POST, &path, &body)
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let path = format!("/{}/zones/{zone}/records/{}", self.account()?, rec.id);
        let mut body = Self::body(&rec.name, &rec.rtype, ttl, value);
        body.as_object_mut().map(|o| o.remove("type"));
        self.api.send(Method::PATCH, &path, &body)
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        let path = format!("/{}/zones/{zone}/records/{}", self.account()?, rec.id);
        self.api.delete(&path)
    }

    fn default_ttl(&self) -> u32 {
        3600
    }

    fn min_ttl(&self) -> u32 {
        60
    }
}
