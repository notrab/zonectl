//! One module per area of the CLI. `main` parses arguments and hands each
//! command to the function here that runs it.

pub mod account;
pub mod domain;
pub mod edit;
pub mod find;
pub mod records;

use crate::config::Config;
use crate::providers::{self, Provider};
use anyhow::Result;

/// A tracked domain's canonical name and a provider ready to talk to it.
pub fn open(cfg: &Config, domain: &str) -> Result<(String, Box<dyn Provider>)> {
    let (name, d) = cfg.domain(domain)?;
    let provider = providers::build(&d.account, cfg.account(&d.account)?)?;
    Ok((name, provider))
}

/// The domain the command was given, or one picked from the tracked domains.
pub fn domain_arg(cfg: &Config, domain: Option<String>, prompt: &str) -> Result<String> {
    crate::prompt::or_ask(domain, "a domain", || crate::prompt::domain(cfg, prompt))
}
