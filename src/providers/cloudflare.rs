use super::{Rec, RecordApi, split_value, unquote};
use crate::http::{base, client, json};
use crate::rrset::{fqdn, relative};
use anyhow::{Result, bail};
use reqwest::Method;
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{Value, json};

pub struct Cloudflare {
    ids: super::Ids,
    token: String,
    url: String,
    http: Client,
}

impl Cloudflare {
    pub fn new(token: String) -> Self {
        Cloudflare {
            token,
            url: base("cloudflare", "https://api.cloudflare.com/client/v4"),
            http: client(),
            ids: Default::default(),
        }
    }

    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.url))
            .bearer_auth(&self.token)
    }

    fn paged(&self, path: &str, extra: &[(&str, &str)]) -> Result<Vec<Value>> {
        let mut out = vec![];
        for page in 1.. {
            let p = page.to_string();
            let mut q = vec![("page", p.as_str()), ("per_page", "100")];
            q.extend_from_slice(extra);
            let res = json("cloudflare", self.req(Method::GET, path).query(&q))?;
            out.extend(res["result"].as_array().cloned().unwrap_or_default());
            if page >= res["result_info"]["total_pages"].as_u64().unwrap_or(1) {
                break;
            }
        }
        Ok(out)
    }

    fn zone_id(&self, zone: &str) -> Result<String> {
        self.ids.get(zone, || self.find_zone(zone))
    }

    fn find_zone(&self, zone: &str) -> Result<String> {
        match self.paged("/zones", &[("name", zone)])?.first() {
            Some(z) => Ok(z["id"].as_str().unwrap_or_default().to_string()),
            None => bail!("cloudflare has no zone {zone}"),
        }
    }

    fn body(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Value {
        let (prio, rest) = split_value(rtype, value);
        let p: Vec<&str> = rest.split_whitespace().collect();
        let t = if rtype == "ALIAS" { "CNAME" } else { rtype };
        let mut b = json!({ "type": t, "name": fqdn(name, zone), "ttl": ttl });
        match rtype {
            "MX" => {
                b["content"] = json!(rest);
                b["priority"] = json!(prio);
            }
            "SRV" => {
                b["data"] = json!({ "priority": prio, "weight": p[0].parse::<u16>().unwrap_or(0), "port": p[1].parse::<u16>().unwrap_or(0), "target": p[2] })
            }
            "CAA" => {
                b["data"] = json!({ "flags": p[0].parse::<u8>().unwrap_or(0), "tag": p[1], "value": p[2..].join(" ").trim_matches('"') })
            }
            _ => b["content"] = json!(value),
        }
        b
    }
}

impl RecordApi for Cloudflare {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(self
            .paged("/zones", &[])?
            .iter()
            .filter_map(|z| z["name"].as_str().map(str::to_lowercase))
            .collect())
    }

    fn records(&self, zone: &str) -> Result<Vec<Rec>> {
        let id = self.zone_id(zone)?;
        Ok(self
            .paged(&format!("/zones/{id}/dns_records"), &[])?
            .iter()
            .map(|r| {
                let name = relative(r["name"].as_str().unwrap_or(""), zone);
                let mut rtype = r["type"].as_str().unwrap_or("").to_string();
                let c = r["content"].as_str().unwrap_or("").to_string();
                let d = &r["data"];
                let value = match rtype.as_str() {
                    "MX" => format!("{} {c}", r["priority"]),
                    "SRV" => format!(
                        "{} {} {} {}",
                        d["priority"],
                        d["weight"],
                        d["port"],
                        d["target"].as_str().unwrap_or("")
                    ),
                    "CAA" => format!(
                        "{} {} \"{}\"",
                        d["flags"],
                        d["tag"].as_str().unwrap_or(""),
                        d["value"].as_str().unwrap_or("")
                    ),
                    "TXT" => unquote(&c),
                    _ => c,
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
        let id = self.zone_id(zone)?;
        json(
            "cloudflare",
            self.req(Method::POST, &format!("/zones/{id}/dns_records"))
                .json(&self.body(zone, name, rtype, ttl, value)),
        )?;
        Ok(())
    }

    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()> {
        let id = self.zone_id(zone)?;
        let mut body = self.body(zone, &rec.name, &rec.rtype, ttl, value);
        body.as_object_mut().map(|o| o.remove("type"));
        json(
            "cloudflare",
            self.req(
                Method::PATCH,
                &format!("/zones/{id}/dns_records/{}", rec.id),
            )
            .json(&body),
        )?;
        Ok(())
    }

    fn delete(&self, zone: &str, rec: &Rec) -> Result<()> {
        let id = self.zone_id(zone)?;
        json(
            "cloudflare",
            self.req(
                Method::DELETE,
                &format!("/zones/{id}/dns_records/{}", rec.id),
            ),
        )?;
        Ok(())
    }

    fn default_ttl(&self) -> u32 {
        1
    }
}
