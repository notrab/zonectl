//! Interactive prompts, drawn on stderr so stdout stays clean for tables and JSON.
//!
//! The rule: a complete command never prompts. Leave something out and zonectl asks
//! for it, but only when a person is at the keyboard (stdin and stderr are both
//! terminals, `--no-input` wasn't passed and `CI` isn't set). Anywhere else a
//! missing argument is an error that says what to pass.

use crate::config::Config;
use crate::providers;
use crate::rrset;
use anyhow::{Result, anyhow, bail};
use std::collections::BTreeSet;
use std::fmt;
use std::io::{self, IsTerminal};
use std::sync::OnceLock;

static ENABLED: OnceLock<bool> = OnceLock::new();

/// Decide once, at startup, whether prompts may run.
pub fn init(no_input: bool) {
    let on = !no_input
        && std::env::var_os("CI").is_none()
        && io::stdin().is_terminal()
        && io::stderr().is_terminal();
    let _ = ENABLED.set(on);
}

pub fn enabled() -> bool {
    *ENABLED.get().unwrap_or(&false)
}

/// Returned when someone presses Esc or Ctrl-C at a prompt. `main` exits quietly.
#[derive(Debug)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}

fn io<T>(r: io::Result<T>) -> Result<T> {
    r.map_err(|e| {
        if e.kind() == io::ErrorKind::Interrupted {
            anyhow!(Cancelled)
        } else {
            e.into()
        }
    })
}

/// `value` if it was given; otherwise ask with `ask`, or, when nobody can answer,
/// fail with a message naming the missing argument.
pub fn or_ask<T>(value: Option<T>, what: &str, ask: impl FnOnce() -> Result<T>) -> Result<T> {
    match value {
        Some(v) => Ok(v),
        None if enabled() => ask(),
        None => bail!("missing {what}; pass it, or run this in a terminal to be asked"),
    }
}

/// Free text. `default` is used when the person just presses enter.
pub fn text(
    prompt: &str,
    placeholder: &str,
    default: Option<&str>,
    check: impl Fn(&str) -> Result<()> + 'static,
) -> Result<String> {
    let mut input = cliclack::input(prompt).placeholder(placeholder);
    if let Some(d) = default {
        input = input.default_input(d);
    }
    let value: String = io(input
        .validate(move |s: &String| check(s.trim()).map_err(|e| e.to_string()))
        .interact())?;
    Ok(value.trim().to_string())
}

/// Like `text`, but an empty answer is allowed and means "no more".
pub fn optional_text(prompt: &str, placeholder: &str) -> Result<Option<String>> {
    let value: String = io(cliclack::input(prompt)
        .placeholder(placeholder)
        .required(false)
        .interact())?;
    let value = value.trim().to_string();
    Ok((!value.is_empty()).then_some(value))
}

/// Hidden input for an API key or secret.
pub fn secret(prompt: &str, allow_empty: bool) -> Result<String> {
    let mut p = cliclack::password(prompt).mask('▪');
    if allow_empty {
        p = p.allow_empty();
    }
    Ok(io(p.interact())?.trim().to_string())
}

pub fn confirm(prompt: &str, default: bool) -> Result<bool> {
    io(cliclack::confirm(prompt).initial_value(default).interact())
}

/// Pick one of `items` (value, label, hint). Typing filters the list.
pub fn select<T: Clone + Eq>(prompt: &str, items: Vec<(T, String, String)>) -> Result<T> {
    let filter = items.len() > 7;
    let mut s = cliclack::select(prompt).items(&items).max_rows(12);
    if filter {
        s = s.filter_mode();
    }
    io(s.interact())
}

/// Pick any number of `items`; all start ticked when `all` is set.
pub fn multiselect<T: Clone + Eq>(
    prompt: &str,
    items: Vec<(T, String, String)>,
    all: bool,
) -> Result<Vec<T>> {
    let mut s = cliclack::multiselect(prompt)
        .items(&items)
        .max_rows(12)
        .required(true);
    if all {
        s = s.initial_values(items.iter().map(|i| i.0.clone()).collect());
    }
    if items.len() > 7 {
        s = s.filter_mode();
    }
    io(s.interact())
}

pub fn intro(title: &str) -> Result<()> {
    io(cliclack::intro(title))
}

pub fn outro(message: &str) -> Result<()> {
    io(cliclack::outro(message))
}

pub fn note(message: &str) -> Result<()> {
    io(cliclack::log::remark(message))
}

/// A tracked domain, filtered by typing when there are many.
pub fn domain(cfg: &Config, prompt: &str) -> Result<String> {
    if cfg.domains.is_empty() {
        bail!(
            "no domains tracked yet; run `zonectl domain add` or `zonectl domain import` to add some"
        );
    }
    if let [(only, _)] = cfg.domains.iter().collect::<Vec<_>>().as_slice() {
        note(&format!("Using {only}, the only domain tracked"))?;
        return Ok((*only).clone());
    }
    let items = cfg
        .domains
        .iter()
        .map(|(name, d)| {
            (
                name.clone(),
                name.clone(),
                format!("{} · {}", d.group, d.account),
            )
        })
        .collect();
    select(prompt, items)
}

/// An account, picked from those `keep` allows. With only one, it's used without asking.
pub fn account(
    cfg: &Config,
    prompt: &str,
    keep: impl Fn(&crate::config::Account) -> bool,
) -> Result<String> {
    let names: Vec<(&String, &crate::config::Account)> =
        cfg.accounts.iter().filter(|(_, a)| keep(a)).collect();
    match names.as_slice() {
        [] if cfg.accounts.is_empty() => {
            bail!("no accounts connected yet; run `zonectl account add` to connect one")
        }
        [] => bail!("none of your accounts can do that"),
        [(only, a)] => {
            if only.as_str() == a.provider {
                note(&format!("Using {only}"))?;
            } else {
                note(&format!("Using {only} ({})", a.provider))?;
            }
            Ok((*only).clone())
        }
        _ => select(
            prompt,
            names
                .iter()
                .map(|(n, a)| {
                    let count = cfg.domains.values().filter(|d| &d.account == *n).count();
                    (
                        (*n).clone(),
                        (*n).clone(),
                        format!("{} · {}", a.provider, crate::guide::plural(count, "domain")),
                    )
                })
                .collect(),
        ),
    }
}

/// Accounts whose provider can list its own domains (everything but `manual`).
pub fn listable(a: &crate::config::Account) -> bool {
    providers::spec(&a.provider).is_ok_and(|s| s.name != "manual")
}

/// A provider for a new account, with what it needs as the hint.
pub fn provider() -> Result<&'static str> {
    let items = providers::SPECS
        .iter()
        .map(|s| {
            let hint = if s.name == "manual" {
                "123-reg, Fasthosts or any registrar without a DNS API".to_string()
            } else {
                short(s.note)
            };
            (s.name, s.name.to_string(), hint)
        })
        .collect();
    select("Where does this account's DNS live?", items)
}

fn short(note: &str) -> String {
    let first = note.split(';').next().unwrap_or(note).trim();
    if first.chars().count() > 60 {
        format!("{}…", first.chars().take(59).collect::<String>())
    } else {
        first.to_string()
    }
}

/// A group for new domains: one that exists, `personal`, or a new one.
pub fn group(cfg: &Config) -> Result<String> {
    const NEW: &str = "\u{0}new";
    let mut groups: BTreeSet<String> = cfg.domains.values().map(|d| d.group.clone()).collect();
    groups.insert("personal".into());
    let mut items: Vec<(String, String, String)> = groups
        .into_iter()
        .map(|g| {
            let n = cfg.domains.values().filter(|d| d.group == g).count();
            let hint = if n == 0 {
                String::new()
            } else {
                crate::guide::plural(n, "domain")
            };
            (g.clone(), g, hint)
        })
        .collect();
    items.push((NEW.into(), "New group…".into(), "e.g. client:acme".into()));
    let picked = select("Which group?", items)?;
    if picked != NEW {
        return Ok(picked);
    }
    text("Name the group", "client:acme", None, |g| {
        if g.is_empty() || g.contains(char::is_whitespace) {
            bail!("use a single word like client:acme")
        }
        Ok(())
    })
}

/// A record type, most common first.
pub fn rtype() -> Result<String> {
    const COMMON: [(&str, &str); 6] = [
        ("A", "IPv4 address"),
        ("AAAA", "IPv6 address"),
        ("CNAME", "alias to another hostname"),
        ("MX", "mail server"),
        ("TXT", "text, e.g. SPF or a verification code"),
        ("CAA", "which CAs may issue certificates"),
    ];
    let mut items: Vec<(String, String, String)> = COMMON
        .iter()
        .map(|(t, h)| (t.to_string(), t.to_string(), h.to_string()))
        .collect();
    items.extend(
        rrset::TYPES
            .iter()
            .filter(|t| !COMMON.iter().any(|(c, _)| c == *t))
            .map(|t| (t.to_string(), t.to_string(), String::new())),
    );
    select("Record type", items)
}

/// A record name relative to `zone`.
pub fn record_name(zone: &str) -> Result<String> {
    let zone = zone.to_string();
    text(
        &format!("Name (@ for {zone} itself)"),
        "@ or www",
        Some("@"),
        move |n| rrset::check_name(&crate::rrset::relative(n, &zone)),
    )
}

/// One value for `rtype`, checked as it's typed.
pub fn record_value(prompt: &str, rtype: &str) -> Result<String> {
    let t = rtype.to_string();
    text(
        prompt,
        rrset::example(rtype).unwrap_or("value"),
        None,
        move |v| rrset::check_value(&t, v),
    )
}

/// One or more values for `rtype`: the first is required, then more until an
/// empty answer. A CNAME only ever gets one.
pub fn record_values(rtype: &str) -> Result<Vec<String>> {
    let mut values = vec![record_value("Value", rtype)?];
    if rtype.eq_ignore_ascii_case("CNAME") {
        return Ok(values);
    }
    loop {
        let t = rtype.to_string();
        let more: String = io(cliclack::input("Another value?")
            .placeholder("leave empty to finish")
            .required(false)
            .validate(move |v: &String| {
                let v = v.trim();
                if v.is_empty() {
                    Ok(())
                } else {
                    rrset::check_value(&t, v).map_err(|e| e.to_string())
                }
            })
            .interact())?;
        match more.trim() {
            "" => return Ok(values),
            v => values.push(v.to_string()),
        }
    }
}

/// A spinner for a slow call. Does nothing when prompts are off, so piped and
/// scripted output never contains it.
pub struct Spinner(Option<cliclack::ProgressBar>);

pub fn spinner(message: &str) -> Spinner {
    if !enabled() {
        return Spinner(None);
    }
    let s = cliclack::spinner();
    s.start(message);
    Spinner(Some(s))
}

impl Spinner {
    /// Remove the spinner, leaving nothing behind.
    pub fn clear(self) {
        if let Some(s) = &self.0 {
            s.clear();
        }
    }

    /// Replace the spinner with a finished line.
    pub fn done(self, message: &str) {
        if let Some(s) = &self.0 {
            s.stop(message);
        }
    }

    pub fn fail(self, message: &str) {
        if let Some(s) = &self.0 {
            s.error(message);
        }
    }
}

/// Run `work` under a spinner, clearing it either way.
pub fn with_spinner<T>(message: &str, work: impl FnOnce() -> Result<T>) -> Result<T> {
    let s = spinner(message);
    let out = work();
    s.clear();
    out
}
