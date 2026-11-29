//! Changing a domain: `set`, `add`, `rm` and `apply`. Each builds a plan, shows
//! it, asks, then applies it through the provider. Leave out the domain, type,
//! name or value in a terminal and zonectl asks for them; `rm` offers the
//! domain's existing records to pick from.

use crate::cli::{AddArgs, ApplyArgs, RmArgs, SetArgs};
use crate::commands::{domain_arg, open, read};
use crate::config::Config;
use crate::guide::plural;
use crate::prompt;
use crate::rrset::{Op, PlanOptions, RRset, ZoneFile, canonical, plan, relative};
use crate::ui::{self, color, ecolor};
use anyhow::{Context, Result, bail};
use std::io::Write;

const NO_PRUNE: PlanOptions = PlanOptions {
    prune: false,
    prune_all: false,
};

/// The record a single-record command works on.
struct Target {
    zone: String,
    rtype: String,
    name: String,
}

impl Target {
    /// The domain, type and name the command was given, asking for any left out.
    fn ask(
        cfg: &Config,
        domain: Option<String>,
        rtype: Option<String>,
        name: Option<String>,
        question: &str,
    ) -> Result<Self> {
        let zone = cfg.domain(&domain_arg(cfg, domain, question)?)?.0;
        let rtype = prompt::or_ask(rtype, "a record type", prompt::rtype)?;
        let name = prompt::or_ask(name, "a record name", || prompt::record_name(&zone))?;
        Ok(Target::new(zone, &rtype, &name))
    }

    fn new(zone: String, rtype: &str, name: &str) -> Self {
        Target {
            name: relative(name, &zone),
            rtype: rtype.to_uppercase(),
            zone,
        }
    }

    /// The set as the command wants it.
    fn set(&self, ttl: Option<u32>, values: Vec<String>) -> RRset {
        RRset::new(&self.name, &self.rtype, ttl, values)
    }

    /// Which record a provider with no full listing should look up.
    fn hints(&self) -> Vec<(String, String)> {
        vec![(self.name.clone(), self.rtype.clone())]
    }

    /// The set as it is now, if it exists.
    fn find<'a>(&self, existing: &'a [RRset]) -> Option<&'a RRset> {
        existing
            .iter()
            .find(|s| s.name == self.name && s.rtype == self.rtype)
    }
}

/// How to handle the plan once it's built.
struct Run {
    json: bool,
    yes: bool,
    /// Show the plan without applying it; `Some(true)` also exits 2 when there are changes.
    dry_run: Option<bool>,
}

pub fn set(cfg: &Config, args: SetArgs, json: bool) -> Result<()> {
    let SetArgs {
        domain,
        rtype,
        name,
        values,
        w,
    } = args;
    let t = Target::ask(cfg, domain, rtype, name, "Change records on which domain?")?;
    let values = if values.is_empty() {
        prompt::or_ask(None, "at least one value", || {
            prompt::record_values(&t.rtype)
        })?
    } else {
        values
    };
    let run = Run {
        json,
        yes: w.yes,
        dry_run: None,
    };
    change(cfg, &t.zone, &run, &t.hints(), |existing| {
        plan(existing, &[t.set(w.ttl, values)], &NO_PRUNE)
    })
}

pub fn add(cfg: &Config, args: AddArgs, json: bool) -> Result<()> {
    let AddArgs {
        domain,
        rtype,
        name,
        value,
        w,
    } = args;
    let t = Target::ask(cfg, domain, rtype, name, "Add a record to which domain?")?;
    let value = prompt::or_ask(value, "a value", || {
        prompt::record_value("Value to add", &t.rtype)
    })?;
    let run = Run {
        json,
        yes: w.yes,
        dry_run: None,
    };
    change(cfg, &t.zone, &run, &t.hints(), |existing| {
        let mut values = t
            .find(existing)
            .map(|s| s.values.clone())
            .unwrap_or_default();
        values.push(value);
        plan(existing, &[t.set(w.ttl, values)], &NO_PRUNE)
    })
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
    let t = match (rtype, name) {
        (Some(t), Some(n)) => Target::new(zone, &t, &n),
        (t, n) => {
            let (set, v) = prompt::or_ask(None, "a record (TYPE and NAME)", || {
                pick_record(cfg, &zone, t.as_deref(), n.as_deref(), value.is_none())
            })?;
            value = value.or(v);
            Target::new(zone, &set.rtype, &set.name)
        }
    };
    let run = Run {
        json,
        yes,
        dry_run: None,
    };
    change(cfg, &t.zone, &run, &t.hints(), |existing| {
        let Some(current) = t.find(existing) else {
            bail!("{} {} doesn't exist on {}", t.name, t.rtype, t.zone)
        };
        Ok(vec![remove(current, value.as_deref())?])
    })
}

/// The change that takes `value` out of `current`, or all of it when `value` is
/// `None` or the last one goes.
fn remove(current: &RRset, value: Option<&str>) -> Result<Op> {
    current.ensure_removable()?;
    let rest: Vec<String> = match value {
        None => vec![],
        Some(v) => {
            let c = canonical(&current.rtype, v);
            let rest: Vec<String> = current
                .values
                .iter()
                .filter(|x| canonical(&current.rtype, x) != c)
                .cloned()
                .collect();
            if rest.len() == current.values.len() {
                bail!(
                    "{} {} has no value {v}; it has {}",
                    current.name,
                    current.rtype,
                    current.values.join(", ")
                );
            }
            rest
        }
    };
    Ok(if rest.is_empty() {
        Op::Delete(current.clone())
    } else {
        Op::Update {
            before: current.clone(),
            after: RRset {
                values: rest,
                ..current.clone()
            },
        }
    })
}

/// Pick one of the zone's records to remove, narrowed by any type or name
/// already given, and then which of its values (or all of them).
fn pick_record(
    cfg: &Config,
    zone: &str,
    rtype: Option<&str>,
    name: Option<&str>,
    ask_value: bool,
) -> Result<(RRset, Option<String>)> {
    let (zone, p) = open(cfg, zone)?;
    let name = name.map(|n| relative(n, &zone));
    let mut sets: Vec<RRset> = read(p.as_ref(), &zone, &[])?
        .into_iter()
        .filter(|s| (s.removable || !s.is_system()) && s.matches(rtype, name.as_deref()))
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
    let set = sets.swap_remove(picked);
    let value = if ask_value && set.values.len() > 1 {
        let all = (
            None,
            format!("All {} values", set.values.len()),
            String::new(),
        );
        let each = set
            .values
            .iter()
            .map(|v| (Some(v.clone()), v.clone(), String::new()));
        prompt::select(
            "Remove which value?",
            std::iter::once(all).chain(each).collect(),
        )?
    } else {
        None
    };
    Ok((set, value))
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
        .map(|r| Target::new(zone.clone(), &r.rtype, &r.name).set(r.ttl, r.values.clone()))
        .collect();
    let opts = PlanOptions {
        prune: prune || prune_all,
        prune_all,
    };
    let hints: Vec<_> = wanted.iter().map(RRset::key).collect();
    let run = Run {
        json,
        yes,
        dry_run: dry_run.then_some(exit_code),
    };
    change(cfg, &zone, &run, &hints, |existing| {
        plan(existing, &wanted, &opts)
    })
}

fn print_plan(zone: &str, ops: &[Op]) {
    let ttl = |s: &RRset| s.ttl.map(|t| format!(" ttl {t}")).unwrap_or_default();
    let ttl_or_dash = |t: Option<u32>| t.map_or("-".into(), |t| t.to_string());
    println!("{}", color(ui::BOLD, zone));
    for op in ops {
        match op {
            Op::Create(s) => println!(
                "  {} {} {}{} = {}",
                color(ui::GREEN, "+"),
                s.name,
                s.rtype,
                ttl(s),
                s.values.join(", ")
            ),
            Op::Delete(s) => println!(
                "  {} {} {} = {}",
                color(ui::RED, "-"),
                s.name,
                s.rtype,
                s.values.join(", ")
            ),
            Op::Update { before, after } => {
                println!(
                    "  {} {} {}{}",
                    color(ui::YELLOW, "~"),
                    after.name,
                    after.rtype,
                    ttl(after)
                );
                for v in after.missing(&before.values) {
                    println!("      {}", color(ui::RED, &format!("- {v}")));
                }
                for v in before.missing(&after.values) {
                    println!("      {}", color(ui::GREEN, &format!("+ {v}")));
                }
                if before.ttl != after.ttl {
                    println!(
                        "      ttl {} -> {}",
                        ttl_or_dash(before.ttl),
                        ttl_or_dash(after.ttl)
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

/// Read the zone, build the plan with `edit`, show it, then apply it as `run` says.
fn change(
    cfg: &Config,
    zone: &str,
    run: &Run,
    hints: &[(String, String)],
    edit: impl FnOnce(&[RRset]) -> Result<Vec<Op>>,
) -> Result<()> {
    let (zone, p) = open(cfg, zone)?;
    let existing = read(p.as_ref(), &zone, hints)?;
    let mut ops = clamp(edit(&existing)?, p.min_ttl());
    if !p.writable() {
        // Public DNS reports a cached, counting-down TTL, so only values can be compared.
        ops.retain(|o| !matches!(o, Op::Update { before, after } if before.same_values(after)));
    }
    if ops.is_empty() {
        if run.json {
            println!("[]");
        } else {
            println!("{zone} already matches; nothing to change");
        }
        return Ok(());
    }
    if run.json {
        ui::json(&ops.iter().map(op_json).collect::<Vec<_>>())?;
    } else {
        print_plan(&zone, &ops);
    }
    if let Some(exit_code) = run.dry_run {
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
        run.yes,
        &format!("Apply {} to {zone}?", plural(ops.len(), "change")),
    )?;
    prompt::with_spinner(&format!("Updating {zone}"), || p.apply(&zone, &ops)).with_context(
        || format!("{zone} wasn't fully updated; run the same command again to see what's left"),
    )?;
    eprintln!("{} {zone} updated", ecolor(ui::GREEN, "✓"));
    Ok(())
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
