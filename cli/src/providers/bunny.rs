use super::{Rec, RecordApi};
use crate::http::{base, client, json};
use crate::rrset::relative;
use anyhow::{Result, bail};
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{Value, json};

const TYPES: [&str; 16] = [
    "A", "AAAA", "CNAME", "TXT", "MX", "REDIRECT", "ALIAS", "PULLZONE", "SRV", "CAA", "PTR",
    "SCRIPT", "NS", "SVCB", "HTTPS", "TLSA",
];

pub struct Bunny {
    ids: super::Ids,
    key: String,
    url: String,
    http: Client,
}

impl Bunny {
    pub fn new(key: String) -> Self {
        Bunny {
            key,
            url: base("bunny", "https://api.bunny.net"),
            http: client(),
            ids: Default::default(),
        }
    }

    fn req(&self, method: reqwest::Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.url))
            .header("AccessKey", &self.key)
    }

    fn zone_id(&self, zone: &str) -> Result<String> {
        self.ids.get(zone, || self.find_zone(zone))
    }

    fn find_zone(&self, zone: &str) -> Result<String> {
        let res = json(
            "bunny",
            self.req(reqwest::Method::GET, "/dnszone").query(&[
                ("search", zone),
                ("perPage", "100"),
                ("view", "1"),
            ]),
        )?;
        match res["Items"].as_array().and_then(|a| {
            a.iter()
                .find(|z| z["Domain"].as_str().map(str::to_lowercase).as_deref() == Some(zone))
        }) {
            Some(z) => Ok(z["Id"].to_string()),
            None => bail!("bunny has no zone {zone}"),
        }
    }

    fn body(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<Value> {
        let Some(code) = TYPES.iter().position(|t| *t == rtype) else {
            bail!("bunny doesn't support {rtype} records")
        };
        let p: Vec<&str> = value.split_whitespace().collect();
        let name = if name == "@" {
            String::new()
        } else {
            relative(name, zone)
        };
        let mut b = json!({ "Type": code, "Name": name, "Ttl": ttl, "Value": value });
        match rtype {
            "MX" => {
                b = json!({ "Type": code, "Name": name, "Ttl": ttl, "Priority": p[0].parse::<u16>()?, "Value": p[1] })
            }
            "SRV" => {
                b = json!({ "Type": code, "Name": name, "Ttl": ttl, "Priority": p[0].parse::<u16>()?, "Weight": p[1].parse::<u16>()?, "Port": p[2].parse::<u16>()?, "Value": p[3] })
            }
            "CAA" => {
                b = json!({ "Type": code, "Name": name, "Ttl": ttl, "Flags": p[0].parse::<u8>()?, "Tag": p[1], "Value": p[2..].join(" ").trim_matches('"') })
            }
            _ => {}
        }
        Ok(b)
    }
}

impl RecordApi for Bunny {
    fn zones(&self) -> Result<Vec<String>> {
        let mut out = vec![];
        for page in 1.. {
            let res = json(
                "bunny",
                self.req(reqwest::Method::GET, "/dnszone").query(&[
                    ("page", page.to_string()),
                    ("perPage", "1000".into()),
                    ("view", "1".into()),
                ]),
            )?;
            out.extend(
                res["Items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|z| z["Domain"].as_str().map(str::to_lowercase)),
            );
            if !res["HasMoreItems"].as_bool().unwrap_or(false) {
                break;
            }
        }
        Ok(out)
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let id = self.zone_id(zone)?;
        let res = json(
            "bunny",
            self.req(reqwest::Method::GET, &format!("/dnszone/{id}")),
        )?;
        Ok(res["Records"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                let rtype = TYPES
                    .get(r["Type"].as_u64().unwrap_or(99) as usize)
                    .copied()
                    .unwrap_or("UNKNOWN")
                    .to_string();
                let v = r["Value"].as_str().unwrap_or("").to_string();
                let value = match rtype.as_str() {
                    "MX" => format!("{} {v}", r["Priority"]),
                    "SRV" => format!("{} {} {} {v}", r["Priority"], r["Weight"], r["Port"]),
                    "CAA" => format!("{} {} \"{v}\"", r["Flags"], r["Tag"].as_str().unwrap_or("")),
                    "PULLZONE" => format!("pullzone:{}", r["AcceleratedPullZoneId"]),
                    "SCRIPT" => format!("script:{v}"),
                    _ => v,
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
        let id = self.zone_id(zone)?;
        json(
            "bunny",
            self.req(reqwest::Method::PUT, &format!("/dnszone/{id}/records"))
                .json(&self.body(zone, name, rtype, ttl, value)?),
        )?;
        Ok(())
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let id = self.zone_id(zone)?;
        json(
            "bunny",
            self.req(
                reqwest::Method::POST,
                &format!("/dnszone/{id}/records/{}", rec.id),
            )
            .json(&self.body(zone, &rec.name, &rec.rtype, ttl, value)?),
        )?;
        Ok(())
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        let id = self.zone_id(zone)?;
        json(
            "bunny",
            self.req(
                reqwest::Method::DELETE,
                &format!("/dnszone/{id}/records/{}", rec.id),
            ),
        )?;
        Ok(())
    }

    fn default_ttl(&self) -> u32 {
        300
    }
}
