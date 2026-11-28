//! Reading a domain: `records`, `export` and `lookup`.

use crate::cli::{ExportArgs, LookupArgs, RecordsArgs};
use crate::commands::{domain_arg, open};
use crate::config::{Config, normalize_domain};
use crate::rrset::{RRset, ZoneFile, fqdn, relative};
use crate::ui::{self, color, table};
use crate::{doh, prompt};
use anyhow::Result;

pub fn records(cfg: &Config, args: RecordsArgs, json: bool) -> Result<()> {
    let RecordsArgs {
        domain,
        rtype,
        name,
    } = args;
    let domain = domain_arg(cfg, domain, "Show records for which domain?")?;
    let (zone, p) = open(cfg, &domain)?;
    let name = name.map(|n| relative(&n, &zone));
    let hints: Vec<_> = name
        .iter()
        .map(|n| (n.clone(), rtype.as_deref().unwrap_or("*").to_uppercase()))
        .collect();
    let sets: Vec<RRset> =
        prompt::with_spinner(&format!("Reading {zone}"), || p.list_for(&zone, &hints))?
            .into_iter()
            .filter(|s| {
                rtype
                    .as_ref()
                    .is_none_or(|t| s.rtype.eq_ignore_ascii_case(t))
            })
            .filter(|s| name.as_ref().is_none_or(|n| &s.name == n))
            .collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&sets)?);
    } else if sets.is_empty() {
        no_records(&zone, name.as_deref(), rtype.as_deref(), p.writable());
    } else {
        print_sets(&sets);
    }
    Ok(())
}

pub fn export(cfg: &Config, args: ExportArgs) -> Result<()> {
    let ExportArgs { domain } = args;
    let domain = domain_arg(cfg, domain, "Export which domain?")?;
    let (zone, p) = open(cfg, &domain)?;
    let records = prompt::with_spinner(&format!("Reading {zone}"), || p.list(&zone))?
        .into_iter()
        .filter(|s| !s.is_system())
        .collect();
    print!("{}", toml::to_string_pretty(&ZoneFile { records })?);
    Ok(())
}

pub fn lookup(args: LookupArgs, json: bool) -> Result<()> {
    let LookupArgs { name, rtype } = args;
    let name = prompt::or_ask(name, "a hostname", || {
        prompt::text("Look up which hostname?", "www.example.com", None, |n| {
            if n.contains('.') {
                Ok(())
            } else {
                anyhow::bail!("use a full hostname, like www.example.com")
            }
        })
    })?;
    let (status, answers) = prompt::with_spinner("Asking public DNS", || {
        doh::lookup(&normalize_domain(&name), &rtype.to_uppercase())
    })?;
    if json {
        let a: Vec<_> = answers.iter().map(|a| serde_json::json!({ "name": a.name, "type": a.rtype, "ttl": a.ttl, "data": a.data })).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "status": status, "answers": a }))?
        );
    } else if answers.is_empty() {
        println!(
            "no {} records for {name} ({})",
            rtype.to_uppercase(),
            if status == 3 {
                "NXDOMAIN"
            } else {
                "empty answer"
            }
        );
    } else {
        let mut rows = vec![vec![
            "NAME".into(),
            "TYPE".into(),
            "TTL".into(),
            "DATA".into(),
        ]];
        rows.extend(answers.iter().map(|a| {
            vec![
                a.name.clone(),
                a.rtype.clone(),
                a.ttl.to_string(),
                a.data.clone(),
            ]
        }));
        table(&rows);
    }
    Ok(())
}

fn print_sets(sets: &[RRset]) {
    let mut rows = vec![vec![
        "NAME".into(),
        "TYPE".into(),
        "TTL".into(),
        "VALUE".into(),
    ]];
    for s in sets {
        for v in &s.values {
            let ttl = s.ttl.map(|t| t.to_string()).unwrap_or_else(|| "-".into());
            let name = if s.readonly {
                format!("{} {}", s.name, color("2", "(managed)"))
            } else {
                s.name.clone()
            };
            rows.push(vec![name, s.rtype.clone(), ttl, v.clone()]);
        }
    }
    table(&rows);
}

/// What `records` prints when nothing matches, naming exactly what was asked for.
/// `listed` is false for registrars without an API, which only check common names.
fn no_records(zone: &str, name: Option<&str>, rtype: Option<&str>, listed: bool) {
    let rtype = rtype.map(str::to_uppercase);
    let kind = rtype
        .as_deref()
        .map_or("records".into(), |t| format!("{t} records"));
    match name {
        Some(n) => {
            let fqdn = fqdn(n, zone);
            println!("No {kind} at {fqdn}.");
            println!(
                "  {}",
                color(
                    ui::DIM,
                    &format!(
                        "To see what public DNS serves: zonectl lookup {fqdn} {}",
                        rtype.as_deref().unwrap_or("A")
                    )
                )
            );
        }
        None => {
            println!("{zone} has no {kind}.");
            if !listed {
                println!(
                    "  {}",
                    color(
                        ui::DIM,
                        "Its registrar has no DNS API, so only common names are checked; ask about another with --name"
                    )
                );
            }
        }
    }
}
