use super::{Rec, RecordApi, split_value, unquote};
use crate::http::{base, client, json};
use crate::rrset::{fqdn, relative};
use anyhow::{Result, bail};
use reqwest::Method;
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::json;

pub struct Ionos {
    ids: super::Ids,
    key: String,
    url: String,
    http: Client,
}

impl Ionos {
    pub fn new(key: String) -> Self {
        Ionos {
            key,
            url: base("ionos", "https://api.hosting.ionos.com/dns/v1"),
            http: client(),
            ids: Default::default(),
        }
    }

    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.url))
            .header("X-API-Key", &self.key)
    }

    fn zone_id(&self, zone: &str) -> Result<String> {
        self.ids.get(zone, || self.find_zone(zone))
    }

    fn find_zone(&self, zone: &str) -> Result<String> {
        let res = json("ionos", self.req(Method::GET, "/zones"))?;
        match res
            .as_array()
            .and_then(|a| a.iter().find(|z| z["name"].as_str() == Some(zone)))
        {
            Some(z) => Ok(z["id"].as_str().unwrap_or_default().to_string()),
            None => bail!("ionos has no zone {zone}"),
        }
    }
}

impl RecordApi for Ionos {
    fn zones(&self) -> Result<Vec<String>> {
        let res = json("ionos", self.req(Method::GET, "/zones"))?;
        Ok(res
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|z| z["name"].as_str().map(str::to_lowercase))
            .collect())
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let id = self.zone_id(zone)?;
        let res = json("ionos", self.req(Method::GET, &format!("/zones/{id}")))?;
        Ok(res["records"]
            .as_array()
            .into_iter()
            .flatten()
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
        let (prio, content) = split_value(rtype, value);
        let body = json!([{ "name": fqdn(name, zone), "type": rtype, "content": content, "ttl": ttl, "prio": prio.unwrap_or(0), "disabled": false }]);
        json(
            "ionos",
            self.req(Method::POST, &format!("/zones/{id}/records"))
                .json(&body),
        )
        .map(|_| ())
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let id = self.zone_id(zone)?;
        let (prio, content) = split_value(&rec.rtype, value);
        let body =
            json!({ "content": content, "ttl": ttl, "prio": prio.unwrap_or(0), "disabled": false });
        json(
            "ionos",
            self.req(Method::PUT, &format!("/zones/{id}/records/{}", rec.id))
                .json(&body),
        )
        .map(|_| ())
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        let id = self.zone_id(zone)?;
        json(
            "ionos",
            self.req(Method::DELETE, &format!("/zones/{id}/records/{}", rec.id)),
        )
        .map(|_| ())
    }

    fn default_ttl(&self) -> u32 {
        3600
    }
}
