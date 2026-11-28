use anyhow::{Result, bail};
use reqwest::Method;
use reqwest::blocking::{Client, RequestBuilder};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

fn client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("zonectl/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http client")
}

/// How a provider's API wants its key.
pub enum Auth {
    /// The provider signs or carries its key itself, in the body or query.
    None,
    Bearer(String),
    Header(&'static str, String),
}

/// One provider's HTTP API: its name for error messages, its base URL
/// (overridable with `ZONECTL_<NAME>_URL`) and how it authenticates.
pub struct Api {
    name: &'static str,
    url: String,
    auth: Auth,
    query: Vec<(&'static str, String)>,
    http: Client,
}

impl Api {
    pub fn new(name: &'static str, default_url: &str, auth: Auth) -> Self {
        let url = std::env::var(format!("ZONECTL_{}_URL", name.to_uppercase()))
            .unwrap_or_else(|_| default_url.to_string());
        Api {
            name,
            url,
            auth,
            query: vec![],
            http: client(),
        }
    }

    /// Call it something else in error messages.
    pub fn label(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }

    /// Add a query parameter to every request, like Vercel's `teamId`.
    pub fn with_query(mut self, key: &'static str, value: Option<String>) -> Self {
        if let Some(v) = value {
            self.query.push((key, v));
        }
        self
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// A request to `path`, relative to the base URL, with the key attached.
    pub fn req(&self, method: Method, path: &str) -> RequestBuilder {
        let mut r = self.http.request(method, format!("{}{path}", self.url));
        // Only when set: Route 53 signs its URL, so leave it untouched otherwise.
        if !self.query.is_empty() {
            r = r.query(&self.query);
        }
        match &self.auth {
            Auth::None => r,
            Auth::Bearer(t) => r.bearer_auth(t),
            Auth::Header(h, v) => r.header(*h, v),
        }
    }

    /// Send `req` and return the body, retrying once if rate limited.
    pub fn text(&self, req: RequestBuilder) -> Result<String> {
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
            let name = self.name;
            let detail: String = text.chars().take(300).collect();
            match status.as_u16() {
                401 | 403 => bail!("{name} rejected the credentials ({status}): {detail}"),
                404 => bail!("{name} couldn't find that ({status}): {detail}"),
                _ => bail!("{name} responded {status}: {detail}"),
            }
        }
        Ok(text)
    }

    /// Send `req` and parse the JSON reply. An empty body is `null`.
    pub fn json(&self, req: RequestBuilder) -> Result<Value> {
        let text = self.text(req)?;
        Ok(if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text)?
        })
    }

    pub fn get(&self, path: &str) -> Result<Value> {
        self.json(self.req(Method::GET, path))
    }

    pub fn get_with(&self, path: &str, query: &(impl Serialize + ?Sized)) -> Result<Value> {
        self.json(self.req(Method::GET, path).query(query))
    }

    /// POST, PUT or PATCH `body` to `path`, ignoring the reply.
    pub fn send(&self, method: Method, path: &str, body: &impl Serialize) -> Result<()> {
        self.json(self.req(method, path).json(body)).map(|_| ())
    }

    pub fn delete(&self, path: &str) -> Result<()> {
        self.json(self.req(Method::DELETE, path)).map(|_| ())
    }
}

/// Fetch page 1, 2, ... and join the items. `fetch` returns a page's items
/// and whether more pages follow.
pub fn pages(mut fetch: impl FnMut(u32) -> Result<(Vec<Value>, bool)>) -> Result<Vec<Value>> {
    let mut out = vec![];
    for page in 1.. {
        let (items, more) = fetch(page)?;
        out.extend(items);
        if !more {
            break;
        }
    }
    Ok(out)
}
