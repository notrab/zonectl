use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RRset {
    pub name: String,
    #[serde(rename = "type")]
    pub rtype: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttl: Option<u32>,
    pub values: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub readonly: bool,
    /// Managed, but `rm` may still delete it, like a registrar's parking redirect.
    #[serde(skip)]
    pub removable: bool,
}

fn is_false(b: &bool) -> bool {
    !b
}

impl RRset {
    pub fn new(name: &str, rtype: &str, ttl: Option<u32>, values: Vec<String>) -> Self {
        RRset {
            name: name.into(),
            rtype: rtype.to_uppercase(),
            ttl,
            values,
            readonly: false,
            removable: false,
        }
    }

    pub fn key(&self) -> (String, String) {
        (self.name.clone(), self.rtype.clone())
    }

    fn canon(&self) -> BTreeSet<String> {
        self.values
            .iter()
            .map(|v| canonical(&self.rtype, v))
            .collect()
    }

    pub fn same_values(&self, other: &RRset) -> bool {
        self.canon() == other.canon()
    }

    pub fn is_system(&self) -> bool {
        self.readonly || self.rtype == "SOA" || (self.rtype == "NS" && self.name == "@")
    }

    /// An error for records the provider manages, such as SOA, apex NS and pull zones.
    pub fn ensure_editable(&self) -> Result<()> {
        if self.is_system() {
            bail!(
                "{} {} is managed by the provider and can't be changed here",
                self.name,
                self.rtype
            );
        }
        Ok(())
    }

    /// Like `ensure_editable`, but lets through managed records `rm` may delete.
    pub fn ensure_removable(&self) -> Result<()> {
        if self.removable {
            return Ok(());
        }
        self.ensure_editable()
    }

    /// Whether the set has type `rtype` (any case) and the relative name `name`,
    /// where each is given.
    pub fn matches(&self, rtype: Option<&str>, name: Option<&str>) -> bool {
        rtype.is_none_or(|t| self.rtype.eq_ignore_ascii_case(t))
            && name.is_none_or(|n| self.name == n)
    }

    /// Those of `values` that aren't in this set, compared the way the type compares them.
    pub fn missing<'a>(&self, values: &'a [String]) -> Vec<&'a String> {
        let have = self.canon();
        values
            .iter()
            .filter(|v| !have.contains(&canonical(&self.rtype, v)))
            .collect()
    }
}

pub fn relative(name: &str, zone: &str) -> String {
    let n = name.trim().trim_end_matches('.').to_lowercase();
    let z = zone.trim_end_matches('.').to_lowercase();
    if n.is_empty() || n == "@" || n == z {
        "@".into()
    } else if let Some(stripped) = n.strip_suffix(&format!(".{z}")) {
        stripped.into()
    } else {
        n
    }
}

pub fn fqdn(name: &str, zone: &str) -> String {
    match relative(name, zone).as_str() {
        "@" => zone.to_string(),
        n => format!("{n}.{zone}"),
    }
}

pub fn host(v: &str) -> String {
    let v = v.trim();
    if v == "." {
        ".".into()
    } else {
        v.trim_end_matches('.').to_lowercase()
    }
}

/// The fields of an MX, SRV or CAA value, which most APIs store separately.
/// Any other type, or a value that doesn't parse, is `Other`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Parts<'a> {
    Mx {
        priority: u16,
        host: &'a str,
    },
    Srv {
        priority: u16,
        weight: u16,
        port: u16,
        target: &'a str,
    },
    Caa {
        flags: u8,
        tag: &'a str,
        value: &'a str,
    },
    Other(&'a str),
}

/// The first word of `s`, and the rest.
fn word(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.split_once(char::is_whitespace) {
        Some((w, rest)) => (w, rest.trim_start()),
        None => (s, ""),
    }
}

/// `s` if it's exactly one word.
fn one_word(s: &str) -> Option<&str> {
    (!s.is_empty() && !s.contains(char::is_whitespace)).then_some(s)
}

impl<'a> Parts<'a> {
    pub fn parse(rtype: &str, v: &'a str) -> Self {
        Self::fields(rtype, v).unwrap_or(Parts::Other(v))
    }

    fn fields(rtype: &str, v: &'a str) -> Option<Self> {
        let (first, rest) = word(v);
        Some(match rtype {
            "MX" => Parts::Mx {
                priority: first.parse().ok()?,
                host: one_word(rest)?,
            },
            "SRV" => {
                let (weight, rest) = word(rest);
                let (port, target) = word(rest);
                Parts::Srv {
                    priority: first.parse().ok()?,
                    weight: weight.parse().ok()?,
                    port: port.parse().ok()?,
                    target: one_word(target)?,
                }
            }
            "CAA" => {
                let (tag, value) = word(rest);
                if tag.is_empty() || value.is_empty() {
                    return None;
                }
                Parts::Caa {
                    flags: first.parse().ok()?,
                    tag,
                    value: value.trim_matches('"'),
                }
            }
            _ => return None,
        })
    }
}

/// Zone-file presentation, the form zonectl shows and compares.
impl fmt::Display for Parts<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Parts::Mx { priority, host } => write!(f, "{priority} {host}"),
            Parts::Srv {
                priority,
                weight,
                port,
                target,
            } => write!(f, "{priority} {weight} {port} {target}"),
            Parts::Caa { flags, tag, value } => write!(f, "{flags} {tag} \"{value}\""),
            Parts::Other(v) => f.write_str(v),
        }
    }
}

/// An MX or SRV value's priority, for APIs that store it apart, and the rest
/// of the value. Other values come back whole.
pub fn split_priority(rtype: &str, v: &str) -> (Option<u16>, String) {
    match Parts::parse(rtype, v) {
        Parts::Mx { priority, host } => (Some(priority), host.to_string()),
        Parts::Srv {
            priority,
            weight,
            port,
            target,
        } => (Some(priority), format!("{weight} {port} {target}")),
        _ => (None, v.to_string()),
    }
}

pub fn canonical(rtype: &str, v: &str) -> String {
    match (rtype, Parts::parse(rtype, v)) {
        ("A", _) => v.trim().into(),
        ("AAAA", _) => v
            .trim()
            .parse::<Ipv6Addr>()
            .map(|a| a.to_string())
            .unwrap_or_else(|_| v.trim().to_lowercase()),
        ("CNAME" | "NS" | "PTR" | "ALIAS", _) => host(v),
        (_, Parts::Mx { priority, host: h }) => format!("{priority} {}", host(h)),
        (
            _,
            Parts::Srv {
                priority,
                weight,
                port,
                target,
            },
        ) => format!("{priority} {weight} {port} {}", host(target)),
        (_, Parts::Caa { flags, tag, value }) => {
            format!("{flags} {} {value}", tag.to_lowercase())
        }
        _ => v.to_string(),
    }
}

/// Every record type zonectl writes.
pub const TYPES: [&str; 14] = [
    "A", "AAAA", "ALIAS", "CAA", "CNAME", "HTTPS", "MX", "NS", "PTR", "SRV", "SSHFP", "SVCB",
    "TLSA", "TXT",
];

pub fn validate(set: &RRset) -> Result<()> {
    let n = &set.name;
    if !TYPES.contains(&set.rtype.as_str()) {
        bail!(
            "\"{}\" isn't a record type zonectl writes; use one of {}",
            set.rtype,
            TYPES.join(", ")
        );
    }
    check_name(n)?;
    if set.values.is_empty() {
        bail!("{} {} needs at least one value", n, set.rtype);
    }
    if set.rtype == "CNAME" && n == "@" {
        bail!("a CNAME can't be at the zone apex; use ALIAS if the provider supports it");
    }
    if set.rtype == "CNAME" && set.values.len() > 1 {
        bail!("{n} can only have one CNAME value");
    }
    for v in &set.values {
        check_value(&set.rtype, v)?;
    }
    Ok(())
}

/// A record name relative to its zone: `@`, `www`, `_dmarc` or `*.sites`.
pub fn check_name(n: &str) -> Result<()> {
    if n == "@" {
        return Ok(());
    }
    for (i, label) in n.split('.').enumerate() {
        let ok = (label == "*" && i == 0)
            || (!label.is_empty()
                && label.len() <= 63
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        if !ok {
            bail!("\"{n}\" isn't a valid name (bad label \"{label}\")");
        }
    }
    Ok(())
}

/// One value in zone-file presentation for `rtype`, e.g. `10 mail.example.com` for MX.
pub fn check_value(rtype: &str, v: &str) -> Result<()> {
    let fine = match rtype {
        "A" => v.trim().parse::<Ipv4Addr>().is_ok(),
        "AAAA" => v.trim().parse::<Ipv6Addr>().is_ok(),
        "MX" | "SRV" | "CAA" => !matches!(Parts::parse(rtype, v), Parts::Other(_)),
        _ => !v.is_empty(),
    };
    if !fine {
        let hint = example(rtype)
            .map(|e| format!(" (e.g. {e})"))
            .unwrap_or_default();
        bail!("\"{v}\" isn't a valid {rtype} value{hint}");
    }
    Ok(())
}

/// A sample value for `rtype`, for error hints and prompt placeholders.
pub fn example(rtype: &str) -> Option<&'static str> {
    Some(match rtype {
        "A" => "203.0.113.10",
        "AAAA" => "2001:db8::10",
        "CNAME" | "ALIAS" => "target.example.net",
        "MX" => "10 mail.example.com",
        "TXT" => "v=spf1 include:example.net -all",
        "SRV" => "10 5 443 target.example.net",
        "CAA" => "0 issue \"letsencrypt.org\"",
        "NS" => "ns1.example.net",
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Create(RRset),
    Update { before: RRset, after: RRset },
    Delete(RRset),
}

impl Op {
    pub fn set(&self) -> &RRset {
        match self {
            Op::Create(s) | Op::Delete(s) => s,
            Op::Update { after, .. } => after,
        }
    }
}

pub struct PlanOptions {
    pub prune: bool,
    pub prune_all: bool,
}

pub fn plan(existing: &[RRset], desired: &[RRset], opts: &PlanOptions) -> Result<Vec<Op>> {
    let have: BTreeMap<_, _> = existing.iter().map(|s| (s.key(), s)).collect();
    let mut want: BTreeMap<(String, String), RRset> = BTreeMap::new();
    for d in desired {
        validate(d)?;
        if want.insert(d.key(), d.clone()).is_some() {
            bail!(
                "{} {} is listed twice; put all its values in one entry",
                d.name,
                d.rtype
            );
        }
    }

    let mut ops = Vec::new();
    for (key, w) in &want {
        match have.get(key) {
            None => ops.push(Op::Create(w.clone())),
            Some(h) => {
                h.ensure_editable()?;
                let ttl_changed = w.ttl.is_some() && w.ttl != h.ttl;
                if !h.same_values(w) || ttl_changed {
                    let after = RRset {
                        ttl: w.ttl.or(h.ttl),
                        ..w.clone()
                    };
                    ops.push(Op::Update {
                        before: (*h).clone(),
                        after,
                    });
                }
            }
        }
    }

    if opts.prune {
        let types: BTreeSet<&str> = desired.iter().map(|d| d.rtype.as_str()).collect();
        for h in existing {
            if h.is_system() || want.contains_key(&h.key()) {
                continue;
            }
            if opts.prune_all || types.contains(h.rtype.as_str()) {
                ops.push(Op::Delete(h.clone()));
            }
        }
    }

    let mut final_state: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let deleted: BTreeSet<_> = ops
        .iter()
        .filter_map(|o| {
            if let Op::Delete(s) = o {
                Some(s.key())
            } else {
                None
            }
        })
        .collect();
    for s in existing
        .iter()
        .filter(|s| !deleted.contains(&s.key()))
        .chain(want.values())
    {
        final_state
            .entry(s.name.clone())
            .or_default()
            .insert(s.rtype.clone());
    }
    for (name, types) in final_state {
        if types.contains("CNAME") && types.len() > 1 && want.keys().any(|(n, _)| *n == name) {
            bail!(
                "{name} would have a CNAME beside {} records; remove those first (or use --prune)",
                types
                    .into_iter()
                    .filter(|t| t != "CNAME")
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    Ok(ops)
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ZoneFile {
    #[serde(default, rename = "record")]
    pub records: Vec<RRset>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rr(name: &str, t: &str, ttl: Option<u32>, v: &[&str]) -> RRset {
        RRset::new(name, t, ttl, v.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn plan_is_idempotent_and_prunes_only_listed_types() {
        let existing = vec![
            rr("@", "A", Some(300), &["1.1.1.1"]),
            rr("old", "A", Some(300), &["9.9.9.9"]),
            rr("@", "MX", Some(300), &["10 Mail.Example.com."]),
            rr("@", "NS", Some(3600), &["ns1.host.net"]),
        ];
        let desired = vec![
            rr("@", "A", None, &["1.1.1.1"]),
            rr("@", "MX", None, &["10 mail.example.com"]),
        ];
        let opts = PlanOptions {
            prune: true,
            prune_all: false,
        };
        let ops = plan(&existing, &desired, &opts).unwrap();
        assert_eq!(ops, vec![Op::Delete(existing[1].clone())]);

        let only_a = vec![rr("@", "A", None, &["1.1.1.1"])];
        assert_eq!(plan(&existing, &only_a, &opts).unwrap().len(), 1);
    }

    #[test]
    fn plan_catches_cname_collisions_and_bad_values() {
        let existing = vec![rr("app", "A", Some(300), &["1.1.1.1"])];
        let cname = vec![rr("app", "CNAME", None, &["edge.example.net"])];
        assert!(
            plan(
                &existing,
                &cname,
                &PlanOptions {
                    prune: false,
                    prune_all: false
                }
            )
            .is_err()
        );
        assert!(
            plan(
                &existing,
                &cname,
                &PlanOptions {
                    prune: true,
                    prune_all: true
                }
            )
            .is_ok()
        );
        assert!(validate(&rr("@", "CNAME", None, &["x.net"])).is_err());
        assert!(validate(&rr("x", "A", None, &["010.0.0.1"])).is_err());
        assert!(validate(&rr("x", "MX", None, &["mail.example.com"])).is_err());
    }

    #[test]
    fn equivalent_spellings_match() {
        assert!(
            rr("v6", "AAAA", None, &["2001:0DB8::0001"]).same_values(&rr(
                "v6",
                "AAAA",
                None,
                &["2001:db8::1"]
            ))
        );
        assert!(
            rr("@", "CAA", None, &["0 ISSUE \"le.org\""]).same_values(&rr(
                "@",
                "CAA",
                None,
                &["0 issue le.org"]
            ))
        );
        assert_eq!(relative("WWW.Example.com.", "example.com"), "www");
    }

    #[test]
    fn parts_split_and_print_values() {
        assert_eq!(
            Parts::parse("MX", " 10  mail.example.com "),
            Parts::Mx {
                priority: 10,
                host: "mail.example.com"
            }
        );
        let srv = Parts::parse("SRV", "10 5 443 sip.example.net");
        assert_eq!(srv.to_string(), "10 5 443 sip.example.net");
        let caa = Parts::parse("CAA", "0 issue \"letsencrypt.org\"");
        assert_eq!(
            caa,
            Parts::Caa {
                flags: 0,
                tag: "issue",
                value: "letsencrypt.org"
            }
        );
        assert_eq!(caa.to_string(), "0 issue \"letsencrypt.org\"");
        for bad in ["mail.example.com", "10", "10 a b", "x mail.example.com"] {
            assert_eq!(Parts::parse("MX", bad), Parts::Other(bad), "{bad}");
        }
        assert_eq!(
            Parts::parse("SRV", "10 5 sip.example.net"),
            Parts::Other("10 5 sip.example.net")
        );
        assert_eq!(Parts::parse("TXT", "10 x"), Parts::Other("10 x"));
        assert_eq!(
            split_priority("SRV", "10 5 443 t.net"),
            (Some(10), "5 443 t.net".into())
        );
        assert_eq!(
            split_priority("CAA", "0 issue x"),
            (None, "0 issue x".into())
        );
    }
}
