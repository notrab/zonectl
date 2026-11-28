//! `zonectl find`: search every tracked domain's records at once.

use crate::cli::FindArgs;
use crate::config::Config;
use crate::providers::{self, Provider};
use crate::rrset::RRset;
use crate::ui::{self, ecolor, table};
use crate::{guide, prompt};
use anyhow::Result;
use std::collections::BTreeMap;

pub fn run(cfg: &Config, args: FindArgs, json: bool) -> Result<()> {
    let pattern = prompt::or_ask(args.pattern, "something to search for", || {
        prompt::text(
            "Search every domain for",
            "an IP, hostname or any text",
            None,
            |p| {
                if p.is_empty() {
                    anyhow::bail!("type something to search for")
                }
                Ok(())
            },
        )
    })?;
    find(cfg, &pattern, args.group.as_deref(), json)
}

fn find(cfg: &Config, pattern: &str, group: Option<&str>, json: bool) -> Result<()> {
    let needle = pattern.to_lowercase();
    let domains = cfg.domains_in(group);
    if domains.is_empty() && !json {
        guide::no_domains(cfg, group);
        return Ok(());
    }
    // One provider per account, so a 1Password or keychain prompt happens once, not per domain.
    let mut built: BTreeMap<String, std::result::Result<Box<dyn Provider>, String>> =
        BTreeMap::new();
    for (_, d) in &domains {
        if !built.contains_key(&d.account) {
            let p = cfg
                .account(&d.account)
                .and_then(|a| providers::build(&d.account, a))
                .map_err(|e| format!("{e:#}"));
            built.insert(d.account.clone(), p);
        }
    }
    let searching = prompt::spinner(&format!(
        "Searching {} for \"{pattern}\"",
        guide::plural(domains.len(), "domain")
    ));
    // A few at a time: GoDaddy and Namecheap rate-limit hard.
    let results: Vec<(String, Result<Vec<RRset>>)> = domains
        .chunks(6)
        .flat_map(|chunk| {
            std::thread::scope(|scope| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|(name, d)| {
                        let p = &built[&d.account];
                        scope.spawn(move || {
                            let found = match p {
                                Ok(p) => p.list(name),
                                Err(e) => Err(anyhow::anyhow!("{e}")),
                            };
                            (name.clone(), found)
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().expect("lookup thread"))
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    searching.clear();
    let mut hits = vec![];
    let mut failed = vec![];
    for (domain, res) in results {
        match res {
            Ok(sets) => {
                for s in sets {
                    for v in &s.values {
                        if s.name.contains(&needle)
                            || v.to_lowercase().contains(&needle)
                            || s.rtype.eq_ignore_ascii_case(&needle)
                        {
                            hits.push((domain.clone(), s.name.clone(), s.rtype.clone(), v.clone()));
                        }
                    }
                }
            }
            Err(e) => failed.push((domain, format!("{e:#}"))),
        }
    }
    if json {
        let h: Vec<_> = hits
            .iter()
            .map(
                |(d, n, t, v)| serde_json::json!({ "domain": d, "name": n, "type": t, "value": v }),
            )
            .collect();
        let f: Vec<_> = failed
            .iter()
            .map(|(d, e)| serde_json::json!({ "domain": d, "error": e }))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "matches": h, "errors": f }))?
        );
        return Ok(());
    }
    if hits.is_empty() {
        println!(
            "Nothing matches \"{pattern}\" in {}.",
            guide::plural(domains.len() - failed.len(), "domain")
        );
    } else {
        let mut rows = vec![vec![
            "DOMAIN".into(),
            "NAME".into(),
            "TYPE".into(),
            "VALUE".into(),
        ]];
        rows.extend(hits.into_iter().map(|(d, n, t, v)| vec![d, n, t, v]));
        table(&rows);
    }
    for (d, e) in failed {
        eprintln!("{} {d}: {e}", ecolor(ui::YELLOW, "skipped"));
    }
    Ok(())
}
