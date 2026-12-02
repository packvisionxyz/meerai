pub fn format_tokens(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

pub fn format_ratio(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "n/a".to_owned();
    }
    format!(
        "{:.1}% {}/{}",
        part as f64 * 100.0 / whole as f64,
        format_tokens(part),
        format_tokens(whole)
    )
}

pub fn format_duration_ms(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1_000.0)
    } else {
        let total_secs = ms / 1_000;
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        format!("{mins}m {secs:02}s")
    }
}

#[cfg(target_arch = "wasm32")]
pub fn format_clock(at_ms: u64) -> String {
    if at_ms == 0 {
        return String::new();
    }
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(at_ms as f64));
    let hours = date.get_hours();
    let minutes = date.get_minutes();
    format!("{hours:02}:{minutes:02}")
}

#[cfg(target_arch = "wasm32")]
pub fn format_clock_full(at_ms: u64) -> String {
    if at_ms == 0 {
        return String::new();
    }
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(at_ms as f64));
    format!(
        "{} {} {} {:02}:{:02}:{:02}",
        date.get_full_year(),
        date.get_month() + 1,
        date.get_date(),
        date.get_hours(),
        date.get_minutes(),
        date.get_seconds()
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn format_clock(at_ms: u64) -> String {
    if at_ms == 0 {
        return String::new();
    }
    let total_secs = at_ms / 1_000;
    let hours = (total_secs / 3_600) % 24;
    let minutes = (total_secs / 60) % 60;
    format!("{hours:02}:{minutes:02}")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn format_clock_full(at_ms: u64) -> String {
    if at_ms == 0 {
        return String::new();
    }
    let total_secs = at_ms / 1_000;
    let hours = (total_secs / 3_600) % 24;
    let minutes = (total_secs / 60) % 60;
    let seconds = total_secs % 60;
    format!(
        "{} {:02}:{:02}:{:02}",
        at_ms / 1_000,
        hours,
        minutes,
        seconds
    )
}

#[cfg(target_arch = "wasm32")]
pub fn now_ms() -> u64 {
    js_sys::Date::now() as u64
}

#[cfg(not(target_arch = "wasm32"))]
pub fn now_ms() -> u64 {
    0
}

pub fn workspace_config_dir(workspace: &str) -> String {
    let trimmed = workspace.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return ".meerai".to_owned();
    }
    format!("{trimmed}/.meerai")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_config_dir_is_derived_from_the_workspace_path() {
        assert_eq!(workspace_config_dir("/work/acme"), "/work/acme/.meerai");
        assert_eq!(
            workspace_config_dir("/work/acme/"),
            "/work/acme/.meerai",
            "a trailing separator must not double the slash"
        );
        assert_eq!(workspace_config_dir("/work/acme//"), "/work/acme/.meerai");
        assert_eq!(workspace_config_dir(""), ".meerai");
        assert_eq!(workspace_config_dir("/"), ".meerai");
    }
}
