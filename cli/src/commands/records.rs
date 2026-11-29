//! Reading a domain: `records`, `export` and `lookup`.

use crate::cli::{ExportArgs, LookupArgs, RecordsArgs};
use crate::commands::{domain_arg, open, read};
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
    let sets: Vec<RRset> = read(p.as_ref(), &zone, &hints)?
        .into_iter()
        .filter(|s| s.matches(rtype.as_deref(), name.as_deref()))
        .collect();
    if json {
        ui::json(&sets)?;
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
    let records = read(p.as_ref(), &zone, &[])?
        .into_iter()
        .filter(|s| !s.is_system())
        .collect();
    print!("{}", toml::to_string_pretty(&ZoneFile { records })?);
    Ok(())
}

pub fn lookup(args: LookupArgs, json: bool) -> Result<()> {
    let LookupArgs { name, rtype } = args;
    let name = prompt::or_ask(name, "a hostname", || {
        prompt::hostname("Look up which hostname?", "www.example.com")
    })?;
    let (status, answers) = prompt::with_spinner("Asking public DNS", || {
        doh::lookup(&normalize_domain(&name), &rtype.to_uppercase())
    })?;
    if json {
        let a: Vec<_> = answers.iter().map(|a| serde_json::json!({ "name": a.name, "type": a.rtype, "ttl": a.ttl, "data": a.data })).collect();
        ui::json(&serde_json::json!({ "status": status, "answers": a }))?;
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
        let rows = answers
            .into_iter()
            .map(|a| vec![a.name, a.rtype, a.ttl.to_string(), a.data]);
        table(&["NAME", "TYPE", "TTL", "DATA"], rows);
    }
    Ok(())
}

fn print_sets(sets: &[RRset]) {
    let rows = sets.iter().flat_map(|s| {
        let ttl = s.ttl.map_or("-".into(), |t| t.to_string());
        let name = if s.removable {
            format!("{} {}", s.name, color(ui::DIM, "(remove only)"))
        } else if s.readonly {
            format!("{} {}", s.name, color(ui::DIM, "(managed)"))
        } else {
            s.name.clone()
        };
        s.values
            .iter()
            .map(move |v| vec![name.clone(), s.rtype.clone(), ttl.clone(), v.clone()])
    });
    table(&["NAME", "TYPE", "TTL", "VALUE"], rows);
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
