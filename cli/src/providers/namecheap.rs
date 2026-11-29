use super::Provider;
use crate::http::{Api, Auth};
use crate::rrset::{Op, RRset};
use anyhow::{Result, bail};
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use reqwest::Method;
use std::collections::BTreeMap;

pub struct Namecheap {
    user: String,
    key: String,
    ip: String,
    api: Api,
}

type Attrs = BTreeMap<String, String>;

pub fn elements(xml: &str, tag: &str) -> Result<Vec<Attrs>> {
    let mut reader = Reader::from_str(xml);
    let mut out = vec![];
    loop {
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e)
                if e.local_name().as_ref().eq_ignore_ascii_case(tag) =>
            {
                let mut m = Attrs::new();
                for a in e.attributes().flatten() {
                    m.insert(
                        a.key.as_ref().to_lowercase(),
                        a.normalized_value(XmlVersion::Implicit1_0)?.into_owned(),
                    );
                }
                out.push(m);
            }
            Event::Eof => return Ok(out),
            _ => {}
        }
    }
}

fn check(xml: &str) -> Result<()> {
    if xml.contains("Status=\"ERROR\"") {
        let msg = xml
            .split("<Error")
            .nth(1)
            .and_then(|s| s.split('>').nth(1))
            .and_then(|s| s.split('<').next())
            .unwrap_or("request failed");
        bail!("namecheap: {}", msg.trim());
    }
    Ok(())
}

impl Namecheap {
    pub fn new(user: String, key: String, ip: String) -> Self {
        Namecheap {
            user,
            key,
            ip,
            api: Api::new(
                "namecheap",
                "https://api.namecheap.com/xml.response",
                Auth::None,
            ),
        }
    }

    fn call(&self, command: &str, params: &[(String, String)]) -> Result<String> {
        let mut q: Vec<(String, String)> = vec![
            ("ApiUser".into(), self.user.clone()),
            ("ApiKey".into(), self.key.clone()),
            ("UserName".into(), self.user.clone()),
            ("ClientIp".into(), self.ip.clone()),
            ("Command".into(), command.into()),
        ];
        q.extend_from_slice(params);
        let xml = self.api.text(self.api.req(Method::POST, "").form(&q))?;
        check(&xml)?;
        Ok(xml)
    }

    fn split(zone: &str) -> Vec<(String, String)> {
        let (sld, tld) = zone.split_once('.').unwrap_or((zone, ""));
        vec![("SLD".into(), sld.into()), ("TLD".into(), tld.into())]
    }

    fn hosts(&self, zone: &str) -> Result<(Vec<Attrs>, Option<String>)> {
        let xml = self.call("namecheap.domains.dns.getHosts", &Self::split(zone))?;
        let email = elements(&xml, "DomainDNSGetHostsResult")?
            .first()
            .and_then(|r| r.get("emailtype").cloned());
        Ok((elements(&xml, "host")?, email))
    }
}

fn to_set(h: &Attrs) -> RRset {
    let rtype = h.get("type").cloned().unwrap_or_default();
    let addr = h.get("address").cloned().unwrap_or_default();
    let value = if rtype == "MX" {
        format!(
            "{} {addr}",
            h.get("mxpref").map(String::as_str).unwrap_or("10")
        )
    } else {
        addr
    };
    let mut s = RRset::new(
        &h.get("name").cloned().unwrap_or("@".into()).to_lowercase(),
        &rtype,
        h.get("ttl").and_then(|t| t.parse().ok()),
        vec![value],
    );
    // Redirects zonectl can't write, but can delete: a new domain's parking
    // page is one, and it blocks an A record at the same name.
    s.removable = matches!(rtype.as_str(), "URL" | "URL301" | "FRAME");
    s.readonly = s.removable || rtype == "MXE";
    s
}

impl Provider for Namecheap {
    fn zones(&self) -> Result<Vec<String>> {
        let mut out = vec![];
        for page in 1.. {
            let xml = self.call(
                "namecheap.domains.getList",
                &[
                    ("PageSize".into(), "100".into()),
                    ("Page".into(), page.to_string()),
                ],
            )?;
            let batch: Vec<String> = elements(&xml, "Domain")?
                .into_iter()
                .filter_map(|d| d.get("name").map(|n| n.to_lowercase()))
                .collect();
            let done = batch.len() < 100;
            out.extend(batch);
            if done {
                return Ok(out);
            }
        }
        unreachable!()
    }

    fn list(&self, zone: &str) -> Result<Vec<RRset>> {
        let mut sets: BTreeMap<(String, String), RRset> = BTreeMap::new();
        for h in self.hosts(zone)?.0 {
            let s = to_set(&h);
            sets.entry(s.key())
                .and_modify(|e| e.values.extend(s.values.clone()))
                .or_insert(s);
        }
        Ok(sets.into_values().collect())
    }

    fn apply(&self, zone: &str, ops: &[Op]) -> Result<()> {
        let (hosts, email) = self.hosts(zone)?;
        let touched: Vec<_> = ops.iter().map(|o| o.set().key()).collect();
        let mut rows: Vec<(String, String, String, String, String)> = hosts
            .iter()
            .map(to_set)
            .zip(hosts.iter())
            .filter(|(s, _)| !touched.contains(&s.key()))
            .map(|(s, h)| {
                (
                    s.name,
                    s.rtype,
                    h.get("address").cloned().unwrap_or_default(),
                    h.get("mxpref").cloned().unwrap_or("10".into()),
                    h.get("ttl").cloned().unwrap_or("1800".into()),
                )
            })
            .collect();
        for op in ops {
            if let Op::Delete(_) = op {
                continue;
            }
            let s = op.set();
            for v in &s.values {
                let (pref, addr) = match s.rtype.as_str() {
                    "MX" => v
                        .split_once(' ')
                        .map(|(p, a)| (p.to_string(), a.to_string()))
                        .unwrap_or(("10".into(), v.clone())),
                    _ => ("10".into(), v.clone()),
                };
                rows.push((
                    s.name.clone(),
                    s.rtype.clone(),
                    addr,
                    pref,
                    s.ttl.unwrap_or(1800).to_string(),
                ));
            }
        }
        let mut params = Self::split(zone);
        for (i, (name, rtype, addr, pref, ttl)) in rows.iter().enumerate() {
            let n = i + 1;
            params.extend([
                (format!("HostName{n}"), name.clone()),
                (format!("RecordType{n}"), rtype.clone()),
                (format!("Address{n}"), addr.clone()),
                (format!("MXPref{n}"), pref.clone()),
                (format!("TTL{n}"), ttl.clone()),
            ]);
        }
        let email = if rows.iter().any(|r| r.1 == "MX") {
            Some("MX".into())
        } else {
            email.filter(|e| e != "MX")
        };
        if let Some(e) = email {
            params.push(("EmailType".into(), e));
        }
        self.call("namecheap.domains.dns.setHosts", &params)
            .map(|_| ())
    }
}
