mod cli;
mod commands;
mod config;
mod doh;
mod guide;
mod http;
mod prompt;
mod providers;
mod rrset;
mod secrets;
mod ui;

use anyhow::Result;
use clap::{CommandFactory, Parser};
use cli::{Cli, Cmd};
use commands::{account, domain, edit, find, records};
use config::Config;
use ui::ecolor;

fn main() {
    let cli = Cli::parse();
    prompt::init(cli.no_input);
    if let Err(e) = run(cli) {
        if e.downcast_ref::<prompt::Cancelled>().is_some() {
            // The prompt has already drawn its own "cancelled" line.
            std::process::exit(130);
        }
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
        Cmd::Account(c) => account::run(&mut cfg, c, json),
        Cmd::Domain(c) => domain::run(&mut cfg, c, json),
        Cmd::Groups => domain::groups(&cfg, json),
        Cmd::Records(a) => records::records(&cfg, a, json),
        Cmd::Set(a) => edit::set(&cfg, a, json),
        Cmd::Add(a) => edit::add(&cfg, a, json),
        Cmd::Rm(a) => edit::rm(&cfg, a, json),
        Cmd::Apply(a) => edit::apply(&cfg, a, json),
        Cmd::Export(a) => records::export(&cfg, a),
        Cmd::Find(a) => find::run(&cfg, a, json),
        Cmd::Lookup(a) => records::lookup(a, json),
    }
}
