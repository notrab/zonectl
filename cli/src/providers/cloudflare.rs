use super::{Rec, RecordApi, domain_names, items, num, unquote};
use crate::http::{Api, Auth, pages};
use crate::rrset::{Parts, fqdn, relative};
use anyhow::{Result, bail};
use reqwest::Method;
use serde_json::{Value, json};

pub struct Cloudflare {
    api: Api,
    ids: super::Ids,
}

impl Cloudflare {
    pub fn new(token: String) -> Self {
        Cloudflare {
            api: Api::new(
                "cloudflare",
                "https://api.cloudflare.com/client/v4",
                Auth::Bearer(token),
            ),
            ids: Default::default(),
        }
    }

    /// Every page of `path`. `/zones` takes at most 50 a page; records take more.
    fn paged(&self, path: &str, per_page: &str, extra: &[(&str, &str)]) -> Result<Vec<Value>> {
        pages(|page| {
            let p = page.to_string();
            let mut q = vec![("page", p.as_str()), ("per_page", per_page)];
            q.extend_from_slice(extra);
            let res = self.api.get_with(path, &q)?;
            let more = u64::from(page) < res["result_info"]["total_pages"].as_u64().unwrap_or(1);
            Ok((items(&res["result"]).to_vec(), more))
        })
    }

    fn zone_id(&self, zone: &str) -> Result<String> {
        self.ids.get(zone, || {
            match self.paged("/zones", "50", &[("name", zone)])?.first() {
                Some(z) => Ok(z["id"].as_str().unwrap_or_default().to_string()),
                None => bail!("cloudflare has no zone {zone}"),
            }
        })
    }

    fn records_path(&self, zone: &str, rec: Option<&Rec>) -> Result<String> {
        let id = self.zone_id(zone)?;
        Ok(match rec {
            Some(r) => format!("/zones/{id}/dns_records/{}", r.id),
            None => format!("/zones/{id}/dns_records"),
        })
    }

    fn body(zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Value {
        let t = if rtype == "ALIAS" { "CNAME" } else { rtype };
        let mut b = json!({ "type": t, "name": fqdn(name, zone), "ttl": ttl });
        match Parts::parse(rtype, value) {
            Parts::Mx { priority, host } => {
                b["content"] = json!(host);
                b["priority"] = json!(priority);
            }
            Parts::Srv {
                priority,
                weight,
                port,
                target,
            } => {
                b["data"] = json!({ "priority": priority, "weight": weight, "port": port, "target": target })
            }
            Parts::Caa { flags, tag, value } => {
                b["data"] = json!({ "flags": flags, "tag": tag, "value": value })
            }
            Parts::Other(v) => b["content"] = json!(v),
        }
        b
    }
}

impl RecordApi for Cloudflare {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(domain_names(&self.paged("/zones", "50", &[])?, "name"))
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let id = self.zone_id(zone)?;
        Ok(self
            .paged(&format!("/zones/{id}/dns_records"), "100", &[])?
            .iter()
            .map(|r| {
                let name = relative(r["name"].as_str().unwrap_or(""), zone);
                let mut rtype = r["type"].as_str().unwrap_or("").to_string();
                let c = r["content"].as_str().unwrap_or("");
                let d = &r["data"];
                let value = match rtype.as_str() {
                    "MX" => Parts::Mx {
                        priority: num(&r["priority"]),
                        host: c,
                    }
                    .to_string(),
                    "SRV" => Parts::Srv {
                        priority: num(&d["priority"]),
                        weight: num(&d["weight"]),
                        port: num(&d["port"]),
                        target: d["target"].as_str().unwrap_or(""),
                    }
                    .to_string(),
                    "CAA" => Parts::Caa {
                        flags: num(&d["flags"]),
                        tag: d["tag"].as_str().unwrap_or(""),
                        value: d["value"].as_str().unwrap_or(""),
                    }
                    .to_string(),
                    "TXT" => unquote(c),
                    _ => c.to_string(),
                };
                if rtype == "CNAME" && name == "@" {
                    rtype = "ALIAS".into();
                }
                Rec {
                    id: r["id"].as_str().unwrap_or("").into(),
                    name,
                    rtype,
                    ttl: r["ttl"].as_u64().unwrap_or(1) as u32,
                    value,
                    readonly: false,
                }
            })
            .collect())
    }

    fn create(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<()> {
        if rtype == "ALIAS" && name != "@" {
            bail!("cloudflare only flattens CNAMEs at the apex; use CNAME for {name}");
        }
        let body = Self::body(zone, name, rtype, ttl, value);
        self.api
            .send(Method::POST, &self.records_path(zone, None)?, &body)
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let mut body = Self::body(zone, &rec.name, &rec.rtype, ttl, value);
        body.as_object_mut().map(|o| o.remove("type"));
        self.api
            .send(Method::PATCH, &self.records_path(zone, Some(rec))?, &body)
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        self.api.delete(&self.records_path(zone, Some(rec))?)
    }

    fn default_ttl(&self) -> u32 {
        1
    }
}
