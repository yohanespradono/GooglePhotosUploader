use anyhow::{Result, anyhow};

/// A short-lived loopback HTTP server that captures the OAuth redirect.
pub struct LoopbackServer {
    server: tiny_http::Server,
    port: u16,
}

impl LoopbackServer {
    pub fn bind() -> Result<Self> {
        let server = tiny_http::Server::http("127.0.0.1:0")
            .map_err(|e| anyhow!("failed to bind the loopback server: {e}"))?;
        let port = server
            .server_addr()
            .to_ip()
            .ok_or_else(|| anyhow!("loopback server address is not an IP"))?
            .port();
        Ok(Self { server, port })
    }

    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Waits for the redirect request and returns the `code`.
    pub fn wait_for_code(&self, expected_state: &str) -> Result<String> {
        for request in self.server.incoming_requests() {
            let query = request
                .url()
                .split_once('?')
                .map(|(_, q)| q.to_string())
                .unwrap_or_default();
            let params = parse_query(&query);
            let get = |key: &str| {
                params
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };

            if let Some(err) = get("error") {
                let _ = respond(request, &format!("<h1>Login failed</h1><p>{err}</p>"));
                return Err(anyhow!("OAuth error: {err}"));
            }

            if let Some(code) = get("code") {
                let state_ok = get("state").as_deref() == Some(expected_state);
                let body = if state_ok {
                    "<h1>Success</h1><p>You can close this tab and return to the terminal.</p>"
                } else {
                    "<h1>State mismatch</h1><p>The request was rejected.</p>"
                };
                let _ = respond(request, body);
                if state_ok {
                    return Ok(code);
                }
                return Err(anyhow!("OAuth state mismatch"));
            }

            let _ = respond(request, "<h1>Waiting for the OAuth redirect...</h1>");
        }
        Err(anyhow!("loopback server stopped before receiving a code"))
    }
}

fn respond(request: tiny_http::Request, body: &str) -> Result<()> {
    let header =
        tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..])
            .map_err(|_| anyhow!("invalid header"))?;
    let response = tiny_http::Response::from_string(body).with_header(header);
    request
        .respond(response)
        .map_err(|e| anyhow!("failed to respond to the redirect: {e}"))
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (
                urlencoding::decode(k)
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| k.to_string()),
                urlencoding::decode(v)
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| v.to_string()),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_query_params() {
        let params = parse_query("code=abc%20123&state=xyz");
        assert_eq!(params[0], ("code".to_string(), "abc 123".to_string()));
        assert_eq!(params[1], ("state".to_string(), "xyz".to_string()));
    }
}
