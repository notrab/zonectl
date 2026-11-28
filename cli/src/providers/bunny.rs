use super::{Rec, RecordApi, items, num};
use crate::http::{Api, Auth, pages};
use crate::rrset::{Parts, relative};
use anyhow::{Result, bail};
use reqwest::Method;
use serde_json::{Value, json};

const TYPES: [&str; 16] = [
    "A", "AAAA", "CNAME", "TXT", "MX", "REDIRECT", "ALIAS", "PULLZONE", "SRV", "CAA", "PTR",
    "SCRIPT", "NS", "SVCB", "HTTPS", "TLSA",
];

pub struct Bunny {
    api: Api,
    ids: super::Ids,
}

impl Bunny {
    pub fn new(key: String) -> Self {
        Bunny {
            api: Api::new(
                "bunny",
                "https://api.bunny.net",
                Auth::Header("AccessKey", key),
            ),
            ids: Default::default(),
        }
    }

    fn zone_id(&self, zone: &str) -> Result<String> {
        self.ids.get(zone, || {
            let res = self.api.get_with(
                "/dnszone",
                &[("search", zone), ("perPage", "100"), ("view", "1")],
            )?;
            match items(&res["Items"])
                .iter()
                .find(|z| z["Domain"].as_str().map(str::to_lowercase).as_deref() == Some(zone))
            {
                Some(z) => Ok(z["Id"].to_string()),
                None => bail!("bunny has no zone {zone}"),
            }
        })
    }

    fn records_path(&self, zone: &str, rec: Option<&Rec>) -> Result<String> {
        let id = self.zone_id(zone)?;
        Ok(match rec {
            Some(r) => format!("/dnszone/{id}/records/{}", r.id),
            None => format!("/dnszone/{id}/records"),
        })
    }

    fn body(zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<Value> {
        let Some(code) = TYPES.iter().position(|t| *t == rtype) else {
            bail!("bunny doesn't support {rtype} records")
        };
        let name = if name == "@" {
            String::new()
        } else {
            relative(name, zone)
        };
        let mut b = json!({ "Type": code, "Name": name, "Ttl": ttl, "Value": value });
        match Parts::parse(rtype, value) {
            Parts::Mx { priority, host } => {
                b["Priority"] = json!(priority);
                b["Value"] = json!(host);
            }
            Parts::Srv {
                priority,
                weight,
                port,
                target,
            } => {
                b["Priority"] = json!(priority);
                b["Weight"] = json!(weight);
                b["Port"] = json!(port);
                b["Value"] = json!(target);
            }
            Parts::Caa { flags, tag, value } => {
                b["Flags"] = json!(flags);
                b["Tag"] = json!(tag);
                b["Value"] = json!(value);
            }
            Parts::Other(_) => {}
        }
        Ok(b)
    }
}

impl RecordApi for Bunny {
    fn zones(&self) -> Result<Vec<String>> {
        let zones = pages(|page| {
            let q = [
                ("page", page.to_string()),
                ("perPage", "1000".into()),
                ("view", "1".into()),
            ];
            let res = self.api.get_with("/dnszone", &q)?;
            let more = res["HasMoreItems"].as_bool().unwrap_or(false);
            Ok((items(&res["Items"]).to_vec(), more))
        })?;
        Ok(super::domain_names(&zones, "Domain"))
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let id = self.zone_id(zone)?;
        let res = self.api.get(&format!("/dnszone/{id}"))?;
        Ok(items(&res["Records"])
            .iter()
            .map(|r| {
                let rtype = TYPES
                    .get(r["Type"].as_u64().unwrap_or(99) as usize)
                    .copied()
                    .unwrap_or("UNKNOWN")
                    .to_string();
                let v = r["Value"].as_str().unwrap_or("");
                let value = match rtype.as_str() {
                    "MX" => Parts::Mx {
                        priority: num(&r["Priority"]),
                        host: v,
                    }
                    .to_string(),
                    "SRV" => Parts::Srv {
                        priority: num(&r["Priority"]),
                        weight: num(&r["Weight"]),
                        port: num(&r["Port"]),
                        target: v,
                    }
                    .to_string(),
                    "CAA" => Parts::Caa {
                        flags: num(&r["Flags"]),
                        tag: r["Tag"].as_str().unwrap_or(""),
                        value: v,
                    }
                    .to_string(),
                    "PULLZONE" => format!("pullzone:{}", r["AcceleratedPullZoneId"]),
                    "SCRIPT" => format!("script:{v}"),
                    _ => v.to_string(),
                };
                Rec {
                    id: r["Id"].to_string(),
                    name: relative(r["Name"].as_str().unwrap_or(""), zone),
                    readonly: matches!(
                        rtype.as_str(),
                        "PULLZONE" | "SCRIPT" | "REDIRECT" | "UNKNOWN"
                    ),
                    rtype,
                    ttl: r["Ttl"].as_u64().unwrap_or(300) as u32,
                    value,
                }
            })
            .collect())
    }

    fn create(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(zone, name, rtype, ttl, value)?;
        self.api
            .send(Method::PUT, &self.records_path(zone, None)?, &body)
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let body = Self::body(zone, &rec.name, &rec.rtype, ttl, value)?;
        self.api
            .send(Method::POST, &self.records_path(zone, Some(rec))?, &body)
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        self.api.delete(&self.records_path(zone, Some(rec))?)
    }

    fn default_ttl(&self) -> u32 {
        300
    }
}
