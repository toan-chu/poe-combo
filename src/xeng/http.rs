//! One HTTPS call at a time, through a trait so checks can answer without a network.

use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Tells the trade site and poe.ninja who is calling and where to reach the author.
pub const USER_AGENT: &str = concat!(
    "PoECombo-XengPOE/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/toan-chu/poe-combo)"
);

/// A JSON POST when there is a body, a GET otherwise.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub url: String,
    pub body: Option<String>,
    pub etag: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn json(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.body).ok()
    }
}

pub trait Http: Send {
    /// Any status is an answer. The error is for calls that got none.
    fn send(&mut self, request: &Request) -> Result<Response, String>;
}

pub struct WebHttp {
    agent: ureq::Agent,
}

impl WebHttp {
    pub fn new() -> Self {
        // Without an explicit provider this version of ureq fails on its first call.
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .user_agent(USER_AGENT)
            .timeout_global(Some(Duration::from_secs(20)))
            .build();
        Self {
            agent: config.into(),
        }
    }
}

impl Http for WebHttp {
    fn send(&mut self, request: &Request) -> Result<Response, String> {
        let answer = match &request.body {
            Some(body) => self
                .agent
                .post(&request.url)
                .header("Content-Type", "application/json")
                .send(body.as_str()),
            None => {
                let mut get = self.agent.get(&request.url);
                if let Some(etag) = &request.etag {
                    get = get.header("If-None-Match", etag);
                }
                get.call()
            }
        };
        let mut answer = answer.map_err(|error| error.to_string())?;
        let headers = answer
            .headers()
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_str().unwrap_or("").to_owned()))
            .collect();
        let status = answer.status().as_u16();
        let body = answer
            .body_mut()
            .read_to_vec()
            .map_err(|error| error.to_string())?;
        Ok(Response {
            status,
            headers,
            body,
        })
    }
}

/// Percent-encodes one part of an address.
pub fn encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_league_name_is_safe_inside_an_address() {
        assert_eq!(
            encode("Conquerors of Wraeclast"),
            "Conquerors%20of%20Wraeclast"
        );
        assert_eq!(encode("Rừng/?#"), "R%E1%BB%ABng%2F%3F%23");
    }

    #[test]
    fn header_names_ignore_case() {
        let answer = Response {
            headers: vec![("X-Rate-Limit-Ip".into(), "5:10:60".into())],
            ..Default::default()
        };
        assert_eq!(answer.header("x-rate-limit-ip"), Some("5:10:60"));
        assert_eq!(answer.header("retry-after"), None);
    }

    #[test]
    fn the_app_names_itself_and_refuses_plain_http() {
        assert!(USER_AGENT.starts_with("PoECombo-XengPOE/"));
        assert!(USER_AGENT.ends_with("(+https://github.com/toan-chu/poe-combo)"));
        let refused = WebHttp::new().send(&Request {
            url: "http://127.0.0.1:9/".into(),
            ..Default::default()
        });
        assert!(refused.unwrap_err().contains("https only"));
    }
}
