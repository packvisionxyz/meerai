use serde::{Deserialize, Serialize};

use crate::kernel::KernelError;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleCue {
    pub index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    pub text: String,
}

pub fn parse_srt(raw: &str) -> Result<Vec<SubtitleCue>, KernelError> {
    let mut cues = Vec::new();
    let normalized = raw.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.len() < 2 {
            continue;
        }
        let (index, time_idx) = if let Ok(num) = lines[0].parse::<usize>() {
            (num, 1)
        } else {
            (cues.len() + 1, 0)
        };
        let Some(time_line) = lines.get(time_idx) else {
            continue;
        };
        let Some((start_raw, end_raw)) = time_line.split_once("-->") else {
            return Err(KernelError::Parse(format!(
                "invalid SRT timestamp line: {time_line}"
            )));
        };
        let start_ms = parse_ts_ms(start_raw.trim())?;
        let end_ms = parse_ts_ms(end_raw.trim())?;
        let body = lines[time_idx + 1..].join("\n");
        let (speaker, text) = if let Some((spk, rest)) = body.split_once(':')
            && spk.len() <= 24
            && !spk.contains(' ')
        {
            (Some(spk.trim().to_string()), rest.trim().to_string())
        } else {
            (None, body)
        };
        cues.push(SubtitleCue {
            index,
            start_ms,
            end_ms,
            speaker,
            text,
        });
    }
    Ok(cues)
}

pub fn render_srt(cues: &[SubtitleCue]) -> String {
    let mut out = String::new();
    for (idx, cue) in cues.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n",
            cue.index,
            fmt_ts(cue.start_ms, ','),
            fmt_ts(cue.end_ms, ','),
            match &cue.speaker {
                Some(s) => format!("{s}: {}", cue.text),
                None => cue.text.clone(),
            }
        ));
    }
    out
}

pub fn render_vtt(cues: &[SubtitleCue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for cue in cues {
        let text = match &cue.speaker {
            Some(s) => format!("<v {s}>{}</v>", cue.text),
            None => cue.text.clone(),
        };
        out.push_str(&format!(
            "{} --> {}\n{}\n\n",
            fmt_ts(cue.start_ms, '.'),
            fmt_ts(cue.end_ms, '.'),
            text
        ));
    }
    out
}

pub fn render_ass(cues: &[SubtitleCue]) -> String {
    let mut out = String::from(
        "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize\nStyle: Default,Inter,48\n\n[Events]\nFormat: Layer, Start, End, Style, Name, Text\n",
    );
    for cue in cues {
        out.push_str(&format!(
            "Dialogue: 0,{},{},Default,{},{}\n",
            fmt_ass_ts(cue.start_ms),
            fmt_ass_ts(cue.end_ms),
            cue.speaker.as_deref().unwrap_or(""),
            cue.text.replace('\n', "\\N")
        ));
    }
    out
}

fn parse_ts_ms(raw: &str) -> Result<u64, KernelError> {
    let normalized = raw.replace(',', ".");
    let (hms, ms_str) = normalized
        .split_once('.')
        .ok_or_else(|| KernelError::Parse(format!("invalid timestamp: {raw}")))?;
    let parts: Vec<&str> = hms.split(':').collect();
    if parts.len() != 3 {
        return Err(KernelError::Parse(format!("invalid timestamp: {raw}")));
    }
    let h: u64 = parts[0]
        .parse()
        .map_err(|_| KernelError::Parse(format!("invalid hour: {raw}")))?;
    let m: u64 = parts[1]
        .parse()
        .map_err(|_| KernelError::Parse(format!("invalid minute: {raw}")))?;
    let s: u64 = parts[2]
        .parse()
        .map_err(|_| KernelError::Parse(format!("invalid second: {raw}")))?;
    let ms: u64 = ms_str
        .chars()
        .take(3)
        .collect::<String>()
        .parse()
        .map_err(|_| KernelError::Parse(format!("invalid ms: {raw}")))?;
    Ok(((h * 3600 + m * 60 + s) * 1000) + ms)
}

fn fmt_ts(ms: u64, sep: char) -> String {
    let total_s = ms / 1000;
    let rem_ms = ms % 1000;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    format!("{h:02}:{m:02}:{s:02}{sep}{rem_ms:03}")
}

fn fmt_ass_ts(ms: u64) -> String {
    let total_s = ms / 1000;
    let cs = (ms % 1000) / 10;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_srt_to_vtt_and_ass() {
        let srt = "1\n00:00:01,000 --> 00:00:03,500\nHost: Welcome back\n";
        let cues = parse_srt(srt).unwrap();
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].speaker.as_deref(), Some("Host"));
        assert!(render_vtt(&cues).starts_with("WEBVTT"));
        assert!(render_ass(&cues).contains("Dialogue: 0,0:00:01.00,0:00:03.50"));
    }
}
