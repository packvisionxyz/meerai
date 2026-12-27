use std::env;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

const SERVICE_NAME: &str = "{{package_name}}";

fn build_response(request_line: &str) -> (&'static str, String) {
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    if method == "GET" && path == "/health" {
        (
            "200 OK",
            format!("{{\"status\":\"ok\",\"service\":\"{SERVICE_NAME}\"}}"),
        )
    } else {
        (
            "404 Not Found",
            "{\"error\":\"not_found\"}".to_string(),
        )
    }
}

fn handle_client(mut stream: TcpStream) {
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).unwrap_or(0);
    let raw = String::from_utf8_lossy(&buf[..n]);
    let request_line = raw.lines().next().unwrap_or("");
    let (status, body) = build_response(request_line);
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
}

fn main() {
    let port = env::var("PORT").unwrap_or_else(|_| "8080".to_string());
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr).expect("bind server port");
    println!("API listening on http://{addr}");
    for stream in listener.incoming().flatten() {
        handle_client(stream);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_route_returns_ok_json() {
        let (status, body) = build_response("GET /health HTTP/1.1");
        assert_eq!(status, "200 OK");
        assert!(body.contains("\"status\":\"ok\""));
    }

    #[test]
    fn unknown_route_returns_not_found() {
        let (status, body) = build_response("GET /missing HTTP/1.1");
        assert_eq!(status, "404 Not Found");
        assert!(body.contains("not_found"));
    }
}
