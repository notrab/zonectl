//! `zonectl account ...`: connecting provider logins.

use crate::cli::{AccountAddArgs, AccountCmd};
use crate::commands::domain;
use crate::config::{Account, Config};
use crate::guide::plural;
use crate::providers::{self, Spec};
use crate::ui::{self, color, table};
use crate::{guide, prompt, secrets};
use anyhow::{Result, bail};

pub fn run(cfg: &mut Config, c: AccountCmd, json: bool) -> Result<()> {
    match c {
        AccountCmd::Add(args) => add(cfg, args),
        AccountCmd::List => list(cfg, json),
        AccountCmd::Test { name } => {
            let name = pick(cfg, name, "Test which account?")?;
            let p = providers::build(&name, cfg.account(&name)?)?;
            let zones = prompt::with_spinner(&format!("Checking {name}"), || p.zones())?;
            println!(
                "{} {name} works and can see {}",
                color(ui::GREEN, "✓"),
                plural(zones.len(), "domain")
            );
            Ok(())
        }
        AccountCmd::Remove { name, yes } => remove(cfg, name, yes),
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

/// The account the command named, or one picked from the connected accounts.
fn pick(cfg: &Config, name: Option<String>, prompt_text: &str) -> Result<String> {
    prompt::or_ask(name, "an account name", || {
        prompt::account(cfg, prompt_text, |_| true)
    })
}

/// `account add`. Given a name and provider it asks only for keys; leave either
/// out in a terminal and it walks through the whole setup, ending with which
/// domains to track.
fn add(cfg: &mut Config, args: AccountAddArgs) -> Result<()> {
    let AccountAddArgs {
        name,
        provider,
        options,
        secrets: refs,
    } = args;
    let guided = prompt::enabled() && (name.is_none() || provider.is_none());
    if guided {
        prompt::intro("Connect an account")?;
    }

    let provider = match provider {
        Some(p) => p,
        None if prompt::enabled() => prompt::provider()?.to_string(),
        None => bail!(
            "pick a provider with --provider, for example `zonectl account add {} --provider cloudflare`\n\nProviders: {}\n\nRun `zonectl account providers` to see what each one needs.",
            name.as_deref().unwrap_or("<name>"),
            providers::names().join(", ")
        ),
    };
    let spec = providers::spec(&provider.to_lowercase())?;
    let provider = spec.name.to_string();
    let name = prompt::or_ask(name, "an account name", || {
        let suggested = free_name(cfg, &provider);
        prompt::text(
            "What should zonectl call this account?",
            &suggested,
            Some(&suggested),
            check_account_name,
        )
    })?;
    check_account_name(&name)?;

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
            if !prompt::enabled() {
                bail!("{provider} needs --option {o}=...");
            }
            let o: &'static str = o;
            let value = prompt::text(&format!("{provider} {o}"), option_hint(o), None, move |v| {
                if v.is_empty() {
                    bail!("{o} can't be empty")
                }
                Ok(())
            })?;
            acct.options.insert(o.to_string(), value);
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

    ask_keys(&name, spec, &mut acct)?;
    cfg.accounts.insert(name.clone(), acct);
    cfg.save()?;

    if guided {
        return track_after_add(cfg, &name, spec);
    }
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

/// Ask for each key the provider needs and save it to the keychain. A key
/// already saved for this account is kept when the answer is left empty.
fn ask_keys(name: &str, spec: &Spec, acct: &mut Account) -> Result<()> {
    let needed: Vec<&&str> = spec
        .secrets
        .iter()
        .filter(|f| acct.secrets.get(**f).is_none_or(|r| r == "keychain"))
        .collect();
    if needed.is_empty() {
        return Ok(());
    }
    if prompt::enabled() {
        prompt::note(spec.note)?;
    } else {
        println!("{}", color(ui::DIM, spec.note));
    }
    for field in needed {
        let stored = secrets::exists(name, field);
        let value = if prompt::enabled() {
            let label = if stored {
                format!("{field} (enter to keep the saved one)")
            } else {
                field.to_string()
            };
            prompt::secret(&label, stored)?
        } else {
            let hint = if stored {
                " (enter to keep the saved one)"
            } else {
                ""
            };
            rpassword::prompt_password(format!("{name} {field}{hint}: "))?
                .trim()
                .to_string()
        };
        match (value.is_empty(), stored) {
            (true, true) => {}
            (true, false) => bail!("{field} can't be empty"),
            (false, _) => secrets::store(name, field, &value)?,
        }
        acct.secrets.insert(field.to_string(), "keychain".into());
    }
    Ok(())
}

/// The end of a guided `account add`: check the key works, then offer to track
/// the account's domains (or, for a registrar without an API, add one by hand).
fn track_after_add(cfg: &mut Config, name: &str, spec: &Spec) -> Result<()> {
    if spec.name == "manual" {
        prompt::note(
            "This registrar has no DNS API, so zonectl reads public DNS and tells you what to change in its dashboard.",
        )?;
        let Some(d) = prompt::optional_text(
            "Add a domain it looks after?",
            "example.com, or leave empty to skip",
        )?
        else {
            return prompt::outro(&format!(
                "Saved {name}. Add domains later with `zonectl domain add`"
            ));
        };
        let group = prompt::group(cfg)?;
        let added = domain::track(cfg, &d, name, &group, true)?;
        return prompt::outro(&format!(
            "Tracking {added} in {group}. Try `zonectl records {added}`"
        ));
    }

    let p = providers::build(name, cfg.account(name)?)?;
    let s = prompt::spinner(&format!("Checking {name}"));
    let zones = match p.zones() {
        Ok(z) => {
            s.done(&format!(
                "{name} works and can see {}",
                plural(z.len(), "domain")
            ));
            z
        }
        Err(e) => {
            s.fail("That key didn't work");
            return Err(e.context(format!(
                "{name} is saved, but {} rejected the key; run `zonectl account add {name}` to enter it again",
                spec.name
            )));
        }
    };
    let fresh: Vec<String> = zones
        .into_iter()
        .filter(|z| !cfg.domains.contains_key(z))
        .collect();
    if fresh.is_empty() {
        return prompt::outro("Every domain it can see is already tracked");
    }
    let picked = prompt::multiselect(
        "Which domains should zonectl track?",
        fresh
            .iter()
            .map(|z| (z.clone(), z.clone(), String::new()))
            .collect(),
        true,
    )?;
    let group = prompt::group(cfg)?;
    domain::track_all(cfg, name, &picked, &group)?;
    prompt::outro(&format!(
        "Tracking {} in {group}. Try `zonectl records`",
        plural(picked.len(), "domain")
    ))
}

/// `cf`, then `cf-2`, ... whichever isn't taken. Uses the provider's name.
fn free_name(cfg: &Config, provider: &str) -> String {
    let base = match provider {
        "manual" => "registrar",
        p => p,
    };
    (1..)
        .map(|n| {
            if n == 1 {
                base.to_string()
            } else {
                format!("{base}-{n}")
            }
        })
        .find(|n| !cfg.accounts.contains_key(n))
        .expect("an unused name")
}

fn check_account_name(n: &str) -> Result<()> {
    if n.is_empty()
        || !n
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("use letters, numbers, - and _ only, like cf or acme-nc");
    }
    Ok(())
}

fn option_hint(option: &str) -> &'static str {
    match option {
        "username" => "your account's username",
        "client_ip" => "your public IP, which you allowlisted",
        _ => "",
    }
}

fn list(cfg: &Config, json: bool) -> Result<()> {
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

fn remove(cfg: &mut Config, name: Option<String>, yes: bool) -> Result<()> {
    let name = pick(cfg, name, "Remove which account?")?;
    if !cfg.accounts.contains_key(&name) {
        cfg.account(&name)?;
    }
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
    if !yes
        && prompt::enabled()
        && !prompt::confirm(
            &format!("Remove {name}? Its keys are deleted from your keychain too."),
            false,
        )?
    {
        return Err(prompt::Cancelled.into());
    }
    let acct = cfg.accounts.remove(&name).expect("checked above");
    for (field, r) in &acct.secrets {
        if r == "keychain" {
            secrets::forget(&name, field);
        }
    }
    cfg.save()?;
    println!("removed {name} and its keychain entries");
    Ok(())
}
