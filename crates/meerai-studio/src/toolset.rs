use std::collections::HashSet;

use meerai_core::{
    EffectClass, LazyToolset, ToolDefinition, ToolError, ToolOutput, Toolset, async_trait,
};
use meerai_store::{StudioAssetEdge, StudioEdgeRelation, StudioModule, StudioThreadKind};

use crate::board_store::{
    NewStudioChangeRequest, NewStudioCrSubtask, StudioAnchorKind, StudioChangeRequestPatch,
    StudioChangeRequestStatus, StudioCrReviewOutcome, StudioCrSubtaskPatch, StudioExecutionMode,
    StudioIssuePriority, StudioMilestonePatch, StudioMilestoneStatus, StudioReviewSeverity,
    StudioReviewVerdict, StudioSubtaskKind, StudioSubtaskStatus, StudioTicketOrigin,
};
use meerai_studio_core::aec::{
    evaluate_boq, evaluate_calc_sheet, inspect_dxf, inspect_geojson, inspect_ifc, render_dxf_svg,
    render_geojson_svg,
};
use meerai_studio_core::eda::{
    evaluate_bom, inspect_gerber, inspect_kicad_pcb, inspect_kicad_sch, inspect_spice,
    render_gerber_svg, render_kicad_pcb_svg,
};
use meerai_studio_core::hdl::{
    inspect_ic_layout, inspect_rtl, inspect_sdc, inspect_vcd, render_vcd_svg,
};
use meerai_studio_core::extended::{
    parse_comic_book, parse_course_doc, validate_comic_book, validate_course_doc,
};
use serde_json::{Value, json};

use crate::engine::StudioEngine;

pub struct StudioToolset {
    engine: StudioEngine,
    project_id: String,
    role_id: String,
    modules: HashSet<StudioModule>,
    read_only: bool,
}

impl StudioToolset {
    pub fn new(engine: StudioEngine, project_id: impl Into<String>) -> Self {
        let project_id = project_id.into();
        let modules = engine
            .get_project(&project_id)
            .map(|p| p.modules.into_iter().collect())
            .unwrap_or_default();
        Self {
            engine,
            project_id,
            role_id: "director".to_string(),
            modules,
            read_only: false,
        }
    }

    pub fn with_role_id(mut self, role_id: impl Into<String>) -> Self {
        let role_id = role_id.into();
        let trimmed = role_id.trim();
        if !trimmed.is_empty() {
            self.role_id = trimmed.to_string();
        }
        self
    }

    pub fn with_modules(
        engine: StudioEngine,
        project_id: impl Into<String>,
        modules: impl IntoIterator<Item = StudioModule>,
    ) -> Self {
        Self {
            engine,
            project_id: project_id.into(),
            role_id: "director".to_string(),
            modules: modules.into_iter().collect(),
            read_only: false,
        }
    }

    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    fn has_module(&self, module: StudioModule) -> bool {
        self.modules.contains(&module)
    }

    fn read_project_utf8_file(&self, rel_path: &str) -> Result<String, String> {
        let project = self
            .engine
            .get_project(&self.project_id)
            .map_err(|e| e.to_string())?;
        let safe = crate::indexer::resolve_safe_path(&project.root_path, rel_path)
            .map_err(|e| e.to_string())?;
        std::fs::read_to_string(&safe.path).map_err(|e| e.to_string())
    }

    fn all_definitions(&self) -> Vec<ToolDefinition> {
        let mut defs = vec![
            tool_def(
                "studio_read_constitution",
                "Read CONSTITUTION.md and its sha256.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_list_binaries",
                "List curated binaries (bun, uv, ffmpeg, rg, just) and install status. Installed ones are already on PATH — run by name without exporting PATH.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_request_permission",
                "Ask the operator to approve a project network host, standalone binary download into .meerai/bin/ (bun, uv, ffmpeg, rg, just), or project MCP server.",
                json!({
                    "type": "object",
                    "properties": {
                        "kind": {"type": "string", "enum": ["network", "binary", "mcp"]},
                        "target": {"type": "string"},
                        "reason": {"type": "string"}
                    },
                    "required": ["kind", "target"]
                }),
            ),
            tool_def(
                "studio_migrate_project",
                "Inspect or apply Studio project migrations with a safety checkpoint and LLM merge guidance.",
                json!({
                    "type": "object",
                    "properties": {
                        "apply": {"type": "boolean"}
                    }
                }),
            ),
            tool_def(
                "studio_generate_media",
                "Generate an image, 3D model, audio/SFX, TTS voice, or video clip via a configured Studio media provider and save it under assets/generated/.",
                json!({
                    "type": "object",
                    "properties": {
                        "modality": {"type": "string", "enum": ["image", "3d", "audio", "tts", "video", "stt"]},
                        "prompt": {"type": "string"},
                        "provider_id": {"type": "string"},
                        "model": {"type": "string"},
                        "output_rel_path": {"type": "string"},
                        "source_rel_path": {"type": "string"},
                        "size": {"type": "string"},
                        "voice": {"type": "string"}
                    },
                    "required": ["modality", "prompt"]
                }),
            ),
            tool_def(
                "studio_inspect_3d",
                "Inspect a .glb, .obj, .ply, or .spz 3D asset inside the project and return node, mesh, material, animation, or splat counts.",
                json!({
                    "type": "object",
                    "properties": {
                        "rel_path": {"type": "string"}
                    },
                    "required": ["rel_path"]
                }),
            ),
            tool_def(
                "studio_apply_codegen",
                "Compile indexed project assets into typed Three.js TypeScript modules under src/generated/.",
                json!({
                    "type": "object",
                    "properties": {
                        "target_runtime": {"type": "string"}
                    }
                }),
            ),
            tool_def(
                "studio_pack_atlas",
                "Pack sprite rectangles into a TexturePacker JSON and libGDX .atlas file under assets/sprites/.",
                json!({
                    "type": "object",
                    "properties": {
                        "name": {"type": "string"},
                        "sprites": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": {"type": "string"},
                                    "w": {"type": "integer"},
                                    "h": {"type": "integer"}
                                },
                                "required": ["name", "w", "h"]
                            }
                        },
                        "max_size": {"type": "integer"},
                        "padding": {"type": "integer"},
                        "output_dir": {"type": "string"}
                    },
                    "required": ["name", "sprites"]
                }),
            ),
            tool_def(
                "studio_list_board",
                "List Board milestones, change requests, and subtask summaries.",
                json!({
                    "type": "object",
                    "properties": {
                        "milestone_id": {"type": "string"}
                    }
                }),
            ),
            tool_def(
                "studio_create_milestone",
                "Create a milestone on the project Board.",
                json!({
                    "type": "object",
                    "properties": {
                        "title": {"type": "string"},
                        "description": {"type": "string"},
                        "sort_order": {"type": "integer"},
                        "target_date": {"type": "string"}
                    },
                    "required": ["title"]
                }),
            ),
            tool_def(
                "studio_update_milestone",
                "Update a milestone title, description, status, order, or target date.",
                json!({
                    "type": "object",
                    "properties": {
                        "milestone_id": {"type": "string"},
                        "title": {"type": "string"},
                        "description": {"type": "string"},
                        "status": {"type": "string"},
                        "sort_order": {"type": "integer"},
                        "target_date": {"type": "string"}
                    },
                    "required": ["milestone_id"]
                }),
            ),
            tool_def(
                "studio_update_change_request",
                "Update a change request title, brief, milestone, status, priority, lead agent (assignee), or acceptance criteria.",
                json!({
                    "type": "object",
                    "properties": {
                        "change_request_id": {"type": "string"},
                        "title": {"type": "string"},
                        "brief": {"type": "string"},
                        "milestone_id": {"type": "string"},
                        "status": {"type": "string"},
                        "priority": {"type": "string", "enum": ["low", "medium", "high", "urgent"]},
                        "assignee": {"type": "string"},
                        "acceptance_criteria": {"type": "array", "items": {"type": "string"}},
                        "depends_on": {"type": "array", "items": {"type": "string"}},
                        "owned_paths": {"type": "array", "items": {"type": "string"}}
                    },
                    "required": ["change_request_id"]
                }),
            ),
            tool_def(
                "studio_execute_change_request",
                "Start or queue a change request. Set schedule to 'parallel' to run immediately alongside ongoing tickets, 'queue' to wait in To Do, or 'auto' to decide.",
                json!({
                    "type": "object",
                    "properties": {
                        "change_request_id": {"type": "string"},
                        "schedule": {"type": "string", "enum": ["auto", "parallel", "queue"]},
                        "execution_mode": {"type": "string", "enum": ["auto", "checkpoint_direct", "git_worktree"]}
                    },
                    "required": ["change_request_id"]
                }),
            ),
            tool_def(
                "studio_schedule_backlog",
                "Schedule Backlog change requests in bulk. Set schedule to 'auto' (Director parallel/queue) or 'queue' (wait in To Do).",
                json!({
                    "type": "object",
                    "properties": {
                        "schedule": {"type": "string", "enum": ["auto", "parallel", "queue"]},
                        "cr_ids": {"type": "array", "items": {"type": "string"}}
                    }
                }),
            ),
            tool_def(
                "studio_orchestrate_todo",
                "Ask Director to orchestrate queued To Do tickets, choosing which start now and whether to use git_worktree or checkpoint_direct.",
                json!({
                    "type": "object",
                    "properties": {}
                }),
            ),
            tool_def(
                "studio_plan_change_request",
                "Create a change request with ordered or parallel worker subtasks.",
                json!({
                    "type": "object",
                    "properties": {
                        "title": {"type": "string"},
                        "brief": {"type": "string"},
                        "milestone_id": {"type": "string"},
                        "priority": {"type": "string", "enum": ["low", "medium", "high", "urgent"]},
                        "assignee": {"type": "string"},
                        "execution_mode": {"type": "string", "enum": ["auto", "checkpoint_direct", "git_worktree"]},
                        "acceptance_criteria": {"type": "array", "items": {"type": "string"}},
                        "depends_on": {"type": "array", "items": {"type": "string"}},
                        "owned_paths": {"type": "array", "items": {"type": "string"}},
                        "subtasks": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "id": {"type": "string"},
                                    "role_id": {"type": "string"},
                                    "title": {"type": "string"},
                                    "prompt_text": {"type": "string"},
                                    "depends_on": {"type": "array", "items": {"type": "string"}}
                                },
                                "required": ["title", "prompt_text"]
                            }
                        }
                    },
                    "required": ["title", "brief"]
                }),
            ),
            tool_def(
                "studio_update_subtask",
                "Update a change request subtask, including reassigning it to another worker role_id, editing its title or prompt, or updating its status.",
                json!({
                    "type": "object",
                    "properties": {
                        "change_request_id": {"type": "string"},
                        "subtask_id": {"type": "string"},
                        "role_id": {"type": "string"},
                        "title": {"type": "string"},
                        "prompt_text": {"type": "string"},
                        "status": {"type": "string", "enum": ["pending", "running", "completed", "failed", "cancelled"]}
                    },
                    "required": ["change_request_id", "subtask_id"]
                }),
            ),
            tool_def(
                "studio_assign_worker",
                "Dispatch a CR subtask after its dependencies complete.",
                json!({
                    "type": "object",
                    "properties": {
                        "change_request_id": {"type": "string"},
                        "subtask_id": {"type": "string"},
                        "approved_by_operator": {"type": "boolean"}
                    },
                    "required": ["change_request_id", "subtask_id"]
                }),
            ),
            tool_def(
                "studio_check_worker",
                "Check status, deliverables, handoff note, and cost of a subtask.",
                json!({
                    "type": "object",
                    "properties": {
                        "subtask_id": {"type": "string"}
                    },
                    "required": ["subtask_id"]
                }),
            ),
            tool_def(
                "studio_message_worker",
                "Send steering instructions to a subtask worker thread.",
                json!({
                    "type": "object",
                    "properties": {
                        "subtask_id": {"type": "string"},
                        "message": {"type": "string"}
                    },
                    "required": ["subtask_id", "message"]
                }),
            ),
            tool_def(
                "studio_request_qa",
                "Create and queue a critic-qa subtask for a change request.",
                json!({
                    "type": "object",
                    "properties": {
                        "change_request_id": {"type": "string"},
                        "prompt_text": {"type": "string"},
                        "depends_on": {"type": "array", "items": {"type": "string"}}
                    },
                    "required": ["change_request_id", "prompt_text"]
                }),
            ),
            tool_def(
                "studio_diff_change_request",
                "Inspect changed files and optional unified patch for a change request.",
                json!({
                    "type": "object",
                    "properties": {
                        "change_request_id": {"type": "string"},
                        "include_patch": {"type": "boolean"}
                    },
                    "required": ["change_request_id"]
                }),
            ),
            tool_def(
                "studio_submit_cr_review",
                "Submit an automated QA review verdict (approve or request_changes) for a change request.",
                json!({
                    "type": "object",
                    "properties": {
                        "change_request_id": {"type": "string"},
                        "verdict": {"type": "string", "enum": ["approve", "request_changes"]},
                        "summary": {"type": "string"},
                        "feedback": {"type": "array", "items": {"type": "string"}}
                    },
                    "required": ["change_request_id", "verdict", "summary"]
                }),
            ),
            tool_def(
                "studio_publish_deliverable",
                "Record output files, update asset lineage, and complete a subtask.",
                json!({
                    "type": "object",
                    "properties": {
                        "subtask_id": {"type": "string"},
                        "output_paths": {"type": "array", "items": {"type": "string"}},
                        "source_asset_id": {"type": "string"},
                        "handoff_note": {"type": "string"}
                    },
                    "required": ["subtask_id", "output_paths"]
                }),
            ),
            tool_def(
                "studio_handoff",
                "Complete a subtask with a handoff note and list unlocked subtasks.",
                json!({
                    "type": "object",
                    "properties": {
                        "subtask_id": {"type": "string"},
                        "handoff_note": {"type": "string"},
                        "output_paths": {"type": "array", "items": {"type": "string"}}
                    },
                    "required": ["subtask_id", "handoff_note"]
                }),
            ),
            tool_def(
                "studio_escalate",
                "Surface a blocking question or decision to Needs Review.",
                json!({
                    "type": "object",
                    "properties": {
                        "change_request_id": {"type": "string"},
                        "message": {"type": "string"}
                    },
                    "required": ["message"]
                }),
            ),
            tool_def(
                "studio_reindex",
                "Reindex project assets and rebuild dependency edges.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_list_assets",
                "List indexed assets in the active studio project.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_list_links",
                "List read-only links to other studio projects.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_link_project",
                "Link another studio project in read-only mode.",
                json!({
                    "type": "object",
                    "properties": {
                        "linked_project_id": {"type": "string"},
                        "alias": {"type": "string"},
                        "allowed_roots": {"type": "array", "items": {"type": "string"}},
                        "pinned_sha256": {"type": "string"}
                    },
                    "required": ["linked_project_id", "alias", "allowed_roots"]
                }),
            ),
            tool_def(
                "studio_list_reviews",
                "List review pins in the active studio project.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_create_review",
                "Create an anchored review pin for an asset.",
                json!({
                    "type": "object",
                    "properties": {
                        "asset_id": {"type": "string"},
                        "title": {"type": "string"},
                        "severity": {"type": "string"},
                        "anchor_kind": {"type": "string"},
                        "anchor_json": {"type": "string"}
                    },
                    "required": ["asset_id", "title", "anchor_kind"]
                }),
            ),
            tool_def(
                "studio_checkpoint_create",
                "Create a shadow-git workspace checkpoint for this project.",
                json!({
                    "type": "object",
                    "properties": {
                        "label": {"type": "string"},
                        "reason": {"type": "string"},
                        "snapshot_id": {"type": "string"},
                        "tags": {"type": "array", "items": {"type": "string"}}
                    },
                    "required": ["label"]
                }),
            ),
            tool_def(
                "studio_checkpoint_list",
                "List recent workspace checkpoints for this project.",
                json!({
                    "type": "object",
                    "properties": {
                        "limit": {"type": "integer"}
                    }
                }),
            ),
            tool_def(
                "studio_checkpoint_diff",
                "Diff a workspace checkpoint against another checkpoint or working tree.",
                json!({
                    "type": "object",
                    "properties": {
                        "from": {"type": "string"},
                        "to": {"type": "string"},
                        "include_patch": {"type": "boolean"}
                    },
                    "required": ["from"]
                }),
            ),
            tool_def(
                "studio_list_snapshots",
                "List captured 3D turntable and viewport snapshots.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_browser_probe",
                "Probe a loopback URL via Chrome CDP for screenshots, errors, DOM, flicker/pop, and frame-time checks.",
                json!({
                    "type": "object",
                    "properties": {
                        "url": {"type": "string", "description": "Loopback http:// URL (127.0.0.1, localhost, or [::1]) with explicit port."},
                        "width": {"type": "integer", "description": "Viewport CSS width in px (64-3840, default 1280)."},
                        "height": {"type": "integer", "description": "Viewport CSS height in px (64-2160, default 720)."},
                        "wait_ms": {"type": "integer", "description": "Initial settle wait after load in ms (100-15000, default 1000)."},
                        "cameras": {"type": "array", "items": {"type": "string"}, "description": "Named camera presets passed to __MEERAI_STUDIO__.setCamera (max 8)."},
                        "step_ticks": {"type": "integer", "description": "Deterministic simulation ticks via __MEERAI_STUDIO__.step (max 600)."},
                        "step_dt_sec": {"type": "number", "description": "Seconds per simulation tick (default 1/60, max 0.1)."},
                        "save_snapshots": {"type": "boolean", "description": "Persist PNG captures under studio/renders/ (blocked in readonly profile)."},
                        "asset_id": {"type": "string", "description": "Optional Studio asset ID to associate saved snapshots with."},
                        "device_scale_factor": {"type": "number", "description": "Emulated device pixel ratio (1.0-3.0, default 1.0)."},
                        "mobile": {"type": "boolean", "description": "Enable mobile viewport emulation (default false)."},
                        "burst_frames": {"type": "integer", "description": "Capture 4-30 consecutive frames for temporal flicker and tile-pop analysis."},
                        "measure_frame_times_ms": {"type": "integer", "description": "Measure requestAnimationFrame deltas for 100-5000 ms to grade p99 and hitches."},
                        "target_fps": {"type": "number", "description": "Target frame rate for frame-time budget grading (15-240, default 60)."}
                    },
                    "required": ["url"]
                }),
            ),
            tool_def(
                "studio_checkpoint_restore",
                "Restore files from a workspace checkpoint after saving a safety checkpoint.",
                json!({
                    "type": "object",
                    "properties": {
                        "checkpoint_id": {"type": "string"},
                        "paths": {"type": "array", "items": {"type": "string"}},
                        "reason": {"type": "string"},
                        "force": {"type": "boolean"}
                    },
                    "required": ["checkpoint_id"]
                }),
            ),
        ];

        if self.has_module(StudioModule::Game) {
            defs.push(tool_def(
                "studio_spine_eval",
                "Evaluate a Spine 4.2 skeleton pose at a timestamp.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_spine": {"type": "string"},
                        "animation": {"type": "string"},
                        "time_s": {"type": "number"}
                    },
                    "required": ["raw_spine"]
                }),
            ));
            defs.push(tool_def(
                "studio_physics_step",
                "Step a deterministic physics world forward.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_physics": {"type": "string"},
                        "ticks": {"type": "integer"},
                        "dt": {"type": "number"}
                    },
                    "required": ["raw_physics"]
                }),
            ));
        }

        if self.has_module(StudioModule::Video) {
            defs.push(tool_def(
                "studio_timeline_otio",
                "Export a studio timeline document to OTIO JSON.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_timeline": {"type": "string"}
                    },
                    "required": ["raw_timeline"]
                }),
            ));
        }

        if self.has_module(StudioModule::Audio) {
            defs.push(tool_def(
                "studio_audio_bounce",
                "Bounce a DAW project spec to WAV with LUFS metrics.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_daw": {"type": "string"}
                    },
                    "required": ["raw_daw"]
                }),
            ));
        }

        if self.has_module(StudioModule::Design) {
            defs.push(tool_def(
                "studio_design_audit",
                "Run WCAG contrast and layout checks on a design doc.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_design": {"type": "string"},
                        "raw_tokens": {"type": "string"}
                    },
                    "required": ["raw_design"]
                }),
            ));
        }

        if self.has_module(StudioModule::Dev) {
            defs.push(tool_def(
                "studio_a2a_validate",
                "Validate an A2A agent card JSON document.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_card": {"type": "string"}
                    },
                    "required": ["raw_card"]
                }),
            ));
        }

        if self.has_module(StudioModule::Motion) {
            defs.push(tool_def(
                "studio_motion_reframe",
                "Reframe a motion composition to an aspect ratio.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_motion": {"type": "string"},
                        "aspect": {"type": "string"}
                    },
                    "required": ["raw_motion", "aspect"]
                }),
            ));
        }

        if self.has_module(StudioModule::Game)
            || self.has_module(StudioModule::Spatial3d)
            || self.has_module(StudioModule::Video)
            || self.has_module(StudioModule::Motion)
        {
            defs.push(tool_def(
                "studio_validate_shader",
                "Validate a WGSL, GLSL, or .vfx.json asset by rel_path or inline source with naga.",
                json!({
                    "type": "object",
                    "properties": {
                        "rel_path": {"type": "string"},
                        "source": {"type": "string"},
                        "kind": {"type": "string", "enum": ["wgsl", "glsl", "vfx"]},
                        "stage": {"type": "string", "enum": ["vertex", "fragment", "compute"]}
                    }
                }),
            ));
        }

        if self.has_module(StudioModule::Game)
            || self.has_module(StudioModule::Spatial3d)
            || self.has_module(StudioModule::Architecture)
            || self.has_module(StudioModule::Civil)
            || self.has_module(StudioModule::Eda)
        {
            defs.push(tool_def(
                "studio_capture_turntable",
                "Render a 6-angle 3D turntable into studio/renders/ and record snapshot entries.",
                json!({
                    "type": "object",
                    "properties": {
                        "asset_id": {"type": "string"},
                        "scene_spec": {
                            "type": "object",
                            "properties": {
                                "id": {"type": "string"},
                                "background": {"type": "array", "items": {"type": "integer"}},
                                "colorway": {"type": "string"},
                                "nodes": {
                                    "type": "array",
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "id": {"type": "string"},
                                            "center": {"type": "array", "items": {"type": "number"}},
                                            "radius": {"type": "number"},
                                            "color": {"type": "array", "items": {"type": "integer"}}
                                        },
                                        "required": ["id", "center", "radius", "color"]
                                    }
                                }
                            },
                            "required": ["id", "nodes"]
                        },
                        "width": {"type": "integer"},
                        "height": {"type": "integer"}
                    },
                    "required": ["scene_spec"]
                }),
            ));
        }

        if self.has_module(StudioModule::ComicStory) {
            defs.push(tool_def(
                "studio_comic_validate",
                "Validate comic book panels and character references.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_comic": {"type": "string"}
                    },
                    "required": ["raw_comic"]
                }),
            ));
        }

        if self.has_module(StudioModule::CourseDocs) {
            defs.push(tool_def(
                "studio_course_validate",
                "Validate course lessons and quiz answer indexes.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_course": {"type": "string"}
                    },
                    "required": ["raw_course"]
                }),
            ));
        }

        if self.has_module(StudioModule::Architecture) || self.has_module(StudioModule::Civil) {
            defs.push(tool_def(
                "studio_inspect_ifc",
                "Inspect an IFC (.ifc) STEP file for schema, storeys, units, and element counts.",
                json!({
                    "type": "object",
                    "properties": {
                        "rel_path": {"type": "string"}
                    },
                    "required": ["rel_path"]
                }),
            ));
            defs.push(tool_def(
                "studio_inspect_dxf",
                "Inspect an ASCII DXF (.dxf) drawing for layers, units, entities, and optional SVG.",
                json!({
                    "type": "object",
                    "properties": {
                        "rel_path": {"type": "string"},
                        "include_svg": {"type": "boolean"}
                    },
                    "required": ["rel_path"]
                }),
            ));
            defs.push(tool_def(
                "studio_inspect_geojson",
                "Inspect a GeoJSON (.geojson) site file for bounds, length, area, and optional SVG.",
                json!({
                    "type": "object",
                    "properties": {
                        "rel_path": {"type": "string"},
                        "include_svg": {"type": "boolean"}
                    },
                    "required": ["rel_path"]
                }),
            ));
            defs.push(tool_def(
                "studio_evaluate_boq",
                "Validate and summarize a Bill of Quantities (.boq.json) by path or raw JSON.",
                json!({
                    "type": "object",
                    "properties": {
                        "rel_path": {"type": "string"},
                        "raw_boq": {"type": "string"}
                    }
                }),
            ));
            defs.push(tool_def(
                "studio_evaluate_calc_sheet",
                "Evaluate an engineering calculation sheet (.calc.json) utilization and pass/fail.",
                json!({
                    "type": "object",
                    "properties": {
                        "rel_path": {"type": "string"},
                        "raw_calc": {"type": "string"}
                    }
                }),
            ));
        }

        if self.has_module(StudioModule::Eda) {
            defs.push(tool_def(
                "studio_inspect_schematic",
                "Inspect a KiCad schematic (.kicad_sch) for symbols, refs, labels, and ERC hints.",
                json!({"type": "object", "properties": {"rel_path": {"type": "string"}}, "required": ["rel_path"]}),
            ));
            defs.push(tool_def(
                "studio_inspect_pcb",
                "Inspect a KiCad PCB (.kicad_pcb) for layers, DFM floors, outline, and optional SVG.",
                json!({"type": "object", "properties": {"rel_path": {"type": "string"}, "include_svg": {"type": "boolean"}}, "required": ["rel_path"]}),
            ));
            defs.push(tool_def(
                "studio_inspect_gerber",
                "Inspect an RS-274X Gerber layer (.gbr) for units, apertures, and optional SVG.",
                json!({"type": "object", "properties": {"rel_path": {"type": "string"}, "include_svg": {"type": "boolean"}}, "required": ["rel_path"]}),
            ));
            defs.push(tool_def(
                "studio_inspect_spice",
                "Inspect a SPICE netlist (.cir/.sp) for parts, ground node, and analyses.",
                json!({"type": "object", "properties": {"rel_path": {"type": "string"}}, "required": ["rel_path"]}),
            ));
            defs.push(tool_def(
                "studio_evaluate_bom",
                "Evaluate a BOM schedule (.bom.json) for populated/DNP counts, MPNs, and costs.",
                json!({"type": "object", "properties": {"rel_path": {"type": "string"}, "raw_bom": {"type": "string"}}}),
            ));
        }

        if self.has_module(StudioModule::Hdl) {
            defs.push(tool_def(
                "studio_inspect_rtl",
                "Inspect Verilog/SystemVerilog RTL (.v/.sv) for modules, ports, and lint warnings.",
                json!({"type": "object", "properties": {"rel_path": {"type": "string"}}, "required": ["rel_path"]}),
            ));
            defs.push(tool_def(
                "studio_inspect_sdc",
                "Inspect SDC timing constraints (.sdc) for clocks, frequencies, and I/O delays.",
                json!({"type": "object", "properties": {"rel_path": {"type": "string"}}, "required": ["rel_path"]}),
            ));
            defs.push(tool_def(
                "studio_inspect_vcd",
                "Inspect a VCD waveform (.vcd) for signals, x/z transitions, and optional SVG.",
                json!({"type": "object", "properties": {"rel_path": {"type": "string"}, "include_svg": {"type": "boolean"}}, "required": ["rel_path"]}),
            ));
            defs.push(tool_def(
                "studio_inspect_ic_layout",
                "Inspect a LEF/DEF layout (.lef/.def) for die area, cells, pins, and nets.",
                json!({"type": "object", "properties": {"rel_path": {"type": "string"}}, "required": ["rel_path"]}),
            ));
        }

        if self.read_only {
            defs.retain(|d| allowed_in_read_only(&d.name));
        }
        defs
    }
}

fn tool_effect(fn_name: &str) -> EffectClass {
    match fn_name {
        "studio_reindex"
        | "studio_link_project"
        | "studio_create_review"
        | "studio_submit_cr_review"
        | "studio_checkpoint_create"
        | "studio_checkpoint_restore"
        | "studio_create_milestone"
        | "studio_update_milestone"
        | "studio_update_change_request"
        | "studio_plan_change_request"
        | "studio_update_subtask"
        | "studio_message_worker"
        | "studio_publish_deliverable"
        | "studio_handoff"
        | "studio_apply_codegen"
        | "studio_pack_atlas"
        | "studio_capture_turntable"
        | "studio_migrate_project" => EffectClass::Write,
        "studio_audio_bounce"
        | "studio_assign_worker"
        | "studio_request_qa"
        | "studio_execute_change_request"
        | "studio_schedule_backlog" => EffectClass::Execute,
        "studio_generate_media" => EffectClass::External,
        _ => EffectClass::Read,
    }
}

fn allowed_in_read_only(fn_name: &str) -> bool {
    if fn_name == "studio_request_permission" {
        return false;
    }
    tool_effect(fn_name) == EffectClass::Read
        || matches!(fn_name, "studio_create_review" | "studio_submit_cr_review")
}

pub fn studio_lazy_toolset(engine: StudioEngine, project_id: impl Into<String>) -> LazyToolset {
    LazyToolset::new(Box::new(StudioToolset::new(engine, project_id)))
}

fn validate_tool_role_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
    {
        return Err(format!("invalid role_id '{raw}'"));
    }
    Ok(trimmed.to_string())
}

fn tool_def(name: &str, description: &str, parameters: Value) -> ToolDefinition {
    ToolDefinition {
        r#type: "function".to_string(),
        name: name.to_string(),
        description: description.to_string(),
        parameters,
    }
}

#[async_trait]
impl Toolset for StudioToolset {
    fn name(&self) -> String {
        "studio".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        self.all_definitions()
    }

    fn contain(&self, fn_name: &str) -> bool {
        self.all_definitions().iter().any(|d| d.name == fn_name)
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        tool_effect(fn_name)
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if self.read_only && !allowed_in_read_only(fn_name) {
            return Ok(ToolOutput::Fail(format!(
                "tool '{fn_name}' is not allowed in readonly studio profile"
            )));
        }
        if !self.contain(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        let parsed: Value = if args.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(args)?
        };
        let result: Result<Value, String> = (async {
            match fn_name {
                "studio_read_constitution" => self
                    .engine
                    .read_constitution(&self.project_id)
                    .map(|doc| {
                        json!({
                            "projectId": doc.project_id,
                            "relPath": doc.rel_path,
                            "sha256": doc.sha256,
                            "content": doc.content,
                        })
                    })
                    .map_err(|e| e.to_string()),
                "studio_list_binaries" => self
                    .engine
                    .list_project_binaries(&self.project_id)
                    .map(|binaries| json!({ "binaries": binaries }))
                    .map_err(|e| e.to_string()),
                "studio_request_permission" => {
                    let kind_raw = parsed
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let target = parsed
                        .get("target")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let reason = parsed
                        .get("reason")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let kind = meerai_store::StudioPermissionKind::parse(kind_raw)
                        .map_err(|e| e.to_string())?;
                    self.engine
                        .request_permission(
                            &self.project_id,
                            None,
                            &self.role_id,
                            kind,
                            target,
                            reason,
                        )
                        .map(|req| serde_json::to_value(req).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_migrate_project" => {
                    let apply = parsed
                        .get("apply")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let engine = self.engine.clone();
                    let project_id = self.project_id.clone();
                    tokio::task::spawn_blocking(move || engine.migrate_project(&project_id, apply))
                        .await
                        .map_err(|e| e.to_string())?
                        .map(|report| serde_json::to_value(report).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_list_board" => {
                    let milestone_id = parsed
                        .get("milestone_id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let milestones = self
                        .engine
                        .list_milestones(&self.project_id)
                        .map_err(|e| e.to_string())?;
                    let crs = self
                        .engine
                        .list_change_requests(&self.project_id, milestone_id, None)
                        .map_err(|e| e.to_string())?;
                    let mut cr_items = Vec::with_capacity(crs.len());
                    for cr in crs {
                        let subtasks = self
                            .engine
                            .list_cr_subtasks(&self.project_id, &cr.id)
                            .map_err(|e| e.to_string())?;
                        cr_items.push(json!({
                            "changeRequest": cr,
                            "subtaskCount": subtasks.len(),
                            "subtasks": subtasks,
                        }));
                    }
                    Ok(json!({
                        "milestones": milestones,
                        "changeRequests": cr_items,
                    }))
                }
                "studio_create_milestone" => {
                    let title = parsed
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let description = parsed
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let sort_order = parsed
                        .get("sort_order")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let target_date = parsed
                        .get("target_date")
                        .and_then(Value::as_str)
                        .map(String::from);
                    self.engine
                        .create_milestone(
                            &self.project_id,
                            title,
                            description,
                            sort_order,
                            target_date,
                        )
                        .map(|ms| json!({ "milestone": ms }))
                        .map_err(|e| e.to_string())
                }
                "studio_update_milestone" => {
                    let milestone_id = parsed
                        .get("milestone_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    if milestone_id.is_empty() {
                        Err("milestone_id is required".to_string())
                    } else {
                        let status = match parsed.get("status").and_then(Value::as_str) {
                            Some(raw) => Some(
                                StudioMilestoneStatus::parse(raw).map_err(|e| e.to_string())?,
                            ),
                            None => None,
                        };
                        let patch = StudioMilestonePatch {
                            title: parsed.get("title").and_then(Value::as_str).map(String::from),
                            description: parsed
                                .get("description")
                                .and_then(Value::as_str)
                                .map(String::from),
                            status,
                            sort_order: parsed.get("sort_order").and_then(Value::as_i64),
                            target_date: parsed
                                .get("target_date")
                                .and_then(Value::as_str)
                                .map(|s| Some(s.to_string())),
                        };
                        self.engine
                            .update_milestone(&self.project_id, milestone_id, patch)
                            .map(|ms| json!({ "milestone": ms }))
                            .map_err(|e| e.to_string())
                    }
                }
                "studio_update_change_request" => {
                    let cr_id = parsed
                        .get("change_request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    if cr_id.is_empty() {
                        Err("change_request_id is required".to_string())
                    } else {
                        let status = match parsed.get("status").and_then(Value::as_str) {
                            Some(raw) => Some(
                                StudioChangeRequestStatus::parse(raw)
                                    .map_err(|e| e.to_string())?,
                            ),
                            None => None,
                        };
                        let priority = match parsed.get("priority").and_then(Value::as_str) {
                            Some(raw) => {
                                Some(StudioIssuePriority::parse(raw).map_err(|e| e.to_string())?)
                            }
                            None => None,
                        };
                        let assignee = match parsed.get("assignee").and_then(Value::as_str) {
                            Some(raw) => {
                                let trimmed = raw.trim();
                                if trimmed.is_empty() {
                                    Some(None)
                                } else {
                                    Some(Some(validate_tool_role_id(trimmed)?))
                                }
                            }
                            None => None,
                        };
                        let acceptance_criteria = parsed
                            .get("acceptance_criteria")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(String::from)
                                    .collect()
                            });
                        let depends_on = parsed
                            .get("depends_on")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(String::from)
                                    .collect()
                            });
                        let owned_paths = parsed
                            .get("owned_paths")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(String::from)
                                    .collect()
                            });
                        let patch = StudioChangeRequestPatch {
                            milestone_id: parsed
                                .get("milestone_id")
                                .and_then(Value::as_str)
                                .map(|s| Some(s.to_string())),
                            title: parsed.get("title").and_then(Value::as_str).map(String::from),
                            brief: parsed.get("brief").and_then(Value::as_str).map(String::from),
                            acceptance_criteria,
                            depends_on,
                            owned_paths,
                            status,
                            priority,
                            assignee,
                            actor: Some(self.role_id.clone()),
                            ..Default::default()
                        };
                        self.engine
                            .update_change_request(&self.project_id, cr_id, patch)
                            .map(|cr| json!({ "changeRequest": cr }))
                            .map_err(|e| e.to_string())
                    }
                }
                "studio_execute_change_request" => {
                    let cr_id = parsed
                        .get("change_request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    if cr_id.is_empty() {
                        Err("change_request_id is required".to_string())
                    } else {
                        let schedule = parsed
                            .get("schedule")
                            .and_then(Value::as_str)
                            .map(crate::change_requests::StudioCrScheduleMode::parse)
                            .transpose()
                            .map_err(|e| e.to_string())?
                            .unwrap_or(crate::change_requests::StudioCrScheduleMode::Auto);
                        let exec_mode = parsed
                            .get("execution_mode")
                            .and_then(Value::as_str)
                            .filter(|s| !s.trim().is_empty())
                            .map(StudioExecutionMode::parse)
                            .transpose()
                            .map_err(|e| e.to_string())?;
                        self.engine
                            .schedule_change_request(
                                &self.project_id,
                                cr_id,
                                exec_mode,
                                schedule,
                                Some(&self.role_id),
                            )
                            .await
                            .map(|outcome| serde_json::to_value(outcome).unwrap_or(json!({})))
                            .map_err(|e| e.to_string())
                    }
                }
                "studio_schedule_backlog" => {
                    let schedule = parsed
                        .get("schedule")
                        .and_then(Value::as_str)
                        .map(crate::change_requests::StudioCrScheduleMode::parse)
                        .transpose()
                        .map_err(|e| e.to_string())?
                        .unwrap_or(crate::change_requests::StudioCrScheduleMode::Auto);
                    let cr_ids = parsed
                        .get("cr_ids")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(String::from)
                                .collect::<Vec<_>>()
                        });
                    self.engine
                        .schedule_backlog_change_requests(&self.project_id, schedule, cr_ids)
                        .await
                        .map(|outcome| {
                            json!({
                                "started": outcome.started,
                                "queued": outcome.queued,
                                "skipped": outcome.skipped,
                            })
                        })
                        .map_err(|e| e.to_string())
                }
                "studio_orchestrate_todo" => self
                    .engine
                    .orchestrate_todo_change_requests(&self.project_id, Some(&self.role_id))
                    .await
                    .map(|outcome| {
                        json!({
                            "started": outcome.started,
                            "queued": outcome.queued,
                            "skipped": outcome.skipped,
                        })
                    })
                    .map_err(|e| e.to_string()),
                "studio_plan_change_request" => {
                    let title = parsed
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let brief = parsed
                        .get("brief")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if title.is_empty() || brief.is_empty() {
                        Err("title and brief are required".to_string())
                    } else {
                        let milestone_id = parsed
                            .get("milestone_id")
                            .and_then(Value::as_str)
                            .map(String::from);
                        let execution_mode = parsed
                            .get("execution_mode")
                            .and_then(Value::as_str)
                            .and_then(|raw| StudioExecutionMode::parse(raw).ok())
                            .unwrap_or(StudioExecutionMode::Auto);
                        let acceptance_criteria: Vec<String> = parsed
                            .get("acceptance_criteria")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(String::from)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let priority = match parsed.get("priority").and_then(Value::as_str) {
                            Some(raw) => {
                                StudioIssuePriority::parse(raw).map_err(|e| e.to_string())?
                            }
                            None => StudioIssuePriority::Medium,
                        };
                        let assignee = match parsed.get("assignee").and_then(Value::as_str) {
                            Some(raw) => {
                                let trimmed = raw.trim();
                                if trimmed.is_empty() {
                                    None
                                } else {
                                    Some(validate_tool_role_id(trimmed)?)
                                }
                            }
                            None => None,
                        };
                        let cr_id = new_tool_id("scr");
                        let origin = match self.role_id.as_str() {
                            "product-manager" => StudioTicketOrigin::ProductManager,
                            "director" => StudioTicketOrigin::Director,
                            _ => StudioTicketOrigin::Agent,
                        };
                        let depends_on: Vec<String> = parsed
                            .get("depends_on")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(String::from)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let owned_paths: Vec<String> = parsed
                            .get("owned_paths")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(String::from)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let cr = self
                            .engine
                            .store_create_change_request(NewStudioChangeRequest {
                                id: cr_id.clone(),
                                project_id: self.project_id.clone(),
                                milestone_id,
                                title,
                                brief,
                                acceptance_criteria,
                                depends_on,
                                owned_paths,
                                status: StudioChangeRequestStatus::Planned,
                                priority,
                                assignee: assignee.clone(),
                                column_id: None,
                                origin,
                                execution_mode,
                                worktree_path: None,
                                base_checkpoint_id: None,
                                head_checkpoint_id: None,
                                thread_id: None,
                                sort_order: None,
                            })
                            .map_err(|e| e.to_string())?;
                        let mut created_subtasks = Vec::new();
                        if let Some(arr) = parsed.get("subtasks").and_then(Value::as_array) {
                            for item in arr {
                                let st_id = item
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .map(String::from)
                                    .unwrap_or_else(|| new_tool_id("sst"));
                                let raw_role = item
                                    .get("role_id")
                                    .and_then(Value::as_str)
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| assignee.as_deref().unwrap_or("director"));
                                let role_id = validate_tool_role_id(raw_role)?;
                                let st_title = item
                                    .get("title")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Subtask")
                                    .to_string();
                                let prompt_text = item
                                    .get("prompt_text")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let depends_on: Vec<String> = item
                                    .get("depends_on")
                                    .and_then(Value::as_array)
                                    .map(|deps| {
                                        deps.iter()
                                            .filter_map(Value::as_str)
                                            .map(String::from)
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                let st = self
                                    .engine
                                    .create_cr_subtask(
                                        &self.project_id,
                                        NewStudioCrSubtask {
                                            id: st_id,
                                            change_request_id: cr_id.clone(),
                                            project_id: self.project_id.clone(),
                                            role_id,
                                            title: st_title,
                                            prompt_text,
                                            depends_on,
                                            status: StudioSubtaskStatus::Pending,
                                            kind: StudioSubtaskKind::Implementation,
                                            sort_order: None,
                                            job_id: None,
                                            thread_id: None,
                                            output_paths: Vec::new(),
                                            handoff_note: None,
                                        },
                                    )
                                    .map_err(|e| e.to_string())?;
                                created_subtasks.push(st);
                            }
                        }
                        self.engine
                            .emit(crate::engine::StudioEvent::ChangeRequestUpdated {
                                project_id: self.project_id.clone(),
                                change_request_id: cr.id.clone(),
                                status: cr.status.as_str().to_string(),
                            });
                        Ok(json!({ "changeRequest": cr, "subtasks": created_subtasks }))
                    }
                }
                "studio_update_subtask" => {
                    let cr_id = parsed
                        .get("change_request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let st_id = parsed
                        .get("subtask_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    if cr_id.is_empty() || st_id.is_empty() {
                        Err("change_request_id and subtask_id are required".to_string())
                    } else {
                        let exists = self
                            .engine
                            .get_cr_subtask(&self.project_id, st_id)
                            .map_err(|e| e.to_string())?
                            .filter(|s| {
                                s.project_id == self.project_id && s.change_request_id == cr_id
                            });
                        if exists.is_none() {
                            return Err(format!(
                                "subtask '{st_id}' not found on CR '{cr_id}'"
                            ));
                        }
                        let role_id = match parsed.get("role_id").and_then(Value::as_str) {
                            Some(raw) => Some(validate_tool_role_id(raw)?),
                            None => None,
                        };
                        let title = match parsed.get("title").and_then(Value::as_str) {
                            Some(raw) => {
                                let trimmed = raw.trim();
                                if trimmed.is_empty() {
                                    return Err("title cannot be empty".to_string());
                                }
                                Some(trimmed.to_string())
                            }
                            None => None,
                        };
                        let prompt_text = parsed
                            .get("prompt_text")
                            .and_then(Value::as_str)
                            .map(String::from);
                        let status = match parsed.get("status").and_then(Value::as_str) {
                            Some(raw) => {
                                Some(StudioSubtaskStatus::parse(raw).map_err(|e| e.to_string())?)
                            }
                            None => None,
                        };
                        self.engine
                            .patch_cr_subtask(
                                &self.project_id,
                                cr_id,
                                st_id,
                                StudioCrSubtaskPatch {
                                    role_id,
                                    title,
                                    prompt_text,
                                    status,
                                    actor: Some(self.role_id.clone()),
                                    ..Default::default()
                                },
                            )
                            .map(|(cr, st)| json!({ "changeRequest": cr, "subtask": st }))
                            .map_err(|e| e.to_string())
                    }
                }
                "studio_assign_worker" => {
                    let cr_id = parsed
                        .get("change_request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let st_id = parsed
                        .get("subtask_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let approved = parsed
                        .get("approved_by_operator")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let st = self
                        .engine
                        .get_cr_subtask(&self.project_id, st_id)
                        .map_err(|e| e.to_string())?
                        .filter(|s| s.project_id == self.project_id && s.change_request_id == cr_id)
                        .ok_or_else(|| format!("subtask '{st_id}' not found on CR '{cr_id}'"));
                    match st {
                        Err(msg) => Err(msg),
                        Ok(subtask) => {
                            let all = self
                                .engine
                                .list_cr_subtasks(&self.project_id, cr_id)
                                .map_err(|e| e.to_string())?;
                            let blocked: Vec<String> = subtask
                                .depends_on
                                .iter()
                                .filter(|dep| {
                                    !all.iter().any(|s| {
                                        &s.id == *dep && s.status == StudioSubtaskStatus::Completed
                                    })
                                })
                                .cloned()
                                .collect();
                            if !blocked.is_empty() {
                                Err(format!(
                                    "subtask '{st_id}' is blocked by incomplete dependencies: {}",
                                    blocked.join(", ")
                                ))
                            } else {
                                let cr = self
                                    .engine
                                    .store_get_change_request(&self.project_id, cr_id)
                                    .map_err(|e| e.to_string())?
                                    .ok_or_else(|| format!("change request '{cr_id}' not found"))?;
                                let new_base_cp_id = if cr.base_checkpoint_id.is_none() {
                                    Some(
                                        self.engine
                                            .create_checkpoint(
                                                &self.project_id,
                                                format!("Base CR: {}", cr.title),
                                                Some(format!(
                                                    "Base checkpoint for change request {}",
                                                    cr.id
                                                )),
                                                None,
                                                vec!["cr".to_string(), cr.id.clone()],
                                            )
                                            .map_err(|e| e.to_string())?
                                            .id,
                                    )
                                } else {
                                    None
                                };
                                let job = self
                                    .engine
                                    .dispatch_cr_subtask_job(
                                        &self.project_id,
                                        cr_id,
                                        st_id,
                                        &subtask.role_id,
                                        &subtask.prompt_text,
                                        cr.worktree_path.as_deref(),
                                        approved,
                                    )
                                    .map_err(|e| e.to_string())?;
                                let updated = self
                                    .engine
                                    .update_cr_subtask(
                                        &self.project_id,
                                        st_id,
                                        StudioCrSubtaskPatch {
                                            status: Some(StudioSubtaskStatus::Running),
                                            job_id: Some(Some(job.id.clone())),
                                            actor: Some(self.role_id.clone()),
                                            ..Default::default()
                                        },
                                    )
                                    .map_err(|e| e.to_string())?;
                                let _ = self.engine.store_update_change_request(
                                    &self.project_id,
                                    cr_id,
                                    StudioChangeRequestPatch {
                                        status: Some(StudioChangeRequestStatus::InProgress),
                                        base_checkpoint_id: new_base_cp_id.map(Some),
                                        actor: Some(self.role_id.clone()),
                                        ..Default::default()
                                    },
                                );
                                self.engine
                                    .spawn_job_execution(self.project_id.clone(), job.id.clone());
                                self.engine.emit(
                                    crate::engine::StudioEvent::ChangeRequestUpdated {
                                        project_id: self.project_id.clone(),
                                        change_request_id: cr_id.to_string(),
                                        status: StudioChangeRequestStatus::InProgress
                                            .as_str()
                                            .to_string(),
                                    },
                                );
                                Ok(json!({ "subtask": updated, "job": job }))
                            }
                        }
                    }
                }
                "studio_check_worker" => {
                    let st_id = parsed
                        .get("subtask_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let repo = self.engine.store().studio();
                    let st = self
                        .engine
                        .get_cr_subtask(&self.project_id, st_id)
                        .map_err(|e| e.to_string())?
                        .filter(|s| s.project_id == self.project_id)
                        .ok_or_else(|| format!("subtask '{st_id}' not found"))?;
                    let job = match st.job_id.as_deref() {
                        Some(jid) => repo.get_job(jid).map_err(|e| e.to_string())?,
                        None => None,
                    };
                    Ok(json!({ "subtask": st, "job": job }))
                }
                "studio_message_worker" => {
                    let st_id = parsed
                        .get("subtask_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let message = parsed
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let repo = self.engine.store().studio();
                    let st = self
                        .engine
                        .get_cr_subtask(&self.project_id, st_id)
                        .map_err(|e| e.to_string())?
                        .filter(|s| s.project_id == self.project_id)
                        .ok_or_else(|| format!("subtask '{st_id}' not found"))?;
                    let thread = match st.thread_id.as_deref() {
                        Some(tid) => repo
                            .get_thread(tid)
                            .map_err(|e| e.to_string())?
                            .ok_or_else(|| format!("thread '{tid}' not found"))?,
                        None => self
                            .engine
                            .create_thread(
                                &self.project_id,
                                StudioThreadKind::ChangeRequest,
                                Some(&st.role_id),
                                Some(&st.change_request_id),
                                Some(&st.title),
                            )
                            .map_err(|e| e.to_string())?,
                    };
                    if st.thread_id.is_none() {
                        let _ = self.engine.update_cr_subtask(
                            &self.project_id,
                            st_id,
                            StudioCrSubtaskPatch {
                                thread_id: Some(Some(thread.id.clone())),
                                ..Default::default()
                            },
                        );
                    }
                    self.engine
                        .send_thread_prompt(
                            &self.project_id,
                            &thread.id,
                            message,
                            None,
                            None,
                            None,
                            None,
                            Vec::new(),
                        )
                        .await
                        .map(|state| json!({ "threadId": thread.id, "status": state.status }))
                        .map_err(|e| e.to_string())
                }
                "studio_request_qa" => {
                    let cr_id = parsed
                        .get("change_request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let prompt_text = parsed
                        .get("prompt_text")
                        .and_then(Value::as_str)
                        .unwrap_or("Review change request deliverables and report defects.")
                        .to_string();
                    let depends_on: Vec<String> = parsed
                        .get("depends_on")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(String::from)
                                .collect()
                        })
                        .unwrap_or_default();
                    let st_id = new_tool_id("sst");
                    let st = self
                        .engine
                        .create_cr_subtask(
                            &self.project_id,
                            NewStudioCrSubtask {
                                id: st_id.clone(),
                                change_request_id: cr_id.to_string(),
                                project_id: self.project_id.clone(),
                                role_id: "critic-qa".to_string(),
                                title: "QA Review".to_string(),
                                prompt_text,
                                depends_on,
                                status: StudioSubtaskStatus::Pending,
                                kind: StudioSubtaskKind::Review,
                                sort_order: None,
                                job_id: None,
                                thread_id: None,
                                output_paths: Vec::new(),
                                handoff_note: None,
                            },
                        )
                        .map_err(|e| e.to_string())?;
                    self.engine
                        .emit(crate::engine::StudioEvent::ChangeRequestUpdated {
                            project_id: self.project_id.clone(),
                            change_request_id: cr_id.to_string(),
                            status: StudioChangeRequestStatus::InReview.as_str().to_string(),
                        });
                    Ok(json!({ "subtask": st }))
                }
                "studio_publish_deliverable" => {
                    let st_id = parsed
                        .get("subtask_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let output_paths: Vec<String> = parsed
                        .get("output_paths")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(String::from)
                                .collect()
                        })
                        .unwrap_or_default();
                    let source_asset_id = parsed
                        .get("source_asset_id")
                        .and_then(Value::as_str)
                        .map(String::from);
                    let handoff_note = parsed
                        .get("handoff_note")
                        .and_then(Value::as_str)
                        .map(String::from);
                    let repo = self.engine.store().studio();
                    let st = self
                        .engine
                        .get_cr_subtask(&self.project_id, st_id)
                        .map_err(|e| e.to_string())?
                        .filter(|s| s.project_id == self.project_id)
                        .ok_or_else(|| format!("subtask '{st_id}' not found"))?;
                    if let Some(src_id) = source_asset_id {
                        for out_path in &output_paths {
                            let _ = repo.upsert_edge(StudioAssetEdge {
                                project_id: self.project_id.clone(),
                                from_asset_id: src_id.clone(),
                                to_rel_path: out_path.clone(),
                                to_asset_id: None,
                                relation: StudioEdgeRelation::ConceptOf,
                            });
                        }
                    }
                    let now = meerai_core::env::now_millis() as i64;
                    let updated = self
                        .engine
                        .update_cr_subtask(
                            &self.project_id,
                            st_id,
                            StudioCrSubtaskPatch {
                                status: Some(StudioSubtaskStatus::Completed),
                                output_paths: Some(output_paths),
                                handoff_note: handoff_note.clone().map(Some),
                                completed_at_ms: Some(Some(now)),
                                actor: Some(self.role_id.clone()),
                                ..Default::default()
                            },
                        )
                        .map_err(|e| e.to_string())?;
                    self.engine.append_cr_log_for_task(
                        &st.change_request_id,
                        "info",
                        &self.role_id,
                        match handoff_note.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                            Some(n) => format!("Published deliverable for '{}': {n}", st.title),
                            None => format!("Published deliverable for '{}'", st.title),
                        },
                        st.job_id.clone(),
                        Some(st.id.clone()),
                    );
                    self.engine
                        .emit(crate::engine::StudioEvent::ChangeRequestUpdated {
                            project_id: self.project_id.clone(),
                            change_request_id: st.change_request_id,
                            status: "subtask_completed".to_string(),
                        });
                    Ok(json!({ "subtask": updated }))
                }
                "studio_handoff" => {
                    let st_id = parsed
                        .get("subtask_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let note = parsed
                        .get("handoff_note")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let output_paths: Option<Vec<String>> = parsed
                        .get("output_paths")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(String::from)
                                .collect()
                        });
                    let st = self
                        .engine
                        .get_cr_subtask(&self.project_id, st_id)
                        .map_err(|e| e.to_string())?
                        .filter(|s| s.project_id == self.project_id)
                        .ok_or_else(|| format!("subtask '{st_id}' not found"))?;
                    let now = meerai_core::env::now_millis() as i64;
                    let updated = self
                        .engine
                        .update_cr_subtask(
                            &self.project_id,
                            st_id,
                            StudioCrSubtaskPatch {
                                status: Some(StudioSubtaskStatus::Completed),
                                output_paths,
                                handoff_note: Some(Some(note.clone())),
                                completed_at_ms: Some(Some(now)),
                                actor: Some(self.role_id.clone()),
                                ..Default::default()
                            },
                        )
                        .map_err(|e| e.to_string())?;
                    self.engine.append_cr_log_for_task(
                        &st.change_request_id,
                        "info",
                        &self.role_id,
                        if note.trim().is_empty() {
                            format!("Completed handoff for '{}'", st.title)
                        } else {
                            format!("Completed handoff for '{}': {}", st.title, note.trim())
                        },
                        st.job_id.clone(),
                        Some(st.id.clone()),
                    );
                    let all = self
                        .engine
                        .list_cr_subtasks(&self.project_id, &st.change_request_id)
                        .map_err(|e| e.to_string())?;
                    let unlocked: Vec<String> = all
                        .iter()
                        .filter(|cand| {
                            cand.status == StudioSubtaskStatus::Pending
                                && cand.depends_on.iter().any(|d| d == st_id)
                                && cand.depends_on.iter().all(|dep| {
                                    all.iter().any(|s| {
                                        &s.id == dep && s.status == StudioSubtaskStatus::Completed
                                    })
                                })
                        })
                        .map(|cand| cand.id.clone())
                        .collect();
                    self.engine
                        .emit(crate::engine::StudioEvent::ChangeRequestUpdated {
                            project_id: self.project_id.clone(),
                            change_request_id: st.change_request_id,
                            status: "handoff".to_string(),
                        });
                    Ok(json!({ "subtask": updated, "unlockedSubtaskIds": unlocked }))
                }
                "studio_escalate" => {
                    let cr_id = parsed
                        .get("change_request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("project");
                    let message = parsed.get("message").and_then(Value::as_str).unwrap_or("");
                    let _ = self.engine.create_review(
                        &self.project_id,
                        cr_id,
                        None,
                        &format!("Escalation: {}", message.trim()),
                        StudioReviewSeverity::Blocker,
                        StudioAnchorKind::DesignNode,
                        "{}",
                    );
                    self.engine
                        .emit(crate::engine::StudioEvent::ChangeRequestUpdated {
                            project_id: self.project_id.clone(),
                            change_request_id: cr_id.to_string(),
                            status: "escalated".to_string(),
                        });
                    Ok(json!({ "escalated": true, "message": message }))
                }
                "studio_reindex" => self
                    .engine
                    .reindex_project(&self.project_id)
                    .map(|s| {
                        json!({
                            "project_id": s.project_id,
                            "indexed_count": s.indexed_count,
                            "removed_count": s.removed_count,
                            "warning_count": s.warning_count,
                            "error_count": s.error_count,
                        })
                    })
                    .map_err(|e| e.to_string()),
                "studio_list_assets" => self
                    .engine
                    .list_assets(&self.project_id, None)
                    .map(|items| json!({ "count": items.len(), "assets": items }))
                    .map_err(|e| e.to_string()),
                "studio_list_links" => self
                    .engine
                    .list_project_links(&self.project_id)
                    .map(|links| json!({ "links": links }))
                    .map_err(|e| e.to_string()),
                "studio_link_project" => {
                    let linked_id = parsed
                        .get("linked_project_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let alias = parsed
                        .get("alias")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let roots = parsed
                        .get("allowed_roots")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(ToOwned::to_owned)
                                .collect()
                        })
                        .unwrap_or_default();
                    let pinned = parsed
                        .get("pinned_sha256")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned);
                    self.engine
                        .create_project_link(&self.project_id, linked_id, alias, roots, pinned)
                        .map(|link| json!({ "link": link }))
                        .map_err(|e| e.to_string())
                }
                "studio_list_reviews" => self
                    .engine
                    .list_reviews(&self.project_id, None)
                    .map(|reviews| json!({ "reviews": reviews }))
                    .map_err(|e| e.to_string()),
                "studio_diff_change_request" => {
                    let cr_id = parsed
                        .get("change_request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    if cr_id.is_empty() {
                        Err("change_request_id is required".to_string())
                    } else {
                        let include_patch = parsed
                            .get("include_patch")
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        self.engine
                            .diff_change_request(&self.project_id, cr_id, include_patch)
                            .map(|diff| serde_json::to_value(diff).unwrap_or_else(|_| json!({})))
                            .map_err(|e| e.to_string())
                    }
                }
                "studio_submit_cr_review" => {
                    let cr_id = parsed
                        .get("change_request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let raw_verdict = parsed
                        .get("verdict")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let summary = parsed
                        .get("summary")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let feedback = crate::workers::parse_review_feedback_value(
                        parsed.get("feedback"),
                    );
                    let verdict = match crate::workers::parse_review_verdict_token(raw_verdict) {
                        Some(StudioReviewVerdict::Approved) => StudioReviewVerdict::Approved,
                        Some(StudioReviewVerdict::ChangesRequested) => {
                            StudioReviewVerdict::ChangesRequested
                        }
                        _ => {
                            return Err(format!(
                                "invalid verdict '{raw_verdict}'; expected 'approve' or 'request_changes'"
                            ));
                        }
                    };
                    if cr_id.is_empty() {
                        Err("change_request_id is required".to_string())
                    } else if summary.is_empty() {
                        Err("summary is required".to_string())
                    } else {
                        let (cr, subtasks) = match self
                            .engine
                            .get_change_request_detail(&self.project_id, cr_id)
                        {
                            Ok(detail) => detail,
                            Err(crate::error::StudioError::NotFound(_)) => {
                                let found = self
                                    .engine
                                    .list_change_requests(&self.project_id, None, None)
                                    .map_err(|e| e.to_string())?
                                    .into_iter()
                                    .find(|c| {
                                        c.id == cr_id || c.issue_key.eq_ignore_ascii_case(cr_id)
                                    })
                                    .ok_or_else(|| {
                                        format!("change request '{cr_id}' not found")
                                    })?;
                                self.engine
                                    .get_change_request_detail(&self.project_id, &found.id)
                                    .map_err(|e| e.to_string())?
                            }
                            Err(err) => return Err(err.to_string()),
                        };
                        let resolved_cr_id = cr.id.as_str();
                        let outcome = StudioCrReviewOutcome {
                            verdict,
                            summary: summary.to_string(),
                            feedback,
                        };
                        if let Some(review_st) = subtasks.iter().rev().find(|st| {
                            st.kind == StudioSubtaskKind::Review
                                && st.status == StudioSubtaskStatus::Running
                        }) {
                            let _ = self.engine.update_cr_subtask(
                                &self.project_id,
                                &review_st.id,
                                StudioCrSubtaskPatch {
                                    review_outcome: Some(Some(outcome.clone())),
                                    actor: Some(self.role_id.clone()),
                                    ..Default::default()
                                },
                            );
                        }
                        let _ = self.engine.store_update_change_request(
                            &self.project_id,
                            resolved_cr_id,
                            StudioChangeRequestPatch {
                                last_review_verdict: Some(Some(verdict)),
                                last_review_summary: Some(Some(summary.to_string())),
                                actor: Some(self.role_id.clone()),
                                ..Default::default()
                            },
                        );
                        self.engine.append_cr_log(
                            resolved_cr_id,
                            "decision",
                            &self.role_id,
                            format!("Review verdict ({}): {summary}", verdict.as_str()),
                        );
                        self.engine
                            .emit(crate::engine::StudioEvent::ChangeRequestUpdated {
                                project_id: self.project_id.clone(),
                                change_request_id: resolved_cr_id.to_string(),
                                status: StudioChangeRequestStatus::InReview.as_str().to_string(),
                            });
                        Ok(json!({
                            "recorded": true,
                            "changeRequestId": resolved_cr_id,
                            "verdict": verdict.as_str(),
                            "summary": summary,
                        }))
                    }
                }
                "studio_create_review" => {
                    let asset_id = parsed
                        .get("asset_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let title = parsed
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let severity = parsed
                        .get("severity")
                        .and_then(Value::as_str)
                        .and_then(|s| StudioReviewSeverity::parse(s).ok())
                        .unwrap_or(StudioReviewSeverity::Note);
                    let anchor_kind = parsed
                        .get("anchor_kind")
                        .and_then(Value::as_str)
                        .unwrap_or("image_2d");
                    let anchor_kind =
                        StudioAnchorKind::parse(anchor_kind).map_err(|e| e.to_string())?;
                    let anchor_json = parsed
                        .get("anchor_json")
                        .and_then(Value::as_str)
                        .unwrap_or("{}");
                    self.engine
                        .create_review(
                            &self.project_id,
                            asset_id,
                            None,
                            title,
                            severity,
                            anchor_kind,
                            anchor_json,
                        )
                        .map(|review| json!({ "review": review }))
                        .map_err(|e| e.to_string())
                }
                "studio_spine_eval" => {
                    let raw = parsed
                        .get("raw_spine")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let anim = parsed.get("animation").and_then(Value::as_str);
                    let time_s = parsed.get("time_s").and_then(Value::as_f64).unwrap_or(0.0);
                    self.engine
                        .evaluate_project_spine(&self.project_id, raw, anim, time_s)
                        .map(|pose| serde_json::to_value(pose).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_physics_step" => {
                    let raw = parsed
                        .get("raw_physics")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let ticks = parsed.get("ticks").and_then(Value::as_u64).unwrap_or(60) as u32;
                    let dt = parsed
                        .get("dt")
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0 / 60.0) as f32;
                    self.engine
                        .simulate_project_physics(&self.project_id, raw, ticks, dt)
                        .map(|res| serde_json::to_value(res).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_timeline_otio" => {
                    let raw = parsed
                        .get("raw_timeline")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    self.engine
                        .export_timeline_otio(&self.project_id, None, Some(raw))
                        .map(|otio_json| json!({ "otio_json": otio_json }))
                        .map_err(|e| e.to_string())
                }
                "studio_audio_bounce" => {
                    let raw = parsed
                        .get("raw_daw")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    self.engine
                        .bounce_daw_project(&self.project_id, None, Some(raw), None)
                        .map(|out| {
                            json!({
                                "wav_size_bytes": out.wav_size_bytes,
                                "sha256": out.sha256,
                                "integrated_lufs": out.analysis.integrated_lufs,
                                "true_peak_dbtp": out.analysis.true_peak_dbtp,
                            })
                        })
                        .map_err(|e| e.to_string())
                }
                "studio_design_audit" => {
                    let raw_design = parsed
                        .get("raw_design")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let raw_tokens = parsed.get("raw_tokens").and_then(Value::as_str);
                    self.engine
                        .audit_design_doc(
                            &self.project_id,
                            meerai_studio_core::design::WcagTarget::Aa,
                            None,
                            Some(raw_design),
                            None,
                            raw_tokens,
                        )
                        .map(|report| serde_json::to_value(report).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_a2a_validate" => {
                    let raw = parsed
                        .get("raw_card")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    self.engine
                        .validate_a2a_card(&self.project_id, None, Some(raw))
                        .map(|report| serde_json::to_value(report).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_motion_reframe" => {
                    let raw = parsed
                        .get("raw_motion")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let aspect = parsed
                        .get("aspect")
                        .and_then(Value::as_str)
                        .unwrap_or("9:16");
                    self.engine
                        .reframe_motion_project(&self.project_id, None, Some(raw), aspect)
                        .map(|report| serde_json::to_value(report).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_comic_validate" => {
                    let raw = parsed
                        .get("raw_comic")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    parse_comic_book(raw)
                        .map(|doc| {
                            serde_json::to_value(validate_comic_book(&doc)).unwrap_or(json!({}))
                        })
                        .map_err(|e| e.to_string())
                }
                "studio_course_validate" => {
                    let raw = parsed
                        .get("raw_course")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    parse_course_doc(raw)
                        .map(|doc| {
                            serde_json::to_value(validate_course_doc(&doc)).unwrap_or(json!({}))
                        })
                        .map_err(|e| e.to_string())
                }
                "studio_inspect_ifc" => {
                    let rel = parsed
                        .get("rel_path")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "missing rel_path".to_string())?;
                    let raw = self.read_project_utf8_file(rel)?;
                    inspect_ifc(&raw)
                        .map(|r| serde_json::to_value(r).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_inspect_dxf" => {
                    let rel = parsed
                        .get("rel_path")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "missing rel_path".to_string())?;
                    let include_svg = parsed
                        .get("include_svg")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let raw = self.read_project_utf8_file(rel)?;
                    let inspection = inspect_dxf(&raw).map_err(|e| e.to_string())?;
                    let svg = if include_svg {
                        render_dxf_svg(&raw).ok()
                    } else {
                        None
                    };
                    Ok(json!({
                        "rel_path": rel,
                        "inspection": inspection,
                        "svg": svg,
                    }))
                }
                "studio_inspect_geojson" => {
                    let rel = parsed
                        .get("rel_path")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "missing rel_path".to_string())?;
                    let include_svg = parsed
                        .get("include_svg")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let raw = self.read_project_utf8_file(rel)?;
                    let inspection = inspect_geojson(&raw).map_err(|e| e.to_string())?;
                    let svg = if include_svg {
                        render_geojson_svg(&raw).ok()
                    } else {
                        None
                    };
                    Ok(json!({
                        "rel_path": rel,
                        "inspection": inspection,
                        "svg": svg,
                    }))
                }
                "studio_evaluate_boq" => {
                    let raw = match parsed.get("raw_boq").and_then(Value::as_str) {
                        Some(s) => s.to_string(),
                        None => {
                            let rel = parsed
                                .get("rel_path")
                                .and_then(Value::as_str)
                                .ok_or_else(|| "missing rel_path or raw_boq".to_string())?;
                            self.read_project_utf8_file(rel)?
                        }
                    };
                    evaluate_boq(&raw)
                        .map(|r| serde_json::to_value(r).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_evaluate_calc_sheet" => {
                    let raw = match parsed.get("raw_calc").and_then(Value::as_str) {
                        Some(s) => s.to_string(),
                        None => {
                            let rel = parsed
                                .get("rel_path")
                                .and_then(Value::as_str)
                                .ok_or_else(|| "missing rel_path or raw_calc".to_string())?;
                            self.read_project_utf8_file(rel)?
                        }
                    };
                    evaluate_calc_sheet(&raw)
                        .map(|r| serde_json::to_value(r).unwrap_or(json!({})))
                        .map_err(|e| e.to_string())
                }
                "studio_inspect_schematic" => {
                    let rel = parsed.get("rel_path").and_then(Value::as_str).ok_or_else(|| "missing rel_path".to_string())?;
                    let raw = self.read_project_utf8_file(rel)?;
                    inspect_kicad_sch(&raw).map(|r| serde_json::to_value(r).unwrap_or(json!({}))).map_err(|e| e.to_string())
                }
                "studio_inspect_pcb" => {
                    let rel = parsed.get("rel_path").and_then(Value::as_str).ok_or_else(|| "missing rel_path".to_string())?;
                    let include_svg = parsed.get("include_svg").and_then(Value::as_bool).unwrap_or(false);
                    let raw = self.read_project_utf8_file(rel)?;
                    let inspection = inspect_kicad_pcb(&raw).map_err(|e| e.to_string())?;
                    let svg = if include_svg { render_kicad_pcb_svg(&raw).ok() } else { None };
                    Ok(json!({ "rel_path": rel, "inspection": inspection, "svg": svg }))
                }
                "studio_inspect_gerber" => {
                    let rel = parsed.get("rel_path").and_then(Value::as_str).ok_or_else(|| "missing rel_path".to_string())?;
                    let include_svg = parsed.get("include_svg").and_then(Value::as_bool).unwrap_or(false);
                    let raw = self.read_project_utf8_file(rel)?;
                    let inspection = inspect_gerber(&raw).map_err(|e| e.to_string())?;
                    let svg = if include_svg { render_gerber_svg(&raw).ok() } else { None };
                    Ok(json!({ "rel_path": rel, "inspection": inspection, "svg": svg }))
                }
                "studio_inspect_spice" => {
                    let rel = parsed.get("rel_path").and_then(Value::as_str).ok_or_else(|| "missing rel_path".to_string())?;
                    let raw = self.read_project_utf8_file(rel)?;
                    inspect_spice(&raw).map(|r| serde_json::to_value(r).unwrap_or(json!({}))).map_err(|e| e.to_string())
                }
                "studio_evaluate_bom" => {
                    let raw = match parsed.get("raw_bom").and_then(Value::as_str) {
                        Some(s) => s.to_string(),
                        None => {
                            let rel = parsed.get("rel_path").and_then(Value::as_str).ok_or_else(|| "missing rel_path or raw_bom".to_string())?;
                            self.read_project_utf8_file(rel)?
                        }
                    };
                    evaluate_bom(&raw).map(|r| serde_json::to_value(r).unwrap_or(json!({}))).map_err(|e| e.to_string())
                }
                "studio_inspect_rtl" => {
                    let rel = parsed.get("rel_path").and_then(Value::as_str).ok_or_else(|| "missing rel_path".to_string())?;
                    let raw = self.read_project_utf8_file(rel)?;
                    inspect_rtl(&raw).map(|r| serde_json::to_value(r).unwrap_or(json!({}))).map_err(|e| e.to_string())
                }
                "studio_inspect_sdc" => {
                    let rel = parsed.get("rel_path").and_then(Value::as_str).ok_or_else(|| "missing rel_path".to_string())?;
                    let raw = self.read_project_utf8_file(rel)?;
                    inspect_sdc(&raw).map(|r| serde_json::to_value(r).unwrap_or(json!({}))).map_err(|e| e.to_string())
                }
                "studio_inspect_vcd" => {
                    let rel = parsed.get("rel_path").and_then(Value::as_str).ok_or_else(|| "missing rel_path".to_string())?;
                    let include_svg = parsed.get("include_svg").and_then(Value::as_bool).unwrap_or(false);
                    let raw = self.read_project_utf8_file(rel)?;
                    let inspection = inspect_vcd(&raw).map_err(|e| e.to_string())?;
                    let svg = if include_svg { render_vcd_svg(&raw).ok() } else { None };
                    Ok(json!({ "rel_path": rel, "inspection": inspection, "svg": svg }))
                }
                "studio_inspect_ic_layout" => {
                    let rel = parsed.get("rel_path").and_then(Value::as_str).ok_or_else(|| "missing rel_path".to_string())?;
                    let raw = self.read_project_utf8_file(rel)?;
                    inspect_ic_layout(&raw).map(|r| serde_json::to_value(r).unwrap_or(json!({}))).map_err(|e| e.to_string())
                }
                "studio_checkpoint_create" => {
                    let label = parsed
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    let reason = parsed
                        .get("reason")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned);
                    let snapshot_id = parsed
                        .get("snapshot_id")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned);
                    let tags = parsed
                        .get("tags")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(ToOwned::to_owned)
                                .collect()
                        })
                        .unwrap_or_default();
                    let engine = self.engine.clone();
                    let project_id = self.project_id.clone();
                    tokio::task::spawn_blocking(move || {
                        engine.create_checkpoint(&project_id, label, reason, snapshot_id, tags)
                    })
                    .await
                    .map_err(|e| e.to_string())?
                    .map(|cp| serde_json::to_value(cp).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
                }
                "studio_checkpoint_list" => {
                    let limit = parsed.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
                    let engine = self.engine.clone();
                    let project_id = self.project_id.clone();
                    tokio::task::spawn_blocking(move || engine.list_checkpoints(&project_id, limit))
                        .await
                        .map_err(|e| e.to_string())?
                        .map(|list| json!({ "checkpoints": list }))
                        .map_err(|e| e.to_string())
                }
                "studio_checkpoint_diff" => {
                    let from = parsed
                        .get("from")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    let to = parsed
                        .get("to")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned);
                    let include_patch = parsed
                        .get("include_patch")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let engine = self.engine.clone();
                    let project_id = self.project_id.clone();
                    tokio::task::spawn_blocking(move || {
                        engine.diff_checkpoint(&project_id, &from, to.as_deref(), include_patch)
                    })
                    .await
                    .map_err(|e| e.to_string())?
                    .map(|diff| serde_json::to_value(diff).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
                }
                "studio_checkpoint_restore" => {
                    let checkpoint_id = parsed
                        .get("checkpoint_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    let paths = parsed.get("paths").and_then(Value::as_array).map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect()
                    });
                    let reason = parsed
                        .get("reason")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned);
                    let force = parsed
                        .get("force")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let engine = self.engine.clone();
                    let project_id = self.project_id.clone();
                    tokio::task::spawn_blocking(move || {
                        engine.restore_checkpoint(&project_id, &checkpoint_id, paths, reason, force)
                    })
                    .await
                    .map_err(|e| e.to_string())?
                    .map(|report| serde_json::to_value(report).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
                }
                "studio_list_snapshots" => self
                    .engine
                    .store()
                    .studio()
                    .list_snapshots(&self.project_id, 50)
                    .map(|snaps| json!({ "snapshots": snaps }))
                    .map_err(|e| e.to_string()),
                "studio_browser_probe" => {
                    let save_snapshots = parsed
                        .get("save_snapshots")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if self.read_only && save_snapshots {
                        Err("save_snapshots=true is not allowed in readonly studio profile; omit save_snapshots for read-only browser QA".to_string())
                    } else {
                        match serde_json::from_value::<crate::StudioBrowserProbeRequest>(
                            parsed.clone(),
                        ) {
                            Err(err) => Err(format!("invalid browser probe request: {err}")),
                            Ok(req) => self
                                .engine
                                .probe_browser_url(&self.project_id, req)
                                .await
                                .map(|report| serde_json::to_value(report).unwrap_or(json!({})))
                                .map_err(|e| e.to_string()),
                        }
                    }
                }
                "studio_validate_shader" => {
                    let rel_path = parsed
                        .get("rel_path")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let inline_source = parsed.get("source").and_then(Value::as_str);
                    let raw = if let Some(src) = inline_source {
                        Ok(src.to_string())
                    } else if let Some(rel) = rel_path {
                        self.engine
                            .get_project(&self.project_id)
                            .map_err(|e| e.to_string())
                            .and_then(|project| {
                                crate::indexer::resolve_safe_path(&project.root_path, rel)
                                    .map_err(|e| e.to_string())
                            })
                            .and_then(|full| {
                                std::fs::read_to_string(&full.path).map_err(|e| e.to_string())
                            })
                    } else {
                        Err("provide either rel_path or source".to_string())
                    };
                    raw.and_then(|content| {
                        let lower_path = rel_path.unwrap_or_default().to_ascii_lowercase();
                        let explicit_kind = parsed
                            .get("kind")
                            .and_then(Value::as_str)
                            .map(|s| s.trim().to_ascii_lowercase());
                        let kind = explicit_kind.unwrap_or_else(|| {
                            if lower_path.ends_with(".wgsl") {
                                "wgsl".to_string()
                            } else if lower_path.ends_with(".glsl")
                                || lower_path.ends_with(".vert")
                                || lower_path.ends_with(".frag")
                                || lower_path.ends_with(".comp")
                            {
                                "glsl".to_string()
                            } else if lower_path.ends_with(".vfx.json") {
                                "vfx".to_string()
                            } else {
                                "wgsl".to_string()
                            }
                        });
                        let explicit_stage = parsed
                            .get("stage")
                            .and_then(Value::as_str)
                            .and_then(meerai_studio_render::ShaderStageKind::parse);
                        let inferred_stage = if lower_path.ends_with(".vert") {
                            Some(meerai_studio_render::ShaderStageKind::Vertex)
                        } else if lower_path.ends_with(".comp") {
                            Some(meerai_studio_render::ShaderStageKind::Compute)
                        } else if lower_path.ends_with(".frag") {
                            Some(meerai_studio_render::ShaderStageKind::Fragment)
                        } else {
                            None
                        };
                        let stage = explicit_stage.or(inferred_stage);
                        match kind.as_str() {
                            "wgsl" => Ok(serde_json::to_value(
                                meerai_studio_render::validate_shader(
                                    meerai_studio_render::ShaderLanguage::Wgsl,
                                    stage,
                                    &content,
                                ),
                            )
                            .unwrap_or(json!({}))),
                            "glsl" => Ok(serde_json::to_value(
                                meerai_studio_render::validate_shader(
                                    meerai_studio_render::ShaderLanguage::Glsl,
                                    stage,
                                    &content,
                                ),
                            )
                            .unwrap_or(json!({}))),
                            "vfx" => Ok(serde_json::to_value(
                                meerai_studio_core::game::validate_vfx_and_shader(&content, "vfx"),
                            )
                            .unwrap_or(json!({}))),
                            other => Err(format!("unsupported shader/vfx kind '{other}'")),
                        }
                    })
                }
                "studio_capture_turntable" => {
                    let asset_id = parsed
                        .get("asset_id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned);
                    let spec_val = parsed
                        .get("scene_spec")
                        .cloned()
                        .ok_or_else(|| "scene_spec is required".to_string());
                    let width = parsed
                        .get("width")
                        .and_then(Value::as_u64)
                        .unwrap_or(512) as u32;
                    let height = parsed
                        .get("height")
                        .and_then(Value::as_u64)
                        .unwrap_or(512) as u32;
                    match spec_val {
                        Err(err) => Err(err),
                        Ok(val) => {
                            match serde_json::from_value::<meerai_studio_render::Scene3dSpec>(val) {
                                Err(err) => Err(format!("invalid scene_spec: {err}")),
                                Ok(scene_spec) => {
                                    let engine = self.engine.clone();
                                    let project_id = self.project_id.clone();
                                    tokio::task::spawn_blocking(move || {
                                        engine.capture_turntable_snapshots(
                                            &project_id,
                                            asset_id.as_deref(),
                                            &scene_spec,
                                            width,
                                            height,
                                        )
                                    })
                                    .await
                                    .map_err(|e| e.to_string())?
                                    .map(|records| json!({ "snapshots": records }))
                                    .map_err(|e| e.to_string())
                                }
                            }
                        }
                    }
                }
                "studio_inspect_3d" => {
                    let rel = parsed
                        .get("rel_path")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .trim();
                    if rel.is_empty() {
                        Err("rel_path is required".to_string())
                    } else {
                        let project = self
                            .engine
                            .get_project(&self.project_id)
                            .map_err(|e| e.to_string())?;
                        let full = crate::indexer::resolve_safe_path(&project.root_path, rel)
                            .map_err(|e| e.to_string())?;
                        let bytes = std::fs::read(&full.path).map_err(|e| e.to_string())?;
                        let lower = rel.to_ascii_lowercase();
                        if lower.ends_with(".glb") {
                            meerai_studio_render::inspect_glb(&bytes)
                                .map(|s| serde_json::to_value(s).unwrap_or(json!({})))
                                .map_err(|e| e.to_string())
                        } else if lower.ends_with(".obj") {
                            let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
                            meerai_studio_render::inspect_obj(text)
                                .map(|s| serde_json::to_value(s).unwrap_or(json!({})))
                                .map_err(|e| e.to_string())
                        } else if lower.ends_with(".spz") || lower.ends_with(".ply") {
                            let fmt = if lower.ends_with(".spz") {
                                "spz"
                            } else {
                                "ply"
                            };
                            meerai_studio_render::inspect_gaussian_splat(fmt, &bytes)
                                .map(|s| serde_json::to_value(s).unwrap_or(json!({})))
                                .map_err(|e| e.to_string())
                        } else {
                            Err(format!("unsupported 3D format for '{rel}' (expected .glb, .obj, .ply, or .spz)"))
                        }
                    }
                }
                "studio_apply_codegen" => {
                    let runtime = parsed.get("target_runtime").and_then(Value::as_str);
                    self.engine
                        .apply_game_codegen(&self.project_id, runtime)
                        .map(|files| {
                            json!({
                                "ok": true,
                                "files": files.into_iter().map(|f| f.rel_path).collect::<Vec<_>>()
                            })
                        })
                        .map_err(|e| e.to_string())
                }
                "studio_pack_atlas" => {
                    let name = parsed
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("atlas")
                        .trim();
                    let output_dir = parsed
                        .get("output_dir")
                        .and_then(Value::as_str)
                        .unwrap_or("assets/sprites")
                        .trim()
                        .trim_end_matches('/');
                    let max_size = parsed
                        .get("max_size")
                        .and_then(Value::as_u64)
                        .unwrap_or(1024) as u32;
                    let padding = parsed
                        .get("padding")
                        .and_then(Value::as_u64)
                        .unwrap_or(2) as u32;
                    let sprites = parsed
                        .get("sprites")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|item| {
                                    Some(meerai_studio_core::sprite::AtlasSpriteInput {
                                        id: item.get("name")?.as_str()?.to_string(),
                                        width: item.get("w")?.as_u64()? as u32,
                                        height: item.get("h")?.as_u64()? as u32,
                                    })
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    if sprites.is_empty() {
                        Err("sprites array must not be empty".to_string())
                    } else {
                        let req = meerai_studio_core::sprite::AtlasPackRequest {
                            atlas_name: name.to_string(),
                            sprites,
                            max_size,
                            power_of_two: true,
                            padding,
                            extrude: 0,
                            max_atlas_pages: 4,
                        };
                        let out = meerai_studio_core::sprite::pack_atlas(&req)
                            .map_err(|e| e.to_string())?;
                        let project = self
                            .engine
                            .get_project(&self.project_id)
                            .map_err(|e| e.to_string())?;
                        let atlas_rel = format!("{output_dir}/{name}.atlas");
                        let json_rel = format!("{output_dir}/{name}.atlas.json");
                        let root = std::path::Path::new(&project.root_path);
                        let atlas_path = crate::indexer::resolve_safe_path(&project.root_path, &atlas_rel)
                            .map(|f| f.path)
                            .unwrap_or_else(|_| root.join(&atlas_rel));
                        let json_path = crate::indexer::resolve_safe_path(&project.root_path, &json_rel)
                            .map(|f| f.path)
                            .unwrap_or_else(|_| root.join(&json_rel));
                        crate::scaffold::write_file_atomic(
                            &atlas_path,
                            out.libgdx_atlas.as_bytes(),
                        )
                        .map_err(|e| e.to_string())?;
                        crate::scaffold::write_file_atomic(
                            &json_path,
                            out.texture_packer_json.as_bytes(),
                        )
                        .map_err(|e| e.to_string())?;
                        let _ = self.engine.reindex_project(&self.project_id);
                        Ok(json!({
                            "ok": true,
                            "atlasPath": atlas_rel,
                            "jsonPath": json_rel,
                            "pageCount": out.pages.len(),
                        }))
                    }
                }
                "studio_generate_media" => {
                    execute_generate_media(&self.engine, &self.project_id, &parsed).await
                }
                other => Err(format!("unknown studio tool '{other}'")),
            }
        })
        .await;
        match result {
            Ok(val) => Ok(ToolOutput::Text(val.to_string())),
            Err(msg) => Ok(ToolOutput::Fail(msg)),
        }
    }
}

async fn execute_generate_media(
    engine: &StudioEngine,
    project_id: &str,
    args: &Value,
) -> Result<Value, String> {
    use base64::Engine as _;

    let modality = args
        .get("modality")
        .and_then(Value::as_str)
        .unwrap_or("image")
        .trim()
        .to_ascii_lowercase();
    let prompt = args
        .get("prompt")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if prompt.is_empty() {
        return Err("prompt is required".to_string());
    }
    let providers = engine.list_media_providers().map_err(|e| e.to_string())?;
    let requested_id = args
        .get("provider_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let provider = providers.into_iter().find(|p| {
        if let Some(id) = requested_id {
            p.id == id
        } else {
            p.modality == modality && p.has_api_key
        }
    });
    let Some(provider) = provider else {
        return Ok(json!({
            "ok": false,
            "configured": false,
            "modality": modality,
            "message": format!(
                "No media provider with an API key is configured for modality '{modality}'. You can generate procedural Three.js/GLTF/SVG/Canvas/WGSL/WAV assets directly with code-write_file and code-shell, or ask the operator to configure a provider in Studio Settings -> Media Providers."
            )
        }));
    };
    let secret_key = format!("studio:media:{}", provider.id);
    let api_key = engine
        .secrets()
        .get_key(&secret_key)
        .map_err(|e| e.to_string())?
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| {
            format!(
                "missing API key in Studio vault for media provider '{}'",
                provider.id
            )
        })?;
    let project = engine.get_project(project_id).map_err(|e| e.to_string())?;
    if let Some(cap) = project.project_max_cost_usd {
        let spent = engine
            .sum_project_cost_usd(project_id)
            .map_err(|e| e.to_string())?;
        if spent >= cap - 1e-9 {
            return Err(format!(
                "project spend ({spent:.4}) reached project_max_cost_usd ({cap:.4})"
            ));
        }
    }
    let base_url = provider
        .base_url
        .as_deref()
        .unwrap_or("https://api.openai.com/v1")
        .trim_end_matches('/');
    let model = args
        .get("model")
        .and_then(Value::as_str)
        .or(provider.default_model.as_deref())
        .unwrap_or(match modality.as_str() {
            "tts" => "tts-1",
            _ => "gpt-image-1",
        });
    let client = reqwest::Client::new();
    let (url, body) = match modality.as_str() {
        "image" => (
            format!("{base_url}/images/generations"),
            json!({
                "model": model,
                "prompt": prompt,
                "size": args.get("size").and_then(Value::as_str).unwrap_or("1024x1024"),
            }),
        ),
        "tts" => (
            format!("{base_url}/audio/speech"),
            json!({
                "model": model,
                "input": prompt,
                "voice": args.get("voice").and_then(Value::as_str).unwrap_or("alloy"),
            }),
        ),
        _ => (
            base_url.to_string(),
            json!({
                "modality": modality,
                "model": model,
                "prompt": prompt,
            }),
        ),
    };
    let resp = client
        .post(&url)
        .bearer_auth(&api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("media provider request failed: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("media provider returned HTTP {status}: {text}"));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let (bytes, default_ext) = if content_type.contains("json") {
        let payload: Value = resp
            .json()
            .await
            .map_err(|e| format!("invalid JSON from media provider: {e}"))?;
        let b64 = payload
            .pointer("/data/0/b64_json")
            .or_else(|| payload.get("b64_json"))
            .and_then(Value::as_str);
        if let Some(encoded) = b64 {
            let raw = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|e| format!("invalid base64 payload: {e}"))?;
            (raw, default_ext_for_modality(&modality))
        } else if let Some(dl_url) = payload
            .pointer("/data/0/url")
            .or_else(|| payload.get("url"))
            .and_then(Value::as_str)
        {
            let asset_bytes = client
                .get(dl_url)
                .send()
                .await
                .map_err(|e| format!("asset download failed: {e}"))?
                .bytes()
                .await
                .map_err(|e| format!("asset download body failed: {e}"))?
                .to_vec();
            (asset_bytes, default_ext_for_modality(&modality))
        } else {
            return Err("media provider response contained no b64_json or url".to_string());
        }
    } else {
        let raw = resp
            .bytes()
            .await
            .map_err(|e| format!("failed reading media bytes: {e}"))?
            .to_vec();
        (raw, default_ext_for_modality(&modality))
    };

    let sha = meerai_studio_core::kernel::sha256_hex(&bytes);
    let output_rel = args
        .get("output_rel_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("assets/generated/{modality}/{}.{}", &sha[..12], default_ext));
    let root = std::path::Path::new(&project.root_path);
    let full = crate::indexer::resolve_safe_path(&project.root_path, &output_rel)
        .map(|f| f.path)
        .or_else(|_| {
            if output_rel.contains("..") || output_rel.starts_with('/') {
                Err(crate::error::StudioError::InvalidInput(
                    "output_rel_path escapes project root".to_string(),
                ))
            } else {
                Ok(root.join(&output_rel))
            }
        })
        .map_err(|e| e.to_string())?;
    crate::scaffold::write_file_atomic(&full, &bytes).map_err(|e| e.to_string())?;
    let _ = engine.reindex_project(project_id);
    if let Some(src_rel) = args
        .get("source_rel_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let (Ok(Some(src)), Ok(Some(out))) = (
            engine
                .store()
                .studio()
                .get_asset_by_path(project_id, src_rel),
            engine
                .store()
                .studio()
                .get_asset_by_path(project_id, &output_rel),
        )
    {
        let _ = engine
            .store()
            .studio()
            .upsert_edge(meerai_store::StudioAssetEdge {
                project_id: project_id.to_string(),
                from_asset_id: src.id,
                to_rel_path: output_rel.clone(),
                to_asset_id: Some(out.id),
                relation: meerai_store::StudioEdgeRelation::ConceptOf,
            });
    }
    Ok(json!({
        "ok": true,
        "provider": provider.id,
        "modality": modality,
        "relPath": output_rel,
        "bytes": bytes.len(),
        "sha256": sha,
    }))
}

fn default_ext_for_modality(modality: &str) -> &'static str {
    match modality {
        "image" => "png",
        "3d" => "glb",
        "audio" | "tts" => "mp3",
        "video" => "mp4",
        _ => "bin",
    }
}

fn new_tool_id(prefix: &str) -> String {
    let mut bytes = [0u8; 8];
    let _ = getrandom::fill(&mut bytes);
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{prefix}_{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Arc;

    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::{Store, StudioKind};

    use crate::board_store::{StudioAuthorKind, StudioReviewStatus};
    use meerai_studio_core::kernel::sha256_hex;

    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(
            &self,
            _id: &SessionId,
            _turn: &TurnId,
        ) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
            Ok(false)
        }
    }

    fn test_engine() -> StudioEngine {
        let store = Store::open(":memory:").unwrap();
        StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap()
    }

    #[test]
    fn links_enforce_read_only_root_and_sha_and_reviews_round_trip() {
        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        let design_dir = dir_b.path().join("assets/design");
        fs::create_dir_all(&design_dir).unwrap();
        let token_path = design_dir.join("tokens.json");
        let token_bytes = br#"{"color":"ok"}"#;
        fs::write(&token_path, token_bytes).unwrap();
        let outside_path = dir_b.path().join("secret.txt");
        fs::write(&outside_path, b"nope").unwrap();

        let engine = test_engine();
        let proj_a = engine
            .create_project(CreateStudioProjectInput {
                name: "Game A".to_string(),
                root_path: dir_a.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let proj_b = engine
            .create_project(CreateStudioProjectInput {
                name: "Design B".to_string(),
                root_path: dir_b.path().to_path_buf(),
                template_id: "design".to_string(),
                studio_kind: Some(StudioKind::Design),
                modules: Some(vec![StudioModule::Design]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        assert!(
            engine
                .create_project_link(
                    &proj_a.id,
                    &proj_a.id,
                    "self",
                    vec!["assets".to_string()],
                    None,
                )
                .is_err()
        );

        let good_sha = sha256_hex(token_bytes);
        let link = engine
            .create_project_link(
                &proj_a.id,
                &proj_b.id,
                "brand",
                vec!["assets/design".to_string()],
                Some(good_sha),
            )
            .unwrap();
        assert!(link.read_only);
        assert_eq!(
            engine
                .read_linked_asset_readonly(&proj_a.id, "brand", "assets/design/tokens.json")
                .unwrap(),
            token_bytes
        );
        assert!(
            engine
                .read_linked_asset_readonly(&proj_a.id, "brand", "secret.txt")
                .is_err()
        );
        assert!(
            engine
                .read_linked_asset_readonly(&proj_a.id, "brand", "assets/design/../secret.txt")
                .is_err()
        );

        fs::write(&token_path, br#"{"color":"tampered"}"#).unwrap();
        assert!(
            engine
                .read_linked_asset_readonly(&proj_a.id, "brand", "assets/design/tokens.json")
                .is_err()
        );

        engine
            .store()
            .studio()
            .upsert_asset(meerai_store::UpsertStudioAsset {
                id: "asset-1".to_string(),
                project_id: proj_a.id.clone(),
                rel_path: "assets/hero.png".to_string(),
                kind: meerai_store::StudioAssetKind::Concept,
                content_sha256: "sha-1".to_string(),
                size_bytes: 16,
                metadata_json: "{}".to_string(),
                diagnostics_json: "[]".to_string(),
                thumbnail_rel_path: None,
                parse_state: meerai_store::StudioParseState::Ok,
            })
            .unwrap();

        let rev = engine
            .create_review(
                &proj_a.id,
                "asset-1",
                None,
                "Check rim light",
                StudioReviewSeverity::Major,
                StudioAnchorKind::Camera3d,
                r#"{"yaw":30}"#,
            )
            .unwrap();
        let rev = engine
            .update_review_status(&proj_a.id, &rev.id, StudioReviewStatus::ChangesRequested)
            .unwrap();
        assert_eq!(rev.status, StudioReviewStatus::ChangesRequested);
        engine
            .add_review_comment(&proj_a.id, &rev.id, StudioAuthorKind::Operator, "Fix seam.")
            .unwrap();
        assert_eq!(
            engine
                .list_review_comments(&proj_a.id, &rev.id)
                .unwrap()
                .len(),
            1
        );

        let diff = engine
            .diff_snapshots_rgba8(&proj_a.id, 2, 2, &[0; 16], &[255; 16], 5)
            .unwrap();
        assert_eq!(diff.changed_pixels, 4);
    }

    #[test]
    fn toolset_filters_by_active_modules_and_wraps_lazy() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Comic".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "comic_story".to_string(),
                studio_kind: Some(StudioKind::ComicStory),
                modules: Some(vec![StudioModule::ComicStory]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let ts = StudioToolset::new(engine.clone(), &proj.id);
        assert!(ts.contain("studio_reindex"));
        assert!(ts.contain("studio_comic_validate"));
        assert!(!ts.contain("studio_spine_eval"));
        assert!(!ts.contain("studio_audio_bounce"));
        for def in ts.definition() {
            assert!(
                def.description.len() <= 160,
                "description too long for {}",
                def.name
            );
        }

        let lazy = studio_lazy_toolset(engine, &proj.id);
        assert_eq!(lazy.name(), "studio");
    }

    #[tokio::test]
    async fn aec_tools_are_module_gated_and_available_in_read_only_mode() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Bridge Study".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "civil".to_string(),
                studio_kind: Some(StudioKind::Civil),
                modules: Some(vec![StudioModule::Civil]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        std::fs::create_dir_all(dir.path().join("drawings")).unwrap();
        std::fs::write(
            dir.path().join("drawings/site.dxf"),
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nC-ROAD\n10\n0\n20\n0\n11\n50\n21\n0\n0\nENDSEC\n0\nEOF\n",
        )
        .unwrap();

        let ro = StudioToolset::new(engine, &proj.id).with_read_only(true);
        for name in [
            "studio_inspect_ifc",
            "studio_inspect_dxf",
            "studio_inspect_geojson",
            "studio_evaluate_boq",
            "studio_evaluate_calc_sheet",
        ] {
            assert!(ro.contain(name), "missing {name} in read-only AEC toolset");
        }
        assert!(!ro.contain("studio_capture_turntable"));
        for def in ro.definition() {
            assert!(
                def.description.len() <= 160,
                "description too long for {}",
                def.name
            );
        }

        let res = ro
            .invoke(
                "studio_inspect_dxf",
                r#"{"rel_path":"drawings/site.dxf","include_svg":true}"#,
            )
            .await
            .unwrap();
        let payload: Value = match res {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        assert_eq!(payload["inspection"]["units"], "m");
        assert!(payload["svg"].as_str().unwrap().contains("<svg"));
    }

    #[tokio::test]
    async fn product_manager_board_tools_manage_milestones_and_change_requests() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "PM Board".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let ts = StudioToolset::new(engine.clone(), &proj.id);

        let created_ms = ts
            .invoke(
                "studio_create_milestone",
                &json!({
                    "title": "Alpha Slice",
                    "description": "Core playable loop",
                    "sort_order": 1
                })
                .to_string(),
            )
            .await
            .unwrap();
        let ms_json: Value = match created_ms {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        let ms_id = ms_json["milestone"]["id"].as_str().unwrap();

        let updated_ms = ts
            .invoke(
                "studio_update_milestone",
                &json!({
                    "milestone_id": ms_id,
                    "title": "Alpha Slice v2",
                    "status": "active"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(updated_ms, ToolOutput::Text(s) if s.contains("Alpha Slice v2")));

        let plan_out = ts
            .invoke(
                "studio_plan_change_request",
                &json!({
                    "milestone_id": ms_id,
                    "title": "Player movement",
                    "brief": "Add WASD controls",
                    "acceptance_criteria": ["Player moves smoothly"]
                })
                .to_string(),
            )
            .await
            .unwrap();
        let plan_json: Value = match plan_out {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        let cr_id = plan_json["changeRequest"]["id"].as_str().unwrap();

        let updated_cr = ts
            .invoke(
                "studio_update_change_request",
                &json!({
                    "change_request_id": cr_id,
                    "status": "in_progress"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(updated_cr, ToolOutput::Text(s) if s.contains("in_progress")));

        let board_out = ts
            .invoke(
                "studio_list_board",
                &json!({ "milestone_id": ms_id }).to_string(),
            )
            .await
            .unwrap();
        let board_json: Value = match board_out {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        assert_eq!(board_json["milestones"].as_array().unwrap().len(), 1);
        assert_eq!(board_json["changeRequests"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn director_delegation_enforces_deps_publishes_edges_and_handoff_unlocks() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Collab".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        engine
            .store()
            .studio()
            .upsert_asset(meerai_store::UpsertStudioAsset {
                id: "src-concept".to_string(),
                project_id: proj.id.clone(),
                rel_path: "concepts/hero.png".to_string(),
                kind: meerai_store::StudioAssetKind::Concept,
                content_sha256: "sha".to_string(),
                size_bytes: 10,
                metadata_json: "{}".to_string(),
                diagnostics_json: "[]".to_string(),
                thumbnail_rel_path: None,
                parse_state: meerai_store::StudioParseState::Ok,
            })
            .unwrap();

        let ts = StudioToolset::new(engine.clone(), &proj.id);
        let plan_out = ts
            .invoke(
                "studio_plan_change_request",
                &json!({
                    "title": "Hero asset pipeline",
                    "brief": "Concept then model",
                    "subtasks": [
                        { "id": "st-concept", "role_id": "artist-2d", "title": "Concept", "prompt_text": "Draw hero" },
                        { "id": "st-model", "role_id": "artist-3d", "title": "Model", "prompt_text": "Build GLB", "depends_on": ["st-concept"] }
                    ]
                })
                .to_string(),
            )
            .await
            .unwrap();
        let plan_json: Value = match plan_out {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        let cr_id = plan_json["changeRequest"]["id"].as_str().unwrap();

        let blocked = ts
            .invoke(
                "studio_assign_worker",
                &json!({ "change_request_id": cr_id, "subtask_id": "st-model" }).to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(blocked, ToolOutput::Fail(msg) if msg.contains("blocked")));

        let pub_out = ts
            .invoke(
                "studio_publish_deliverable",
                &json!({
                    "subtask_id": "st-concept",
                    "output_paths": ["assets/hero_sheet.png"],
                    "source_asset_id": "src-concept",
                    "handoff_note": "Sheet ready"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(pub_out, ToolOutput::Text(_)));
        let edges = engine
            .store()
            .studio()
            .list_edges_from_asset("src-concept")
            .unwrap();
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].to_rel_path, "assets/hero_sheet.png");

        let handoff_out = ts
            .invoke(
                "studio_handoff",
                &json!({
                    "subtask_id": "st-concept",
                    "handoff_note": "Ready for 3D"
                })
                .to_string(),
            )
            .await
            .unwrap();
        let handoff_json: Value = match handoff_out {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        assert_eq!(handoff_json["unlockedSubtaskIds"], json!(["st-model"]));
    }

    #[tokio::test]
    async fn assign_worker_captures_base_checkpoint_once() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "CheckpointAssign".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let ts = StudioToolset::new(engine.clone(), &proj.id).with_role_id("director");
        let plan_out = ts
            .invoke(
                "studio_plan_change_request",
                &json!({
                    "title": "Audio pass",
                    "brief": "Add SFX and music",
                    "subtasks": [
                        { "id": "st-1", "role_id": "audio-designer", "title": "SFX", "prompt_text": "Add SFX" },
                        { "id": "st-2", "role_id": "composer", "title": "Music", "prompt_text": "Add music" }
                    ]
                })
                .to_string(),
            )
            .await
            .unwrap();
        let plan_json: Value = match plan_out {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        let cr_id = plan_json["changeRequest"]["id"].as_str().unwrap();

        let first = ts
            .invoke(
                "studio_assign_worker",
                &json!({
                    "change_request_id": cr_id,
                    "subtask_id": "st-1",
                    "approved_by_operator": true
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(first, ToolOutput::Text(_)));

        let (cr_after_first, _) = engine.get_change_request_detail(&proj.id, cr_id).unwrap();
        let first_cp_id = cr_after_first
            .base_checkpoint_id
            .expect("expected base_checkpoint_id after first dispatch");
        let checkpoints = engine.list_checkpoints(&proj.id, 10).unwrap();
        assert!(checkpoints.iter().any(|cp| cp.id == first_cp_id));

        let second = ts
            .invoke(
                "studio_assign_worker",
                &json!({
                    "change_request_id": cr_id,
                    "subtask_id": "st-2",
                    "approved_by_operator": true
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(second, ToolOutput::Text(_)));

        let (cr_after_second, _) = engine.get_change_request_detail(&proj.id, cr_id).unwrap();
        assert_eq!(
            cr_after_second.base_checkpoint_id.as_deref(),
            Some(first_cp_id.as_str())
        );
    }

    #[tokio::test]
    async fn studio_inspect_3d_and_generate_media_fallback() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("media-proj");
        std::fs::create_dir_all(proj_dir.join("assets/models")).unwrap();
        let total_len: u32 = 64;
        let json_body = br#"{"asset":{"version":"2.0"}}"#;
        let chunk_len = total_len - 20;
        let mut glb = Vec::with_capacity(total_len as usize);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&total_len.to_le_bytes());
        glb.extend_from_slice(&chunk_len.to_le_bytes());
        glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
        glb.extend_from_slice(json_body);
        glb.resize(total_len as usize, 0x20);
        std::fs::write(proj_dir.join("assets/models/cube.glb"), glb).unwrap();

        let store = meerai_store::Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            crate::StudioEngineConfig {
                config_dir: None,
                data_dir: Some(tmp.path().join("data")),
            },
            store,
            std::sync::Arc::new(DummyOpener),
            meerai_host::SessionRegistry::new(),
            std::sync::Arc::new(meerai_common::secrets::MemorySecretStore::new()),
        )
        .unwrap();
        let project = engine
            .create_project(crate::CreateStudioProjectInput {
                name: "Media".to_string(),
                root_path: proj_dir,
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let ts = StudioToolset::new(engine, project.id);

        let inspect = ts
            .invoke(
                "studio_inspect_3d",
                &json!({ "rel_path": "assets/models/cube.glb" }).to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(inspect, ToolOutput::Text(ref s) if s.contains("mesh")));

        let gen_out = ts
            .invoke(
                "studio_generate_media",
                &json!({
                    "modality": "image",
                    "prompt": "sci-fi crate icon"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(
            gen_out,
            ToolOutput::Text(ref s)
                if s.contains("procedural") || s.contains("not configured") || s.contains("configured")
        ));
    }

    #[tokio::test]
    async fn readonly_toolset_allows_review_pins_and_snapshots_only() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "QA Review".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let ro = StudioToolset::new(engine.clone(), &proj.id).with_read_only(true);
        assert!(ro.contain("studio_create_review"));
        assert!(ro.contain("studio_diff_change_request"));
        assert!(ro.contain("studio_submit_cr_review"));
        assert!(ro.contain("studio_list_snapshots"));
        assert!(!ro.contain("studio_apply_codegen"));
        assert!(!ro.contain("studio_capture_turntable"));

        engine
            .store()
            .studio()
            .upsert_asset(meerai_store::UpsertStudioAsset {
                id: "asset-qa".to_string(),
                project_id: proj.id.clone(),
                rel_path: "assets/models/hero.glb".to_string(),
                kind: meerai_store::StudioAssetKind::Model3d,
                content_sha256: "qa-sha".to_string(),
                size_bytes: 12,
                metadata_json: "{}".to_string(),
                diagnostics_json: "[]".to_string(),
                thumbnail_rel_path: None,
                parse_state: meerai_store::StudioParseState::Ok,
            })
            .unwrap();

        let created = ro
            .invoke(
                "studio_create_review",
                &json!({
                    "asset_id": "asset-qa",
                    "title": "Check shadow acne",
                    "severity": "major",
                    "anchor_kind": "camera_3d",
                    "anchor_json": "{\"yaw\":45}"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(created, ToolOutput::Text(ref s) if s.contains("Check shadow acne")));

        let snaps = ro.invoke("studio_list_snapshots", "{}").await.unwrap();
        assert!(matches!(snaps, ToolOutput::Text(ref s) if s.contains("snapshots")));

        let denied_codegen = ro.invoke("studio_apply_codegen", "{}").await.unwrap();
        assert!(matches!(denied_codegen, ToolOutput::Fail(ref s) if s.contains("readonly")));

        let denied_turntable = ro
            .invoke(
                "studio_capture_turntable",
                &json!({
                    "scene_spec": {
                        "id": "hero",
                        "nodes": [{ "id": "body", "center": [0, 0, 0], "radius": 1.0, "color": [200, 100, 50] }]
                    }
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(denied_turntable, ToolOutput::Fail(ref s) if s.contains("readonly")));
    }

    #[tokio::test]
    async fn submit_cr_review_resolves_issue_key_and_normalizes_feedback() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Submit Review".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Dev]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let cr = engine
            .create_change_request(&proj.id, None, "Add login", "Need auth", vec![], None)
            .unwrap();
        let review_st = engine
            .create_cr_subtask(
                &proj.id,
                crate::board_store::NewStudioCrSubtask {
                    id: "sst_review_key".to_string(),
                    change_request_id: cr.id.clone(),
                    project_id: proj.id.clone(),
                    role_id: "critic-qa".to_string(),
                    title: "AI Review".to_string(),
                    prompt_text: "Check login".to_string(),
                    depends_on: Vec::new(),
                    status: crate::board_store::StudioSubtaskStatus::Running,
                    kind: crate::board_store::StudioSubtaskKind::Review,
                    sort_order: None,
                    job_id: None,
                    thread_id: None,
                    output_paths: Vec::new(),
                    handoff_note: None,
                },
            )
            .unwrap();
        let ro = StudioToolset::new(engine.clone(), &proj.id)
            .with_role_id("critic-qa")
            .with_read_only(true);
        let out = ro
            .invoke(
                "studio_submit_cr_review",
                &json!({
                    "change_request_id": cr.issue_key.to_ascii_lowercase(),
                    "verdict": "needs_changes",
                    "summary": "Missing CSRF check",
                    "feedback": [
                        { "file": "src/auth.rs", "line": 12, "message": "Verify origin header" },
                        "Add regression test"
                    ]
                })
                .to_string(),
            )
            .await
            .unwrap();
        match out {
            ToolOutput::Text(s) => {
                assert!(s.contains(&cr.id), "got {s}");
                assert!(s.contains("changes_requested"), "got {s}");
            }
            other => panic!("expected Text output, got {other:?}"),
        }
        let updated_st = engine
            .get_cr_subtask(&proj.id, &review_st.id)
            .unwrap()
            .unwrap();
        let outcome = updated_st.review_outcome.expect("review_outcome saved");
        assert_eq!(outcome.verdict, StudioReviewVerdict::ChangesRequested);
        assert_eq!(
            outcome.feedback,
            vec![
                "src/auth.rs:12: Verify origin header".to_string(),
                "Add regression test".to_string(),
            ]
        );
    }

    #[tokio::test]
    async fn capture_turntable_writes_six_snapshots_for_game_module() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Turntable".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let ts = StudioToolset::new(engine, &proj.id);
        assert!(ts.contain("studio_capture_turntable"));
        assert!(ts.contain("studio_list_snapshots"));

        let out = ts
            .invoke(
                "studio_capture_turntable",
                &json!({
                    "scene_spec": {
                        "id": "hero",
                        "nodes": [{ "id": "body", "center": [0, 0, 0], "radius": 1.0, "color": [120, 180, 240] }]
                    },
                    "width": 64,
                    "height": 64
                })
                .to_string(),
            )
            .await
            .unwrap();
        let val: Value = match out {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        assert_eq!(val["snapshots"].as_array().unwrap().len(), 6);

        let listed = ts.invoke("studio_list_snapshots", "{}").await.unwrap();
        let listed_val: Value = match listed {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        assert_eq!(listed_val["snapshots"].as_array().unwrap().len(), 6);
        let renders_dir = dir.path().join("studio/renders");
        let png_count = std::fs::read_dir(&renders_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("png"))
            .count();
        assert_eq!(png_count, 6);
    }

    #[tokio::test]
    async fn validate_shader_runs_in_readonly_mode_for_wgsl_glsl_and_vfx() {
        let dir = tempfile::tempdir().unwrap();
        let vfx_dir = dir.path().join("assets/vfx");
        std::fs::create_dir_all(&vfx_dir).unwrap();
        std::fs::write(
            vfx_dir.join("glow.wgsl"),
            "@fragment\nfn main() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }\n",
        )
        .unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Shaders".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let ro = StudioToolset::new(engine, &proj.id).with_read_only(true);
        assert!(ro.contain("studio_validate_shader"));

        let wgsl_ok = ro
            .invoke(
                "studio_validate_shader",
                &json!({ "rel_path": "assets/vfx/glow.wgsl" }).to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(wgsl_ok, ToolOutput::Text(ref s) if s.contains("\"valid\":true")));

        let wgsl_bad = ro
            .invoke(
                "studio_validate_shader",
                &json!({
                    "kind": "wgsl",
                    "source": "@fragment fn main() -> @location(0) vec4<f32> { return 1.0; }"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(wgsl_bad, ToolOutput::Text(ref s) if s.contains("\"valid\":false")));

        let glsl_ok = ro
            .invoke(
                "studio_validate_shader",
                &json!({
                    "kind": "glsl",
                    "stage": "fragment",
                    "source": "#version 450\nlayout(location=0) out vec4 c;\nvoid main(){ c = vec4(1.0); }\n"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(glsl_ok, ToolOutput::Text(ref s) if s.contains("\"valid\":true")));

        let vfx_bad = ro
            .invoke(
                "studio_validate_shader",
                &json!({
                    "kind": "vfx",
                    "source": "{\"id\":\"x\",\"flipbook\":{\"cols\":0,\"rows\":2,\"fps\":24,\"frame_px\":128}}"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(vfx_bad, ToolOutput::Text(ref s) if s.contains("\"valid\":false")));
    }

    #[tokio::test]
    async fn migrate_project_tool_respects_readonly_and_applies_safely() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "MigrateTool".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        std::fs::write(
            dir.path().join("studio.jsonc"),
            r#"{"project_name":"MigrateTool","studio_kind":"game","modules":["game"],"target_runtime":"ts_threejs"}"#,
        )
        .unwrap();

        let ro = StudioToolset::new(engine.clone(), &proj.id).with_read_only(true);
        assert!(!ro.contain("studio_migrate_project"));
        let denied = ro
            .invoke("studio_migrate_project", r#"{"apply":true}"#)
            .await
            .unwrap();
        assert!(matches!(denied, ToolOutput::Fail(ref s) if s.contains("readonly")));

        let rw = StudioToolset::new(engine, &proj.id);
        let dry = rw
            .invoke("studio_migrate_project", r#"{"apply":false}"#)
            .await
            .unwrap();
        assert!(matches!(dry, ToolOutput::Text(ref s) if s.contains("\"dry_run\":true")));

        let applied = rw
            .invoke("studio_migrate_project", r#"{"apply":true}"#)
            .await
            .unwrap();
        assert!(matches!(applied, ToolOutput::Text(ref s) if s.contains("\"up_to_date\":true")));
    }

    #[tokio::test]
    async fn browser_probe_tool_allows_readonly_and_rejects_writes_and_remote_urls() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "ProbeTool".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let ro = StudioToolset::new(engine, &proj.id).with_read_only(true);
        assert!(ro.contain("studio_browser_probe"));

        let deny_save = ro
            .invoke(
                "studio_browser_probe",
                r#"{"url":"http://127.0.0.1:5173/","save_snapshots":true}"#,
            )
            .await
            .unwrap();
        assert!(matches!(deny_save, ToolOutput::Fail(ref s) if s.contains("readonly")));

        let deny_remote = ro
            .invoke("studio_browser_probe", r#"{"url":"https://example.com/"}"#)
            .await
            .unwrap();
        assert!(matches!(deny_remote, ToolOutput::Fail(ref s) if s.contains("loopback")));
    }

    #[tokio::test]
    async fn list_binaries_and_request_permission_tools_work_and_respect_readonly() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "PermTool".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let rw = StudioToolset::new(engine.clone(), &proj.id).with_role_id("product-manager");
        assert!(rw.contain("studio_list_binaries"));
        assert!(rw.contain("studio_request_permission"));

        let listed = rw.invoke("studio_list_binaries", "{}").await.unwrap();
        assert!(
            matches!(listed, ToolOutput::Text(ref s) if s.contains("\"bun\"") && s.contains("\"uv\""))
        );

        let requested = rw
            .invoke(
                "studio_request_permission",
                r#"{"kind":"network","target":"registry.npmjs.org","reason":"install deps"}"#,
            )
            .await
            .unwrap();
        assert!(
            matches!(requested, ToolOutput::Text(ref s) if s.contains("product-manager") && s.contains("pending"))
        );

        let ro = StudioToolset::new(engine, &proj.id).with_read_only(true);
        assert!(ro.contain("studio_list_binaries"));
        assert!(!ro.contain("studio_request_permission"));
        let denied = ro
            .invoke(
                "studio_request_permission",
                r#"{"kind":"binary","target":"bun","reason":"readonly test"}"#,
            )
            .await
            .unwrap();
        assert!(matches!(denied, ToolOutput::Fail(ref s) if s.contains("readonly")));
    }

    #[tokio::test]
    async fn workers_and_managers_can_assign_tickets_and_reassign_subtasks_with_history() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "AssignFlow".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let pm = StudioToolset::new(engine.clone(), &proj.id).with_role_id("product-manager");
        let plan_out = pm
            .invoke(
                "studio_plan_change_request",
                &json!({
                    "title": "Combat audio",
                    "brief": "Add SFX and hit reactions",
                    "priority": "high",
                    "assignee": "gameplay-coder",
                    "subtasks": [
                        { "id": "st-1", "title": "Wire hooks", "prompt_text": "Hook audio events" },
                        { "id": "st-2", "role_id": "artist-2d", "title": "Hit flash", "prompt_text": "Draw flash" }
                    ]
                })
                .to_string(),
            )
            .await
            .unwrap();
        let plan_json: Value = match plan_out {
            ToolOutput::Text(s) => serde_json::from_str(&s).unwrap(),
            other => panic!("unexpected: {other:?}"),
        };
        let cr_id = plan_json["changeRequest"]["id"].as_str().unwrap();
        let subtasks = plan_json["subtasks"].as_array().unwrap();
        assert_eq!(subtasks[0]["role_id"].as_str(), Some("gameplay-coder"));
        assert_eq!(subtasks[1]["role_id"].as_str(), Some("artist-2d"));

        let worker = StudioToolset::new(engine.clone(), &proj.id).with_role_id("gameplay-coder");
        let updated_cr = worker
            .invoke(
                "studio_update_change_request",
                &json!({
                    "change_request_id": cr_id,
                    "assignee": "artist-3d",
                    "priority": "urgent"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(updated_cr, ToolOutput::Text(_)));

        let updated_st = worker
            .invoke(
                "studio_update_subtask",
                &json!({
                    "change_request_id": cr_id,
                    "subtask_id": "st-1",
                    "role_id": "audio-designer"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(updated_st, ToolOutput::Text(_)));

        let (cr, loaded_subtasks) = engine.get_change_request_detail(&proj.id, cr_id).unwrap();
        assert_eq!(cr.origin, StudioTicketOrigin::ProductManager);
        assert_eq!(cr.assignee.as_deref(), Some("artist-3d"));
        assert_eq!(cr.priority, StudioIssuePriority::Urgent);
        let st1 = loaded_subtasks.iter().find(|s| s.id == "st-1").unwrap();
        assert_eq!(st1.role_id, "audio-designer");
        assert!(
            cr.history
                .iter()
                .any(|h| h.actor == "gameplay-coder" && h.kind == "agent")
        );
        assert!(
            cr.history
                .iter()
                .any(|h| h.actor == "gameplay-coder" && h.kind == "priority")
        );
        assert!(
            cr.history
                .iter()
                .any(|h| h.actor == "gameplay-coder" && h.kind == "subtask_updated")
        );

        let ro = StudioToolset::new(engine, &proj.id).with_read_only(true);
        assert!(!ro.contain("studio_update_subtask"));
        let denied = ro
            .invoke(
                "studio_update_subtask",
                &json!({
                    "change_request_id": cr_id,
                    "subtask_id": "st-1",
                    "role_id": "dev"
                })
                .to_string(),
            )
            .await
            .unwrap();
        assert!(matches!(denied, ToolOutput::Fail(ref s) if s.contains("readonly")));
    }
}
