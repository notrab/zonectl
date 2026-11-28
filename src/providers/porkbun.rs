use super::{Rec, RecordApi, split_value, unquote};
use crate::http::{base, client, json};
use crate::rrset::relative;
use anyhow::{Result, bail};
use reqwest::blocking::Client;
use serde_json::{Value, json};

pub struct Porkbun {
    key: String,
    secret: String,
    url: String,
    http: Client,
}

impl Porkbun {
    pub fn new(key: String, secret: String) -> Self {
        Porkbun {
            key,
            secret,
            url: base("porkbun", "https://api.porkbun.com/api/json/v3"),
            http: client(),
        }
    }

    fn call(&self, path: &str, mut body: Value) -> Result<Value> {
        body["apikey"] = json!(self.key);
        body["secretapikey"] = json!(self.secret);
        let res = json(
            "porkbun",
            self.http.post(format!("{}{path}", self.url)).json(&body),
        )?;
        if res["status"] != "SUCCESS" {
            bail!(
                "porkbun: {}",
                res["message"].as_str().unwrap_or("request failed")
            );
        }
        Ok(res)
    }

    fn body(name: &str, rtype: &str, ttl: u32, value: &str) -> Value {
        let (prio, content) = split_value(rtype, value);
        let mut b = json!({ "name": if name == "@" { "" } else { name }, "type": rtype, "content": content, "ttl": ttl.to_string() });
        if let Some(p) = prio {
            b["prio"] = json!(p.to_string());
        }
        b
    }
}

impl RecordApi for Porkbun {
    fn zones(&self) -> Result<Vec<String>> {
        let res = self.call("/domain/listAll", json!({}))?;
        Ok(res["domains"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d["domain"].as_str().map(str::to_lowercase))
            .collect())
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let res = self.call(&format!("/dns/retrieve/{zone}"), json!({}))?;
        Ok(res["records"]
            .as_array()
            .into_iter()
            .flatten()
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
        self.call(
            &format!("/dns/create/{zone}"),
            Self::body(name, rtype, ttl.max(600), value),
        )
        .map(|_| ())
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        self.call(
            &format!("/dns/edit/{zone}/{}", rec.id),
            Self::body(&rec.name, &rec.rtype, ttl.max(600), value),
        )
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
