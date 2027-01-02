use crate::error::StudioError;

fn format_prefixed_hex(prefix: &str, bytes: &[u8]) -> String {
    let mut out = String::with_capacity(prefix.len() + 1 + bytes.len() * 2);
    out.push_str(prefix);
    out.push('_');
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub(crate) fn new_prefixed_id<const N: usize>(prefix: &str) -> Result<String, StudioError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|err| StudioError::Internal(err.to_string()))?;
    Ok(format_prefixed_hex(prefix, &bytes))
}

pub(crate) fn new_prefixed_id_lossy<const N: usize>(prefix: &str) -> String {
    let mut bytes = [0u8; N];
    let _ = getrandom::fill(&mut bytes);
    format_prefixed_hex(prefix, &bytes)
}
