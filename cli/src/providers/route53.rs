use super::Provider;
use crate::http::{base, client, send};
use crate::rrset::{Op, RRset, fqdn, host, relative};
use anyhow::{Result, bail};
use hmac::{Hmac, KeyInit, Mac};
use reqwest::Method;
use reqwest::blocking::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub struct Route53 {
    key_id: String,
    secret: String,
    token: Option<String>,
    url: String,
    http: Client,
}

fn hmac(key: &[u8], data: &str) -> Vec<u8> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).expect("hmac key");
    m.update(data.as_bytes());
    m.finalize().into_bytes().to_vec()
}

fn sha_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn canonical_query(query: &[(String, String)]) -> String {
    let mut q: Vec<_> = query.iter().map(|(k, v)| (encode(k), encode(v))).collect();
    q.sort();
    q.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

pub struct Signed {
    pub authorization: String,
    pub headers: Vec<(String, String)>,
}

#[allow(clippy::too_many_arguments)]
pub fn sign(
    method: &str,
    host: &str,
    path: &str,
    query: &[(String, String)],
    body: &[u8],
    key_id: &str,
    secret: &str,
    token: Option<&str>,
    amz_date: &str,
    region: &str,
    service: &str,
) -> Signed {
    let date = &amz_date[..8];
    let canonical_query = canonical_query(query);
    let mut headers = vec![
        ("host".to_string(), host.to_string()),
        ("x-amz-date".to_string(), amz_date.to_string()),
    ];
    if let Some(t) = token {
        headers.push(("x-amz-security-token".into(), t.into()));
    }
    let canonical_headers: String = headers.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let signed_headers = headers
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let request = format!(
        "{method}\n{path}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{}",
        sha_hex(body)
    );
    let scope = format!("{date}/{region}/{service}/aws4_request");
    let to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        sha_hex(request.as_bytes())
    );
    let k = hmac(format!("AWS4{secret}").as_bytes(), date);
    let k = hmac(&k, region);
    let k = hmac(&k, service);
    let k = hmac(&k, "aws4_request");
    let signature = hex::encode(hmac(&k, &to_sign));
    Signed {
        authorization: format!(
            "AWS4-HMAC-SHA256 Credential={key_id}/{scope}, SignedHeaders={signed_headers}, Signature={signature}"
        ),
        headers: headers.into_iter().filter(|(k, _)| k != "host").collect(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ZonesResponse {
    hosted_zones: Zones,
    #[serde(default)]
    is_truncated: bool,
    next_marker: Option<String>,
}

#[derive(Deserialize)]
struct Zones {
    #[serde(rename = "HostedZone", default)]
    items: Vec<Zone>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Zone {
    id: String,
    name: String,
    config: Option<ZoneConfig>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ZoneConfig {
    #[serde(default)]
    private_zone: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SetsResponse {
    resource_record_sets: Sets,
    #[serde(default)]
    is_truncated: bool,
    next_record_name: Option<String>,
    next_record_type: Option<String>,
}

#[derive(Deserialize)]
struct Sets {
    #[serde(rename = "ResourceRecordSet", default)]
    items: Vec<Set>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Set {
    name: String,
    #[serde(rename = "Type")]
    rtype: String,
    #[serde(rename = "TTL")]
    ttl: Option<u32>,
    resource_records: Option<Values>,
    alias_target: Option<Alias>,
    set_identifier: Option<String>,
}

#[derive(Deserialize)]
struct Values {
    #[serde(rename = "ResourceRecord", default)]
    items: Vec<Value>,
}

#[derive(Deserialize)]
struct Value {
    #[serde(rename = "Value")]
    value: String,
}

#[derive(Deserialize)]
struct Alias {
    #[serde(rename = "DNSName")]
    dns_name: String,
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn txt_encode(text: &str) -> String {
    text.as_bytes()
        .chunks(255)
        .map(|c| {
            format!(
                "\"{}\"",
                String::from_utf8_lossy(c)
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn txt_decode(v: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => out.extend(chars.next()),
            c if quoted => out.push(c),
            _ => {}
        }
    }
    out
}

impl Route53 {
    pub fn new(key_id: String, secret: String, token: Option<String>) -> Self {
        Route53 {
            key_id,
            secret,
            token,
            url: base("route53", "https://route53.amazonaws.com"),
            http: client(),
        }
    }

    fn call(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        body: Option<String>,
    ) -> Result<String> {
        let now = time::OffsetDateTime::now_utc().format(time::macros::format_description!(
            "[year][month][day]T[hour][minute][second]Z"
        ))?;
        let host = self
            .url
            .split("://")
            .nth(1)
            .unwrap_or("")
            .trim_end_matches('/');
        let bytes = body.clone().unwrap_or_default();
        let s = sign(
            method.as_str(),
            host,
            path,
            query,
            bytes.as_bytes(),
            &self.key_id,
            &self.secret,
            self.token.as_deref(),
            &now,
            "us-east-1",
            "route53",
        );
        let q = canonical_query(query);
        let url = if q.is_empty() {
            format!("{}{path}", self.url)
        } else {
            format!("{}{path}?{q}", self.url)
        };
        let mut req = self
            .http
            .request(method, url)
            .header("Authorization", s.authorization);
        for (k, v) in s.headers {
            req = req.header(k, v);
        }
        if let Some(b) = body {
            req = req.header("content-type", "application/xml").body(b);
        }
        send("route53", req)
    }

    fn all_zones(&self) -> Result<Vec<Zone>> {
        let mut out = vec![];
        let mut marker: Option<String> = None;
        loop {
            let q: Vec<(String, String)> = marker
                .iter()
                .map(|m| ("marker".to_string(), m.clone()))
                .collect();
            let res: ZonesResponse = quick_xml::de::from_str(&self.call(
                Method::GET,
                "/2013-04-01/hostedzone",
                &q,
                None,
            )?)?;
            out.extend(
                res.hosted_zones
                    .items
                    .into_iter()
                    .filter(|z| !z.config.as_ref().is_some_and(|c| c.private_zone)),
            );
            if !res.is_truncated {
                return Ok(out);
            }
            marker = res.next_marker;
        }
    }

    fn zone_id(&self, zone: &str) -> Result<String> {
        match self
            .all_zones()?
            .into_iter()
            .find(|z| z.name.trim_end_matches('.') == zone)
        {
            Some(z) => Ok(z.id.trim_start_matches("/hostedzone/").to_string()),
            None => bail!("route53 has no public hosted zone {zone}"),
        }
    }

    fn raw_sets(&self, id: &str) -> Result<Vec<Set>> {
        let mut out = vec![];
        let mut next: Vec<(String, String)> = vec![];
        loop {
            let path = format!("/2013-04-01/hostedzone/{id}/rrset");
            let res: SetsResponse =
                quick_xml::de::from_str(&self.call(Method::GET, &path, &next, None)?)?;
            out.extend(res.resource_record_sets.items);
            if !res.is_truncated {
                return Ok(out);
            }
            next = vec![
                ("name".into(), res.next_record_name.unwrap_or_default()),
                ("type".into(), res.next_record_type.unwrap_or_default()),
            ];
        }
    }

    fn change(op: &str, name: &str, rtype: &str, ttl: u32, values: &[String]) -> String {
        let values: String = values
            .iter()
            .map(|v| {
                format!(
                    "<ResourceRecord><Value>{}</Value></ResourceRecord>",
                    xml_escape(v)
                )
            })
            .collect();
        format!(
            "<Change><Action>{op}</Action><ResourceRecordSet><Name>{name}.</Name><Type>{rtype}</Type><TTL>{ttl}</TTL><ResourceRecords>{values}</ResourceRecords></ResourceRecordSet></Change>"
        )
    }

    fn encoded(zone: &str, op: &str, s: &RRset) -> String {
        let values: Vec<String> = s
            .values
            .iter()
            .map(|v| {
                if s.rtype == "TXT" {
                    txt_encode(v)
                } else {
                    v.clone()
                }
            })
            .collect();
        Self::change(
            op,
            &fqdn(&s.name, zone),
            &s.rtype,
            s.ttl.unwrap_or(300),
            &values,
        )
    }
}

impl Provider for Route53 {
    fn zones(&self) -> Result<Vec<String>> {
        Ok(self
            .all_zones()?
            .into_iter()
            .map(|z| z.name.trim_end_matches('.').to_lowercase())
            .collect())
    }

    fn list(&self, zone: &str) -> Result<Vec<RRset>> {
        let id = self.zone_id(zone)?;
        Ok(self
            .raw_sets(&id)?
            .into_iter()
            .map(|s| {
                let name = relative(&s.name.replace("\\052", "*"), zone);
                let mut set = match s.alias_target {
                    Some(a) => {
                        let alias = format!("alias:{}", host(&a.dns_name));
                        RRset::new(&name, &s.rtype, None, vec![alias])
                    }
                    None => {
                        let values = s
                            .resource_records
                            .map(|v| v.items)
                            .unwrap_or_default()
                            .into_iter()
                            .map(|v| match s.rtype.as_str() {
                                "TXT" => txt_decode(&v.value),
                                _ => v.value,
                            })
                            .collect();
                        RRset::new(&name, &s.rtype, s.ttl, values)
                    }
                };
                set.readonly = set.values.iter().any(|v| v.starts_with("alias:"))
                    || s.set_identifier.is_some();
                set
            })
            .collect())
    }

    fn apply(&self, zone: &str, ops: &[Op]) -> Result<()> {
        let id = self.zone_id(zone)?;
        let raw = if ops.iter().any(|o| matches!(o, Op::Delete(_))) {
            self.raw_sets(&id)?
        } else {
            vec![]
        };
        let mut changes = String::new();
        for op in ops {
            changes += &match op {
                Op::Create(s) => Self::encoded(zone, "CREATE", s),
                Op::Update { after, .. } => Self::encoded(zone, "UPSERT", after),
                Op::Delete(s) => {
                    let name = fqdn(&s.name, zone);
                    let Some(r) = raw.iter().find(|r| {
                        r.rtype == s.rtype
                            && r.name.trim_end_matches('.').replace("\\052", "*") == name
                    }) else {
                        bail!(
                            "{} {} disappeared before it could be deleted",
                            s.name,
                            s.rtype
                        );
                    };
                    let values: Vec<String> = r
                        .resource_records
                        .iter()
                        .flat_map(|v| v.items.iter().map(|x| x.value.clone()))
                        .collect();
                    Self::change("DELETE", &name, &r.rtype, r.ttl.unwrap_or(300), &values)
                }
            };
        }
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ChangeResourceRecordSetsRequest xmlns=\"https://route53.amazonaws.com/doc/2013-04-01/\"><ChangeBatch><Changes>{changes}</Changes></ChangeBatch></ChangeResourceRecordSetsRequest>"
        );
        let path = format!("/2013-04-01/hostedzone/{id}/rrset");
        self.call(Method::POST, &path, &[], Some(body)).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_the_aws_get_vanilla_vector() {
        let s = sign(
            "GET",
            "example.amazonaws.com",
            "/",
            &[],
            b"",
            "AKIDEXAMPLE",
            "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
            None,
            "20150830T123600Z",
            "us-east-1",
            "service",
        );
        assert!(
            s.authorization.ends_with(
                "Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"
            ),
            "{}",
            s.authorization
        );
    }

    #[test]
    fn txt_round_trips_with_quotes_and_long_values() {
        let long = "k=".to_string() + &"A".repeat(400);
        assert_eq!(txt_decode(&txt_encode(&long)), long);
        assert_eq!(txt_decode(&txt_encode("say \"hi\"")), "say \"hi\"");
    }
}
