use anyhow::{Result, anyhow};

/// Server HTTP loopback singkat untuk menangkap redirect OAuth.
pub struct LoopbackServer {
    server: tiny_http::Server,
    port: u16,
}

impl LoopbackServer {
    pub fn bind() -> Result<Self> {
        let server = tiny_http::Server::http("127.0.0.1:0")
            .map_err(|e| anyhow!("gagal bind server loopback: {e}"))?;
        let port = server
            .server_addr()
            .to_ip()
            .ok_or_else(|| anyhow!("alamat server loopback bukan IP"))?
            .port();
        Ok(Self { server, port })
    }

    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Menunggu request redirect dan mengembalikan `code`.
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
                let _ = respond(request, &format!("<h1>Login gagal</h1><p>{err}</p>"));
                return Err(anyhow!("OAuth error: {err}"));
            }

            if let Some(code) = get("code") {
                let state_ok = get("state").as_deref() == Some(expected_state);
                let body = if state_ok {
                    "<h1>Berhasil</h1><p>Silakan tutup tab ini dan kembali ke terminal.</p>"
                } else {
                    "<h1>State tidak cocok</h1><p>Permintaan ditolak.</p>"
                };
                let _ = respond(request, body);
                if state_ok {
                    return Ok(code);
                }
                return Err(anyhow!("state OAuth tidak cocok"));
            }

            let _ = respond(request, "<h1>Menunggu redirect OAuth...</h1>");
        }
        Err(anyhow!("server loopback berhenti sebelum menerima kode"))
    }
}

fn respond(request: tiny_http::Request, body: &str) -> Result<()> {
    let header =
        tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..])
            .map_err(|_| anyhow!("header tidak valid"))?;
    let response = tiny_http::Response::from_string(body).with_header(header);
    request
        .respond(response)
        .map_err(|e| anyhow!("gagal merespons redirect: {e}"))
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
