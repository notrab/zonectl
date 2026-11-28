//! What zonectl prints when there's nothing to show yet: the screen for a bare
//! `zonectl`, and the empty states for lists before any account or domain exists.

use crate::config::Config;
use crate::ui::{BOLD, CMD, DIM, GREEN, color, heading, shell};
use std::collections::BTreeSet;

/// Commands on the home screen, in the order a new user meets them.
const SECTIONS: &[(&str, &[&str])] = &[
    ("Accounts and domains", &["account", "domain", "groups"]),
    (
        "Records",
        &["records", "set", "add", "rm", "apply", "export"],
    ),
    ("Search and check", &["find", "lookup"]),
];

/// The screen for `zonectl` with no command: where you are, what to run next,
/// and every command grouped by what it's for.
pub fn home(cfg: &Config, cli: &clap::Command) {
    println!(
        "{} {}",
        heading("zonectl"),
        color(DIM, env!("CARGO_PKG_VERSION"))
    );
    if let Some(about) = cli.get_about() {
        println!("{about}");
    }
    println!();

    if cfg.accounts.is_empty() {
        get_started();
    } else if cfg.domains.is_empty() {
        next_steps(cfg);
    } else {
        summary(cfg);
    }

    let width = SECTIONS
        .iter()
        .flat_map(|(_, names)| names.iter())
        .map(|n| n.len())
        .max()
        .unwrap_or(0);
    for (title, names) in SECTIONS {
        println!("{}", heading(title));
        for name in *names {
            let Some(sub) = cli.find_subcommand(name) else {
                continue;
            };
            let about = sub.get_about().map(|a| a.to_string()).unwrap_or_default();
            let children: Vec<&str> = sub
                .get_subcommands()
                .map(|c| c.get_name())
                .filter(|n| *n != "help")
                .collect();
            let children = if children.is_empty() {
                String::new()
            } else {
                format!(" {}", color(DIM, &format!("({})", children.join(", "))))
            };
            println!(
                "  {}  {about}{children}",
                color(CMD, &format!("{name:<width$}"))
            );
        }
        println!();
    }

    println!(
        "Run {} for details, or {} for every option.",
        color(CMD, "zonectl <command> --help"),
        color(CMD, "zonectl --help")
    );
    println!(
        "Add {} to any command for output you can script.",
        color(CMD, "--json")
    );
}

fn step(n: usize, what: &str, cmd: &str) {
    println!("  {} {what}", color(BOLD, &format!("{n}.")));
    println!("     {}", shell(cmd));
}

fn get_started() {
    println!("{}", heading("Get started"));
    step(
        1,
        "See which DNS hosts and registrars zonectl works with",
        "zonectl account providers",
    );
    step(
        2,
        "Connect one. Keys go to your keychain, never the config file",
        "zonectl account add cf --provider cloudflare",
    );
    step(
        3,
        "Track every domain that account can see",
        "zonectl domain import cf",
    );
    step(
        4,
        "Look at a domain's records",
        "zonectl records example.com",
    );
    println!();
}

/// The first account by name, and whether it can list its own domains.
fn first_account(cfg: &Config) -> Option<(&str, bool)> {
    cfg.accounts.iter().next().map(|(name, a)| {
        let listable = crate::providers::spec(&a.provider).is_ok_and(|s| s.name != "manual");
        (name.as_str(), listable)
    })
}

fn track_steps(cfg: &Config, first: usize) {
    let Some((account, listable)) = first_account(cfg) else {
        return;
    };
    let mut n = first;
    if listable {
        step(
            n,
            "Track every domain it can see",
            &format!("zonectl domain import {account}"),
        );
        n += 1;
    }
    step(
        n,
        if listable {
            "Or add domains one at a time"
        } else {
            "Add each domain you look after"
        },
        &format!("zonectl domain add example.com --account {account}"),
    );
}

fn next_steps(cfg: &Config) {
    let names: Vec<&str> = cfg.accounts.keys().map(String::as_str).collect();
    println!("{}", heading("Next"));
    println!(
        "  {} connected ({}), but no domains tracked yet.",
        plural(names.len(), "account"),
        names.join(", ")
    );
    track_steps(cfg, 1);
    println!();
}

fn summary(cfg: &Config) {
    let groups: BTreeSet<&str> = cfg.domains.values().map(|d| d.group.as_str()).collect();
    println!(
        "{} {} in {}, across {}",
        color(GREEN, "✓"),
        color(BOLD, &plural(cfg.domains.len(), "domain")),
        plural(groups.len(), "group"),
        plural(cfg.accounts.len(), "account"),
    );
    println!("  {}", color(DIM, &format!("config: {}", tilde(&cfg.path))));
    println!();
}

/// Printed by list commands when no account is connected.
pub fn no_accounts() {
    println!("No accounts connected yet.");
    println!();
    println!("  Connect one. Keys go to your keychain, never the config file:");
    println!(
        "    {}",
        shell("zonectl account add <name> --provider <provider>")
    );
    println!("  See every provider and what it needs:");
    println!("    {}", shell("zonectl account providers"));
}

/// Printed by list commands when accounts exist but nothing matches.
/// With `group`, says which groups do exist instead.
pub fn no_domains(cfg: &Config, group: Option<&str>) {
    if cfg.accounts.is_empty() {
        return no_accounts();
    }
    if let Some(g) = group.filter(|_| !cfg.domains.is_empty()) {
        let groups: BTreeSet<&str> = cfg.domains.values().map(|d| d.group.as_str()).collect();
        println!("No domains in group \"{g}\".");
        println!(
            "  Groups you have: {}",
            groups.into_iter().collect::<Vec<_>>().join(", ")
        );
        return;
    }
    println!("No domains tracked yet.");
    println!();
    track_steps(cfg, 1);
}

pub fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

fn tilde(path: &std::path::Path) -> String {
    match dirs::home_dir().and_then(|h| path.strip_prefix(h).ok().map(|p| p.to_path_buf())) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}
