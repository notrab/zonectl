use super::Provider;
use crate::doh;
use crate::rrset::{Op, RRset, fqdn};
use anyhow::{Result, bail};

pub struct Manual;

const NAMES: [&str; 5] = ["@", "www", "mail", "_dmarc", "autodiscover"];
const TYPES: [&str; 6] = ["A", "AAAA", "CNAME", "MX", "TXT", "NS"];

impl Provider for Manual {
    fn zones(&self) -> Result<Vec<String>> {
        bail!(
            "manual accounts can't list domains; add each one with `zonectl domain add <domain> --account <account>`"
        )
    }

    fn list(&self, zone: &str) -> Result<Vec<RRset>> {
        let mut out = vec![];
        for name in NAMES {
            let full = fqdn(name, zone);
            for t in TYPES {
                if t == "NS" && name != "@" {
                    continue;
                }
                let (_, answers) = doh::lookup(&full, t)?;
                let values: Vec<String> = answers
                    .into_iter()
                    .filter(|a| a.name == full && a.rtype == t)
                    .map(|a| a.data)
                    .collect();
                if !values.is_empty() {
                    out.push(RRset::new(name, t, None, values));
                }
            }
        }
        Ok(out)
    }

    fn apply(&self, zone: &str, _ops: &[Op]) -> Result<()> {
        bail!(
            "{zone} uses a registrar without a DNS API; make this change in its dashboard, then run `zonectl records {zone}` to check it's live"
        )
    }

    fn writable(&self) -> bool {
        false
    }
}
