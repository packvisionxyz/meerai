use meerai_core::ToolDefinition;

use crate::code::{CodeTools, ToolRun, failure_run, success_run};
use crate::video::{VideoInspectRequest, inspect_video_file};

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct InspectVideoArgs {
    #[schemars(description = "Video path, relative to the workspace root or absolute.")]
    #[serde(alias = "file", alias = "file_path", alias = "filename")]
    pub(crate) path: String,

    #[schemars(description = "Start timestamp in seconds (>= 0). Defaults to 0.")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_f64_value")]
    start_sec: Option<f64>,

    #[schemars(description = "End timestamp in seconds (> start_sec). Defaults to duration.")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_f64_value")]
    end_sec: Option<f64>,

    #[schemars(
        range(min = 1, max = 8),
        description = "Maximum number of frames to sample (1-8). Defaults to 6."
    )]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_usize_value")]
    max_frames: Option<usize>,

    #[schemars(
        range(min = 256, max = 1280),
        description = "Maximum frame width in pixels (256-1280). Defaults to 960."
    )]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_u32_value")]
    max_width: Option<u32>,
}

pub(crate) fn definition(name: &str) -> ToolDefinition {
    crate::code::definition_for::<InspectVideoArgs>(
        name,
        "Probe a video with ffprobe and sample JPEG frames for custom time ranges or frame counts.",
    )
}

impl CodeTools {
    pub(crate) async fn inspect_video(&self, args: InspectVideoArgs) -> ToolRun {
        let path = match self.resolve_for_read(&args.path).await {
            Ok(path) => path,
            Err(issue) => return issue.into_run(),
        };

        match tokio::fs::metadata(&path).await {
            Ok(metadata) if metadata.is_dir() => {
                return failure_run(format!("path is a directory: {}", args.path));
            }
            Ok(_) => {}
            Err(error) => {
                return failure_run(format!("cannot inspect {}: {error}", args.path));
            }
        }

        let injected_env = self.resolve_injected_env();
        let injected_path = injected_env.get("PATH").map(String::as_str);
        match inspect_video_file(
            &path,
            &args.path,
            self.workspace_root(),
            injected_path,
            VideoInspectRequest {
                start_sec: args.start_sec,
                end_sec: args.end_sec,
                max_frames: args.max_frames,
                max_width: args.max_width,
            },
        )
        .await
        {
            Ok(out) => {
                let text =
                    serde_json::to_string_pretty(&out.report).unwrap_or_else(|_| "{}".to_string());
                success_run(text).with_images(out.images)
            }
            Err(err) => failure_run(err),
        }
    }
}
