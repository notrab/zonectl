mod config;
mod doh;
mod guide;
mod http;
mod providers;
mod rrset;
mod secrets;
mod ui;

use anyhow::{Context, Result, bail};
use clap::{Args, CommandFactory, Parser, Subcommand};
use config::{Account, Config, Domain, normalize_domain};
use providers::Provider;
use rrset::{Op, PlanOptions, RRset, ZoneFile, canonical, plan, relative};
use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use ui::{color, ecolor};

const HELP: &str = "\
\x1b[1;32m{name}\x1b[0m \x1b[2m{version}\x1b[0m
{about}

{usage-heading} {usage}

{all-args}{after-help}";

const AFTER_HELP: &str = "\
\x1b[1;32mExamples:\x1b[0m
  \x1b[1;36mzonectl account add cf --provider cloudflare\x1b[0m   Save a Cloudflare token to your keychain
  \x1b[1;36mzonectl domain import cf --group personal\x1b[0m      Track every domain the account can see
  \x1b[1;36mzonectl set acme.co.uk A @ 203.0.113.10\x1b[0m        Change a record, after showing the plan
  \x1b[1;36mzonectl find 76.76.21.21 --group client\x1b[0m        Find client domains pointing at an IP

Run \x1b[1;36mzonectl\x1b[0m on its own to see where you're up to.
Docs: https://github.com/notrab/zonectl";

#[derive(Parser)]
#[command(
    name = "zonectl",
    version,
    about = "One CLI for DNS across every registrar you use",
    styles = ui::STYLES,
    help_template = HELP,
    after_help = AFTER_HELP
)]
struct Cli {
    #[arg(
        long,
        global = true,
        env = "ZONECTL_CONFIG",
        hide_env_values = true,
        help = "Config file (default: ~/.config/zonectl/config.toml)"
    )]
    config: Option<PathBuf>,
    #[arg(long, global = true, help = "Print JSON instead of tables")]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(
        subcommand,
        about = "Connect provider logins",
        arg_required_else_help = true
    )]
    Account(AccountCmd),
    #[command(
        subcommand,
        about = "Track domains in groups",
        arg_required_else_help = true
    )]
    Domain(DomainCmd),
    #[command(about = "List groups and how many domains are in each")]
    Groups,
    #[command(about = "Show a domain's records")]
    Records {
        domain: String,
        #[arg(
            long = "type",
            short = 't',
            short_alias = 'r',
            value_name = "TYPE",
            help = "Only records of this type, e.g. MX"
        )]
        rtype: Option<String>,
        #[arg(long, short, help = "Only records at this name, e.g. www or @")]
        name: Option<String>,
    },
    #[command(about = "Replace the values of one name+type")]
    Set {
        domain: String,
        rtype: String,
        name: String,
        #[arg(required = true)]
        values: Vec<String>,
        #[command(flatten)]
        w: Write_,
    },
    #[command(about = "Add a value to one name+type, keeping the others")]
    Add {
        domain: String,
        rtype: String,
        name: String,
        value: String,
        #[command(flatten)]
        w: Write_,
    },
    #[command(about = "Remove one value, or the whole name+type")]
    Rm {
        domain: String,
        rtype: String,
        name: String,
        value: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    #[command(about = "Make a domain match a TOML file of [[record]] entries")]
    Apply {
        domain: String,
        #[arg(long, short)]
        file: PathBuf,
        #[arg(
            long,
            help = "Delete records of the types in the file that the file doesn't list"
        )]
        prune: bool,
        #[arg(long, help = "Delete every record the file doesn't list")]
        prune_all: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(
            long,
            requires = "dry_run",
            help = "With --dry-run, exit 2 when the domain doesn't match the file"
        )]
        exit_code: bool,
        #[arg(long)]
        yes: bool,
    },
    #[command(about = "Print a domain as a TOML file `apply` accepts")]
    Export { domain: String },
    #[command(about = "Search records across every tracked domain")]
    Find {
        pattern: String,
        #[arg(long, short)]
        group: Option<String>,
    },
    #[command(about = "Query public DNS (over HTTPS) to see what's live")]
    Lookup {
        name: String,
        #[arg(default_value = "A")]
        rtype: String,
    },
}

#[derive(Args)]
struct Write_ {
    #[arg(long)]
    ttl: Option<u32>,
    #[arg(long)]
    yes: bool,
}

#[derive(Subcommand)]
enum AccountCmd {
    #[command(
        about = "Add or update an account; prompts for keys and saves them to the OS keychain"
    )]
    Add {
        #[arg(help = "A name you choose for this login, e.g. cf or acme-nc")]
        name: String,
        #[arg(long, short, value_parser = providers::possible_values(), ignore_case = true, help = "Where this account's DNS lives")]
        provider: Option<String>,
        #[arg(long = "option", value_parser = kv, help = "Provider option, e.g. username=jamie")]
        options: Vec<(String, String)>,
        #[arg(long = "secret", value_parser = kv, help = "Read a key from op://vault/item/field or env:VAR instead of the keychain")]
        secrets: Vec<(String, String)>,
    },
    #[command(about = "List connected accounts")]
    List,
    #[command(about = "Check an account's credentials by listing its domains")]
    Test { name: String },
    #[command(about = "Disconnect an account and delete its keychain entries")]
    Remove { name: String },
    #[command(about = "List supported providers and what each needs")]
    Providers,
}

#[derive(Subcommand)]
enum DomainCmd {
    #[command(about = "Track one domain")]
    Add {
        domain: String,
        #[arg(long, short)]
        account: String,
        #[arg(long, short, default_value = "personal")]
        group: String,
        #[arg(long, help = "Don't check that the account can see the domain")]
        no_check: bool,
    },
    #[command(about = "Track every domain an account can see")]
    Import {
        account: String,
        #[arg(long, short, default_value = "personal")]
        group: String,
    },
    #[command(about = "List tracked domains")]
    List {
        #[arg(long, short)]
        group: Option<String>,
    },
    #[command(about = "Move domains to another group")]
    Move {
        #[arg(required = true)]
        domains: Vec<String>,
        #[arg(long, short)]
        group: String,
    },
    #[command(about = "Stop tracking a domain (its DNS is untouched)")]
    Remove { domain: String },
}

fn kv(s: &str) -> Result<(String, String), String> {
    s.split_once('=')
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .ok_or_else(|| format!("expected key=value, got {s}"))
}

fn table(rows: &[Vec<String>]) {
    let widths: Vec<usize> = (0..rows.first().map_or(0, Vec::len))
        .map(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0))
        .collect();
    for (n, r) in rows.iter().enumerate() {
        let line: Vec<String> = r
            .iter()
            .zip(&widths)
            .map(|(c, w)| format!("{c:<w$}"))
            .collect();
        let line = line.join("  ").trim_end().to_string();
        println!("{}", if n == 0 { color("2", &line) } else { line });
    }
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
            let fqdn = if n == "@" {
                zone.to_string()
            } else {
                format!("{n}.{zone}")
            };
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

fn confirm(yes: bool, prompt: &str) -> Result<()> {
    if yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        bail!("not a terminal; pass --yes to apply without confirming");
    }
    eprint!("{prompt} [y/N] ");
    std::io::stderr().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    if !matches!(answer.trim(), "y" | "Y" | "yes") {
        bail!("cancelled");
    }
    Ok(())
}

fn open(cfg: &Config, domain: &str) -> Result<(String, Box<dyn Provider>)> {
    let (name, d) = cfg.domain(domain)?;
    let provider = providers::build(&d.account, cfg.account(&d.account)?)?;
    Ok((name, provider))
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
    let existing = p.list_for(&zone, hints)?;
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
    p.apply(&zone, &ops).with_context(|| {
        format!("{zone} wasn't fully updated; run the same command again to see what's left")
    })?;
    eprintln!("{} {zone} updated", color("32", "✓"));
    Ok(())
}

fn hint(cfg: &Config, domain: &str, rtype: &str, name: &str) -> Result<Vec<(String, String)>> {
    let zone = cfg.domain(domain)?.0;
    Ok(vec![(relative(name, &zone), rtype.to_uppercase())])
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

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("{} {e:#}", ecolor(ui::RED, "error:"));
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let mut cfg = Config::load(cli.config)?;
    let json = cli.json;
    let Some(cmd) = cli.cmd else {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "config": cfg.path,
                    "accounts": cfg.accounts.len(),
                    "domains": cfg.domains.len(),
                }))?
            );
        } else {
            guide::home(&cfg, &Cli::command());
        }
        return Ok(());
    };
    match cmd {
        Cmd::Account(c) => account(&mut cfg, c, json),
        Cmd::Domain(c) => domain(&mut cfg, c, json),
        Cmd::Groups => {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for d in cfg.domains.values() {
                *counts.entry(&d.group).or_default() += 1;
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&counts)?);
            } else if counts.is_empty() {
                guide::no_domains(&cfg, None);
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
        Cmd::Records {
            domain,
            rtype,
            name,
        } => {
            let (zone, p) = open(&cfg, &domain)?;
            let name = name.map(|n| relative(&n, &zone));
            let hints: Vec<_> = name
                .iter()
                .map(|n| (n.clone(), rtype.as_deref().unwrap_or("*").to_uppercase()))
                .collect();
            let sets: Vec<RRset> = p
                .list_for(&zone, &hints)?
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
        Cmd::Set {
            domain,
            rtype,
            name,
            values,
            w,
        } => change(
            &cfg,
            &domain,
            json,
            w.yes,
            None,
            &hint(&cfg, &domain, &rtype, &name)?,
            |existing| {
                let zone = cfg.domain(&domain)?.0;
                plan(
                    existing,
                    &[desired(&zone, &rtype, &name, w.ttl, values)],
                    &PlanOptions {
                        prune: false,
                        prune_all: false,
                    },
                )
            },
        ),
        Cmd::Add {
            domain,
            rtype,
            name,
            value,
            w,
        } => change(
            &cfg,
            &domain,
            json,
            w.yes,
            None,
            &hint(&cfg, &domain, &rtype, &name)?,
            |existing| {
                let zone = cfg.domain(&domain)?.0;
                let mut d = desired(&zone, &rtype, &name, w.ttl, vec![]);
                let mut values = existing
                    .iter()
                    .find(|s| s.key() == d.key())
                    .map(|s| s.values.clone())
                    .unwrap_or_default();
                values.push(value);
                d.values = values;
                plan(
                    existing,
                    &[d],
                    &PlanOptions {
                        prune: false,
                        prune_all: false,
                    },
                )
            },
        ),
        Cmd::Rm {
            domain,
            rtype,
            name,
            value,
            yes,
        } => change(
            &cfg,
            &domain,
            json,
            yes,
            None,
            &hint(&cfg, &domain, &rtype, &name)?,
            |existing| {
                let zone = cfg.domain(&domain)?.0;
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
        ),
        Cmd::Apply {
            domain,
            file,
            prune,
            prune_all,
            dry_run,
            exit_code,
            yes,
        } => {
            let text = std::fs::read_to_string(&file)
                .with_context(|| format!("couldn't read {}", file.display()))?;
            let zf: ZoneFile = toml::from_str(&text)
                .with_context(|| format!("couldn't parse {}", file.display()))?;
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
            change(&cfg, &domain, json, yes, dry_run, &hints, |existing| {
                plan(existing, &wanted, &opts)
            })
        }
        Cmd::Export { domain } => {
            let (zone, p) = open(&cfg, &domain)?;
            let records = p
                .list(&zone)?
                .into_iter()
                .filter(|s| !s.is_system())
                .collect();
            print!("{}", toml::to_string_pretty(&ZoneFile { records })?);
            Ok(())
        }
        Cmd::Find { pattern, group } => find(&cfg, &pattern, group.as_deref(), json),
        Cmd::Lookup { name, rtype } => {
            let (status, answers) = doh::lookup(&normalize_domain(&name), &rtype.to_uppercase())?;
            if json {
                let a: Vec<_> = answers.iter().map(|a| serde_json::json!({ "name": a.name, "type": a.rtype, "ttl": a.ttl, "data": a.data })).collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({ "status": status, "answers": a })
                    )?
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
    }
}

fn account(cfg: &mut Config, c: AccountCmd, json: bool) -> Result<()> {
    match c {
        AccountCmd::Add {
            name,
            provider,
            options,
            secrets: refs,
        } => {
            let Some(provider) = provider else {
                bail!(
                    "pick a provider with --provider, for example `zonectl account add {name} --provider cloudflare`\n\nProviders: {}\n\nRun `zonectl account providers` to see what each one needs.",
                    providers::names().join(", ")
                );
            };
            let spec = providers::spec(&provider.to_lowercase())?;
            let provider = spec.name.to_string();
            let mut acct = cfg
                .accounts
                .get(&name)
                .cloned()
                .filter(|a| a.provider == provider)
                .unwrap_or(Account {
                    provider: provider.clone(),
                    options: Default::default(),
                    secrets: Default::default(),
                });
            acct.options.extend(options);
            for o in spec.options {
                if !acct.options.contains_key(*o) {
                    bail!("{provider} needs --option {o}=...");
                }
            }
            for (field, reference) in refs {
                if !spec.secrets.contains(&field.as_str()) {
                    bail!(
                        "{provider} has no secret called {field}; it uses {}",
                        spec.secrets.join(", ")
                    );
                }
                if !secrets::is_reference(&reference) || reference == "keychain" {
                    bail!(
                        "--secret {field}= takes op://vault/item/field or env:VAR; leave it out to be prompted and use the keychain"
                    );
                }
                acct.secrets.insert(field, reference);
            }
            println!("{}", color("2", spec.note));
            for field in spec.secrets {
                if acct.secrets.get(*field).is_some_and(|r| r != "keychain") {
                    continue;
                }
                let stored = secrets::exists(&name, field);
                let hint = if stored {
                    " (enter to keep the saved one)"
                } else {
                    ""
                };
                let value = rpassword::prompt_password(format!("{name} {field}{hint}: "))?;
                match (value.trim().is_empty(), stored) {
                    (true, true) => {}
                    (true, false) => bail!("{field} can't be empty"),
                    (false, _) => secrets::store(&name, field, value.trim())?,
                }
                acct.secrets.insert(field.to_string(), "keychain".into());
            }
            cfg.accounts.insert(name.clone(), acct);
            cfg.save()?;
            println!("{} saved {name} ({provider})", color(ui::GREEN, "✓"));
            if !cfg.domains.values().any(|d| d.account == name) {
                println!();
                if spec.name == "manual" {
                    println!("Next, add each domain it looks after:");
                    println!(
                        "  {}",
                        ui::shell(&format!("zonectl domain add example.com --account {name}"))
                    );
                } else {
                    println!("Next, track every domain it can see:");
                    println!("  {}", ui::shell(&format!("zonectl domain import {name}")));
                }
            }
            Ok(())
        }
        AccountCmd::List => {
            if json {
                println!("{}", serde_json::to_string_pretty(&cfg.accounts)?);
                return Ok(());
            }
            if cfg.accounts.is_empty() {
                guide::no_accounts();
                return Ok(());
            }
            let mut rows = vec![vec![
                "ACCOUNT".into(),
                "PROVIDER".into(),
                "SECRETS".into(),
                "DOMAINS".into(),
            ]];
            for (n, a) in &cfg.accounts {
                let s: Vec<String> = a
                    .secrets
                    .iter()
                    .map(|(k, v)| {
                        format!(
                            "{k}={}",
                            if v.starts_with("op://") {
                                "1password"
                            } else {
                                v
                            }
                        )
                    })
                    .collect();
                let count = cfg.domains.values().filter(|d| &d.account == n).count();
                rows.push(vec![
                    n.clone(),
                    a.provider.clone(),
                    s.join(" "),
                    count.to_string(),
                ]);
            }
            table(&rows);
            Ok(())
        }
        AccountCmd::Test { name } => {
            let zones = providers::build(&name, cfg.account(&name)?)?.zones()?;
            println!(
                "{} {name} works and can see {} domain{}",
                color("32", "✓"),
                zones.len(),
                if zones.len() == 1 { "" } else { "s" }
            );
            Ok(())
        }
        AccountCmd::Remove { name } => {
            let acct = cfg
                .accounts
                .remove(&name)
                .with_context(|| format!("no account named {name}"))?;
            let used: Vec<&String> = cfg
                .domains
                .iter()
                .filter(|(_, d)| d.account == name)
                .map(|(n, _)| n)
                .collect();
            if !used.is_empty() {
                bail!(
                    "{name} still has domains: {}; remove or re-point them first",
                    used.into_iter().cloned().collect::<Vec<_>>().join(", ")
                );
            }
            for (field, r) in &acct.secrets {
                if r == "keychain" {
                    secrets::forget(&name, field);
                }
            }
            cfg.save()?;
            println!("removed {name} and its keychain entries");
            Ok(())
        }
        AccountCmd::Providers => {
            let mut rows = vec![vec![
                "PROVIDER".into(),
                "SECRETS".into(),
                "OPTIONS".into(),
                "NOTE".into(),
            ]];
            rows.extend(providers::SPECS.iter().map(|s| {
                vec![
                    s.name.into(),
                    s.secrets.join(","),
                    s.options.join(","),
                    s.note.into(),
                ]
            }));
            table(&rows);
            Ok(())
        }
    }
}

fn domain(cfg: &mut Config, c: DomainCmd, json: bool) -> Result<()> {
    match c {
        DomainCmd::Add {
            domain,
            account,
            group,
            no_check,
        } => {
            let name = normalize_domain(&domain);
            let acct = cfg.account(&account)?;
            if !no_check {
                check_domain(&account, acct, &name)?;
            }
            cfg.domains.insert(
                name.clone(),
                Domain {
                    account,
                    group: group.clone(),
                },
            );
            cfg.save()?;
            println!("tracking {name} in {group}");
            Ok(())
        }
        DomainCmd::Import { account, group } => {
            let zones = providers::build(&account, cfg.account(&account)?)?.zones()?;
            let mut added = 0;
            for z in zones {
                if let std::collections::btree_map::Entry::Vacant(e) = cfg.domains.entry(z) {
                    e.insert(Domain {
                        account: account.clone(),
                        group: group.clone(),
                    });
                    added += 1;
                }
            }
            cfg.save()?;
            println!(
                "imported {added} new domain{} from {account} into {group}",
                if added == 1 { "" } else { "s" }
            );
            Ok(())
        }
        DomainCmd::List { group } => {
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
        DomainCmd::Move { domains, group } => {
            for d in &domains {
                let name = cfg.domain(d)?.0;
                cfg.domains.get_mut(&name).expect("tracked").group = group.clone();
            }
            cfg.save()?;
            println!("moved {} to {group}", domains.join(", "));
            Ok(())
        }
        DomainCmd::Remove { domain } => {
            let name = cfg.domain(&domain)?.0;
            cfg.domains.remove(&name);
            cfg.save()?;
            println!("stopped tracking {name} (its DNS is untouched)");
            Ok(())
        }
    }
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
