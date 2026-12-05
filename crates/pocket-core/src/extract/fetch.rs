//! Page fetching for extraction.
//!
//! Only the desktop app fetches pages; the browser extension sends the URL (and
//! optionally the HTML it already has) and never talks to the network on its
//! own. Requests are bounded so a hostile or broken page cannot exhaust memory.

use std::time::Duration;

use crate::error::{Error, Result};

/// A fetched HTML document.
#[derive(Debug, Clone)]
pub struct FetchedPage {
    /// URL after redirects.
    pub url: String,
    /// Decoded HTML.
    pub html: String,
    /// HTTP status code.
    pub status: u16,
    /// `Content-Type` header, when the server sent one.
    pub content_type: Option<String>,
}

impl FetchedPage {
    /// Reject responses that are clearly not HTML (PDFs, images, binaries...).
    pub fn ensure_html(&self) -> Result<()> {
        if self.status >= 400 {
            return Err(Error::Extract(format!(
                "el servidor respondió con estado {}",
                self.status
            )));
        }
        if let Some(content_type) = &self.content_type {
            let lower = content_type.to_ascii_lowercase();
            let is_html = lower.contains("text/html")
                || lower.contains("application/xhtml")
                || lower.contains("text/plain");
            if !is_html {
                return Err(Error::Extract(format!(
                    "el contenido no es HTML ({content_type})"
                )));
            }
        }
        Ok(())
    }
}

/// Abstraction over HTTP so tests can run offline.
pub trait Fetcher: Send + Sync {
    /// Fetch `url`, following redirects.
    fn fetch(&self, url: &str) -> Result<FetchedPage>;
}

/// Real HTTP client used by the app, the API and the CLI.
#[derive(Debug, Clone)]
pub struct HttpFetcher {
    client: reqwest::blocking::Client,
    user_agent: String,
    timeout: Duration,
    max_bytes: usize,
}

impl HttpFetcher {
    /// Build a client with a stable user agent and conservative limits.
    pub fn new(user_agent: &str, timeout_secs: u64) -> Result<Self> {
        let timeout = Duration::from_secs(timeout_secs.clamp(5, 120));
        let client = reqwest::blocking::Client::builder()
            .user_agent(user_agent)
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()
            .map_err(|err| Error::Network(err.to_string()))?;
        Ok(Self {
            client,
            user_agent: user_agent.to_string(),
            timeout,
            max_bytes: 8 * 1024 * 1024,
        })
    }

    /// User agent used for requests.
    #[must_use]
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Timeout used for requests.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

impl Fetcher for HttpFetcher {
    fn fetch(&self, url: &str) -> Result<FetchedPage> {
        let parsed = url::Url::parse(url).map_err(|err| Error::InvalidUrl {
            input: url.to_string(),
            reason: err.to_string(),
        })?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(Error::InvalidUrl {
                input: url.to_string(),
                reason: "sólo se admiten http y https".into(),
            });
        }

        let response = self
            .client
            .get(parsed)
            .header(
                reqwest::header::ACCEPT,
                "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5",
            )
            .header(reqwest::header::ACCEPT_LANGUAGE, "es,en;q=0.8")
            .send()
            .map_err(|err| Error::Network(friendly_network_error(&err)))?;

        let status = response.status().as_u16();
        let final_url = response.url().to_string();
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);

        if let Some(length) = response.content_length()
            && length as usize > self.max_bytes
        {
            return Err(Error::Extract(format!(
                "la página pesa {} bytes, más del límite de {}",
                length, self.max_bytes
            )));
        }

        let html = response
            .text()
            .map_err(|err| Error::Network(friendly_network_error(&err)))?;
        if html.len() > self.max_bytes {
            return Err(Error::Extract("la página es demasiado grande".into()));
        }

        Ok(FetchedPage {
            url: final_url,
            html,
            status,
            content_type,
        })
    }
}

fn friendly_network_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        return "tiempo de espera agotado al descargar la página".to_string();
    }
    if err.is_connect() {
        return "no se pudo conectar con el sitio (¿sin conexión?)".to_string();
    }
    if err.is_builder() || err.is_request() {
        return format!("petición HTTP inválida: {err}");
    }
    format!("no se pudo descargar la página: {err}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_html_content_is_rejected() {
        let page = FetchedPage {
            url: "https://example.com/file.pdf".into(),
            html: String::new(),
            status: 200,
            content_type: Some("application/pdf".into()),
        };
        assert!(page.ensure_html().is_err());

        let ok = FetchedPage {
            content_type: Some("text/html; charset=utf-8".into()),
            ..page.clone()
        };
        ok.ensure_html().unwrap();

        let no_header = FetchedPage {
            content_type: None,
            ..page
        };
        no_header.ensure_html().unwrap();
    }

    #[test]
    fn error_statuses_are_rejected() {
        let page = FetchedPage {
            url: "https://example.com".into(),
            html: String::new(),
            status: 404,
            content_type: Some("text/html".into()),
        };
        let err = page.ensure_html().unwrap_err();
        assert!(err.to_string().contains("404"));
    }

    #[test]
    fn client_rejects_invalid_user_agent() {
        // A user agent with a newline is rejected by the HTTP layer.
        assert!(HttpFetcher::new("bad\nagent", 10).is_err());
        let client = HttpFetcher::new("OpenPocket/test", 10).unwrap();
        assert_eq!(client.user_agent(), "OpenPocket/test");
    }
}
