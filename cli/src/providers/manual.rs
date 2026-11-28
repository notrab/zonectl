use super::Provider;
use crate::doh;
use crate::rrset::{Op, RRset, fqdn};
use anyhow::{Result, bail};
use std::collections::BTreeSet;

pub struct Manual;

const NAMES: [&str; 5] = ["@", "www", "mail", "_dmarc", "autodiscover"];
const TYPES: [&str; 8] = ["A", "AAAA", "CNAME", "MX", "TXT", "NS", "CAA", "SRV"];

impl Provider for Manual {
    fn zones(&self) -> Result<Vec<String>> {
        bail!(
            "manual accounts can't list domains; add each one with `zonectl domain add <domain> --account <account>`"
        )
    }

    fn list(&self, zone: &str) -> Result<Vec<RRset>> {
        self.list_for(zone, &[])
    }

    fn list_for(&self, zone: &str, hints: &[(String, String)]) -> Result<Vec<RRset>> {
        let mut queries: BTreeSet<(String, &str)> = BTreeSet::new();
        for name in NAMES {
            for t in TYPES {
                if t != "NS" || name == "@" {
                    queries.insert((name.to_string(), t));
                }
            }
        }
        for (name, t) in hints {
            match TYPES.iter().find(|x| *x == t) {
                Some(t) => {
                    queries.insert((name.clone(), t));
                }
                None => queries.extend(TYPES.iter().map(|t| (name.clone(), *t))),
            }
        }
        let mut out = vec![];
        for (name, t) in queries {
            let full = fqdn(&name, zone);
            let (_, answers) = doh::lookup(&full, t)?;
            let values: Vec<String> = answers
                .into_iter()
                .filter(|a| a.name == full && a.rtype == t)
                .map(|a| a.data)
                .collect();
            if !values.is_empty() {
                out.push(RRset::new(&name, t, None, values));
            }
        }
        Ok(out)
    }

    fn apply(&self, zone: &str, _ops: &[Op]) -> Result<()> {
        bail!(
            "{zone} uses a registrar without a DNS API; make the change above in its dashboard, then run this command again: it says \"already matches\" once the change is live"
        )
    }

    fn writable(&self) -> bool {
        false
    }
}
