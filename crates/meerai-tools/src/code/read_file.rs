use std::fmt::Write as _;
use std::path::Path;

use base64::Engine as _;
use meerai_core::text::floor_char_boundary;
use meerai_core::{ToolDefinition, ToolError, ToolImage};

use crate::code::paths::PathIssue;
use crate::code::{
    CodeTools, MAX_OUTPUT_BYTES, ToolRun, cap_tool_output, failure_run, success_run,
};
use crate::video::{VideoInspectRequest, inspect_video_file, is_video_path};

const DEFAULT_LIMIT: usize = 2000;
const MAX_LINE_BYTES: usize = 2_048;
const MAX_READ_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_BATCH_FILES: usize = 10;
const MIN_BATCH_FILE_CAP: usize = 4_096;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct ReadFileEntry {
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

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct ReadFileArgs {
    #[schemars(description = "File path, relative to the workspace root or absolute.")]
    #[serde(default, alias = "file", alias = "file_path", alias = "filename")]
    pub(crate) path: Option<String>,

    #[schemars(description = "1-based line number to start reading from. Defaults to 1.")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_usize_value")]
    offset: Option<usize>,

    #[schemars(description = "Maximum number of lines to return. Defaults to 2000.")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_usize_value")]
    limit: Option<usize>,

    #[schemars(
        description = "Batch of up to 10 file/range reads. Do not combine with top-level `path`."
    )]
    #[serde(default, alias = "paths")]
    pub(crate) files: Option<Vec<ReadFileEntry>>,
}

pub(crate) fn parse_read_args(args: &str) -> Result<ReadFileArgs, ToolError> {
    let mut value = match serde_json::from_str::<serde_json::Value>(args) {
        Ok(value) => value,
        Err(err) => meerai_core::lenient::parse_tool_arguments(args)
            .ok_or(ToolError::WrongArguments(err))?,
    };
    value = meerai_core::lenient::normalize_tool_arguments(&value);
    if let Some(obj) = value.as_object_mut() {
        for key in ["files", "paths"] {
            if let Some(serde_json::Value::Array(items)) = obj.get_mut(key) {
                for item in items.iter_mut() {
                    if let serde_json::Value::String(s) = item {
                        *item = serde_json::json!({ "path": s });
                    }
                }
            }
        }
    }
    serde_json::from_value(value).map_err(ToolError::WrongArguments)
}

pub(crate) fn definition(name: &str) -> ToolDefinition {
    crate::code::definition_for::<ReadFileArgs>(
        name,
        "Read one file (text, image, video) or batch up to 10 reads via `files`. Use `code-inspect_video` for custom video ranges/frames.",
    )
}

enum ReadOutcome {
    Ok {
        text: String,
        images: Vec<ToolImage>,
    },
    Security(PathIssue),
    Error(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl ImageFormat {
    fn from_path(path: &Path) -> Option<Self> {
        match path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref()
        {
            Some("png") => Some(Self::Png),
            Some("jpg") | Some("jpeg") => Some(Self::Jpeg),
            Some("gif") => Some(Self::Gif),
            Some("webp") => Some(Self::Webp),
            _ => None,
        }
    }

    const fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }

    fn has_valid_header(self, bytes: &[u8]) -> bool {
        match self {
            Self::Png => {
                bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
            }
            Self::Jpeg => bytes.len() >= 3 && bytes[..3] == [0xFF, 0xD8, 0xFF],
            Self::Gif => bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a"),
            Self::Webp => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        }
    }
}

impl CodeTools {
    async fn read_one(
        &self,
        raw_path: &str,
        offset: Option<usize>,
        limit: Option<usize>,
        max_bytes: usize,
    ) -> ReadOutcome {
        let path = match self.resolve_for_read(raw_path).await {
            Ok(path) => path,
            Err(issue @ (PathIssue::Escape(_) | PathIssue::Denied(_))) => {
                return ReadOutcome::Security(issue);
            }
            Err(PathIssue::Missing(msg) | PathIssue::Failure(msg)) => {
                return ReadOutcome::Error(msg);
            }
        };

        let metadata = match tokio::fs::metadata(&path).await {
            Ok(metadata) if metadata.is_dir() => {
                return ReadOutcome::Error(format!("path is a directory: {raw_path}"));
            }
            Ok(metadata) => metadata,
            Err(error) => {
                return ReadOutcome::Error(format!("cannot inspect {raw_path}: {error}"));
            }
        };

        if let Some(format) = ImageFormat::from_path(&path) {
            if metadata.len() > MAX_READ_IMAGE_BYTES {
                return ReadOutcome::Error(format!(
                    "image {raw_path} is {} bytes (limit {MAX_READ_IMAGE_BYTES} bytes)",
                    metadata.len()
                ));
            }
            let bytes = match tokio::fs::read(&path).await {
                Ok(bytes) => bytes,
                Err(error) => {
                    return ReadOutcome::Error(format!("cannot read {raw_path}: {error}"));
                }
            };
            if !format.has_valid_header(&bytes) {
                let mime = format.mime_type();
                return ReadOutcome::Error(format!(
                    "invalid or corrupted {mime} image header: {raw_path}"
                ));
            }
            let mime = format.mime_type();
            let data_base64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            return ReadOutcome::Ok {
                text: format!(
                    "Loaded image {raw_path} ({mime}, {} bytes) for visual inspection.",
                    bytes.len()
                ),
                images: vec![ToolImage {
                    mime_type: mime.to_string(),
                    data_base64,
                    name,
                }],
            };
        }

        if is_video_path(&path) {
            let injected_env = self.resolve_injected_env();
            let injected_path = injected_env.get("PATH").map(String::as_str);
            return match inspect_video_file(
                &path,
                raw_path,
                self.workspace_root(),
                injected_path,
                VideoInspectRequest::default(),
            )
            .await
            {
                Ok(out) => {
                    let meta = serde_json::to_string_pretty(&out.report)
                        .unwrap_or_else(|_| "{}".to_string());
                    ReadOutcome::Ok {
                        text: format!(
                            "Sampled {} frame(s) from video {raw_path} for visual inspection.\n{meta}",
                            out.report.frames_extracted
                        ),
                        images: out.images,
                    }
                }
                Err(err) => ReadOutcome::Error(err),
            };
        }

        let content = match tokio::fs::read_to_string(&path).await {
            Ok(content) => content,
            Err(error) => return ReadOutcome::Error(format!("cannot read {raw_path}: {error}")),
        };

        ReadOutcome::Ok {
            text: render_lines(&content, offset, limit, max_bytes),
            images: Vec::new(),
        }
    }

    pub(crate) async fn read_file(&self, args: ReadFileArgs) -> ToolRun {
        let single_path = args.path.filter(|p| !p.trim().is_empty());
        let batch_files = args.files.filter(|f| !f.is_empty());

        match (single_path, batch_files) {
            (Some(path), None) => match self
                .read_one(&path, args.offset, args.limit, MAX_OUTPUT_BYTES)
                .await
            {
                ReadOutcome::Ok { text, images } => success_run(text).with_images(images),
                ReadOutcome::Security(issue) => issue.into_run(),
                ReadOutcome::Error(msg) => failure_run(msg),
            },
            (None, Some(entries)) => {
                if entries.len() > MAX_BATCH_FILES {
                    return failure_run(format!(
                        "too many files in batch ({}); maximum is {MAX_BATCH_FILES}",
                        entries.len()
                    ));
                }
                let per_file_cap = (MAX_OUTPUT_BYTES / entries.len()).max(MIN_BATCH_FILE_CAP);
                let mut sections: Vec<String> = Vec::with_capacity(entries.len());
                let mut all_images: Vec<ToolImage> = Vec::new();
                let mut ok_count = 0usize;

                for entry in &entries {
                    let header = batch_header(entry);
                    match self
                        .read_one(&entry.path, entry.offset, entry.limit, per_file_cap)
                        .await
                    {
                        ReadOutcome::Ok { text, images } => {
                            ok_count += 1;
                            all_images.extend(images);
                            sections.push(format!("{header}\n{}", text.trim_end()));
                        }
                        ReadOutcome::Security(issue) => return issue.into_run(),
                        ReadOutcome::Error(msg) => {
                            sections.push(format!("=== {} (error) ===\n{msg}", entry.path));
                        }
                    }
                }

                let combined = cap_tool_output(sections.join("\n\n"), MAX_OUTPUT_BYTES);
                if ok_count == 0 {
                    failure_run(combined)
                } else {
                    success_run(combined).with_images(all_images)
                }
            }
            (Some(_), Some(_)) => {
                failure_run("provide either `path` or `files`, not both".to_string())
            }
            (None, None) => failure_run("provide `path` or non-empty `files`".to_string()),
        }
    }
}

fn batch_header(entry: &ReadFileEntry) -> String {
    match (entry.offset, entry.limit) {
        (Some(offset), Some(limit)) => {
            let start = offset.max(1);
            let end = start.saturating_add(limit.max(1)).saturating_sub(1);
            format!("=== {} (lines {start}-{end}) ===", entry.path)
        }
        (Some(offset), None) => {
            format!("=== {} (from line {}) ===", entry.path, offset.max(1))
        }
        (None, Some(limit)) => {
            format!("=== {} (lines 1-{}) ===", entry.path, limit.max(1))
        }
        (None, None) => format!("=== {} ===", entry.path),
    }
}

fn render_lines(
    content: &str,
    offset: Option<usize>,
    limit: Option<usize>,
    max_bytes: usize,
) -> String {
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

    cap_tool_output(output, max_bytes)
}
