//! Changing a domain: `set`, `add`, `rm` and `apply`. Each builds a plan, shows
//! it, asks, then applies it through the provider. Leave out the domain, type,
//! name or value in a terminal and zonectl asks for them; `rm` offers the
//! domain's existing records to pick from.

use crate::cli::{AddArgs, ApplyArgs, RmArgs, SetArgs};
use crate::commands::{domain_arg, open};
use crate::config::Config;
use crate::prompt;
use crate::rrset::{Op, PlanOptions, RRset, ZoneFile, canonical, plan, relative};
use crate::ui::color;
use anyhow::{Context, Result, bail};
use std::io::Write;

const NO_PRUNE: PlanOptions = PlanOptions {
    prune: false,
    prune_all: false,
};

pub fn set(cfg: &Config, args: SetArgs, json: bool) -> Result<()> {
    let SetArgs {
        domain,
        rtype,
        name,
        values,
        w,
    } = args;
    let domain = domain_arg(cfg, domain, "Change records on which domain?")?;
    let zone = cfg.domain(&domain)?.0;
    let rtype = prompt::or_ask(rtype, "a record type", prompt::rtype)?;
    let name = prompt::or_ask(name, "a record name", || prompt::record_name(&zone))?;
    let values = if values.is_empty() {
        prompt::or_ask(None, "at least one value", || prompt::record_values(&rtype))?
    } else {
        values
    };
    change(
        cfg,
        &domain,
        json,
        w.yes,
        None,
        &hint(&zone, &rtype, &name),
        |existing| {
            plan(
                existing,
                &[desired(&zone, &rtype, &name, w.ttl, values)],
                &NO_PRUNE,
            )
        },
    )
}

pub fn add(cfg: &Config, args: AddArgs, json: bool) -> Result<()> {
    let AddArgs {
        domain,
        rtype,
        name,
        value,
        w,
    } = args;
    let domain = domain_arg(cfg, domain, "Add a record to which domain?")?;
    let zone = cfg.domain(&domain)?.0;
    let rtype = prompt::or_ask(rtype, "a record type", prompt::rtype)?;
    let name = prompt::or_ask(name, "a record name", || prompt::record_name(&zone))?;
    let value = prompt::or_ask(value, "a value", || {
        prompt::record_value("Value to add", &rtype)
    })?;
    change(
        cfg,
        &domain,
        json,
        w.yes,
        None,
        &hint(&zone, &rtype, &name),
        |existing| {
            let mut d = desired(&zone, &rtype, &name, w.ttl, vec![]);
            let mut values = existing
                .iter()
                .find(|s| s.key() == d.key())
                .map(|s| s.values.clone())
                .unwrap_or_default();
            values.push(value);
            d.values = values;
            plan(existing, &[d], &NO_PRUNE)
        },
    )
}

pub fn rm(cfg: &Config, args: RmArgs, json: bool) -> Result<()> {
    let RmArgs {
        domain,
        rtype,
        name,
        mut value,
        yes,
    } = args;
    let domain = domain_arg(cfg, domain, "Remove a record from which domain?")?;
    let zone = cfg.domain(&domain)?.0;
    let (rtype, name) = match (rtype, name) {
        (Some(t), Some(n)) => (t, n),
        (t, n) => {
            let (t, n, v) = prompt::or_ask(None, "a record (TYPE and NAME)", || {
                pick_record(cfg, &domain, t.as_deref(), n.as_deref(), value.is_none())
            })?;
            if v.is_some() {
                value = v;
            }
            (t, n)
        }
    };
    change(
        cfg,
        &domain,
        json,
        yes,
        None,
        &hint(&zone, &rtype, &name),
        |existing| {
            let key = desired(&zone, &rtype, &name, None, vec![]).key();
            let Some(current) = existing.iter().find(|s| s.key() == key) else {
                bail!("{} {} doesn't exist on {zone}", key.0, key.1)
            };
            if current.is_system() {
                bail!(
                    "{} {} is managed by the provider and can't be changed here",
                    key.0,
                    key.1
                );
            }
            let rest: Vec<String> = match &value {
                None => vec![],
                Some(v) => {
                    let c = canonical(&key.1, v);
                    if !current.values.iter().any(|x| canonical(&key.1, x) == c) {
                        bail!(
                            "{} {} has no value {v}; it has {}",
                            key.0,
                            key.1,
                            current.values.join(", ")
                        );
                    }
                    current
                        .values
                        .iter()
                        .filter(|x| canonical(&key.1, x) != c)
                        .cloned()
                        .collect()
                }
            };
            Ok(if rest.is_empty() {
                vec![Op::Delete(current.clone())]
            } else {
                vec![Op::Update {
                    before: current.clone(),
                    after: RRset {
                        values: rest,
                        ..current.clone()
                    },
                }]
            })
        },
    )
}

/// Pick one of the domain's records to remove, narrowed by any type or name
/// already given, and then which of its values (or all of them).
fn pick_record(
    cfg: &Config,
    domain: &str,
    rtype: Option<&str>,
    name: Option<&str>,
    ask_value: bool,
) -> Result<(String, String, Option<String>)> {
    let (zone, p) = open(cfg, domain)?;
    let sets = prompt::with_spinner(&format!("Reading {zone}"), || p.list(&zone))?;
    let name = name.map(|n| relative(n, &zone));
    let sets: Vec<RRset> = sets
        .into_iter()
        .filter(|s| !s.is_system())
        .filter(|s| rtype.is_none_or(|t| s.rtype.eq_ignore_ascii_case(t)))
        .filter(|s| name.as_ref().is_none_or(|n| &s.name == n))
        .collect();
    if sets.is_empty() {
        bail!("{zone} has no records zonectl can remove there");
    }
    let picked = prompt::select(
        "Remove which record?",
        sets.iter()
            .enumerate()
            .map(|(i, s)| (i, format!("{} {}", s.name, s.rtype), summary(&s.values)))
            .collect(),
    )?;
    let set = &sets[picked];
    let value = if ask_value && set.values.len() > 1 {
        let mut items = vec![(
            None,
            format!("All {} values", set.values.len()),
            String::new(),
        )];
        items.extend(
            set.values
                .iter()
                .map(|v| (Some(v.clone()), v.clone(), String::new())),
        );
        prompt::select("Remove which value?", items)?
    } else {
        None
    };
    Ok((set.rtype.clone(), set.name.clone(), value))
}

fn summary(values: &[String]) -> String {
    let joined = values.join(", ");
    if joined.chars().count() > 50 {
        format!("{}…", joined.chars().take(49).collect::<String>())
    } else {
        joined
    }
}

pub fn apply(cfg: &Config, args: ApplyArgs, json: bool) -> Result<()> {
    let ApplyArgs {
        domain,
        file,
        prune,
        prune_all,
        dry_run,
        exit_code,
        yes,
    } = args;
    let domain = domain_arg(cfg, domain, "Apply the file to which domain?")?;
    let text = std::fs::read_to_string(&file)
        .with_context(|| format!("couldn't read {}", file.display()))?;
    let zf: ZoneFile =
        toml::from_str(&text).with_context(|| format!("couldn't parse {}", file.display()))?;
    let zone = cfg.domain(&domain)?.0;
    let wanted: Vec<RRset> = zf
        .records
        .iter()
        .map(|r| desired(&zone, &r.rtype, &r.name, r.ttl, r.values.clone()))
        .collect();
    let opts = PlanOptions {
        prune: prune || prune_all,
        prune_all,
    };
    let hints: Vec<_> = wanted.iter().map(RRset::key).collect();
    let dry_run = dry_run.then_some(exit_code);
    change(cfg, &domain, json, yes, dry_run, &hints, |existing| {
        plan(existing, &wanted, &opts)
    })
}

fn print_plan(domain: &str, ops: &[Op]) {
    println!("{}", color("1", domain));
    for op in ops {
        let ttl = |s: &RRset| s.ttl.map(|t| format!(" ttl {t}")).unwrap_or_default();
        match op {
            Op::Create(s) => println!(
                "  {} {} {}{} = {}",
                color("32", "+"),
                s.name,
                s.rtype,
                ttl(s),
                s.values.join(", ")
            ),
            Op::Delete(s) => println!(
                "  {} {} {} = {}",
                color("31", "-"),
                s.name,
                s.rtype,
                s.values.join(", ")
            ),
            Op::Update { before, after } => {
                println!(
                    "  {} {} {}{}",
                    color("33", "~"),
                    after.name,
                    after.rtype,
                    ttl(after)
                );
                for v in &before.values {
                    if !after
                        .values
                        .iter()
                        .any(|a| canonical(&after.rtype, a) == canonical(&after.rtype, v))
                    {
                        println!("      {}", color("31", &format!("- {v}")));
                    }
                }
                for v in &after.values {
                    if !before
                        .values
                        .iter()
                        .any(|b| canonical(&after.rtype, b) == canonical(&after.rtype, v))
                    {
                        println!("      {}", color("32", &format!("+ {v}")));
                    }
                }
                if before.ttl != after.ttl {
                    println!(
                        "      ttl {} -> {}",
                        before.ttl.map_or("-".into(), |t| t.to_string()),
                        after.ttl.map_or("-".into(), |t| t.to_string())
                    );
                }
            }
        }
    }
}

/// Ask before applying, unless `--yes` was passed. Where nobody can answer, say how
/// to apply without asking.
fn confirm(yes: bool, question: &str) -> Result<()> {
    if yes {
        return Ok(());
    }
    if !prompt::enabled() {
        bail!("can't ask for confirmation here; pass --yes to apply without confirming");
    }
    if !prompt::confirm(question, false)? {
        return Err(prompt::Cancelled.into());
    }
    Ok(())
}

fn change(
    cfg: &Config,
    domain: &str,
    json: bool,
    yes: bool,
    dry_run: Option<bool>,
    hints: &[(String, String)],
    edit: impl FnOnce(&[RRset]) -> Result<Vec<Op>>,
) -> Result<()> {
    let (zone, p) = open(cfg, domain)?;
    let existing = prompt::with_spinner(&format!("Reading {zone}"), || p.list_for(&zone, hints))?;
    let mut ops = clamp(edit(&existing)?, p.min_ttl());
    if !p.writable() {
        // Public DNS reports a cached, counting-down TTL, so only values can be compared.
        ops.retain(|o| !matches!(o, Op::Update { before, after } if before.same_values(after)));
    }
    if ops.is_empty() {
        if json {
            println!("[]");
        } else {
            println!("{zone} already matches; nothing to change");
        }
        return Ok(());
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&ops.iter().map(op_json).collect::<Vec<_>>())?
        );
    } else {
        print_plan(&zone, &ops);
    }
    if let Some(exit_code) = dry_run {
        if exit_code {
            std::io::stdout().flush()?;
            std::process::exit(2);
        }
        return Ok(());
    }
    if !p.writable() {
        return p.apply(&zone, &ops);
    }
    confirm(
        yes,
        &format!(
            "Apply {} change{} to {zone}?",
            ops.len(),
            if ops.len() == 1 { "" } else { "s" }
        ),
    )?;
    prompt::with_spinner(&format!("Updating {zone}"), || p.apply(&zone, &ops)).with_context(
        || format!("{zone} wasn't fully updated; run the same command again to see what's left"),
    )?;
    eprintln!("{} {zone} updated", color("32", "✓"));
    Ok(())
}

fn hint(zone: &str, rtype: &str, name: &str) -> Vec<(String, String)> {
    vec![(relative(name, zone), rtype.to_uppercase())]
}

fn clamp(ops: Vec<Op>, min: u32) -> Vec<Op> {
    let raise = |mut s: RRset| {
        s.ttl = s.ttl.map(|t| t.max(min));
        s
    };
    ops.into_iter()
        .filter_map(|op| match op {
            Op::Create(s) => Some(Op::Create(raise(s))),
            Op::Update { before, after } => {
                let after = raise(after);
                let same = before.same_values(&after) && before.ttl == after.ttl;
                (!same).then_some(Op::Update { before, after })
            }
            d => Some(d),
        })
        .collect()
}

fn op_json(op: &Op) -> serde_json::Value {
    match op {
        Op::Create(s) => serde_json::json!({ "op": "create", "set": s }),
        Op::Delete(s) => serde_json::json!({ "op": "delete", "set": s }),
        Op::Update { before, after } => {
            serde_json::json!({ "op": "update", "before": before, "after": after })
        }
    }
}

fn desired(zone: &str, rtype: &str, name: &str, ttl: Option<u32>, values: Vec<String>) -> RRset {
    RRset::new(&relative(name, zone), rtype, ttl, values)
}
