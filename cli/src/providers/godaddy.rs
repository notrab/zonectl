use super::{Provider, ordered, split_value};
use crate::http::{base, client, json};
use crate::rrset::{Op, RRset};
use anyhow::{Result, bail};
use reqwest::Method;
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::json;
use std::collections::BTreeMap;

pub struct GoDaddy {
    auth: String,
    url: String,
    http: Client,
}

impl GoDaddy {
    pub fn new(key: String, secret: String) -> Self {
        GoDaddy {
            auth: format!("sso-key {key}:{secret}"),
            url: base("godaddy", "https://api.godaddy.com/v1"),
            http: client(),
        }
    }

    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.url))
            .header("Authorization", &self.auth)
    }
}

const WRITABLE: [&str; 6] = ["A", "AAAA", "CNAME", "MX", "TXT", "NS"];

impl Provider for GoDaddy {
    fn min_ttl(&self) -> u32 {
        600
    }

    fn zones(&self) -> Result<Vec<String>> {
        let res = json(
            "godaddy",
            self.req(Method::GET, "/domains")
                .query(&[("limit", "1000"), ("statuses", "ACTIVE")]),
        )?;
        Ok(res
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d["domain"].as_str().map(str::to_lowercase))
            .collect())
    }

    fn list(&self, zone: &str) -> Result<Vec<RRset>> {
        let res = json(
            "godaddy",
            self.req(Method::GET, &format!("/domains/{zone}/records")),
        )?;
        let mut sets: BTreeMap<(String, String), RRset> = BTreeMap::new();
        for r in res.as_array().into_iter().flatten() {
            let rtype = r["type"].as_str().unwrap_or("").to_string();
            let name = r["name"].as_str().unwrap_or("@").to_lowercase();
            let data = r["data"].as_str().unwrap_or("");
            let value = if rtype == "MX" {
                format!("{} {data}", r["priority"])
            } else {
                data.to_string()
            };
            let s = sets
                .entry((name.clone(), rtype.clone()))
                .or_insert_with(|| {
                    RRset::new(&name, &rtype, r["ttl"].as_u64().map(|t| t as u32), vec![])
                });
            s.values.push(value);
            s.readonly = !WRITABLE.contains(&rtype.as_str());
        }
        Ok(sets.into_values().collect())
    }

    fn apply(&self, zone: &str, ops: &[Op]) -> Result<()> {
        for op in ordered(ops) {
            let s = op.set();
            if !WRITABLE.contains(&s.rtype.as_str()) {
                bail!("zonectl can't write {} records on GoDaddy yet", s.rtype);
            }
            let path = format!("/domains/{zone}/records/{}/{}", s.rtype, s.name);
            match op {
                Op::Delete(_) => {
                    json("godaddy", self.req(Method::DELETE, &path))?;
                }
                _ => {
                    let body: Vec<_> = s
                        .values
                        .iter()
                        .map(|v| {
                            let (prio, data) = split_value(&s.rtype, v);
                            let mut r =
                                json!({ "data": data, "ttl": s.ttl.unwrap_or(3600).max(600) });
                            if let Some(p) = prio {
                                r["priority"] = json!(p);
                            }
                            r
                        })
                        .collect();
                    json("godaddy", self.req(Method::PUT, &path).json(&body))?;
                }
            }
        }
        Ok(())
    }
}
