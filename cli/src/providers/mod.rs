mod bunny;
mod cloudflare;
mod digitalocean;
mod dnsimple;
mod godaddy;
mod ionos;
mod manual;
mod namecheap;
mod porkbun;
pub mod route53;
mod vercel;

use crate::config::Account;
use crate::rrset::{Op, RRset, canonical};
use crate::secrets;
use anyhow::{Result, bail};
use std::collections::BTreeMap;

pub trait Provider: Send + Sync {
    fn zones(&self) -> Result<Vec<String>>;
    fn list(&self, zone: &str) -> Result<Vec<RRset>>;
    fn list_for(&self, zone: &str, _hints: &[(String, String)]) -> Result<Vec<RRset>> {
        self.list(zone)
    }
    fn apply(&self, zone: &str, ops: &[Op]) -> Result<()>;
    fn writable(&self) -> bool {
        true
    }
    fn min_ttl(&self) -> u32 {
        0
    }
}

#[derive(Default)]
pub struct Ids(std::sync::Mutex<BTreeMap<String, String>>);

impl Ids {
    pub fn get(&self, zone: &str, find: impl FnOnce() -> Result<String>) -> Result<String> {
        if let Some(id) = self.0.lock().unwrap().get(zone) {
            return Ok(id.clone());
        }
        let id = find()?;
        self.0.lock().unwrap().insert(zone.into(), id.clone());
        Ok(id)
    }
}

pub struct Spec {
    /// What `--provider` and the config file call it.
    pub name: &'static str,
    /// How people know it, for pickers.
    pub title: &'static str,
    /// What it needs, in a few words, for pickers.
    pub hint: &'static str,
    pub secrets: &'static [&'static str],
    pub options: &'static [&'static str],
    pub note: &'static str,
}

impl Spec {
    /// Whether zonectl talks to the provider's API, so it can list and change
    /// domains itself. Only `manual` can't.
    pub fn has_api(&self) -> bool {
        self.name != "manual"
    }
}

pub const SPECS: &[Spec] = &[
    Spec {
        name: "bunny",
        title: "bunny.net",
        hint: "Account API key from dash.bunny.net",
        secrets: &["api_key"],
        options: &[],
        note: "Account API key from dash.bunny.net > Account > API",
    },
    Spec {
        name: "cloudflare",
        title: "Cloudflare",
        hint: "API token with Zone:DNS:Edit",
        secrets: &["token"],
        options: &[],
        note: "API token with Zone:DNS:Edit (and Zone:Read)",
    },
    Spec {
        name: "porkbun",
        title: "Porkbun",
        hint: "API key, with API access on for each domain",
        secrets: &["api_key", "secret_key"],
        options: &[],
        note: "Enable API access per domain in the Porkbun dashboard",
    },
    Spec {
        name: "namecheap",
        title: "Namecheap",
        hint: "API key and an allowlisted IP",
        secrets: &["api_key"],
        options: &["username", "client_ip"],
        note: "Enable the API and allowlist client_ip (your public IP) under Profile > Tools",
    },
    Spec {
        name: "godaddy",
        title: "GoDaddy",
        hint: "Production API key and secret",
        secrets: &["api_key", "api_secret"],
        options: &[],
        note: "Production key from developer.godaddy.com; GoDaddy limits API access to larger accounts",
    },
    Spec {
        name: "route53",
        title: "AWS Route 53",
        hint: "IAM access key with Route 53 permissions",
        secrets: &["access_key_id", "secret_access_key"],
        options: &[],
        note: "IAM user with route53:List*, route53:Get*, route53:ChangeResourceRecordSets",
    },
    Spec {
        name: "ionos",
        title: "IONOS",
        hint: "Key from developer.hosting.ionos.com",
        secrets: &["api_key"],
        options: &[],
        note: "Key from developer.hosting.ionos.com, written as prefix.secret",
    },
    Spec {
        name: "dnsimple",
        title: "DNSimple",
        hint: "Account API token",
        secrets: &["token"],
        options: &[],
        note: "Account API token from dnsimple.com > Account > Automation (user tokens also need --option account_id=...)",
    },
    Spec {
        name: "vercel",
        title: "Vercel",
        hint: "Token from vercel.com/account/tokens",
        secrets: &["token"],
        options: &[],
        note: "Token from vercel.com/account/tokens; add --option team_id=... for team domains",
    },
    Spec {
        name: "digitalocean",
        title: "DigitalOcean",
        hint: "Personal access token",
        secrets: &["token"],
        options: &[],
        note: "Personal access token with domain read and write scopes",
    },
    Spec {
        name: "manual",
        title: "No DNS API (123-reg, Fasthosts, …)",
        hint: "Reads public DNS and tells you what to change",
        secrets: &[],
        options: &[],
        note: "Any registrar without a DNS API (123-reg, Fasthosts, ...). Reads public DNS; writes print what to change in the dashboard",
    },
];

const ALIASES: [(&str, &str); 4] = [
    ("123-reg", "manual"),
    ("fasthosts", "manual"),
    ("other", "manual"),
    ("aws", "route53"),
];

/// The provider names `--provider` lists: every provider plus the aliases
/// people reach for. `other` still works but is left out of the list.
pub fn names() -> Vec<&'static str> {
    SPECS
        .iter()
        .map(|s| s.name)
        .chain(ALIASES.iter().map(|(a, _)| *a).filter(|a| *a != "other"))
        .collect()
}

/// `--provider` values, for `account add --help` and typo suggestions.
pub fn possible_values() -> clap::builder::PossibleValuesParser {
    let hidden = clap::builder::PossibleValue::new("other").hide(true);
    clap::builder::PossibleValuesParser::new(
        names()
            .into_iter()
            .map(clap::builder::PossibleValue::new)
            .chain([hidden]),
    )
}

pub fn spec(provider: &str) -> Result<&'static Spec> {
    let provider = ALIASES
        .iter()
        .find(|(a, _)| *a == provider)
        .map_or(provider, |(_, p)| p);
    match SPECS.iter().find(|s| s.name == provider) {
        Some(s) => Ok(s),
        None => bail!(
            "unknown provider \"{provider}\"; expected one of {}",
            SPECS.iter().map(|s| s.name).collect::<Vec<_>>().join(", ")
        ),
    }
}

pub fn build(account_name: &str, account: &Account) -> Result<Box<dyn Provider>> {
    let spec = spec(&account.provider)?;
    let mut s = BTreeMap::new();
    for field in spec.secrets {
        let reference = account
            .secrets
            .get(*field)
            .map(String::as_str)
            .unwrap_or("keychain");
        s.insert(*field, secrets::resolve(account_name, field, reference)?);
    }
    let opt = |k: &str| -> Result<String> {
        match account.options.get(k) {
            Some(v) => Ok(v.clone()),
            None => bail!(
                "{account_name} needs option {k}; set it with `zonectl account add {account_name} --provider {} --option {k}=...`",
                spec.name
            ),
        }
    };
    let take = |k: &str| s[k].clone();
    Ok(match spec.name {
        "bunny" => Box::new(PerRecord(bunny::Bunny::new(take("api_key")))),
        "cloudflare" => Box::new(PerRecord(cloudflare::Cloudflare::new(take("token")))),
        "porkbun" => Box::new(PerRecord(porkbun::Porkbun::new(
            take("api_key"),
            take("secret_key"),
        ))),
        "ionos" => Box::new(PerRecord(ionos::Ionos::new(take("api_key")))),
        "dnsimple" => Box::new(PerRecord(dnsimple::Dnsimple::new(
            take("token"),
            account.options.get("account_id").cloned(),
        ))),
        "vercel" => Box::new(PerRecord(vercel::Vercel::new(
            take("token"),
            account.options.get("team_id").cloned(),
        ))),
        "digitalocean" => Box::new(PerRecord(digitalocean::DigitalOcean::new(take("token")))),
        "namecheap" => Box::new(namecheap::Namecheap::new(
            opt("username")?,
            take("api_key"),
            opt("client_ip")?,
        )),
        "godaddy" => Box::new(godaddy::GoDaddy::new(take("api_key"), take("api_secret"))),
        "route53" => Box::new(route53::Route53::new(
            take("access_key_id"),
            take("secret_access_key"),
            std::env::var("AWS_SESSION_TOKEN").ok(),
        )),
        "manual" => Box::new(manual::Manual),
        _ => unreachable!(),
    })
}

pub struct Rec {
    pub id: String,
    pub name: String,
    pub rtype: String,
    pub ttl: u32,
    pub value: String,
    pub readonly: bool,
}

pub trait RecordApi: Send + Sync {
    fn zones(&self) -> Result<Vec<String>>;
    fn records(&self, zone: &str) -> Result<Vec<Rec>>;
    fn create(&self, zone: &str, name: &str, rtype: &str, ttl: u32, value: &str) -> Result<()>;
    fn update(&self, zone: &str, rec: &Rec, ttl: u32, value: &str) -> Result<()>;
    fn delete(&self, zone: &str, rec: &Rec) -> Result<()>;
    fn default_ttl(&self) -> u32;
    fn min_ttl(&self) -> u32 {
        0
    }
}

pub struct PerRecord<T>(pub T);

pub fn group(recs: Vec<Rec>) -> Vec<RRset> {
    let mut sets: BTreeMap<(String, String), RRset> = BTreeMap::new();
    for r in recs {
        let s = sets
            .entry((r.name.clone(), r.rtype.clone()))
            .or_insert_with(|| RRset::new(&r.name, &r.rtype, Some(r.ttl), vec![]));
        s.values.push(r.value);
        s.readonly |= r.readonly;
    }
    sets.into_values()
        .map(|mut s| {
            s.values.sort();
            s
        })
        .collect()
}

pub fn ordered(ops: &[Op]) -> Vec<&Op> {
    let rank = |o: &Op| match o {
        Op::Delete(_) => 0,
        Op::Update { .. } => 1,
        Op::Create(_) => 2,
    };
    let mut v: Vec<&Op> = ops.iter().collect();
    v.sort_by_key(|o| rank(o));
    v
}

impl<T: RecordApi> Provider for PerRecord<T> {
    fn zones(&self) -> Result<Vec<String>> {
        self.0.zones()
    }

    fn list(&self, zone: &str) -> Result<Vec<RRset>> {
        Ok(group(self.0.records(zone)?))
    }

    fn min_ttl(&self) -> u32 {
        self.0.min_ttl()
    }

    fn apply(&self, zone: &str, ops: &[Op]) -> Result<()> {
        let api = &self.0;
        let recs = api.records(zone)?;
        let of = |s: &RRset| {
            recs.iter()
                .filter(|r| r.name == s.name && r.rtype == s.rtype)
                .collect::<Vec<_>>()
        };
        for op in ordered(ops) {
            match op {
                Op::Delete(s) => {
                    for r in of(s) {
                        api.delete(zone, r)?;
                    }
                }
                Op::Create(s) => {
                    for v in &s.values {
                        api.create(
                            zone,
                            &s.name,
                            &s.rtype,
                            s.ttl.unwrap_or(api.default_ttl()),
                            v,
                        )?;
                    }
                }
                Op::Update { after, .. } => {
                    let ttl = after.ttl.unwrap_or(api.default_ttl());
                    let wanted: Vec<String> = after
                        .values
                        .iter()
                        .map(|v| canonical(&after.rtype, v))
                        .collect();
                    let current = of(after);
                    let mut missing: Vec<&String> = after
                        .values
                        .iter()
                        .filter(|v| {
                            !current.iter().any(|r| {
                                canonical(&r.rtype, &r.value) == canonical(&after.rtype, v)
                            })
                        })
                        .collect();
                    for r in current {
                        if wanted.contains(&canonical(&r.rtype, &r.value)) {
                            if r.ttl != ttl {
                                api.update(zone, r, ttl, &r.value)?;
                            }
                        } else if let Some(v) = missing.pop() {
                            api.update(zone, r, ttl, v)?;
                        } else {
                            api.delete(zone, r)?;
                        }
                    }
                    for v in missing {
                        api.create(zone, &after.name, &after.rtype, ttl, v)?;
                    }
                }
            }
        }
        Ok(())
    }
}

pub fn split_value(rtype: &str, value: &str) -> (Option<u16>, String) {
    let parts: Vec<&str> = value.split_whitespace().collect();
    match rtype {
        "MX" if parts.len() == 2 => (parts[0].parse().ok(), parts[1].to_string()),
        "SRV" if parts.len() == 4 => (parts[0].parse().ok(), parts[1..].join(" ")),
        _ => (None, value.to_string()),
    }
}

pub fn unquote(v: &str) -> String {
    let t = v.trim();
    if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        route53::txt_decode(t)
    } else {
        t.to_string()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unquote_keeps_escaped_quotes_and_joins_chunks() {
        assert_eq!(super::unquote(r#""say \"hi\"""#), r#"say "hi""#);
        assert_eq!(
            super::unquote(r#""v=DKIM1; k=rsa; " "p=MIIB""#),
            "v=DKIM1; k=rsa; p=MIIB"
        );
        assert_eq!(super::unquote("plain text"), "plain text");
    }
}
