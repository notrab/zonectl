//! `zonectl domain ...` and `zonectl groups`: which domains are tracked, and where.

use crate::cli::DomainCmd;
use crate::config::{Account, Config, Domain, normalize_domain};
use crate::guide::plural;
use crate::ui::table;
use crate::{doh, guide, prompt, providers};
use anyhow::{Result, bail};
use std::collections::BTreeMap;

const DEFAULT_GROUP: &str = "personal";

pub fn run(cfg: &mut Config, c: DomainCmd, json: bool) -> Result<()> {
    match c {
        DomainCmd::Add {
            domain,
            account,
            group,
            no_check,
        } => add(cfg, domain, account, group, no_check),
        DomainCmd::Import { account, group } => import(cfg, account, group),
        DomainCmd::List { group } => list(cfg, group, json),
        DomainCmd::Move { domains, group } => {
            let domains = if domains.is_empty() {
                prompt::or_ask(None, "the domains to move", || {
                    prompt::multiselect(
                        "Move which domains?",
                        cfg.domains
                            .iter()
                            .map(|(n, d)| (n.clone(), n.clone(), d.group.clone()))
                            .collect(),
                        false,
                    )
                })?
            } else {
                domains
            };
            let group = prompt::or_ask(group, "--group", || prompt::group(cfg))?;
            for d in &domains {
                let name = cfg.domain(d)?.0;
                cfg.domains.get_mut(&name).expect("tracked").group = group.clone();
            }
            cfg.save()?;
            println!("moved {} to {group}", domains.join(", "));
            Ok(())
        }
        DomainCmd::Remove { domain } => {
            let domain = prompt::or_ask(domain, "a domain", || {
                prompt::domain(cfg, "Stop tracking which domain?")
            })?;
            let name = cfg.domain(&domain)?.0;
            cfg.domains.remove(&name);
            cfg.save()?;
            println!("stopped tracking {name} (its DNS is untouched)");
            Ok(())
        }
    }
}

/// `domain add`. Leave out the domain or account in a terminal and it asks,
/// offering the account's own domains to pick from where the provider lists them.
fn add(
    cfg: &mut Config,
    domain: Option<String>,
    account: Option<String>,
    group: Option<String>,
    no_check: bool,
) -> Result<()> {
    let guided = prompt::enabled() && (domain.is_none() || account.is_none());
    let account = prompt::or_ask(account, "--account", || {
        prompt::account(cfg, "Which account is it in?", |_| true)
    })?;
    let mut check = !no_check;
    let domain = match domain {
        Some(d) => d,
        None if prompt::enabled() && prompt::listable(cfg.account(&account)?) => {
            check = false;
            pick_untracked(cfg, &account)?
        }
        None => prompt::or_ask(None, "a domain", || {
            prompt::text("Which domain?", "example.com", None, |d| {
                if d.contains('.') {
                    Ok(())
                } else {
                    bail!("use the full domain, like example.com")
                }
            })
        })?,
    };
    let group = match group {
        Some(g) => g,
        None if guided => prompt::group(cfg)?,
        None => DEFAULT_GROUP.into(),
    };
    let name = track(cfg, &domain, &account, &group, check)?;
    println!("tracking {name} in {group}");
    Ok(())
}

/// One of the account's domains that isn't tracked yet.
fn pick_untracked(cfg: &Config, account: &str) -> Result<String> {
    let p = providers::build(account, cfg.account(account)?)?;
    let zones = prompt::with_spinner(&format!("Listing {account}'s domains"), || p.zones())?;
    let fresh: Vec<(String, String, String)> = zones
        .into_iter()
        .filter(|z| !cfg.domains.contains_key(z))
        .map(|z| (z.clone(), z, String::new()))
        .collect();
    if fresh.is_empty() {
        bail!("every domain {account} can see is already tracked");
    }
    prompt::select("Which domain?", fresh)
}

/// `domain import`. Given an account it imports everything new, as before; leave
/// the account out in a terminal to pick the account, the domains and the group.
fn import(cfg: &mut Config, account: Option<String>, group: Option<String>) -> Result<()> {
    let guided = prompt::enabled() && account.is_none();
    let account = prompt::or_ask(account, "an account", || {
        prompt::account(cfg, "Import from which account?", prompt::listable)
    })?;
    let p = providers::build(&account, cfg.account(&account)?)?;
    let zones = prompt::with_spinner(&format!("Listing {account}'s domains"), || p.zones())?;
    let mut fresh: Vec<String> = zones
        .into_iter()
        .filter(|z| !cfg.domains.contains_key(z))
        .collect();
    if guided {
        if fresh.is_empty() {
            println!("every domain {account} can see is already tracked");
            return Ok(());
        }
        fresh = prompt::multiselect(
            "Which domains should zonectl track?",
            fresh
                .iter()
                .map(|z| (z.clone(), z.clone(), String::new()))
                .collect(),
            true,
        )?;
    }
    let group = match group {
        Some(g) => g,
        None if guided => prompt::group(cfg)?,
        None => DEFAULT_GROUP.into(),
    };
    track_all(cfg, &account, &fresh, &group)?;
    println!(
        "imported {} from {account} into {group}",
        plural(fresh.len(), "new domain")
    );
    Ok(())
}

/// Track `domain` under `account` in `group`, after checking the account can see
/// it when `check` is set. Returns the domain's canonical name.
pub fn track(
    cfg: &mut Config,
    domain: &str,
    account: &str,
    group: &str,
    check: bool,
) -> Result<String> {
    let name = normalize_domain(domain);
    let acct = cfg.account(account)?;
    if check {
        prompt::with_spinner(&format!("Checking {account} can see {name}"), || {
            check_domain(account, acct, &name)
        })?;
    }
    cfg.domains.insert(
        name.clone(),
        Domain {
            account: account.into(),
            group: group.into(),
        },
    );
    cfg.save()?;
    Ok(name)
}

/// Track every one of `domains` under `account` in `group`; already-tracked
/// domains keep their account and group.
pub fn track_all(cfg: &mut Config, account: &str, domains: &[String], group: &str) -> Result<()> {
    for z in domains {
        cfg.domains.entry(z.clone()).or_insert_with(|| Domain {
            account: account.into(),
            group: group.into(),
        });
    }
    cfg.save()
}

fn list(cfg: &Config, group: Option<String>, json: bool) -> Result<()> {
    let list = cfg.domains_in(group.as_deref());
    if json {
        println!("{}", serde_json::to_string_pretty(&list.iter().map(|(n, d)| serde_json::json!({ "domain": n, "account": d.account, "group": d.group })).collect::<Vec<_>>())?);
        return Ok(());
    }
    if list.is_empty() {
        guide::no_domains(cfg, group.as_deref());
        return Ok(());
    }
    let mut rows = vec![vec![
        "DOMAIN".into(),
        "GROUP".into(),
        "ACCOUNT".into(),
        "PROVIDER".into(),
    ]];
    for (n, d) in list {
        let provider = cfg
            .accounts
            .get(&d.account)
            .map(|a| a.provider.clone())
            .unwrap_or_else(|| "?".into());
        rows.push(vec![n, d.group, d.account, provider]);
    }
    table(&rows);
    Ok(())
}

pub fn groups(cfg: &Config, json: bool) -> Result<()> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for d in cfg.domains.values() {
        *counts.entry(&d.group).or_default() += 1;
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&counts)?);
    } else if counts.is_empty() {
        guide::no_domains(cfg, None);
    } else {
        let mut rows = vec![vec!["GROUP".into(), "DOMAINS".into()]];
        rows.extend(
            counts
                .iter()
                .map(|(g, n)| vec![g.to_string(), n.to_string()]),
        );
        table(&rows);
    }
    Ok(())
}

fn check_domain(account: &str, acct: &Account, name: &str) -> Result<()> {
    let p = providers::build(account, acct)?;
    if !p.writable() {
        if doh::lookup(name, "NS")?.0 == 3 {
            bail!("{name} doesn't exist in public DNS; check the spelling, or pass --no-check");
        }
        return Ok(());
    }
    let zones = p.zones()?;
    if zones.iter().any(|z| z == name) {
        return Ok(());
    }
    let shown: Vec<&str> = zones.iter().take(5).map(String::as_str).collect();
    let more = zones.len().saturating_sub(shown.len());
    bail!(
        "{account} can't see {name}{}; pass --no-check to add it anyway",
        match (shown.is_empty(), more) {
            (true, _) => " (it has no domains)".to_string(),
            (false, 0) => format!(" (it has {})", shown.join(", ")),
            (false, n) => format!(" (it has {} and {n} more)", shown.join(", ")),
        }
    )
}
