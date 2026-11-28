use super::{Rec, RecordApi, domain_names, items, unquote};
use crate::http::{Api, Auth};
use crate::rrset::{fqdn, relative, split_priority};
use anyhow::{Result, bail};
use reqwest::Method;
use serde_json::{Value, json};

pub struct Ionos {
    api: Api,
    ids: super::Ids,
}

impl Ionos {
    pub fn new(key: String) -> Self {
        Ionos {
            api: Api::new(
                "ionos",
                "https://api.hosting.ionos.com/dns/v1",
                Auth::Header("X-API-Key", key),
            ),
            ids: Default::default(),
        }
    }

    fn zone_list(&self) -> Result<Value> {
        self.api.get("/zones")
    }

    fn zone_id(&self, zone: &str) -> Result<String> {
        self.ids.get(zone, || {
            match items(&self.zone_list()?)
                .iter()
                .find(|z| z["name"].as_str() == Some(zone))
            {
                Some(z) => Ok(z["id"].as_str().unwrap_or_default().to_string()),
                None => bail!("ionos has no zone {zone}"),
            }
        })
    }
}

impl RecordApi for Ionos {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(domain_names(items(&self.zone_list()?), "name"))
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let id = self.zone_id(zone)?;
        let res = self.api.get(&format!("/zones/{id}"))?;
        Ok(items(&res["records"])
            .iter()
            .map(|r| {
                let rtype = r["type"].as_str().unwrap_or("").to_string();
                let c = r["content"].as_str().unwrap_or("").to_string();
                let value = match rtype.as_str() {
                    "MX" | "SRV" => format!("{} {c}", r["prio"].as_u64().unwrap_or(0)),
                    "TXT" => unquote(&c),
                    _ => c,
                };
                Rec {
                    id: r["id"].as_str().unwrap_or("").into(),
                    name: relative(r["name"].as_str().unwrap_or(""), zone),
                    readonly: false,
                    rtype,
                    ttl: r["ttl"].as_u64().unwrap_or(3600) as u32,
                    value,
                }
            })
            .collect())
    }

    fn create(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<()> {
        let id = self.zone_id(zone)?;
        let (prio, content) = split_priority(rtype, value);
        let body = json!([{ "name": fqdn(name, zone), "type": rtype, "content": content, "ttl": ttl, "prio": prio.unwrap_or(0), "disabled": false }]);
        self.api
            .send(Method::POST, &format!("/zones/{id}/records"), &body)
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let id = self.zone_id(zone)?;
        let (prio, content) = split_priority(&rec.rtype, value);
        let body =
            json!({ "content": content, "ttl": ttl, "prio": prio.unwrap_or(0), "disabled": false });
        self.api.send(
            Method::PUT,
            &format!("/zones/{id}/records/{}", rec.id),
            &body,
        )
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        let id = self.zone_id(zone)?;
        self.api.delete(&format!("/zones/{id}/records/{}", rec.id))
    }

    fn default_ttl(&self) -> u32 {
        3600
    }
}
