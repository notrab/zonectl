use anyhow::{Context, Result, anyhow, bail};
use std::process::Command;

const SERVICE: &str = "zonectl";

fn entry(account: &str, field: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, &format!("{account}/{field}"))
        .context("couldn't open the OS keychain")
}

pub fn store(account: &str, field: &str, value: &str) -> Result<()> {
    entry(account, field)?
        .set_password(value)
        .context("couldn't save to the OS keychain")
}

pub fn exists(account: &str, field: &str) -> bool {
    entry(account, field).is_ok_and(|e| e.get_password().is_ok())
}

pub fn forget(account: &str, field: &str) {
    if let Ok(e) = entry(account, field) {
        let _ = e.delete_credential();
    }
}

pub fn env_override(account: &str, field: &str) -> String {
    format!("ZONECTL_{}_{}", account, field)
        .to_uppercase()
        .replace(['-', '.', '/'], "_")
}

pub fn resolve(account: &str, field: &str, reference: &str) -> Result<String> {
    if let Ok(v) = std::env::var(env_override(account, field)) {
        return Ok(v);
    }
    if reference == "keychain" {
        return entry(account, field)
            .and_then(|e| Ok(e.get_password()?))
            .map_err(|e| anyhow!("couldn't read {account}.{field} from the keychain ({e:#}); run `zonectl account add {account}` again, or use env: or op://"));
    }
    if let Some(var) = reference.strip_prefix("env:") {
        return std::env::var(var)
            .with_context(|| format!("{account}.{field} reads ${var}, which isn't set"));
    }
    if reference.starts_with("op://") {
        let out = Command::new("op")
            .args(["read", "--no-newline", reference])
            .output()
            .context("couldn't run the 1Password CLI (`op`); install it and sign in, or store this key in the keychain")?;
        if !out.status.success() {
            bail!(
                "1Password couldn't read {reference}: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        return Ok(String::from_utf8(out.stdout)?);
    }
    bail!(
        "{account}.{field} must be \"keychain\", \"op://...\" or \"env:NAME\"; plain-text keys aren't read from the config"
    )
}

pub fn is_reference(v: &str) -> bool {
    v == "keychain" || v.starts_with("op://") || v.starts_with("env:")
}
