use super::{Provider, domain_names, items, ordered};
use crate::http::{Api, Auth};
use crate::rrset::{Op, RRset, split_priority};
use anyhow::{Result, bail};
use reqwest::Method;
use serde_json::json;
use std::collections::BTreeMap;

pub struct GoDaddy(Api);

impl GoDaddy {
    pub fn new(token: String) -> Self {
        GoDaddy(Api::new(
            "godaddy",
            "https://api.godaddy.com/v1",
            Auth::Bearer(token),
        ))
    }
}

const WRITABLE: [&str; 6] = ["A", "AAAA", "CNAME", "MX", "TXT", "NS"];

impl Provider for GoDaddy {
    fn min_ttl(&self) -> u32 {
        600
    }

    fn zones(&self) -> Result<Vec<String>> {
        let res = self
            .0
            .get_with("/domains", &[("limit", "1000"), ("statuses", "ACTIVE")])?;
        Ok(domain_names(items(&res), "domain"))
    }

    fn list(&self, zone: &str) -> Result<Vec<RRset>> {
        let res = self.0.get(&format!("/domains/{zone}/records"))?;
        let mut sets: BTreeMap<(String, String), RRset> = BTreeMap::new();
        for r in items(&res) {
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
                Op::Delete(_) => self.0.delete(&path)?,
                _ => {
                    let body: Vec<_> = s
                        .values
                        .iter()
                        .map(|v| {
                            let (prio, data) = split_priority(&s.rtype, v);
                            let mut r = json!({ "data": data, "ttl": s.ttl.unwrap_or(3600) });
                            if let Some(p) = prio {
                                r["priority"] = json!(p);
                            }
                            r
                        })
                        .collect();
                    self.0.send(Method::PUT, &path, &body)?;
                }
            }
        }
        Ok(())
    }
}
