use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub accounts: BTreeMap<String, Account>,
    #[serde(default)]
    pub domains: BTreeMap<String, Domain>,
    #[serde(skip)]
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub provider: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub secrets: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Domain {
    pub account: String,
    #[serde(default = "default_group")]
    pub group: String,
}

fn default_group() -> String {
    "personal".into()
}

pub fn default_path() -> PathBuf {
    if let Ok(p) = std::env::var("ZONECTL_CONFIG") {
        return p.into();
    }
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) => PathBuf::from(dir),
        None if cfg!(windows) => dirs::config_dir().unwrap_or_else(|| ".".into()),
        None => dirs::home_dir()
            .unwrap_or_else(|| ".".into())
            .join(".config"),
    };
    base.join("zonectl").join("config.toml")
}

impl Config {
    pub fn load(path: Option<PathBuf>) -> Result<Self> {
        let path = path.unwrap_or_else(default_path);
        let mut cfg: Config = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .with_context(|| format!("couldn't parse {}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
            Err(e) => return Err(e).with_context(|| format!("couldn't read {}", path.display())),
        };
        cfg.path = path;
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)
            .and_then(|_| std::fs::rename(&tmp, &self.path))
            .with_context(|| format!("couldn't write {}", self.path.display()))
    }

    pub fn account(&self, name: &str) -> Result<&Account> {
        self.accounts.get(name).with_context(|| {
            if self.accounts.is_empty() {
                format!(
                    "no accounts connected yet; connect one with `zonectl account add {name} --provider <provider>` (see `zonectl account providers`)"
                )
            } else {
                format!(
                    "no account named \"{name}\"; you have {}. Connect a new one with `zonectl account add {name} --provider <provider>`",
                    self.accounts.keys().cloned().collect::<Vec<_>>().join(", ")
                )
            }
        })
    }

    pub fn domain(&self, name: &str) -> Result<(String, &Domain)> {
        let name = normalize_domain(name);
        match self.domains.get(&name) {
            Some(d) => Ok((name, d)),
            None if self.accounts.is_empty() => bail!(
                "{name} isn't tracked, and no accounts are connected yet; start with `zonectl account add <name> --provider <provider>`, or run `zonectl` for a walkthrough"
            ),
            None => {
                let account = self
                    .accounts
                    .keys()
                    .next()
                    .map_or("<account>", String::as_str);
                bail!(
                    "{name} isn't tracked yet; add it with `zonectl domain add {name} --account {account}` or `zonectl domain import {account}`"
                )
            }
        }
    }

    /// The tracked domains that belong to `account`.
    pub fn domains_of<'a>(&'a self, account: &'a str) -> impl Iterator<Item = &'a String> {
        self.domains
            .iter()
            .filter(move |(_, d)| d.account == account)
            .map(|(n, _)| n)
    }

    /// Those of `zones` that aren't tracked yet.
    pub fn untracked(&self, zones: Vec<String>) -> Vec<String> {
        zones
            .into_iter()
            .filter(|z| !self.domains.contains_key(z))
            .collect()
    }

    pub fn domains_in(&self, group: Option<&str>) -> Vec<(String, Domain)> {
        self.domains
            .iter()
            .filter(|(_, d)| {
                group.is_none_or(|g| d.group == g || d.group.starts_with(&format!("{g}:")))
            })
            .map(|(n, d)| (n.clone(), d.clone()))
            .collect()
    }
}

pub fn normalize_domain(name: &str) -> String {
    name.trim().trim_end_matches('.').to_lowercase()
}
