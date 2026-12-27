use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::oauth::{CALLBACK_PATH, PREFERRED_CALLBACK_PORT};

const CALLBACK_HOST: &str = "127.0.0.1";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const CALLBACK_BODY: &str =
    "<html><body>meerai sign-in is complete. You can close this window.</body></html>";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallbackQuery {
    pub code: String,
    pub state: Option<String>,
    pub client_id: Option<String>,
}

pub fn callback_redirect_uri(port: u16) -> String {
    format!("http://{CALLBACK_HOST}:{port}{CALLBACK_PATH}")
}

pub async fn bind_listener() -> Result<(TcpListener, u16)> {
    let listener = match TcpListener::bind((CALLBACK_HOST, PREFERRED_CALLBACK_PORT)).await {
        Ok(listener) => listener,
        Err(_) => TcpListener::bind((CALLBACK_HOST, 0))
            .await
            .context("failed to bind a loopback sign-in listener")?,
    };
    let port = listener
        .local_addr()
        .context("failed to read the sign-in listener address")?
        .port();
    Ok((listener, port))
}

pub async fn wait_for_redirect(
    listener: &TcpListener,
    expected_state: &str,
) -> Result<CallbackQuery> {
    loop {
        let (socket, _) = listener
            .accept()
            .await
            .context("failed to accept the sign-in callback")?;
        if let Some(result) = handle_connection(socket, expected_state).await {
            return result;
        }
    }
}

async fn handle_connection<S>(mut socket: S, expected_state: &str) -> Option<Result<CallbackQuery>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut buffer = [0u8; 8192];
    let read = match tokio::time::timeout(REQUEST_TIMEOUT, socket.read(&mut buffer)).await {
        Ok(Ok(read)) => read,
        Ok(Err(_)) | Err(_) => return None,
    };
    let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
    let outcome = evaluate_request(&request, expected_state);
    let reply = match &outcome {
        CallbackOutcome::Continue(reply) => reply,
        CallbackOutcome::Finish { reply, .. } => reply,
    };
    let _ = socket.write_all(reply.as_bytes()).await;
    let _ = socket.shutdown().await;
    match outcome {
        CallbackOutcome::Continue(_) => None,
        CallbackOutcome::Finish { result, .. } => Some(result),
    }
}

enum CallbackOutcome {
    Continue(String),
    Finish {
        reply: String,
        result: Result<CallbackQuery>,
    },
}

fn evaluate_request(request: &str, expected_state: &str) -> CallbackOutcome {
    let target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or_default();
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    };
    if path != CALLBACK_PATH {
        return CallbackOutcome::Continue(not_found());
    }
    let parsed = match callback_from_query(query) {
        Ok(parsed) => parsed,
        Err(err) => {
            if query.is_empty() {
                return CallbackOutcome::Continue(not_found());
            }
            return CallbackOutcome::Finish {
                reply: error_page(&err.to_string()),
                result: Err(err),
            };
        }
    };
    if let Err(err) = verify_state(expected_state, parsed.state.as_deref()) {
        return CallbackOutcome::Finish {
            reply: error_page(&err.to_string()),
            result: Err(err),
        };
    }
    CallbackOutcome::Finish {
        reply: ok_page(),
        result: Ok(parsed),
    }
}

fn ok_page() -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{CALLBACK_BODY}",
        CALLBACK_BODY.len()
    )
}

fn error_page(message: &str) -> String {
    let body = format!(
        "<html><body>meerai sign-in did not complete: {}. Return to meerai and try again.</body></html>",
        escape_html(message)
    );
    format!(
        "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn escape_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn not_found() -> String {
    let body = "<html><body>meerai is waiting for a sign-in callback.</body></html>";
    format!(
        "HTTP/1.1 404 Not Found\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

pub fn verify_state(expected: &str, actual: Option<&str>) -> Result<()> {
    match actual {
        Some(actual) if actual != expected => {
            anyhow::bail!("sign-in callback state does not match this request")
        }
        _ => Ok(()),
    }
}

pub fn parse_callback_input(raw: &str) -> Result<CallbackQuery> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        anyhow::bail!("no sign-in callback was provided");
    }
    if let Some((_, query)) = trimmed.split_once('?') {
        return callback_from_query(query);
    }
    if let Some(query) = trimmed.strip_prefix('?') {
        return callback_from_query(query);
    }
    if trimmed.contains('=') {
        return callback_from_query(trimmed);
    }
    if let Some((code, state)) = trimmed.split_once('#') {
        if code.trim().is_empty() {
            anyhow::bail!("no sign-in code was provided");
        }
        return Ok(CallbackQuery {
            code: code.trim().to_string(),
            state: Some(state.trim().to_string()),
            client_id: None,
        });
    }
    Ok(CallbackQuery {
        code: trimmed.to_string(),
        state: None,
        client_id: None,
    })
}

fn callback_from_query(query: &str) -> Result<CallbackQuery> {
    let params = parse_query(query);
    if let Some(error) = params.get("error") {
        let description = params
            .get("error_description")
            .map(String::as_str)
            .unwrap_or("no description");
        anyhow::bail!("sign-in was rejected ({error}): {description}");
    }
    let code = params
        .get("code")
        .map(|code| code.trim().to_string())
        .filter(|code| !code.is_empty())
        .context("sign-in callback has no code")?;
    Ok(CallbackQuery {
        code,
        state: params.get("state").cloned(),
        client_id: params
            .get("client_id")
            .map(|client_id| client_id.trim().to_string())
            .filter(|client_id| !client_id.is_empty()),
    })
}

fn parse_query(query: &str) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        use meerai_core::text::percent_decode_form;

        params
            .entry(percent_decode_form(key))
            .or_insert_with(|| percent_decode_form(value));
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uri_uses_the_bound_port() {
        assert_eq!(
            callback_redirect_uri(1455),
            "http://127.0.0.1:1455/auth/callback"
        );
        assert_eq!(
            callback_redirect_uri(51234),
            "http://127.0.0.1:51234/auth/callback"
        );
    }

    #[test]
    fn parses_a_full_redirect_url() {
        let parsed = parse_callback_input(
            "http://127.0.0.1:1455/auth/callback?code=abc123&state=xyz&client_id=oaiapp_9",
        )
        .unwrap();
        assert_eq!(parsed.code, "abc123");
        assert_eq!(parsed.state.as_deref(), Some("xyz"));
        assert_eq!(parsed.client_id.as_deref(), Some("oaiapp_9"));
    }

    fn outcome(request: &str, state: &str) -> (String, Option<Result<CallbackQuery>>) {
        match evaluate_request(request, state) {
            CallbackOutcome::Continue(reply) => (reply, None),
            CallbackOutcome::Finish { reply, result } => (reply, Some(result)),
        }
    }

    async fn round_trip_duplex(
        request: &[u8],
        expected_state: &str,
    ) -> (Option<Result<CallbackQuery>>, String) {
        let (server, mut client) = tokio::io::duplex(4096);
        let expected = expected_state.to_owned();
        let server_task = tokio::spawn(async move { handle_connection(server, &expected).await });
        client.write_all(request).await.unwrap();
        let mut response = Vec::new();
        client.read_to_end(&mut response).await.unwrap();
        let outcome = server_task.await.unwrap();
        (outcome, String::from_utf8_lossy(&response).to_string())
    }
}
