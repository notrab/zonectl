//! One module per area of the CLI. `main` parses arguments and hands each
//! command to the function here that runs it.

pub mod account;
pub mod domain;
pub mod edit;
pub mod find;
pub mod records;

use crate::config::Config;
use crate::providers::{self, Provider};
use crate::rrset::RRset;
use anyhow::Result;

/// A tracked domain's canonical name and a provider ready to talk to it.
pub fn open(cfg: &Config, domain: &str) -> Result<(String, Box<dyn Provider>)> {
    let (name, d) = cfg.domain(domain)?;
    let provider = providers::build(&d.account, cfg.account(&d.account)?)?;
    Ok((name, provider))
}

/// The zone's records, under a spinner. `hints` names records a provider without
/// a full listing (a registrar with no API) should also look for.
pub fn read(p: &dyn Provider, zone: &str, hints: &[(String, String)]) -> Result<Vec<RRset>> {
    crate::prompt::with_spinner(&format!("Reading {zone}"), || p.list_for(zone, hints))
}

/// The domain the command was given, or one picked from the tracked domains.
pub fn domain_arg(cfg: &Config, domain: Option<String>, prompt: &str) -> Result<String> {
    crate::prompt::or_ask(domain, "a domain", || crate::prompt::domain(cfg, prompt))
}
