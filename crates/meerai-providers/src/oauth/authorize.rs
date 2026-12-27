use crate::oauth::{AUTHORIZE_ENDPOINT, RESOURCE, SCOPE};

pub struct AuthorizeParams<'a> {
    pub client_id: &'a str,
    pub redirect_uri: &'a str,
    pub state: &'a str,
    pub nonce: &'a str,
    pub code_challenge: &'a str,
    pub host_id: &'a str,
    pub agent_name_hint: Option<&'a str>,
}

pub fn authorize_url(params: &AuthorizeParams<'_>) -> String {
    let mut fields = vec![
        ("client_id", params.client_id),
        ("response_type", "code"),
        ("redirect_uri", params.redirect_uri),
        ("resource", RESOURCE),
        ("scope", SCOPE),
        ("state", params.state),
        ("nonce", params.nonce),
        ("code_challenge", params.code_challenge),
        ("code_challenge_method", "S256"),
    ];
    if let Some(hint) = params.agent_name_hint {
        fields.push(("agent_name_hint", hint));
    }
    fields.push(("ext_agent_host_id", params.host_id));

    let query = fields
        .into_iter()
        .map(|(key, value)| format!("{}={}", encode_component(key), encode_component(value)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{AUTHORIZE_ENDPOINT}?{query}")
}

fn encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
