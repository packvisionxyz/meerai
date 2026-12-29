use std::fmt::Write as _;
use std::path::Path;

use base64::Engine as _;
use meerai_core::text::floor_char_boundary;
use meerai_core::{ToolDefinition, ToolImage};

use crate::code::{
    CodeTools, MAX_OUTPUT_BYTES, ToolRun, cap_tool_output, failure_run, success_run,
};
use crate::video::{VideoInspectRequest, inspect_video_file, is_video_path};

const DEFAULT_LIMIT: usize = 2000;
const MAX_LINE_BYTES: usize = 2_048;
const MAX_READ_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct ReadFileArgs {
    #[schemars(description = "File path, relative to the workspace root or absolute.")]
    #[serde(alias = "file", alias = "file_path", alias = "filename")]
    pub(crate) path: String,

    #[schemars(description = "1-based line number to start reading from. Defaults to 1.")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_usize_value")]
    offset: Option<usize>,

    #[schemars(description = "Maximum number of lines to return. Defaults to 2000.")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_usize_value")]
    limit: Option<usize>,
}

pub(crate) fn definition(name: &str) -> ToolDefinition {
    crate::code::definition_for::<ReadFileArgs>(
        name,
        "Read a UTF-8 text file, view an image (.png, .jpg, .gif, .webp), or sample frames from a video.",
    )
}

fn image_mime_for_path(path: &Path) -> Option<&'static str> {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => Some("image/png"),
        Some("jpg") | Some("jpeg") => Some("image/jpeg"),
        Some("gif") => Some("image/gif"),
        Some("webp") => Some("image/webp"),
        _ => None,
    }
}

fn has_valid_image_header(mime: &str, bytes: &[u8]) -> bool {
    match mime {
        "image/png" => {
            bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
        }
        "image/jpeg" => bytes.len() >= 3 && bytes[..3] == [0xFF, 0xD8, 0xFF],
        "image/gif" => bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a"),
        "image/webp" => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    }
}

impl CodeTools {
    pub(crate) async fn read_file(&self, args: ReadFileArgs) -> ToolRun {
        let path = match self.resolve_for_read(&args.path).await {
            Ok(path) => path,
            Err(issue) => return issue.into_run(),
        };

        let metadata = match tokio::fs::metadata(&path).await {
            Ok(metadata) if metadata.is_dir() => {
                return failure_run(format!("path is a directory: {}", args.path));
            }
            Ok(metadata) => metadata,
            Err(error) => {
                return failure_run(format!("cannot inspect {}: {error}", args.path));
            }
        };

        if let Some(mime) = image_mime_for_path(&path) {
            if metadata.len() > MAX_READ_IMAGE_BYTES {
                return failure_run(format!(
                    "image {} is {} bytes (limit {MAX_READ_IMAGE_BYTES} bytes)",
                    args.path,
                    metadata.len()
                ));
            }
            let bytes = match tokio::fs::read(&path).await {
                Ok(bytes) => bytes,
                Err(error) => return failure_run(format!("cannot read {}: {error}", args.path)),
            };
            if !has_valid_image_header(mime, &bytes) {
                return failure_run(format!(
                    "invalid or corrupted {mime} image header: {}",
                    args.path
                ));
            }
            let data_base64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            return success_run(format!(
                "Loaded image {} ({mime}, {} bytes) for visual inspection.",
                args.path,
                bytes.len()
            ))
            .with_image(ToolImage {
                mime_type: mime.to_string(),
                data_base64,
                name,
            });
        }

        if is_video_path(&path) {
            let injected_env = self.resolve_injected_env();
            let injected_path = injected_env.get("PATH").map(String::as_str);
            return match inspect_video_file(
                &path,
                &args.path,
                self.workspace_root(),
                injected_path,
                VideoInspectRequest::default(),
            )
            .await
            {
                Ok(out) => {
                    let meta = serde_json::to_string_pretty(&out.report)
                        .unwrap_or_else(|_| "{}".to_string());
                    success_run(format!(
                        "Sampled {} frame(s) from video {} for visual inspection.\n{meta}",
                        out.report.frames_extracted, args.path
                    ))
                    .with_images(out.images)
                }
                Err(err) => failure_run(err),
            };
        }

        let content = match tokio::fs::read_to_string(&path).await {
            Ok(content) => content,
            Err(error) => return failure_run(format!("cannot read {}: {error}", args.path)),
        };

        success_run(render_lines(&content, args.offset, args.limit))
    }
}

fn render_lines(content: &str, offset: Option<usize>, limit: Option<usize>) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let total = lines.len();
    if total == 0 {
        return "(file is empty)".to_string();
    }

    let first = offset.unwrap_or(1).max(1);
    let limit = limit.unwrap_or(DEFAULT_LIMIT).max(1);
    let start = (first - 1).min(total);
    let end = start.saturating_add(limit).min(total);

    if start >= total {
        return format!("(no lines: {total} line(s) in file, offset {first} is past the end)");
    }

    let mut output = String::new();
    for (index, line) in lines[start..end].iter().enumerate() {
        let line_number = start + index + 1;
        if line.len() > MAX_LINE_BYTES {
            let cut = floor_char_boundary(line, MAX_LINE_BYTES);
            let _ = writeln!(output, "{line_number}:{}... [line truncated]", &line[..cut]);
        } else {
            let _ = writeln!(output, "{line_number}:{line}");
        }
    }

    if end < total {
        let _ = writeln!(
            output,
            "(truncated: showing lines {}-{end} of {total})",
            start + 1
        );
    }

    cap_tool_output(output, MAX_OUTPUT_BYTES)
}
