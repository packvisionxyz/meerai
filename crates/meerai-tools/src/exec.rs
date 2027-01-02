use std::path::Path;
use std::process::Output;

use meerai_core::{ObservationStatus, ToolObservation, ToolOutput, ToolRun};

use crate::code::{failure_run, refused_run, truncate_middle};
use crate::world::ExecutionWorld;

pub(crate) fn complete(output: Output, max_bytes: usize, failure_label: &str) -> ToolRun {
    let exit_code = output.status.code();
    let stdout = truncate_middle(&String::from_utf8_lossy(&output.stdout), max_bytes);
    let stderr = truncate_middle(&String::from_utf8_lossy(&output.stderr), max_bytes);
    let combined = truncate_middle(&combine(&stdout, &stderr), max_bytes);
    let succeeded = output.status.success();

    let observation = ToolObservation {
        status: if succeeded {
            ObservationStatus::Success
        } else {
            ObservationStatus::Error
        },
        exit_code,
        stdout,
        stderr,
        hint: None,
    };

    if succeeded {
        let text = if combined.is_empty() {
            "(no output)".to_string()
        } else {
            combined
        };
        ToolRun {
            output: ToolOutput::Text(text),
            observation,
            file_changes: Vec::new(),
            images: Vec::new(),
        }
    } else {
        let status = exit_code
            .map(|code| code.to_string())
            .unwrap_or_else(|| "unknown".to_string());
        let mut text = format!("{failure_label} failed with exit code {status}");
        if !combined.is_empty() {
            text.push('\n');
            text.push_str(&combined);
        }
        ToolRun {
            output: ToolOutput::Fail(text),
            observation,
            file_changes: Vec::new(),
            images: Vec::new(),
        }
    }
}

pub(crate) fn combine(stdout: &str, stderr: &str) -> String {
    match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout.to_string(),
        (true, false) => stderr.to_string(),
        (false, false) => format!("{stdout}\n{stderr}"),
    }
}

pub(crate) fn require_sandbox_refusal(
    tool_name: &str,
    world: &dyn ExecutionWorld,
) -> Option<ToolRun> {
    if world.is_sandboxed() {
        return None;
    }
    let suffix = world
        .warning()
        .map(|warning| format!(" ({warning})"))
        .unwrap_or_default();
    Some(refused_run(format!(
        "OS sandbox required for {tool_name}, but execution world is `{}`{suffix}",
        world.kind().as_str()
    )))
}

pub(crate) async fn ensure_workspace_root(cwd: &Path) -> Option<ToolRun> {
    match tokio::fs::metadata(cwd).await {
        Ok(metadata) if metadata.is_dir() => None,
        _ => Some(failure_run(format!(
            "workspace root is not a directory: {}",
            cwd.display()
        ))),
    }
}
