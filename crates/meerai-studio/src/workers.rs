use std::fs;
use std::path::PathBuf;

use meerai_core::prompt;
use meerai_store::{
    NewStudioGenerationJob, StudioApprovalMode, StudioAssetEdge, StudioAssetKind,
    StudioEdgeRelation, StudioGenerationJob, StudioGenerationJobPatch, StudioJobKind,
    StudioJobStatus, StudioParseState, StudioToolProfile, UpsertStudioAsset,
    UpsertStudioWorkerConfig,
};
use meerai_studio_core::kernel::{
    STUDIO_CONSTITUTION_REL_PATH, StudioModuleId, find_mcp_preset, find_worker_role, is_editor_mcp,
    roles_for_modules, sha256_hex,
};
use serde::{Deserialize, Serialize};

use crate::engine::{StudioEngine, StudioEvent, module_to_id};
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioConstitutionDocument {
    pub project_id: String,
    pub rel_path: String,
    pub content: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioWorkerView {
    pub project_id: String,
    pub role_id: String,
    pub label: String,
    pub discipline_group: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mcp_servers: Vec<String>,
    pub tool_profile: StudioToolProfile,
    pub approval_mode: StudioApprovalMode,
    pub max_cost_usd: Option<f64>,
    pub spent_usd: f64,
    pub updated_at_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateStudioWorkerInput {
    pub provider: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mcp_servers: Vec<String>,
    pub tool_profile: StudioToolProfile,
    pub approval_mode: StudioApprovalMode,
    pub max_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DispatchWorkerInput {
    pub role_id: String,
    pub job_kind: StudioJobKind,
    pub mcp_server: Option<String>,
    pub mcp_tool: Option<String>,
    pub prompt_text: String,
    pub seed: Option<String>,
    pub source_rel_path: Option<String>,
    pub output_rel_path: Option<String>,
    pub estimated_cost_usd: Option<f64>,
    pub approved_by_operator: bool,
}

impl StudioEngine {
    pub fn read_constitution(
        &self,
        project_id: &str,
    ) -> Result<StudioConstitutionDocument, StudioError> {
        let project = self.get_project(project_id)?;
        let path = PathBuf::from(&project.root_path).join(STUDIO_CONSTITUTION_REL_PATH);
        let content = if path.is_file() {
            fs::read_to_string(&path)?
        } else {
            String::new()
        };
        let sha256 = sha256_hex(content.as_bytes());
        Ok(StudioConstitutionDocument {
            project_id: project.id,
            rel_path: STUDIO_CONSTITUTION_REL_PATH.to_string(),
            content,
            sha256,
        })
    }

    pub fn update_constitution(
        &self,
        project_id: &str,
        content: &str,
        base_sha256: Option<&str>,
    ) -> Result<StudioConstitutionDocument, StudioError> {
        let project = self.get_project(project_id)?;
        let path = PathBuf::from(&project.root_path).join(STUDIO_CONSTITUTION_REL_PATH);
        let current_sha = if path.is_file() {
            Some(sha256_hex(&fs::read(&path)?))
        } else {
            None
        };
        if let Some(expected) = base_sha256
            && current_sha.as_deref() != Some(expected)
        {
            return Err(StudioError::Conflict(
                "constitution changed on disk (base_sha256 mismatch)".to_string(),
            ));
        }
        write_file_atomic(&path, content.as_bytes())?;
        let sha256 = sha256_hex(content.as_bytes());
        self.emit(StudioEvent::ProjectUpdated {
            project_id: project.id.clone(),
        });
        Ok(StudioConstitutionDocument {
            project_id: project.id,
            rel_path: STUDIO_CONSTITUTION_REL_PATH.to_string(),
            content: content.to_string(),
            sha256,
        })
    }

    pub fn resolve_role_prompt(
        &self,
        project_id: &str,
        role_id: &str,
    ) -> Result<String, StudioError> {
        validate_role_id(role_id)?;
        let project = self.get_project(project_id)?;
        let mut parts = vec![base_role_instruction(role_id).to_string()];

        let constitution = self.read_constitution(project_id)?;
        if !constitution.content.trim().is_empty() {
            parts.push(constitution.content.trim().to_string());
        }

        let root = fs::canonicalize(&project.root_path)?;
        let override_path = root
            .join(".meerai/studio/prompts")
            .join(format!("{role_id}.md"));
        if override_path.is_file() {
            let canonical_override = fs::canonicalize(&override_path)?;
            if !canonical_override.starts_with(&root) {
                return Err(StudioError::InvalidInput(
                    "role prompt override escapes project root".to_string(),
                ));
            }
            let text = fs::read_to_string(&canonical_override)?;
            if !text.trim().is_empty() {
                parts.push(text.trim().to_string());
            }
        }
        Ok(parts.join("\n\n"))
    }

    pub fn list_workers(&self, project_id: &str) -> Result<Vec<StudioWorkerView>, StudioError> {
        let project = self.get_project(project_id)?;
        let module_ids: Vec<StudioModuleId> =
            project.modules.iter().copied().map(module_to_id).collect();
        let saved = self.store().studio().list_worker_configs(project_id)?;
        let specs = roles_for_modules(&module_ids);
        let mut out = Vec::with_capacity(specs.len());
        for spec in specs {
            let cfg = saved.iter().find(|item| item.role_id == spec.role_id);
            let spent_usd = self
                .store()
                .studio()
                .sum_role_cost_usd(project_id, &spec.role_id)?;
            let default_profile = StudioToolProfile::parse(&spec.default_tool_profile)
                .unwrap_or(StudioToolProfile::Creative);
            let default_approval = StudioApprovalMode::parse(&spec.default_approval_mode)
                .unwrap_or(StudioApprovalMode::Ask);
            out.push(StudioWorkerView {
                project_id: project.id.clone(),
                role_id: spec.role_id,
                label: spec.label,
                discipline_group: spec.discipline_group,
                provider: cfg.and_then(|c| c.provider.clone()),
                model: cfg.and_then(|c| c.model.clone()),
                effort: cfg.and_then(|c| c.effort.clone()),
                mcp_servers: cfg
                    .map(|c| c.mcp_servers.clone())
                    .unwrap_or(spec.default_mcps),
                tool_profile: cfg.map(|c| c.tool_profile).unwrap_or(default_profile),
                approval_mode: cfg.map(|c| c.approval_mode).unwrap_or(default_approval),
                max_cost_usd: cfg
                    .and_then(|c| c.max_cost_usd)
                    .or(Some(spec.default_max_cost_usd)),
                spent_usd,
                updated_at_ms: cfg.map(|c| c.updated_at_ms),
            });
        }
        Ok(out)
    }

    pub fn upsert_worker_config(
        &self,
        project_id: &str,
        role_id: &str,
        input: UpdateStudioWorkerInput,
    ) -> Result<StudioWorkerView, StudioError> {
        validate_role_id(role_id)?;
        let spec = find_worker_role(role_id)
            .ok_or_else(|| StudioError::InvalidInput(format!("unknown worker role '{role_id}'")))?;
        if let Some(cap) = input.max_cost_usd
            && cap < 0.0
        {
            return Err(StudioError::InvalidInput(
                "max_cost_usd must be non-negative".to_string(),
            ));
        }
        let saved = self
            .store()
            .studio()
            .upsert_worker_config(UpsertStudioWorkerConfig {
                project_id: project_id.to_string(),
                role_id: spec.role_id.clone(),
                provider: input.provider,
                model: input.model,
                effort: input.effort,
                mcp_servers: input.mcp_servers,
                tool_profile: input.tool_profile,
                approval_mode: input.approval_mode,
                max_cost_usd: input.max_cost_usd,
            })?;
        let spent_usd = self
            .store()
            .studio()
            .sum_role_cost_usd(project_id, &spec.role_id)?;
        self.emit(StudioEvent::WorkerConfigUpdated {
            project_id: project_id.to_string(),
            role_id: spec.role_id.clone(),
        });
        Ok(StudioWorkerView {
            project_id: saved.project_id,
            role_id: saved.role_id,
            label: spec.label,
            discipline_group: spec.discipline_group,
            provider: saved.provider,
            model: saved.model,
            effort: saved.effort,
            mcp_servers: saved.mcp_servers,
            tool_profile: saved.tool_profile,
            approval_mode: saved.approval_mode,
            max_cost_usd: saved.max_cost_usd,
            spent_usd,
            updated_at_ms: Some(saved.updated_at_ms),
        })
    }

    pub fn estimate_dispatch_cost(
        &self,
        mcp_server: Option<&str>,
        requested_cost_usd: Option<f64>,
    ) -> f64 {
        if let Some(explicit) = requested_cost_usd {
            return explicit.max(0.0);
        }
        mcp_server
            .and_then(find_mcp_preset)
            .map(|preset| preset.estimated_unit_cost_usd)
            .unwrap_or(0.0)
    }

    pub fn dispatch_worker(
        &self,
        project_id: &str,
        input: DispatchWorkerInput,
    ) -> Result<StudioGenerationJob, StudioError> {
        validate_role_id(&input.role_id)?;
        let prompt_text = input.prompt_text.trim().to_string();
        if prompt_text.is_empty() {
            return Err(StudioError::InvalidInput(
                "prompt_text must not be empty".to_string(),
            ));
        }
        let spec = find_worker_role(&input.role_id).ok_or_else(|| {
            StudioError::InvalidInput(format!("unknown worker role '{}'", input.role_id))
        })?;
        let project = self.get_project(project_id)?;
        let saved = self
            .store()
            .studio()
            .get_worker_config(project_id, &spec.role_id)?;
        let approval_mode = saved.as_ref().map(|c| c.approval_mode).unwrap_or_else(|| {
            StudioApprovalMode::parse(&spec.default_approval_mode)
                .unwrap_or(StudioApprovalMode::Ask)
        });
        let max_cost_usd = saved
            .as_ref()
            .and_then(|c| c.max_cost_usd)
            .or(Some(spec.default_max_cost_usd));
        let prior_spend = self
            .store()
            .studio()
            .sum_role_cost_usd(project_id, &spec.role_id)?;
        let estimated_cost =
            self.estimate_dispatch_cost(input.mcp_server.as_deref(), input.estimated_cost_usd);

        if let Some(server) = input.mcp_server.as_deref()
            && is_editor_mcp(server)
            && approval_mode != StudioApprovalMode::Auto
            && !input.approved_by_operator
        {
            return Err(StudioError::ApprovalRequired(format!(
                "editor MCP '{server}' requires explicit approval"
            )));
        }

        if let Some(cap) = max_cost_usd
            && prior_spend + estimated_cost > cap + 1e-9
        {
            return Err(StudioError::BudgetExceeded(format!(
                "role '{}' spend ({:.4}) + estimate ({:.4}) exceeds max_cost_usd ({:.4})",
                spec.role_id, prior_spend, estimated_cost, cap
            )));
        }

        let source_asset_id = match input.source_rel_path.as_deref() {
            Some(rel) if !rel.trim().is_empty() => {
                Some(self.ensure_placeholder_asset(&project.id, rel.trim())?)
            }
            _ => None,
        };
        let output_asset_id = match input.output_rel_path.as_deref() {
            Some(rel) if !rel.trim().is_empty() => {
                Some(self.ensure_placeholder_asset(&project.id, rel.trim())?)
            }
            _ => None,
        };

        let params_json = serde_json::json!({
            "provider": saved.as_ref().and_then(|c| c.provider.as_deref()),
            "model": saved.as_ref().and_then(|c| c.model.as_deref()),
            "effort": saved.as_ref().and_then(|c| c.effort.as_deref()),
            "approved_by_operator": input.approved_by_operator,
        })
        .to_string();

        let job = self.store().studio().create_job(NewStudioGenerationJob {
            id: new_job_id()?,
            project_id: project.id.clone(),
            job_kind: input.job_kind,
            worker_role: spec.role_id,
            mcp_server: input.mcp_server,
            mcp_tool: input.mcp_tool,
            status: StudioJobStatus::Queued,
            prompt_text,
            params_json,
            seed: input.seed,
            source_asset_id: source_asset_id.clone(),
            output_asset_id: output_asset_id.clone(),
            cost_usd: Some(estimated_cost),
        })?;

        if let (Some(src_id), Some(out_id), Some(out_rel)) =
            (source_asset_id, output_asset_id, input.output_rel_path)
        {
            self.store().studio().upsert_edge(StudioAssetEdge {
                project_id: project.id,
                from_asset_id: src_id,
                to_rel_path: out_rel,
                to_asset_id: Some(out_id),
                relation: StudioEdgeRelation::ConceptOf,
            })?;
        }

        self.emit(StudioEvent::JobUpdated {
            project_id: job.project_id.clone(),
            job_id: job.id.clone(),
            status: job.status.as_str().to_string(),
        });
        Ok(job)
    }

    pub fn list_jobs(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<StudioGenerationJob>, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(self.store().studio().list_jobs(project_id, limit)?)
    }

    pub fn cancel_job(
        &self,
        project_id: &str,
        job_id: &str,
    ) -> Result<StudioGenerationJob, StudioError> {
        let existing = self
            .store()
            .studio()
            .get_job(job_id)?
            .filter(|j| j.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio job '{job_id}'")))?;
        if matches!(
            existing.status,
            StudioJobStatus::Completed | StudioJobStatus::Cancelled | StudioJobStatus::Failed
        ) {
            return Err(StudioError::Conflict(format!(
                "job '{job_id}' is already {}",
                existing.status.as_str()
            )));
        }
        let now = meerai_core::env::now_millis() as i64;
        let updated = self
            .store()
            .studio()
            .update_job(
                job_id,
                StudioGenerationJobPatch {
                    status: Some(StudioJobStatus::Cancelled),
                    completed_at_ms: Some(Some(now)),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("studio job '{job_id}'")))?;
        self.emit(StudioEvent::JobUpdated {
            project_id: updated.project_id.clone(),
            job_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }

    fn ensure_placeholder_asset(
        &self,
        project_id: &str,
        rel_path: &str,
    ) -> Result<String, StudioError> {
        if let Some(existing) = self
            .store()
            .studio()
            .get_asset_by_path(project_id, rel_path)?
        {
            return Ok(existing.id);
        }
        let id = new_asset_id()?;
        let kind = infer_asset_kind(rel_path);
        let record = self.store().studio().upsert_asset(UpsertStudioAsset {
            id,
            project_id: project_id.to_string(),
            rel_path: rel_path.to_string(),
            kind,
            content_sha256: sha256_hex(rel_path.as_bytes()),
            size_bytes: 0,
            metadata_json: "{}".to_string(),
            diagnostics_json: "[]".to_string(),
            thumbnail_rel_path: None,
            parse_state: StudioParseState::Ok,
        })?;
        Ok(record.id)
    }
}

fn validate_role_id(role_id: &str) -> Result<(), StudioError> {
    let trimmed = role_id.trim();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
    {
        return Err(StudioError::InvalidInput(format!(
            "invalid role_id '{role_id}'"
        )));
    }
    Ok(())
}

fn base_role_instruction(role_id: &str) -> &'static str {
    match role_id {
        "director" => prompt::STUDIO_DIRECTOR_INSTRUCTIONS,
        "critic-qa" => prompt::STUDIO_CRITIC_QA_INSTRUCTIONS,
        "storyteller" | "artist-2d" | "artist-3d" | "tech-artist-3d" | "animator" | "gfx-vfx"
        | "audio-designer" | "level-designer" | "ui-designer" | "physics-engineer"
        | "gameplay-coder" => prompt::STUDIO_GAME_SPECIALIST_INSTRUCTIONS,
        "screenwriter" | "storyboard-artist" | "video-director" | "video-editor"
        | "motion-designer" | "colorist" => prompt::STUDIO_VIDEO_SPECIALIST_INSTRUCTIONS,
        "composer" | "foley-artist" | "voice-director" | "mixing-engineer" | "podcast-editor" => {
            prompt::STUDIO_AUDIO_SPECIALIST_INSTRUCTIONS
        }
        "brand-strategist"
        | "ui-ux-designer"
        | "illustrator"
        | "icon-smith"
        | "accessibility-auditor"
        | "design-coder" => prompt::STUDIO_DESIGN_SPECIALIST_INSTRUCTIONS,
        "prompt-architect" | "eval-engineer" | "workflow-builder" | "mcp-engineer"
        | "red-teamer" => prompt::STUDIO_AI_DEV_SPECIALIST_INSTRUCTIONS,
        _ => prompt::STUDIO_EXTENDED_SPECIALIST_INSTRUCTIONS,
    }
}

fn infer_asset_kind(rel_path: &str) -> StudioAssetKind {
    let lower = rel_path.to_ascii_lowercase();
    if lower.contains("concept") {
        StudioAssetKind::Concept
    } else if lower.ends_with(".glb") || lower.ends_with(".gltf") {
        StudioAssetKind::Model3d
    } else if lower.ends_with(".wav") || lower.ends_with(".ogg") || lower.ends_with(".mp3") {
        StudioAssetKind::Audio
    } else if lower.ends_with(".mp4") || lower.ends_with(".webm") {
        StudioAssetKind::VideoClip
    } else {
        StudioAssetKind::Texture
    }
}

fn new_job_id() -> Result<String, StudioError> {
    let mut bytes = [0u8; 10];
    getrandom::fill(&mut bytes).map_err(|err| StudioError::Internal(err.to_string()))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("sjob_{hex}"))
}

fn new_asset_id() -> Result<String, StudioError> {
    let mut bytes = [0u8; 10];
    getrandom::fill(&mut bytes).map_err(|err| StudioError::Internal(err.to_string()))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("sast_{hex}"))
}
