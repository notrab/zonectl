use anyhow::{Result, bail};
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::Value;
use std::time::Duration;

pub fn client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("zonectl/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http client")
}

pub fn base(provider: &str, default: &str) -> String {
    std::env::var(format!("ZONECTL_{}_URL", provider.to_uppercase()))
        .unwrap_or_else(|_| default.to_string())
}

pub fn send(provider: &str, req: RequestBuilder) -> Result<String> {
    let retryable = req.try_clone();
    let mut res = req.send()?;
    if res.status().as_u16() == 429
        && let Some(again) = retryable
    {
        let wait = res
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
            .unwrap_or(2u64);
        std::thread::sleep(Duration::from_secs(wait.min(30)));
        res = again.send()?;
    }
    let status = res.status();
    let text = res.text()?;
    if !status.is_success() {
        let detail: String = text.chars().take(300).collect();
        match status.as_u16() {
            401 | 403 => bail!("{provider} rejected the credentials ({status}): {detail}"),
            404 => bail!("{provider} couldn't find that ({status}): {detail}"),
            _ => bail!("{provider} responded {status}: {detail}"),
        }
    }
    Ok(text)
}

pub fn json(provider: &str, req: RequestBuilder) -> Result<Value> {
    let text = send(provider, req)?;
    Ok(if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&text)?
    })
}
