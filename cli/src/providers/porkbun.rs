use super::{Rec, RecordApi, domain_names, items, unquote};
use crate::http::{Api, Auth, pages};
use crate::rrset::{relative, split_priority};
use anyhow::{Result, bail};
use reqwest::Method;
use serde_json::{Value, json};

pub struct Porkbun {
    api: Api,
    key: String,
    secret: String,
}

impl Porkbun {
    pub fn new(key: String, secret: String) -> Self {
        Porkbun {
            api: Api::new("porkbun", "https://api.porkbun.com/api/json/v3", Auth::None),
            key,
            secret,
        }
    }

    /// Every Porkbun call is a POST with the keys in the JSON body.
    fn call(&self, path: &str, mut body: Value) -> Result<Value> {
        body["apikey"] = json!(self.key);
        body["secretapikey"] = json!(self.secret);
        let res = self
            .api
            .json(self.api.req(Method::POST, path).json(&body))?;
        if res["status"] != "SUCCESS" {
            bail!(
                "porkbun: {}",
                res["message"].as_str().unwrap_or("request failed")
            );
        }
        Ok(res)
    }

    fn body(name: &str, rtype: &str, ttl: u32, value: &str) -> Value {
        let (prio, content) = split_priority(rtype, value);
        let mut b = json!({ "name": if name == "@" { "" } else { name }, "type": rtype, "content": content, "ttl": ttl.to_string() });
        if let Some(p) = prio {
            b["prio"] = json!(p.to_string());
        }
        b
    }
}

impl RecordApi for Porkbun {
    fn zones(&self) -> Result<Vec<String>> {
        // At most 1000 a call, from the `start` offset.
        let domains = pages(|page| {
            let start = (page - 1) * 1000;
            let res = self.call("/domain/listAll", json!({ "start": start.to_string() }))?;
            let batch = items(&res["domains"]).to_vec();
            let more = batch.len() >= 1000;
            Ok((batch, more))
        })?;
        Ok(domain_names(&domains, "domain"))
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let res = self.call(&format!("/dns/retrieve/{zone}"), json!({}))?;
        Ok(items(&res["records"])
            .iter()
            .map(|r| {
                let rtype = r["type"].as_str().unwrap_or("").to_string();
                let c = r["content"].as_str().unwrap_or("").to_string();
                let prio = r["prio"].as_str().unwrap_or("0");
                let value = match rtype.as_str() {
                    "MX" | "SRV" => format!("{prio} {c}"),
                    "TXT" => unquote(&c),
                    _ => c,
                };
                Rec {
                    id: r["id"].as_str().unwrap_or("").into(),
                    name: relative(r["name"].as_str().unwrap_or(""), zone),
                    readonly: false,
                    rtype,
                    ttl: r["ttl"]
                        .as_str()
                        .and_then(|t| t.parse().ok())
                        .unwrap_or(600),
                    value,
                }
            })
            .collect())
    }

    fn create(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(name, rtype, ttl, value);
        self.call(&format!("/dns/create/{zone}"), body).map(|_| ())
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(&rec.name, &rec.rtype, ttl, value);
        self.call(&format!("/dns/edit/{zone}/{}", rec.id), body)
            .map(|_| ())
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        self.call(&format!("/dns/delete/{zone}/{}", rec.id), json!({}))
            .map(|_| ())
    }

    fn default_ttl(&self) -> u32 {
        600
    }

    fn min_ttl(&self) -> u32 {
        600
    }
}
