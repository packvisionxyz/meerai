use std::path::{Path, PathBuf};

use meerai_host::checkpoints::CheckpointDiffEntry;
use meerai_store::StudioGenerationJob;
use serde::{Deserialize, Serialize};

use crate::board_store::{
    NewStudioChangeRequest, NewStudioCrSubtask, NewStudioMilestone, StudioBoardColumn,
    StudioChangeRequest, StudioChangeRequestPatch, StudioChangeRequestStatus, StudioCrSubtask,
    StudioCrSubtaskPatch, StudioExecutionMode, StudioIssuePriority, StudioMilestone,
    StudioMilestonePatch, StudioMilestoneStatus, StudioSubtaskKind, StudioSubtaskStatus,
    StudioTicketOrigin,
};
use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioCrResumeReport {
    pub resumed_in_progress: Vec<String>,
    pub resumed_reviews: Vec<String>,
    pub started_reviews: Vec<String>,
    pub auto_applied: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCrDiff {
    pub change_request_id: String,
    pub execution_mode: String,
    pub worktree_path: Option<String>,
    pub files_changed: usize,
    pub files: Vec<CheckpointDiffEntry>,
    pub patch: Option<String>,
    pub patch_truncated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioCrScheduleMode {
    Auto,
    Parallel,
    Queue,
}

impl StudioCrScheduleMode {
    pub fn parse(raw: &str) -> Result<Self, StudioError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "parallel" | "now" => Ok(Self::Parallel),
            "queue" | "after_current" | "sequential" => Ok(Self::Queue),
            other => Err(StudioError::InvalidInput(format!(
                "invalid schedule mode '{other}'; expected auto, parallel, or queue"
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCrScheduleOutcome {
    pub change_request: StudioChangeRequest,
    pub decision: String,
    pub decided_by: String,
    pub reason: String,
}

fn parse_schedule_decision(raw: &str) -> Option<(bool, String)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(str::trim)
        .and_then(|s| s.strip_suffix("```").map(str::trim))
        .unwrap_or(trimmed);
    let json_slice = if let (Some(start), Some(end)) = (stripped.find('{'), stripped.rfind('}')) {
        &stripped[start..=end]
    } else {
        stripped
    };
    let val = serde_json::from_str::<serde_json::Value>(json_slice).ok()?;
    let action = val
        .get("action")
        .and_then(|v| v.as_str())?
        .trim()
        .to_ascii_lowercase();
    let reason = val
        .get("reason")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    match action.as_str() {
        "parallel" => Some((true, reason)),
        "queue" => Some((false, reason)),
        _ => None,
    }
}

fn new_prefixed_id(prefix: &str) -> Result<String, StudioError> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|err| StudioError::Internal(err.to_string()))?;
    let mut hex = String::with_capacity(prefix.len() + 1 + 16);
    hex.push_str(prefix);
    hex.push('_');
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

fn is_git_repo(root: &Path) -> bool {
    meerai_host::is_git_repo(root)
}

impl StudioEngine {
    fn resolve_worktree_data_dir(&self, root: &Path) -> PathBuf {
        self.data_dir()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| root.join(".meerai").join("studio-data"))
    }

    pub fn list_milestones(&self, project_id: &str) -> Result<Vec<StudioMilestone>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_list_milestones(project_id)
    }

    pub fn create_milestone(
        &self,
        project_id: &str,
        title: &str,
        description: &str,
        sort_order: i64,
        target_date: Option<String>,
    ) -> Result<StudioMilestone, StudioError> {
        let _ = self.get_project(project_id)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "milestone title must not be empty".to_string(),
            ));
        }
        let milestone = self.store_create_milestone(NewStudioMilestone {
            id: new_prefixed_id("sms")?,
            project_id: project_id.to_string(),
            title: title.to_string(),
            description: description.trim().to_string(),
            status: StudioMilestoneStatus::Planned,
            sort_order,
            target_date: target_date.and_then(|d| {
                let t = d.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
        })?;
        self.emit(StudioEvent::MilestoneUpdated {
            project_id: project_id.to_string(),
            milestone_id: milestone.id.clone(),
            status: milestone.status.as_str().to_string(),
        });
        Ok(milestone)
    }

    pub fn update_milestone(
        &self,
        project_id: &str,
        milestone_id: &str,
        patch: StudioMilestonePatch,
    ) -> Result<StudioMilestone, StudioError> {
        let _ = self.get_project(project_id)?;
        let updated = self
            .store_update_milestone(project_id, milestone_id, patch)?
            .ok_or_else(|| StudioError::NotFound(format!("milestone '{milestone_id}'")))?;
        self.emit(StudioEvent::MilestoneUpdated {
            project_id: project_id.to_string(),
            milestone_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }

    pub fn delete_milestone(
        &self,
        project_id: &str,
        milestone_id: &str,
    ) -> Result<bool, StudioError> {
        let _ = self.get_project(project_id)?;
        let deleted = self.store_delete_milestone(project_id, milestone_id)?;
        if deleted {
            self.emit(StudioEvent::MilestoneUpdated {
                project_id: project_id.to_string(),
                milestone_id: milestone_id.to_string(),
                status: "deleted".to_string(),
            });
        }
        Ok(deleted)
    }

    pub fn list_change_requests(
        &self,
        project_id: &str,
        milestone_id: Option<&str>,
        status: Option<StudioChangeRequestStatus>,
    ) -> Result<Vec<StudioChangeRequest>, StudioError> {
        let _ = self.get_project(project_id)?;
        let mut items = self.store_list_change_requests(project_id, status)?;
        if let Some(mid) = milestone_id.map(str::trim).filter(|s| !s.is_empty()) {
            items.retain(|cr| cr.milestone_id.as_deref() == Some(mid));
        }
        Ok(items)
    }

    pub fn list_board_columns(
        &self,
        project_id: &str,
    ) -> Result<Vec<StudioBoardColumn>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_list_board_columns(project_id)
    }

    pub fn create_board_column(
        &self,
        project_id: &str,
        label: &str,
    ) -> Result<StudioBoardColumn, StudioError> {
        let _ = self.get_project(project_id)?;
        let label = label.trim();
        if label.is_empty() {
            return Err(StudioError::InvalidInput(
                "column label must not be empty".to_string(),
            ));
        }
        let col = self.store_create_board_column(project_id, label)?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: col.id.clone(),
            status: "column_created".to_string(),
        });
        Ok(col)
    }

    pub fn rename_board_column(
        &self,
        project_id: &str,
        column_id: &str,
        label: &str,
    ) -> Result<StudioBoardColumn, StudioError> {
        let _ = self.get_project(project_id)?;
        let label = label.trim();
        if label.is_empty() {
            return Err(StudioError::InvalidInput(
                "column label must not be empty".to_string(),
            ));
        }
        let col = self
            .store_rename_board_column(project_id, column_id, label)?
            .ok_or_else(|| StudioError::NotFound(format!("board column '{column_id}'")))?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: col.id.clone(),
            status: "column_renamed".to_string(),
        });
        Ok(col)
    }

    pub fn delete_board_column(
        &self,
        project_id: &str,
        column_id: &str,
    ) -> Result<bool, StudioError> {
        let _ = self.get_project(project_id)?;
        let deleted = self.store_delete_board_column(project_id, column_id)?;
        if deleted {
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: column_id.to_string(),
                status: "column_deleted".to_string(),
            });
        }
        Ok(deleted)
    }

    pub fn create_change_request(
        &self,
        project_id: &str,
        milestone_id: Option<String>,
        title: &str,
        brief: &str,
        acceptance_criteria: Vec<String>,
        execution_mode: Option<StudioExecutionMode>,
    ) -> Result<StudioChangeRequest, StudioError> {
        self.create_change_request_with_meta(
            project_id,
            milestone_id,
            title,
            brief,
            acceptance_criteria,
            execution_mode,
            None,
            None,
            None,
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_change_request_with_meta(
        &self,
        project_id: &str,
        milestone_id: Option<String>,
        title: &str,
        brief: &str,
        acceptance_criteria: Vec<String>,
        execution_mode: Option<StudioExecutionMode>,
        status: Option<StudioChangeRequestStatus>,
        priority: Option<StudioIssuePriority>,
        assignee: Option<String>,
        column_id: Option<String>,
        origin: Option<StudioTicketOrigin>,
    ) -> Result<StudioChangeRequest, StudioError> {
        let project = self.get_project(project_id)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "change request title must not be empty".to_string(),
            ));
        }
        if let Some(mid) = milestone_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let _ = self
                .store_get_milestone(project_id, mid)?
                .ok_or_else(|| StudioError::NotFound(format!("milestone '{mid}'")))?;
        }
        let root = PathBuf::from(&project.root_path);
        let resolved_mode = match execution_mode {
            Some(StudioExecutionMode::GitWorktree) if is_git_repo(&root) => {
                StudioExecutionMode::GitWorktree
            }
            _ => StudioExecutionMode::CheckpointDirect,
        };
        let cr = self.store_create_change_request(NewStudioChangeRequest {
            id: new_prefixed_id("scr")?,
            project_id: project_id.to_string(),
            milestone_id: milestone_id.and_then(|m| {
                let t = m.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
            title: title.to_string(),
            brief: brief.trim().to_string(),
            acceptance_criteria,
            status: status.unwrap_or(StudioChangeRequestStatus::Planned),
            priority: priority.unwrap_or(StudioIssuePriority::Medium),
            assignee: assignee.and_then(|a| {
                let t = a.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
            column_id: column_id.and_then(|c| {
                let t = c.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
            origin: origin.unwrap_or(StudioTicketOrigin::Operator),
            execution_mode: resolved_mode,
            worktree_path: None,
            base_checkpoint_id: None,
            head_checkpoint_id: None,
            thread_id: None,
            sort_order: None,
        })?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr.id.clone(),
            status: cr.status.as_str().to_string(),
        });
        Ok(cr)
    }

    pub fn add_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        title: &str,
        role_id: Option<&str>,
        prompt_text: Option<&str>,
        status: Option<StudioSubtaskStatus>,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "subtask title must not be empty".to_string(),
            ));
        }
        let resolved_role = role_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| cr.assignee.clone())
            .unwrap_or_else(|| "director".to_string());
        let st = self.create_cr_subtask(
            project_id,
            NewStudioCrSubtask {
                id: new_prefixed_id("sst")?,
                change_request_id: cr.id.clone(),
                project_id: project_id.to_string(),
                role_id: resolved_role,
                title: title.to_string(),
                prompt_text: prompt_text.unwrap_or("").trim().to_string(),
                depends_on: Vec::new(),
                status: status.unwrap_or(StudioSubtaskStatus::Pending),
                kind: StudioSubtaskKind::Implementation,
                sort_order: None,
                job_id: None,
                thread_id: None,
                output_paths: Vec::new(),
                handoff_note: None,
            },
        )?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr.id.clone(),
            status: cr.status.as_str().to_string(),
        });
        let updated_cr = self
            .store_get_change_request(project_id, cr_id)?
            .unwrap_or(cr);
        Ok((updated_cr, st))
    }

    pub fn patch_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        mut patch: StudioCrSubtaskPatch,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        if let Some(status) = patch.status {
            patch.completed_at_ms = Some(if status == StudioSubtaskStatus::Completed {
                Some(meerai_core::env::now_millis() as i64)
            } else {
                None
            });
        }
        let st = self
            .update_cr_subtask(project_id, subtask_id, patch)?
            .ok_or_else(|| StudioError::NotFound(format!("subtask '{subtask_id}'")))?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr.id.clone(),
            status: cr.status.as_str().to_string(),
        });
        let updated_cr = self
            .store_get_change_request(project_id, cr_id)?
            .unwrap_or(cr);
        Ok((updated_cr, st))
    }

    pub fn remove_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
    ) -> Result<bool, StudioError> {
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let deleted = self.delete_cr_subtask(project_id, subtask_id)?;
        if deleted {
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: cr.id.clone(),
                status: cr.status.as_str().to_string(),
            });
        }
        Ok(deleted)
    }

    pub fn move_cr_subtask(
        &self,
        project_id: &str,
        subtask_id: &str,
        target_cr_id: &str,
        target_index: usize,
    ) -> Result<(String, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (source_cr_id, st) =
            self.store_move_cr_subtask(project_id, subtask_id, target_cr_id, target_index)?;
        let target_status = self
            .store_get_change_request(project_id, target_cr_id)?
            .map(|c| c.status.as_str().to_string())
            .unwrap_or_else(|| "planned".to_string());
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: target_cr_id.to_string(),
            status: target_status,
        });
        if source_cr_id != target_cr_id {
            let source_status = self
                .store_get_change_request(project_id, &source_cr_id)?
                .map(|c| c.status.as_str().to_string())
                .unwrap_or_else(|| "planned".to_string());
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: source_cr_id.clone(),
                status: source_status,
            });
        }
        Ok((source_cr_id, st))
    }

    pub fn get_change_request_detail(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<(StudioChangeRequest, Vec<StudioCrSubtask>), StudioError> {
        let _ = self.get_project(project_id)?;
        let cr = self
            .store_get_change_request(project_id, cr_id)?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let subtasks = self.list_cr_subtasks(project_id, cr_id)?;
        Ok((cr, subtasks))
    }

    pub fn update_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        patch: StudioChangeRequestPatch,
    ) -> Result<StudioChangeRequest, StudioError> {
        let (prev, _) = self.get_change_request_detail(project_id, cr_id)?;
        let updated = self
            .store_update_change_request(project_id, cr_id, patch)?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        if prev.status != updated.status {
            self.append_cr_log(
                &updated.id,
                "info",
                "scheduler",
                format!(
                    "Status changed: {} -> {}",
                    prev.status.as_str(),
                    updated.status.as_str()
                ),
            );
        }
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        if prev.status == StudioChangeRequestStatus::InProgress
            && matches!(
                updated.status,
                StudioChangeRequestStatus::InReview
                    | StudioChangeRequestStatus::Applied
                    | StudioChangeRequestStatus::Cancelled
                    | StudioChangeRequestStatus::Planned
            )
        {
            self.try_start_next_queued_cr(project_id);
        }
        Ok(updated)
    }

    pub fn list_cr_jobs(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<Vec<StudioGenerationJob>, StudioError> {
        let (_, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        let subtask_job_ids: std::collections::HashSet<String> =
            subtasks.into_iter().filter_map(|s| s.job_id).collect();
        let all_jobs = self.store().studio().list_jobs(project_id, 200)?;
        let mut matched: Vec<StudioGenerationJob> = all_jobs
            .into_iter()
            .filter(|job| {
                if subtask_job_ids.contains(&job.id) {
                    return true;
                }
                serde_json::from_str::<serde_json::Value>(&job.params_json)
                    .ok()
                    .and_then(|v| {
                        v.get("changeRequestId")
                            .and_then(|id| id.as_str())
                            .map(|id| id == cr_id)
                    })
                    .unwrap_or(false)
            })
            .collect();
        matched.sort_by_key(|j| (j.created_at_ms, j.id.clone()));
        Ok(matched)
    }

    pub async fn schedule_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        requested_mode: Option<StudioExecutionMode>,
        schedule: StudioCrScheduleMode,
        advisor_role: Option<&str>,
    ) -> Result<StudioCrScheduleOutcome, StudioError> {
        let project = self.get_project(project_id)?;
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let root = PathBuf::from(&project.root_path);
        let ongoing: Vec<StudioChangeRequest> = self
            .list_change_requests(
                project_id,
                None,
                Some(StudioChangeRequestStatus::InProgress),
            )?
            .into_iter()
            .filter(|item| item.id != cr_id)
            .collect();

        match schedule {
            StudioCrScheduleMode::Parallel => {
                let effective_req_mode = requested_mode.or_else(|| {
                    (!ongoing.is_empty() && is_git_repo(&root))
                        .then_some(StudioExecutionMode::GitWorktree)
                });
                let updated = self.execute_change_request(project_id, cr_id, effective_req_mode)?;
                let reason = if ongoing.is_empty() {
                    "Started immediately".to_string()
                } else {
                    format!(
                        "Started immediately in parallel with {} ongoing ticket(s)",
                        ongoing.len()
                    )
                };
                self.append_cr_log(&updated.id, "decision", "operator", &reason);
                Ok(StudioCrScheduleOutcome {
                    change_request: updated,
                    decision: "started_parallel".to_string(),
                    decided_by: "operator".to_string(),
                    reason,
                })
            }
            StudioCrScheduleMode::Queue => {
                let reason = "Queued in To Do to run after ongoing ticket(s) complete".to_string();
                let updated = self.update_change_request(
                    project_id,
                    cr_id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::Queued),
                        ..Default::default()
                    },
                )?;
                self.append_cr_log(&updated.id, "decision", "operator", &reason);
                Ok(StudioCrScheduleOutcome {
                    change_request: updated,
                    decision: "queued".to_string(),
                    decided_by: "operator".to_string(),
                    reason,
                })
            }
            StudioCrScheduleMode::Auto => {
                if ongoing.is_empty() {
                    let updated = self.execute_change_request(project_id, cr_id, requested_mode)?;
                    let reason = "No ongoing Change Requests; started immediately".to_string();
                    self.append_cr_log(&updated.id, "decision", "scheduler", &reason);
                    return Ok(StudioCrScheduleOutcome {
                        change_request: updated,
                        decision: "started_now".to_string(),
                        decided_by: "scheduler".to_string(),
                        reason,
                    });
                }

                let preferred = advisor_role
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("director");
                let fallback = if preferred == "director" {
                    "product-manager"
                } else {
                    "director"
                };
                let mut decided_by = preferred.to_string();
                let mut run_parallel = false;
                let mut reason = "Queued to avoid conflicts with ongoing work".to_string();

                let llm_choice = match self.resolve_effective_worker_llm(project_id, preferred) {
                    Ok((Some(provider), Some(model), _)) => Some((preferred, provider, model)),
                    _ => match self.resolve_effective_worker_llm(project_id, fallback) {
                        Ok((Some(provider), Some(model), _)) => Some((fallback, provider, model)),
                        _ => None,
                    },
                };
                if let Some((role_used, provider, model)) = llm_choice {
                    decided_by = role_used.to_string();
                    let ongoing_summary = ongoing
                        .iter()
                        .map(|o| {
                            format!(
                                "- {} ({}): {}",
                                o.title,
                                o.execution_mode.as_str(),
                                o.brief.chars().take(180).collect::<String>()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    let system = meerai_core::prompt::STUDIO_CR_SCHEDULER_PROMPT;
                    let user_prompt = format!(
                        "Ongoing Change Requests:\n{ongoing_summary}\n\nCandidate Change Request:\nTitle: {}\nMode: {}\nGit repo: {}\nBrief: {}",
                        cr.title,
                        cr.execution_mode.as_str(),
                        is_git_repo(&root),
                        cr.brief.chars().take(400).collect::<String>()
                    );
                    if let Ok(completion) = self
                        .opener()
                        .complete_prompt(&provider, &model, system, &user_prompt)
                        .await
                        && let Some((is_parallel, llm_reason)) =
                            parse_schedule_decision(&completion.text)
                    {
                        run_parallel = is_parallel;
                        if !llm_reason.is_empty() {
                            reason = llm_reason;
                        }
                    }
                }

                if run_parallel {
                    let effective_req_mode = requested_mode
                        .or_else(|| is_git_repo(&root).then_some(StudioExecutionMode::GitWorktree));
                    let updated =
                        self.execute_change_request(project_id, cr_id, effective_req_mode)?;
                    self.append_cr_log(
                        &updated.id,
                        "decision",
                        &decided_by,
                        format!("Run in parallel: {reason}"),
                    );
                    Ok(StudioCrScheduleOutcome {
                        change_request: updated,
                        decision: "started_parallel".to_string(),
                        decided_by,
                        reason,
                    })
                } else {
                    let updated = self.update_change_request(
                        project_id,
                        cr_id,
                        StudioChangeRequestPatch {
                            status: Some(StudioChangeRequestStatus::Queued),
                            ..Default::default()
                        },
                    )?;
                    self.append_cr_log(
                        &updated.id,
                        "decision",
                        &decided_by,
                        format!("Queued: {reason}"),
                    );
                    Ok(StudioCrScheduleOutcome {
                        change_request: updated,
                        decision: "queued".to_string(),
                        decided_by,
                        reason,
                    })
                }
            }
        }
    }

    pub(crate) fn try_start_next_queued_cr(&self, project_id: &str) {
        let Ok(in_progress) = self.list_change_requests(
            project_id,
            None,
            Some(StudioChangeRequestStatus::InProgress),
        ) else {
            return;
        };
        if !in_progress.is_empty() {
            return;
        }
        if let Ok(in_review) =
            self.list_change_requests(project_id, None, Some(StudioChangeRequestStatus::InReview))
            && in_review.iter().any(|cr| {
                self.list_cr_subtasks(project_id, &cr.id)
                    .ok()
                    .is_some_and(|sts| sts.iter().any(|s| s.status == StudioSubtaskStatus::Running))
            })
        {
            return;
        }
        let Ok(mut queued) =
            self.list_change_requests(project_id, None, Some(StudioChangeRequestStatus::Queued))
        else {
            return;
        };
        queued.sort_by_key(|c| (c.sort_order, c.created_at_ms, c.id.clone()));
        if let Some(next) = queued.first() {
            self.append_cr_log(
                &next.id,
                "decision",
                "scheduler",
                "Auto-started next queued Change Request after previous CR completed",
            );
            let _ = self.execute_change_request(project_id, &next.id, None);
        }
    }

    pub fn reorder_change_requests(
        &self,
        project_id: &str,
        ordered_ids: Vec<String>,
    ) -> Result<Vec<StudioChangeRequest>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_reorder_change_requests(project_id, &ordered_ids)?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: String::new(),
            status: "reordered".to_string(),
        });
        self.list_change_requests(project_id, None, None)
    }

    pub fn stop_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<StudioChangeRequest, StudioError> {
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        for job in jobs {
            if matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            ) {
                let _ = self.cancel_job(project_id, &job.id);
            }
        }
        for st in subtasks {
            if st.status == StudioSubtaskStatus::Running {
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Cancelled),
                        ..Default::default()
                    },
                );
            }
        }
        let _ = self.create_checkpoint(
            project_id,
            format!("Paused CR: {}", cr.title),
            Some(format!("Paused snapshot for change request {}", cr.id)),
            None,
            vec!["cr".to_string(), "paused".to_string(), cr.id.clone()],
        );
        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::Paused),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        self.append_cr_log(
            &updated.id,
            "decision",
            "operator",
            "Stopped ticket; partial work and session preserved for Continue or Revert",
        );
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            "operator",
            "paused",
            "Paused execution",
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }

    pub fn steer_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        prompt: &str,
    ) -> Result<usize, StudioError> {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return Err(StudioError::InvalidInput(
                "steering prompt must not be empty".to_string(),
            ));
        }
        let (_, _) = self.get_change_request_detail(project_id, cr_id)?;
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        let mut steered = 0usize;
        for job in jobs {
            if job.status != meerai_store::StudioJobStatus::Running {
                continue;
            }
            if let Ok(params) = serde_json::from_str::<serde_json::Value>(&job.params_json)
                && let Some(sid) = params.get("sessionId").and_then(|v| v.as_str())
                && self
                    .registry()
                    .steer_prompt(
                        &meerai_session::SessionId::from_raw(sid.to_string()),
                        trimmed.to_string(),
                        None,
                    )
                    .is_ok()
            {
                steered += 1;
            }
        }
        if steered == 0 {
            return Err(StudioError::Conflict(
                "no active running worker session to steer for this ticket".to_string(),
            ));
        }
        self.append_cr_log(
            cr_id,
            "decision",
            "operator",
            format!("Steered {steered} active worker(s): {trimmed}"),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr_id.to_string(),
            status: "log".to_string(),
        });
        Ok(steered)
    }

    pub async fn continue_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        guidance: Option<&str>,
        schedule: StudioCrScheduleMode,
    ) -> Result<StudioCrScheduleOutcome, StudioError> {
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot continue an already applied change request; revert or create a new ticket"
                    .to_string(),
            ));
        }
        let changed_files = self
            .diff_change_request(project_id, cr_id, false)
            .map(|d| {
                d.files
                    .into_iter()
                    .take(20)
                    .map(|f| f.path)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let mut anchor_parts =
            vec!["Continuing previously paused/stopped work on this Change Request.".to_string()];
        if !changed_files.is_empty() {
            anchor_parts.push(format!(
                "Files already modified in workspace (do not redo completed work):\n- {}",
                changed_files.join("\n- ")
            ));
        }
        if let Some(note) = guidance.map(str::trim).filter(|s| !s.is_empty()) {
            anchor_parts.push(format!("Operator guidance:\n{note}"));
        }
        let continuation_suffix = anchor_parts.join("\n\n");

        let mut reset_any = false;
        for st in &subtasks {
            if matches!(
                st.status,
                StudioSubtaskStatus::Cancelled | StudioSubtaskStatus::Failed
            ) {
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Pending),
                        handoff_note: Some(Some(continuation_suffix.clone())),
                        ..Default::default()
                    },
                );
                reset_any = true;
            }
        }
        if !reset_any
            && !subtasks
                .iter()
                .any(|s| s.status == StudioSubtaskStatus::Pending)
        {
            let st_id = new_prefixed_id("sst")?;
            let _ = self.create_cr_subtask(
                project_id,
                NewStudioCrSubtask {
                    id: st_id,
                    change_request_id: cr.id.clone(),
                    project_id: project_id.to_string(),
                    role_id: cr
                        .assignee
                        .clone()
                        .unwrap_or_else(|| "director".to_string()),
                    title: format!("Continue: {}", cr.title),
                    prompt_text: format!("{}\n\n{continuation_suffix}", cr.brief),
                    depends_on: Vec::new(),
                    status: StudioSubtaskStatus::Pending,
                    kind: StudioSubtaskKind::Implementation,
                    sort_order: None,
                    job_id: None,
                    thread_id: None,
                    output_paths: Vec::new(),
                    handoff_note: None,
                },
            )?;
        }
        self.append_cr_log(
            cr_id,
            "decision",
            "operator",
            match guidance.map(str::trim).filter(|s| !s.is_empty()) {
                Some(note) => format!("Continuing ticket with guidance: {note}"),
                None => "Continuing ticket from preserved baseline and session".to_string(),
            },
        );
        let _ = self.store_append_cr_history(
            project_id,
            cr_id,
            "operator",
            "continued",
            "Continued execution from preserved session",
        );
        self.schedule_change_request(project_id, cr_id, None, schedule, Some("director"))
            .await
    }

    pub fn retry_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        guidance: Option<&str>,
        fresh_session: bool,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let project = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot retry a subtask on an already applied change request".to_string(),
            ));
        }
        let subtask = subtasks
            .iter()
            .find(|s| s.id == subtask_id)
            .cloned()
            .ok_or_else(|| {
                StudioError::NotFound(format!("subtask '{subtask_id}' not found on CR '{cr_id}'"))
            })?;
        if subtask.status == StudioSubtaskStatus::Running {
            return Err(StudioError::Conflict(
                "subtask is already running".to_string(),
            ));
        }
        if subtask.status == StudioSubtaskStatus::Completed {
            return Err(StudioError::Conflict(
                "subtask is already completed".to_string(),
            ));
        }
        let completed_ids: std::collections::HashSet<&str> = subtasks
            .iter()
            .filter(|s| s.status == StudioSubtaskStatus::Completed)
            .map(|s| s.id.as_str())
            .collect();
        let blocked: Vec<&str> = subtask
            .depends_on
            .iter()
            .map(String::as_str)
            .filter(|dep| !completed_ids.contains(dep))
            .collect();
        if !blocked.is_empty() {
            return Err(StudioError::InvalidInput(format!(
                "subtask '{}' is blocked by incomplete dependencies: {}",
                subtask.id,
                blocked.join(", ")
            )));
        }

        let root = PathBuf::from(&project.root_path);
        let effective_mode =
            if cr.execution_mode == StudioExecutionMode::GitWorktree && !is_git_repo(&root) {
                StudioExecutionMode::CheckpointDirect
            } else {
                cr.execution_mode
            };
        let base_cp_id = if let Some(existing_cp) = cr.base_checkpoint_id.clone() {
            existing_cp
        } else {
            self.create_checkpoint(
                project_id,
                format!("Base CR: {}", cr.title),
                Some(format!("Base checkpoint for change request {}", cr.id)),
                None,
                vec!["cr".to_string(), cr.id.clone()],
            )?
            .id
        };
        let worktree_path = if effective_mode == StudioExecutionMode::GitWorktree {
            if let Some(existing_wt) = cr
                .worktree_path
                .clone()
                .filter(|p| PathBuf::from(p).is_dir())
            {
                Some(existing_wt)
            } else {
                let data_dir = self.resolve_worktree_data_dir(&root);
                let wt = meerai_host::worktree::ensure_agent_worktree(&data_dir, &root, &cr.id)?;
                Some(wt.to_string_lossy().to_string())
            }
        } else {
            None
        };
        let updated_cr = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InProgress),
                    execution_mode: Some(effective_mode),
                    base_checkpoint_id: Some(Some(base_cp_id)),
                    worktree_path: Some(worktree_path),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;

        let resume_sid = if fresh_session {
            None
        } else {
            subtask.job_id.as_deref().and_then(|jid| {
                self.store()
                    .studio()
                    .get_job(jid)
                    .ok()
                    .flatten()
                    .and_then(|j| {
                        serde_json::from_str::<serde_json::Value>(&j.params_json)
                            .ok()
                            .and_then(|v| {
                                v.get("sessionId")
                                    .and_then(|s| s.as_str())
                                    .map(String::from)
                            })
                    })
            })
        };
        let dispatch_prompt = match guidance.map(str::trim).filter(|s| !s.is_empty()) {
            Some(note) => format!("{}\n\nRetry guidance:\n{note}", subtask.prompt_text),
            None => subtask.prompt_text.clone(),
        };
        let job = self.dispatch_cr_subtask_job_with_resume(
            project_id,
            cr_id,
            &subtask.id,
            &subtask.role_id,
            &dispatch_prompt,
            updated_cr.worktree_path.as_deref(),
            true,
            resume_sid.as_deref(),
        )?;
        let updated_subtask = self
            .update_cr_subtask(
                project_id,
                &subtask.id,
                StudioCrSubtaskPatch {
                    status: Some(StudioSubtaskStatus::Running),
                    job_id: Some(Some(job.id.clone())),
                    handoff_note: Some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("subtask '{subtask_id}'")))?;
        if tokio::runtime::Handle::try_current().is_ok() {
            self.spawn_job_execution(project_id.to_string(), job.id);
        }
        self.append_cr_log(
            cr_id,
            "decision",
            "operator",
            format!(
                "Retrying subtask '{}' ({})",
                updated_subtask.title, updated_subtask.role_id
            ),
        );
        let _ = self.store_append_cr_history(
            project_id,
            cr_id,
            "operator",
            "subtask_retried",
            format!(
                "Retried subtask \"{}\" ({})",
                updated_subtask.title, updated_subtask.role_id
            ),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr_id.to_string(),
            status: StudioChangeRequestStatus::InProgress.as_str().to_string(),
        });
        Ok((updated_cr, updated_subtask))
    }

    pub fn revert_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        force: bool,
    ) -> Result<StudioChangeRequest, StudioError> {
        let project = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        for job in jobs {
            if matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            ) {
                let _ = self.cancel_job(project_id, &job.id);
            }
        }
        let root = PathBuf::from(&project.root_path);
        if cr.execution_mode == StudioExecutionMode::GitWorktree
            && cr.worktree_path.is_some()
            && cr.status != StudioChangeRequestStatus::Applied
        {
            let data_dir = self.resolve_worktree_data_dir(&root);
            meerai_host::worktree::remove_agent_worktree(&data_dir, &root, &cr.id);
        } else if let Some(base_cp_id) = cr.base_checkpoint_id.as_deref() {
            let preserve_paths = [
                root.join(meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH),
                root.join(meerai_studio_core::kernel::STUDIO_REVIEWS_REL_PATH),
            ];
            let preserved: Vec<(PathBuf, Option<Vec<u8>>)> = preserve_paths
                .into_iter()
                .map(|p| {
                    let bytes = std::fs::read(&p).ok();
                    (p, bytes)
                })
                .collect();
            let _ = self.restore_checkpoint(
                project_id,
                base_cp_id,
                None,
                Some(format!("Revert CR: {}", cr.title)),
                force,
            )?;
            for (path, bytes) in preserved {
                if let Some(data) = bytes {
                    let _ = crate::scaffold::write_file_atomic(&path, &data);
                }
            }
        }
        for st in subtasks {
            if matches!(st.kind, StudioSubtaskKind::Review | StudioSubtaskKind::Fix) {
                let _ = self.delete_cr_subtask(project_id, &st.id);
                continue;
            }
            let _ = self.update_cr_subtask(
                project_id,
                &st.id,
                StudioCrSubtaskPatch {
                    status: Some(StudioSubtaskStatus::Pending),
                    job_id: Some(None),
                    review_outcome: Some(None),
                    ..Default::default()
                },
            );
        }
        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::Planned),
                    worktree_path: Some(None),
                    base_checkpoint_id: Some(None),
                    head_checkpoint_id: Some(None),
                    review_round: Some(0),
                    last_review_verdict: Some(None),
                    last_review_summary: Some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let _ = self.store_set_cr_commit_sha(project_id, cr_id, None);
        let _ = self.reindex_project(project_id);
        self.append_cr_log(
            &updated.id,
            "decision",
            "operator",
            "Reverted Change Request to pre-execution baseline",
        );
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            "operator",
            "reverted",
            "Reverted ticket to pre-execution baseline",
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        self.try_start_next_queued_cr(project_id);
        Ok(updated)
    }

    pub fn delete_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<bool, StudioError> {
        let project = self.get_project(project_id)?;
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.worktree_path.is_some() {
            let root = PathBuf::from(&project.root_path);
            let data_dir = self.resolve_worktree_data_dir(&root);
            meerai_host::worktree::remove_agent_worktree(&data_dir, &root, &cr.id);
        }
        let deleted = self.store_delete_change_request(project_id, cr_id)?;
        if deleted {
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: cr_id.to_string(),
                status: "deleted".to_string(),
            });
            self.try_start_next_queued_cr(project_id);
        }
        Ok(deleted)
    }

    pub fn create_change_request_from_review(
        &self,
        project_id: &str,
        review_id: &str,
        milestone_id: Option<String>,
    ) -> Result<StudioChangeRequest, StudioError> {
        let project = self.get_project(project_id)?;
        let review = self
            .get_review(project_id, review_id)?
            .ok_or_else(|| StudioError::NotFound(format!("review '{review_id}'")))?;
        let title = format!("Fix: {}", review.title);
        let brief = format!(
            "Source review: {}\nAsset: {}\nAnchor: {} ({})\nSeverity: {}",
            review.id,
            review.asset_id,
            review.anchor_kind.as_str(),
            review.anchor_json,
            review.severity.as_str()
        );
        let ac = vec![format!(
            "Resolve review pin {} ({})",
            review.id, review.title
        )];
        let mode = if is_git_repo(Path::new(&project.root_path)) {
            Some(StudioExecutionMode::GitWorktree)
        } else {
            Some(StudioExecutionMode::CheckpointDirect)
        };
        self.create_change_request_with_meta(
            project_id,
            milestone_id,
            &title,
            &brief,
            ac,
            mode,
            None,
            None,
            None,
            None,
            Some(StudioTicketOrigin::Review),
        )
    }

    pub fn execute_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        requested_mode: Option<StudioExecutionMode>,
    ) -> Result<StudioChangeRequest, StudioError> {
        let project = self.get_project(project_id)?;
        let (cr, mut subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        let root = PathBuf::from(&project.root_path);
        let desired_mode = requested_mode.unwrap_or(cr.execution_mode);
        let effective_mode =
            if desired_mode == StudioExecutionMode::GitWorktree && !is_git_repo(&root) {
                StudioExecutionMode::CheckpointDirect
            } else {
                desired_mode
            };

        let needs_default_subtask = subtasks.is_empty()
            || (cr.status == StudioChangeRequestStatus::ChangesRequested
                && !subtasks
                    .iter()
                    .any(|s| s.status == StudioSubtaskStatus::Pending));
        if needs_default_subtask {
            let mut prompt_parts = vec![format!("Change Request: {}", cr.title)];
            if !cr.brief.trim().is_empty() {
                prompt_parts.push(cr.brief.trim().to_string());
            }
            if !cr.acceptance_criteria.is_empty() {
                let criteria = cr
                    .acceptance_criteria
                    .iter()
                    .map(|c| format!("- {c}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                prompt_parts.push(format!("Acceptance Criteria:\n{criteria}"));
            }
            let st_id = new_prefixed_id("sst")?;
            let created = self.create_cr_subtask(
                project_id,
                NewStudioCrSubtask {
                    id: st_id,
                    change_request_id: cr.id.clone(),
                    project_id: project_id.to_string(),
                    role_id: cr
                        .assignee
                        .clone()
                        .unwrap_or_else(|| "director".to_string()),
                    title: cr.title.clone(),
                    prompt_text: prompt_parts.join("\n\n"),
                    depends_on: Vec::new(),
                    status: StudioSubtaskStatus::Pending,
                    kind: StudioSubtaskKind::Implementation,
                    sort_order: None,
                    job_id: None,
                    thread_id: None,
                    output_paths: Vec::new(),
                    handoff_note: None,
                },
            )?;
            subtasks.push(created);
        }

        let base_cp_id = if let Some(existing_cp) = cr.base_checkpoint_id.clone() {
            existing_cp
        } else {
            self.create_checkpoint(
                project_id,
                format!("Base CR: {}", cr.title),
                Some(format!("Base checkpoint for change request {}", cr.id)),
                None,
                vec!["cr".to_string(), cr.id.clone()],
            )?
            .id
        };

        let worktree_path = if effective_mode == StudioExecutionMode::GitWorktree {
            if let Some(existing_wt) = cr
                .worktree_path
                .clone()
                .filter(|p| PathBuf::from(p).is_dir())
            {
                Some(existing_wt)
            } else {
                let data_dir = self.resolve_worktree_data_dir(&root);
                let wt = meerai_host::worktree::ensure_agent_worktree(&data_dir, &root, &cr.id)?;
                Some(wt.to_string_lossy().to_string())
            }
        } else {
            None
        };

        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InProgress),
                    execution_mode: Some(effective_mode),
                    base_checkpoint_id: Some(Some(base_cp_id)),
                    worktree_path: Some(worktree_path),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;

        let completed_ids: std::collections::HashSet<&str> = subtasks
            .iter()
            .filter(|s| s.status == StudioSubtaskStatus::Completed)
            .map(|s| s.id.as_str())
            .collect();
        let worktree_ref = updated.worktree_path.as_deref();
        for st in &subtasks {
            if st.status == StudioSubtaskStatus::Pending
                && st
                    .depends_on
                    .iter()
                    .all(|dep| completed_ids.contains(dep.as_str()))
            {
                let resume_sid = st.job_id.as_deref().and_then(|jid| {
                    self.store()
                        .studio()
                        .get_job(jid)
                        .ok()
                        .flatten()
                        .and_then(|j| {
                            serde_json::from_str::<serde_json::Value>(&j.params_json)
                                .ok()
                                .and_then(|v| {
                                    v.get("sessionId")
                                        .and_then(|s| s.as_str())
                                        .map(String::from)
                                })
                        })
                });
                let dispatch_prompt = match st.handoff_note.as_deref() {
                    Some(note) if note.contains("Continuing previously paused/stopped work") => {
                        format!("{}\n\n{note}", st.prompt_text)
                    }
                    _ => st.prompt_text.clone(),
                };
                if let Ok(job) = self.dispatch_cr_subtask_job_with_resume(
                    project_id,
                    cr_id,
                    &st.id,
                    &st.role_id,
                    &dispatch_prompt,
                    worktree_ref,
                    true,
                    resume_sid.as_deref(),
                ) {
                    let _ = self.update_cr_subtask(
                        project_id,
                        &st.id,
                        StudioCrSubtaskPatch {
                            status: Some(StudioSubtaskStatus::Running),
                            job_id: Some(Some(job.id.clone())),
                            ..Default::default()
                        },
                    );
                    if tokio::runtime::Handle::try_current().is_ok() {
                        self.spawn_job_execution(project_id.to_string(), job.id);
                    }
                } else {
                    let _ = self.update_cr_subtask(
                        project_id,
                        &st.id,
                        StudioCrSubtaskPatch {
                            status: Some(StudioSubtaskStatus::Running),
                            ..Default::default()
                        },
                    );
                }
            }
        }

        self.append_cr_log(
            &updated.id,
            "info",
            "scheduler",
            format!(
                "Started execution ({}) with {} subtask(s)",
                effective_mode.as_str(),
                subtasks.len()
            ),
        );
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            "scheduler",
            "executed",
            format!(
                "Started execution ({}) with {} subtask(s)",
                effective_mode.as_str(),
                subtasks.len()
            ),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }

    pub fn diff_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        include_patch: bool,
    ) -> Result<StudioCrDiff, StudioError> {
        let project = self.get_project(project_id)?;
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let root = PathBuf::from(&project.root_path);
        if cr.execution_mode == StudioExecutionMode::GitWorktree && cr.worktree_path.is_some() {
            let data_dir = self.resolve_worktree_data_dir(&root);
            let diff = meerai_host::worktree::diff_worktree(&data_dir, &cr.id, include_patch)?;
            return Ok(StudioCrDiff {
                change_request_id: cr.id,
                execution_mode: cr.execution_mode.as_str().to_string(),
                worktree_path: cr.worktree_path,
                files_changed: diff.files_changed,
                files: diff.files,
                patch: diff.patch,
                patch_truncated: diff.patch_truncated,
            });
        }
        if let Some(base_id) = cr.base_checkpoint_id.as_deref() {
            let diff = self.diff_checkpoint(project_id, base_id, None, include_patch)?;
            return Ok(StudioCrDiff {
                change_request_id: cr.id,
                execution_mode: cr.execution_mode.as_str().to_string(),
                worktree_path: cr.worktree_path,
                files_changed: diff.files_changed,
                files: diff.files,
                patch: diff.patch,
                patch_truncated: diff.patch_truncated,
            });
        }
        Ok(StudioCrDiff {
            change_request_id: cr.id,
            execution_mode: cr.execution_mode.as_str().to_string(),
            worktree_path: cr.worktree_path,
            files_changed: 0,
            files: Vec::new(),
            patch: None,
            patch_truncated: false,
        })
    }

    fn mark_stale_job_interrupted(&self, job_id: &str) {
        if let Ok(Some(job)) = self.store().studio().get_job(job_id)
            && matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            )
        {
            let now = meerai_core::env::now_millis() as i64;
            let _ = self.store().studio().update_job(
                job_id,
                meerai_store::StudioGenerationJobPatch {
                    status: Some(meerai_store::StudioJobStatus::Interrupted),
                    completed_at_ms: Some(Some(now)),
                    ..Default::default()
                },
            );
        }
    }

    fn extract_job_session_id(&self, job_id: &str) -> Option<String> {
        self.store()
            .studio()
            .get_job(job_id)
            .ok()
            .flatten()
            .and_then(|j| serde_json::from_str::<serde_json::Value>(&j.params_json).ok())
            .and_then(|v| {
                v.get("sessionId")
                    .or_else(|| v.get("resumeSessionId"))
                    .and_then(|s| s.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
            })
    }

    pub fn resume_active_change_requests(
        &self,
        project_id: &str,
    ) -> Result<StudioCrResumeReport, StudioError> {
        use crate::board_store::StudioReviewVerdict;
        use meerai_store::StudioReviewAutomationMode;

        let project = self.get_project(project_id)?;
        let root = PathBuf::from(&project.root_path);
        let policy = self.get_project_automation_policy(project_id)?;
        let crs = self.list_change_requests(project_id, None, None)?;
        let mut report = StudioCrResumeReport::default();

        for cr in &crs {
            if cr.status != StudioChangeRequestStatus::InProgress {
                continue;
            }
            let subtasks = self.list_cr_subtasks(project_id, &cr.id)?;
            let orphaned_running: Vec<StudioCrSubtask> = subtasks
                .iter()
                .filter(|s| {
                    s.status == StudioSubtaskStatus::Running
                        && s.job_id.as_deref().is_none_or(|jid| !self.is_job_live(jid))
                })
                .cloned()
                .collect();

            if !orphaned_running.is_empty() {
                let effective_wt = if cr.execution_mode == StudioExecutionMode::GitWorktree
                    && is_git_repo(&root)
                {
                    match cr
                        .worktree_path
                        .clone()
                        .filter(|p| PathBuf::from(p).is_dir())
                    {
                        Some(existing) => Some(existing),
                        None => {
                            let data_dir = self.resolve_worktree_data_dir(&root);
                            meerai_host::worktree::ensure_agent_worktree(&data_dir, &root, &cr.id)
                                .ok()
                                .map(|p| {
                                    let s = p.to_string_lossy().to_string();
                                    let _ = self.store_update_change_request(
                                        project_id,
                                        &cr.id,
                                        StudioChangeRequestPatch {
                                            worktree_path: Some(Some(s.clone())),
                                            ..Default::default()
                                        },
                                    );
                                    s
                                })
                        }
                    }
                } else {
                    cr.worktree_path.clone()
                };

                let changed_files = self
                    .diff_change_request(project_id, &cr.id, false)
                    .map(|d| {
                        d.files
                            .into_iter()
                            .take(20)
                            .map(|f| f.path)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();

                let mut resume_note = "Studio restarted while this subtask was in progress. Continue from your previous work without redoing completed edits, verify outputs, and summarize modified files.".to_string();
                if !changed_files.is_empty() {
                    resume_note.push_str(&format!(
                        "\n\nFiles already modified in workspace:\n- {}",
                        changed_files.join("\n- ")
                    ));
                }

                for st in orphaned_running {
                    let resume_sid = st.job_id.as_deref().and_then(|jid| {
                        self.mark_stale_job_interrupted(jid);
                        self.extract_job_session_id(jid)
                    });
                    let prompt = format!("{}\n\n{resume_note}", st.prompt_text);
                    if let Ok(job) = self.dispatch_cr_subtask_job_with_resume(
                        project_id,
                        &cr.id,
                        &st.id,
                        &st.role_id,
                        &prompt,
                        effective_wt.as_deref(),
                        true,
                        resume_sid.as_deref(),
                    ) {
                        let _ = self.update_cr_subtask(
                            project_id,
                            &st.id,
                            StudioCrSubtaskPatch {
                                status: Some(StudioSubtaskStatus::Running),
                                job_id: Some(Some(job.id.clone())),
                                ..Default::default()
                            },
                        );
                        if tokio::runtime::Handle::try_current().is_ok() {
                            self.spawn_job_execution(project_id.to_string(), job.id);
                        }
                        self.append_cr_log(
                            &cr.id,
                            "decision",
                            "scheduler",
                            format!("Resumed interrupted subtask '{}' after restart", st.title),
                        );
                        self.emit(StudioEvent::ChangeRequestUpdated {
                            project_id: project_id.to_string(),
                            change_request_id: cr.id.clone(),
                            status: StudioChangeRequestStatus::InProgress.as_str().to_string(),
                        });
                    }
                }
                report.resumed_in_progress.push(cr.id.clone());
                continue;
            }

            let any_running = subtasks
                .iter()
                .any(|s| s.status == StudioSubtaskStatus::Running);
            if any_running {
                continue;
            }

            let completed_ids: std::collections::HashSet<&str> = subtasks
                .iter()
                .filter(|s| s.status == StudioSubtaskStatus::Completed)
                .map(|s| s.id.as_str())
                .collect();
            let ready_pending: Vec<StudioCrSubtask> = subtasks
                .iter()
                .filter(|s| {
                    s.status == StudioSubtaskStatus::Pending
                        && s.depends_on
                            .iter()
                            .all(|dep| completed_ids.contains(dep.as_str()))
                })
                .cloned()
                .collect();

            if !ready_pending.is_empty() {
                for st in ready_pending {
                    if let Ok(job) = self.dispatch_cr_subtask_job(
                        project_id,
                        &cr.id,
                        &st.id,
                        &st.role_id,
                        &st.prompt_text,
                        cr.worktree_path.as_deref(),
                        true,
                    ) {
                        let _ = self.update_cr_subtask(
                            project_id,
                            &st.id,
                            StudioCrSubtaskPatch {
                                status: Some(StudioSubtaskStatus::Running),
                                job_id: Some(Some(job.id.clone())),
                                ..Default::default()
                            },
                        );
                        if tokio::runtime::Handle::try_current().is_ok() {
                            self.spawn_job_execution(project_id.to_string(), job.id);
                        }
                    }
                }
                self.emit(StudioEvent::ChangeRequestUpdated {
                    project_id: project_id.to_string(),
                    change_request_id: cr.id.clone(),
                    status: StudioChangeRequestStatus::InProgress.as_str().to_string(),
                });
                report.resumed_in_progress.push(cr.id.clone());
            } else if !subtasks.is_empty()
                && subtasks
                    .iter()
                    .all(|s| s.status == StudioSubtaskStatus::Completed)
            {
                if policy.mode != StudioReviewAutomationMode::Manual
                    && cr.review_round < policy.max_review_rounds
                {
                    if self
                        .trigger_cr_review(project_id, &cr.id, "scheduler")
                        .is_ok()
                    {
                        report.started_reviews.push(cr.id.clone());
                    }
                } else {
                    let _ = self.store_update_change_request(
                        project_id,
                        &cr.id,
                        StudioChangeRequestPatch {
                            status: Some(StudioChangeRequestStatus::InReview),
                            actor: Some("scheduler".to_string()),
                            ..Default::default()
                        },
                    );
                    self.emit(StudioEvent::ChangeRequestUpdated {
                        project_id: project_id.to_string(),
                        change_request_id: cr.id.clone(),
                        status: StudioChangeRequestStatus::InReview.as_str().to_string(),
                    });
                }
            }
        }

        for cr in &crs {
            if cr.status != StudioChangeRequestStatus::InReview {
                continue;
            }
            let subtasks = self.list_cr_subtasks(project_id, &cr.id)?;
            let orphaned_reviews: Vec<StudioCrSubtask> = subtasks
                .iter()
                .filter(|s| {
                    s.kind == StudioSubtaskKind::Review
                        && s.status == StudioSubtaskStatus::Running
                        && s.job_id.as_deref().is_none_or(|jid| !self.is_job_live(jid))
                })
                .cloned()
                .collect();

            if !orphaned_reviews.is_empty() {
                for st in orphaned_reviews {
                    let resume_sid = st.job_id.as_deref().and_then(|jid| {
                        self.mark_stale_job_interrupted(jid);
                        self.extract_job_session_id(jid)
                    });
                    let prompt = format!(
                        "{}\n\nStudio restarted while this AI review was running. Continue inspecting the diff and submit the final verdict with studio_submit_cr_review.",
                        st.prompt_text
                    );
                    if let Ok(job) = self.dispatch_cr_subtask_job_with_resume(
                        project_id,
                        &cr.id,
                        &st.id,
                        &st.role_id,
                        &prompt,
                        cr.worktree_path.as_deref(),
                        true,
                        resume_sid.as_deref(),
                    ) {
                        let _ = self.update_cr_subtask(
                            project_id,
                            &st.id,
                            StudioCrSubtaskPatch {
                                status: Some(StudioSubtaskStatus::Running),
                                job_id: Some(Some(job.id.clone())),
                                ..Default::default()
                            },
                        );
                        if tokio::runtime::Handle::try_current().is_ok() {
                            self.spawn_job_execution(project_id.to_string(), job.id);
                        }
                        self.append_cr_log(
                            &cr.id,
                            "decision",
                            "scheduler",
                            "Resumed interrupted AI review after restart",
                        );
                        self.emit(StudioEvent::ChangeRequestUpdated {
                            project_id: project_id.to_string(),
                            change_request_id: cr.id.clone(),
                            status: StudioChangeRequestStatus::InReview.as_str().to_string(),
                        });
                    }
                }
                report.resumed_reviews.push(cr.id.clone());
                continue;
            }

            if subtasks.iter().any(|s| {
                matches!(
                    s.status,
                    StudioSubtaskStatus::Running | StudioSubtaskStatus::Pending
                )
            }) {
                continue;
            }

            match cr.last_review_verdict {
                Some(StudioReviewVerdict::Escalated)
                | Some(StudioReviewVerdict::ChangesRequested) => {}
                Some(StudioReviewVerdict::Approved) => {
                    if policy.mode == StudioReviewAutomationMode::Autonomous {
                        match self.apply_change_request_with_options(
                            project_id,
                            &cr.id,
                            policy.auto_commit,
                            "reviewer",
                        ) {
                            Ok(_) => report.auto_applied.push(cr.id.clone()),
                            Err(err) => {
                                let summary = format!(
                                    "Approved by reviewer, but auto-apply failed on resume: {err}"
                                );
                                let _ = self.store_update_change_request(
                                    project_id,
                                    &cr.id,
                                    StudioChangeRequestPatch {
                                        status: Some(StudioChangeRequestStatus::InReview),
                                        last_review_verdict: Some(Some(
                                            StudioReviewVerdict::Escalated,
                                        )),
                                        last_review_summary: Some(Some(summary.clone())),
                                        actor: Some("reviewer".to_string()),
                                        ..Default::default()
                                    },
                                );
                                self.append_cr_log(&cr.id, "error", "reviewer", summary);
                                self.emit(StudioEvent::ChangeRequestUpdated {
                                    project_id: project_id.to_string(),
                                    change_request_id: cr.id.clone(),
                                    status: StudioChangeRequestStatus::InReview
                                        .as_str()
                                        .to_string(),
                                });
                            }
                        }
                    }
                }
                None => {
                    if policy.mode != StudioReviewAutomationMode::Manual
                        && cr.review_round < policy.max_review_rounds
                    {
                        match self.trigger_cr_review(project_id, &cr.id, "scheduler") {
                            Ok(_) => report.started_reviews.push(cr.id.clone()),
                            Err(err) => {
                                let summary =
                                    format!("Could not start automated review on resume: {err}");
                                let _ = self.store_update_change_request(
                                    project_id,
                                    &cr.id,
                                    StudioChangeRequestPatch {
                                        status: Some(StudioChangeRequestStatus::InReview),
                                        last_review_verdict: Some(Some(
                                            StudioReviewVerdict::Escalated,
                                        )),
                                        last_review_summary: Some(Some(summary.clone())),
                                        actor: Some("reviewer".to_string()),
                                        ..Default::default()
                                    },
                                );
                                self.append_cr_log(&cr.id, "error", "reviewer", summary);
                                self.emit(StudioEvent::ChangeRequestUpdated {
                                    project_id: project_id.to_string(),
                                    change_request_id: cr.id.clone(),
                                    status: StudioChangeRequestStatus::InReview
                                        .as_str()
                                        .to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }

        self.try_start_next_queued_cr(project_id);
        Ok(report)
    }

    pub fn trigger_cr_review(
        &self,
        project_id: &str,
        cr_id: &str,
        actor: &str,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if matches!(
            cr.status,
            StudioChangeRequestStatus::Applied | StudioChangeRequestStatus::Cancelled
        ) {
            return Err(StudioError::Conflict(format!(
                "cannot review a {} change request",
                cr.status.as_str()
            )));
        }
        if subtasks.iter().any(|s| {
            s.kind == StudioSubtaskKind::Review && s.status == StudioSubtaskStatus::Running
        }) {
            return Err(StudioError::Conflict(
                "an AI review is already running for this ticket".to_string(),
            ));
        }
        let policy = self.get_project_automation_policy(project_id)?;
        let next_round = cr.review_round + 1;
        let diff_summary = self
            .diff_change_request(project_id, cr_id, true)
            .ok()
            .map(|diff| {
                let mut lines = vec![format!("Files changed: {}", diff.files_changed)];
                for f in diff.files.iter().take(40) {
                    lines.push(format!("- {:?}: {}", f.kind, f.path));
                }
                if let Some(patch) = diff.patch.as_deref() {
                    let preview: String = patch.chars().take(12_000).collect();
                    if !preview.is_empty() {
                        lines.push(String::new());
                        lines.push("Diff preview:".to_string());
                        lines.push(preview);
                    }
                }
                lines.join("\n")
            })
            .unwrap_or_else(|| "No diff available yet.".to_string());
        let completed_notes: Vec<String> = subtasks
            .iter()
            .filter(|s| {
                s.kind != StudioSubtaskKind::Review && s.status == StudioSubtaskStatus::Completed
            })
            .map(|s| {
                let outs = if s.output_paths.is_empty() {
                    String::new()
                } else {
                    format!(" [outputs: {}]", s.output_paths.join(", "))
                };
                let note = s
                    .handoff_note
                    .as_deref()
                    .map(|n| n.chars().take(300).collect::<String>())
                    .unwrap_or_default();
                format!("- {} ({}){outs}: {note}", s.title, s.role_id)
            })
            .collect();
        let mut prompt_parts = vec![
            meerai_core::prompt::STUDIO_CR_REVIEWER_INSTRUCTIONS.to_string(),
            format!(
                "Change Request: {} — {} (id: {})",
                cr.issue_key, cr.title, cr.id
            ),
            format!("Review round: {next_round}/{}", policy.max_review_rounds),
        ];
        if !cr.brief.trim().is_empty() {
            prompt_parts.push(format!("Brief:\n{}", cr.brief.trim()));
        }
        if !cr.acceptance_criteria.is_empty() {
            let criteria = cr
                .acceptance_criteria
                .iter()
                .map(|c| format!("- {c}"))
                .collect::<Vec<_>>()
                .join("\n");
            prompt_parts.push(format!("Acceptance Criteria:\n{criteria}"));
        }
        if !completed_notes.is_empty() {
            prompt_parts.push(format!("Completed work:\n{}", completed_notes.join("\n")));
        }
        prompt_parts.push(diff_summary);

        let st_id = new_prefixed_id("sst")?;
        let created = self.create_cr_subtask(
            project_id,
            NewStudioCrSubtask {
                id: st_id,
                change_request_id: cr.id.clone(),
                project_id: project_id.to_string(),
                role_id: policy.reviewer_role.clone(),
                title: format!(
                    "AI Review (Round {next_round}/{})",
                    policy.max_review_rounds
                ),
                prompt_text: prompt_parts.join("\n\n"),
                depends_on: Vec::new(),
                status: StudioSubtaskStatus::Pending,
                kind: StudioSubtaskKind::Review,
                sort_order: None,
                job_id: None,
                thread_id: None,
                output_paths: Vec::new(),
                handoff_note: None,
            },
        )?;
        let updated_cr = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InReview),
                    review_round: Some(next_round),
                    actor: Some(actor.to_string()),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let job = self.dispatch_cr_subtask_job(
            project_id,
            cr_id,
            &created.id,
            &created.role_id,
            &created.prompt_text,
            updated_cr.worktree_path.as_deref(),
            true,
        )?;
        let running_st = self
            .update_cr_subtask(
                project_id,
                &created.id,
                StudioCrSubtaskPatch {
                    status: Some(StudioSubtaskStatus::Running),
                    job_id: Some(Some(job.id.clone())),
                    actor: Some(actor.to_string()),
                    ..Default::default()
                },
            )?
            .unwrap_or(created);
        if tokio::runtime::Handle::try_current().is_ok() {
            self.spawn_job_execution(project_id.to_string(), job.id);
        }
        self.append_cr_log(
            cr_id,
            "info",
            actor,
            format!(
                "Started AI Review round {next_round}/{} ({})",
                policy.max_review_rounds, policy.reviewer_role
            ),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr_id.to_string(),
            status: StudioChangeRequestStatus::InReview.as_str().to_string(),
        });
        Ok((updated_cr, running_st))
    }

    pub fn apply_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<StudioChangeRequest, StudioError> {
        self.apply_change_request_with_options(project_id, cr_id, false, "operator")
    }

    pub fn apply_change_request_with_options(
        &self,
        project_id: &str,
        cr_id: &str,
        auto_commit: bool,
        actor: &str,
    ) -> Result<StudioChangeRequest, StudioError> {
        let project = self.get_project(project_id)?;
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let root = PathBuf::from(&project.root_path);
        let (head_cp_id, mut touched_paths) = if cr.execution_mode
            == StudioExecutionMode::GitWorktree
            && cr.worktree_path.is_some()
        {
            let data_dir = self.resolve_worktree_data_dir(&root);
            let diff = meerai_host::worktree::diff_worktree(&data_dir, &cr.id, false)?;
            if diff.files_changed == 0 {
                meerai_host::worktree::remove_agent_worktree(&data_dir, &root, &cr.id);
                let cp = self.create_checkpoint(
                    project_id,
                    format!("Applied CR: {}", cr.title),
                    Some(format!("Applied change request {}", cr.id)),
                    None,
                    vec!["cr".to_string(), "applied".to_string(), cr.id.clone()],
                )?;
                (cp.id, Vec::new())
            } else {
                let report = meerai_host::worktree::apply_worktree_to_workspace(
                    &data_dir,
                    &root,
                    &cr.id,
                    "studio:cr",
                    true,
                )?;
                self.emit(StudioEvent::CheckpointCreated {
                    project_id: project_id.to_string(),
                    checkpoint_id: report.applied_checkpoint.id.clone(),
                });
                (report.applied_checkpoint.id, report.changed_paths)
            }
        } else {
            let paths = cr
                .base_checkpoint_id
                .as_deref()
                .and_then(|base_id| self.diff_checkpoint(project_id, base_id, None, false).ok())
                .map(|diff| diff.files.into_iter().map(|f| f.path).collect())
                .unwrap_or_default();
            let cp = self.create_checkpoint(
                project_id,
                format!("Applied CR: {}", cr.title),
                Some(format!("Applied change request {}", cr.id)),
                None,
                vec!["cr".to_string(), "applied".to_string(), cr.id.clone()],
            )?;
            (cp.id, paths)
        };

        let mut updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::Applied),
                    head_checkpoint_id: Some(Some(head_cp_id)),
                    worktree_path: Some(None),
                    actor: Some(actor.to_string()),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let _ = self.reindex_project(project_id);
        self.append_cr_log(
            &updated.id,
            "info",
            actor,
            "Applied Change Request to workspace",
        );
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            actor,
            "applied",
            "Applied changes to workspace",
        );

        if auto_commit && is_git_repo(&root) {
            let plan_rel = meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH;
            if root.join(plan_rel).is_file() && !touched_paths.iter().any(|p| p == plan_rel) {
                touched_paths.push(plan_rel.to_string());
            }
            let subject = if cr.issue_key.trim().is_empty() {
                cr.title.clone()
            } else {
                format!("{}: {}", cr.issue_key, cr.title)
            };
            match meerai_host::commit_workspace_changes(&root, &subject, Some(&touched_paths), None)
            {
                Ok(Some(commit)) => {
                    // Persist commit_sha in gitignored runtime JSON so studio/plan.json stays clean.
                    let _ = self.store_set_cr_commit_sha(
                        project_id,
                        cr_id,
                        Some(commit.commit_oid.clone()),
                    );
                    updated.commit_sha = Some(commit.commit_oid);
                    self.append_cr_log(
                        &updated.id,
                        "info",
                        actor,
                        format!(
                            "Committed {} file(s) ({}) — {subject}",
                            commit.files_committed, commit.short_oid
                        ),
                    );
                    self.emit(StudioEvent::WorkspaceChanged {
                        project_id: project_id.to_string(),
                        paths: touched_paths,
                    });
                }
                Ok(None) => {}
                Err(err) => {
                    self.append_cr_log(
                        &updated.id,
                        "error",
                        actor,
                        format!("Auto-commit failed: {err}"),
                    );
                }
            }
        }

        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        self.try_start_next_queued_cr(project_id);
        Ok(updated)
    }

    pub fn request_changes_on_cr(
        &self,
        project_id: &str,
        cr_id: &str,
        feedback: &str,
    ) -> Result<StudioChangeRequest, StudioError> {
        let feedback = feedback.trim();
        if feedback.is_empty() {
            return Err(StudioError::InvalidInput(
                "feedback must not be empty".to_string(),
            ));
        }
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let next_brief = if cr.brief.is_empty() {
            format!("Changes requested:\n- {feedback}")
        } else {
            format!("{}\n\nChanges requested:\n- {feedback}", cr.brief)
        };
        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    brief: Some(next_brief),
                    status: Some(StudioChangeRequestStatus::ChangesRequested),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            "operator",
            "changes_requested",
            format!("Requested changes: {feedback}"),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;
    use std::sync::Arc;

    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;

    use crate::board_store::{StudioAnchorKind, StudioReviewSeverity};

    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    fn init_git_repo(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        let run = |args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(&["init"]);
        run(&["config", "user.email", "test@meerai.dev"]);
        run(&["config", "user.name", "Test"]);
        fs::write(dir.join("README.md"), "# demo\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-m", "initial"]);
    }

    #[test]
    fn ac14_parallel_worktree_crs_isolate_apply_and_detect_conflict() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("repo");
        let data_dir = tmp.path().join("studio-data");
        init_git_repo(&proj_dir);
        fs::create_dir_all(&data_dir).unwrap();

        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(data_dir),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();

        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "WT Demo".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: false,
            })
            .unwrap();

        let cr1 = engine
            .create_change_request(
                &proj.id,
                None,
                "Add feature A",
                "Work in worktree A",
                vec![],
                Some(StudioExecutionMode::GitWorktree),
            )
            .unwrap();
        let cr2 = engine
            .create_change_request(
                &proj.id,
                None,
                "Add feature B",
                "Work in worktree B",
                vec![],
                Some(StudioExecutionMode::GitWorktree),
            )
            .unwrap();

        let exec1 = engine
            .execute_change_request(&proj.id, &cr1.id, None)
            .unwrap();
        let exec2 = engine
            .execute_change_request(&proj.id, &cr2.id, None)
            .unwrap();
        let wt1 = PathBuf::from(exec1.worktree_path.as_ref().unwrap());
        let wt2 = PathBuf::from(exec2.worktree_path.as_ref().unwrap());
        assert_ne!(wt1, wt2);
        assert!(wt1.exists());
        assert!(wt2.exists());

        fs::write(wt1.join("a.txt"), "from cr1\n").unwrap();
        fs::write(wt2.join("b.txt"), "from cr2\n").unwrap();
        assert!(!proj_dir.join("a.txt").exists());
        assert!(!proj_dir.join("b.txt").exists());

        let diff1 = engine.diff_change_request(&proj.id, &cr1.id, true).unwrap();
        assert_eq!(diff1.files_changed, 1);

        let applied1 = engine.apply_change_request(&proj.id, &cr1.id).unwrap();
        assert_eq!(applied1.status, StudioChangeRequestStatus::Applied);
        assert!(applied1.head_checkpoint_id.is_some());
        assert_eq!(
            fs::read_to_string(proj_dir.join("a.txt")).unwrap(),
            "from cr1\n"
        );

        fs::write(proj_dir.join("b.txt"), "conflicting edit\n").unwrap();
        let err = engine.apply_change_request(&proj.id, &cr2.id).unwrap_err();
        assert!(matches!(err, StudioError::Conflict(_)), "got {err:?}");
    }

    #[test]
    fn ac16_pin_to_cr_preserves_review_context() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("proj");
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(tmp.path().join("data")),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Review Pin".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let assets_dir = proj_dir.join("assets");
        fs::create_dir_all(&assets_dir).unwrap();
        fs::write(assets_dir.join("hero.md"), "# hero\n").unwrap();
        engine.reindex_project(&proj.id).unwrap();
        let asset = engine
            .list_assets(&proj.id, None)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let review = engine
            .create_review(
                &proj.id,
                &asset.id,
                None,
                "Fix shoulder clipping",
                StudioReviewSeverity::Major,
                StudioAnchorKind::SpriteFrame,
                r#"{"frame":4}"#,
            )
            .unwrap();
        let cr = engine
            .create_change_request_from_review(&proj.id, &review.id, None)
            .unwrap();
        assert_eq!(cr.title, "Fix: Fix shoulder clipping");
        assert!(cr.brief.contains(&review.id));
        assert!(cr.brief.contains(&asset.id));
        assert!(cr.brief.contains("sprite_frame"));
        assert!(cr.brief.contains("major"));
    }

    #[test]
    fn execute_change_request_creates_default_director_subtask_when_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("proj");
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(tmp.path().join("data")),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Auto Subtask".to_string(),
                root_path: proj_dir,
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let cr = engine
            .create_change_request(
                &proj.id,
                None,
                "Add start button",
                "Wire start button on title screen",
                vec!["Starts game on click".to_string()],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        let exec = engine
            .execute_change_request(&proj.id, &cr.id, None)
            .unwrap();
        assert_eq!(exec.status, StudioChangeRequestStatus::InProgress);
        let (_, subtasks) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
        assert_eq!(subtasks.len(), 1);
        assert_eq!(subtasks[0].role_id, "director");
        assert!(subtasks[0].prompt_text.contains("Add start button"));
        assert!(subtasks[0].prompt_text.contains("Starts game on click"));
    }

    #[tokio::test]
    async fn schedule_change_request_queues_when_ongoing_and_auto_drains_on_apply() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("proj");
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(tmp.path().join("data")),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Queue Test".to_string(),
                root_path: proj_dir,
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let cr1 = engine
            .create_change_request(
                &proj.id,
                None,
                "Ticket One",
                "First ticket",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        let cr2 = engine
            .create_change_request(
                &proj.id,
                None,
                "Ticket Two",
                "Second ticket",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        let cr3 = engine
            .create_change_request(
                &proj.id,
                None,
                "Ticket Three",
                "Third ticket",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();

        let out1 = engine
            .schedule_change_request(
                &proj.id,
                &cr1.id,
                None,
                StudioCrScheduleMode::Auto,
                Some("director"),
            )
            .await
            .unwrap();
        assert_eq!(out1.decision, "started_now");
        assert_eq!(
            out1.change_request.status,
            StudioChangeRequestStatus::InProgress
        );

        let out2 = engine
            .schedule_change_request(
                &proj.id,
                &cr2.id,
                None,
                StudioCrScheduleMode::Auto,
                Some("product-manager"),
            )
            .await
            .unwrap();
        assert_eq!(out2.decision, "queued");
        assert_eq!(
            out2.change_request.status,
            StudioChangeRequestStatus::Queued
        );
        let logs2 = engine.list_cr_logs(&proj.id, &cr2.id).unwrap();
        assert!(logs2.iter().any(|l| l.message.contains("Queued")));

        let out3 = engine
            .schedule_change_request(
                &proj.id,
                &cr3.id,
                None,
                StudioCrScheduleMode::Parallel,
                None,
            )
            .await
            .unwrap();
        assert_eq!(out3.decision, "started_parallel");
        assert_eq!(
            out3.change_request.status,
            StudioChangeRequestStatus::InProgress
        );

        let _ = engine.apply_change_request(&proj.id, &cr1.id).unwrap();
        let (cr2_mid, _) = engine.get_change_request_detail(&proj.id, &cr2.id).unwrap();
        assert_eq!(cr2_mid.status, StudioChangeRequestStatus::Queued);

        if let Some(wt) = out3.change_request.worktree_path.as_deref() {
            fs::write(PathBuf::from(wt).join("cr3.txt"), "parallel output\n").unwrap();
        }
        let _ = engine.apply_change_request(&proj.id, &cr3.id).unwrap();
        let (cr2_after, _) = engine.get_change_request_detail(&proj.id, &cr2.id).unwrap();
        assert_eq!(cr2_after.status, StudioChangeRequestStatus::InProgress);
        let logs2_after = engine.list_cr_logs(&proj.id, &cr2.id).unwrap();
        assert!(
            logs2_after
                .iter()
                .any(|l| l.message.contains("Auto-started next queued"))
        );
    }

    #[test]
    fn parse_schedule_decision_handles_fenced_json() {
        assert_eq!(
            parse_schedule_decision(
                "```json\n{\"action\":\"parallel\",\"reason\":\"disjoint\"}\n```"
            ),
            Some((true, "disjoint".to_string()))
        );
        assert_eq!(
            parse_schedule_decision("{\"action\":\"queue\",\"reason\":\"shared main.ts\"}"),
            Some((false, "shared main.ts".to_string()))
        );
        assert_eq!(parse_schedule_decision("not json"), None);
    }

    #[tokio::test]
    async fn reorder_stop_continue_and_revert_lifecycle_and_queue_priority() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("proj");
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(tmp.path().join("data")),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Lifecycle Test".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let cr1 = engine
            .create_change_request(
                &proj.id,
                None,
                "First",
                "First brief",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        let cr2 = engine
            .create_change_request(
                &proj.id,
                None,
                "Second",
                "Second brief",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        let cr3 = engine
            .create_change_request(
                &proj.id,
                None,
                "Third",
                "Third brief",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();

        let reordered = engine
            .reorder_change_requests(
                &proj.id,
                vec![cr3.id.clone(), cr2.id.clone(), cr1.id.clone()],
            )
            .unwrap();
        assert_eq!(
            reordered.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec![cr3.id.as_str(), cr2.id.as_str(), cr1.id.as_str()]
        );

        let _ = engine
            .execute_change_request(&proj.id, &cr1.id, None)
            .unwrap();
        let _ = engine
            .schedule_change_request(&proj.id, &cr2.id, None, StudioCrScheduleMode::Queue, None)
            .await
            .unwrap();
        let _ = engine
            .schedule_change_request(&proj.id, &cr3.id, None, StudioCrScheduleMode::Queue, None)
            .await
            .unwrap();

        let (cr1_started, _) = engine.get_change_request_detail(&proj.id, &cr1.id).unwrap();
        let original_base_cp = cr1_started.base_checkpoint_id.clone().unwrap();

        let stopped = engine.stop_change_request(&proj.id, &cr1.id).unwrap();
        assert_eq!(stopped.status, StudioChangeRequestStatus::Paused);
        assert_eq!(
            stopped.base_checkpoint_id.as_deref(),
            Some(original_base_cp.as_str())
        );

        let continued = engine
            .continue_change_request(
                &proj.id,
                &cr1.id,
                Some("Keep existing exports"),
                StudioCrScheduleMode::Parallel,
            )
            .await
            .unwrap();
        assert_eq!(
            continued.change_request.status,
            StudioChangeRequestStatus::InProgress
        );
        assert_eq!(
            continued.change_request.base_checkpoint_id.as_deref(),
            Some(original_base_cp.as_str())
        );

        let reverted = engine
            .revert_change_request(&proj.id, &cr1.id, true)
            .unwrap();
        assert_eq!(reverted.status, StudioChangeRequestStatus::Planned);
        assert!(reverted.base_checkpoint_id.is_none());

        let (cr3_after, _) = engine.get_change_request_detail(&proj.id, &cr3.id).unwrap();
        let (cr2_after, _) = engine.get_change_request_detail(&proj.id, &cr2.id).unwrap();
        assert_eq!(cr3_after.status, StudioChangeRequestStatus::InProgress);
        assert_eq!(cr2_after.status, StudioChangeRequestStatus::Queued);
    }

    #[test]
    fn retry_cr_subtask_requeues_failed_subtask_and_validates_dependencies() {
        let dir = tempfile::tempdir().unwrap();
        let proj_dir = dir.path().join("retry-ws");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(dir.path().join("data")),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Retry Test".to_string(),
                root_path: proj_dir,
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let cr = engine
            .create_change_request(
                &proj.id,
                None,
                "Rules core",
                "Implement rules module",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        let st_failed = engine
            .create_cr_subtask(
                &proj.id,
                NewStudioCrSubtask {
                    id: "st-failed".to_string(),
                    change_request_id: cr.id.clone(),
                    project_id: proj.id.clone(),
                    role_id: "gameplay-coder".to_string(),
                    title: "Turn resolver".to_string(),
                    prompt_text: "Build turn resolver".to_string(),
                    depends_on: vec![],
                    status: StudioSubtaskStatus::Failed,
                    kind: StudioSubtaskKind::Implementation,
                    sort_order: None,
                    job_id: None,
                    thread_id: None,
                    output_paths: vec![],
                    handoff_note: Some("previous transient failure".to_string()),
                },
            )
            .unwrap();
        let _st_blocked = engine
            .create_cr_subtask(
                &proj.id,
                NewStudioCrSubtask {
                    id: "st-blocked".to_string(),
                    change_request_id: cr.id.clone(),
                    project_id: proj.id.clone(),
                    role_id: "gameplay-coder".to_string(),
                    title: "Mission acceptance test".to_string(),
                    prompt_text: "Run mission tests".to_string(),
                    depends_on: vec![st_failed.id.clone()],
                    status: StudioSubtaskStatus::Pending,
                    kind: StudioSubtaskKind::Implementation,
                    sort_order: None,
                    job_id: None,
                    thread_id: None,
                    output_paths: vec![],
                    handoff_note: None,
                },
            )
            .unwrap();

        let blocked_err = engine
            .retry_cr_subtask(&proj.id, &cr.id, "st-blocked", None, false)
            .unwrap_err();
        assert!(matches!(blocked_err, StudioError::InvalidInput(_)));

        let (updated_cr, retried) = engine
            .retry_cr_subtask(
                &proj.id,
                &cr.id,
                "st-failed",
                Some("Retry with fresh context"),
                true,
            )
            .unwrap();
        assert_eq!(updated_cr.status, StudioChangeRequestStatus::InProgress);
        assert_eq!(retried.status, StudioSubtaskStatus::Running);
        assert!(retried.handoff_note.is_none());
        assert_ne!(retried.job_id.as_deref(), Some("old-job-id"));
        assert!(retried.job_id.is_some());
    }

    #[test]
    fn plan_json_is_git_portable_and_survives_fresh_database_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let proj_dir = dir.path().join("portable-ws");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let make_engine = || {
            StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(dir.path().join("data")),
                },
                Store::open(":memory:").unwrap(),
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap()
        };

        let engine1 = make_engine();
        let proj1 = engine1
            .create_project(CreateStudioProjectInput {
                name: "Portable Board".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let ms = engine1
            .create_milestone(&proj1.id, "M1 Core", "Core loop", 0, None)
            .unwrap();
        let cr = engine1
            .create_change_request(
                &proj1.id,
                Some(ms.id.clone()),
                "Rules engine",
                "Pure integer core",
                vec!["No floats".to_string()],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        let st = engine1
            .create_cr_subtask(
                &proj1.id,
                NewStudioCrSubtask {
                    id: "st-1".to_string(),
                    change_request_id: cr.id.clone(),
                    project_id: proj1.id.clone(),
                    role_id: "gameplay-coder".to_string(),
                    title: "Road graph".to_string(),
                    prompt_text: "Build road graph".to_string(),
                    depends_on: vec![],
                    status: StudioSubtaskStatus::Completed,
                    kind: StudioSubtaskKind::Implementation,
                    sort_order: None,
                    job_id: Some("local-job-1".to_string()),
                    thread_id: Some("local-thread-1".to_string()),
                    output_paths: vec!["src/rules/graph.ts".to_string()],
                    handoff_note: Some("Implemented integer road graph".to_string()),
                },
            )
            .unwrap();
        let _ = engine1
            .store_update_change_request(
                &proj1.id,
                &cr.id,
                StudioChangeRequestPatch {
                    worktree_path: Some(Some("/tmp/local-wt".to_string())),
                    base_checkpoint_id: Some(Some("cp-local".to_string())),
                    ..Default::default()
                },
            )
            .unwrap();

        let plan_raw =
            fs::read_to_string(proj_dir.join(meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH))
                .unwrap();
        assert!(!plan_raw.contains("projectId"));
        assert!(!plan_raw.contains("worktreePath"));
        assert!(!plan_raw.contains("baseCheckpointId"));
        assert!(!plan_raw.contains("jobId"));
        assert!(!plan_raw.contains("threadId"));

        let runtime_raw = fs::read_to_string(
            proj_dir.join(meerai_studio_core::kernel::STUDIO_BOARD_RUNTIME_REL_PATH),
        )
        .unwrap();
        assert!(runtime_raw.contains("cp-local"));
        assert!(runtime_raw.contains("local-job-1"));

        let engine2 = make_engine();
        let proj2 = engine2
            .create_project(CreateStudioProjectInput {
                name: "Portable Board".to_string(),
                root_path: proj_dir,
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: false,
            })
            .unwrap();
        let milestones = engine2.list_milestones(&proj2.id).unwrap();
        assert_eq!(milestones.len(), 1);
        assert_eq!(milestones[0].id, ms.id);
        let (reloaded_cr, reloaded_sts) = engine2
            .get_change_request_detail(&proj2.id, &cr.id)
            .unwrap();
        assert_eq!(reloaded_cr.title, "Rules engine");
        assert_eq!(reloaded_cr.project_id, proj2.id);
        assert_eq!(reloaded_sts.len(), 1);
        assert_eq!(reloaded_sts[0].id, st.id);
        assert_eq!(reloaded_sts[0].status, StudioSubtaskStatus::Completed);
        assert_eq!(
            reloaded_sts[0].handoff_note.as_deref(),
            Some("Implemented integer road graph")
        );
    }

    #[test]
    fn jira_board_columns_issue_keys_and_hierarchical_subtask_moves_persist() {
        let dir = tempfile::tempdir().unwrap();
        let proj_dir = dir.path().join("jira-board-ws");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(dir.path().join("data")),
            },
            Store::open(":memory:").unwrap(),
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Kanban Alpha".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let defaults = engine.list_board_columns(&proj.id).unwrap();
        assert_eq!(defaults.len(), 5);
        let custom = engine.create_board_column(&proj.id, "Blocked").unwrap();
        assert_eq!(custom.id, "blocked");
        let renamed = engine
            .rename_board_column(&proj.id, "blocked", "On Hold")
            .unwrap();
        assert_eq!(renamed.label, "On Hold");
        assert!(engine.delete_board_column(&proj.id, "backlog").is_err());

        let cr1 = engine
            .create_change_request_with_meta(
                &proj.id,
                None,
                "Parent One",
                "First task",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
                None,
                Some(StudioIssuePriority::Urgent),
                Some("gameplay-coder".to_string()),
                Some(custom.id.clone()),
                Some(StudioTicketOrigin::ProductManager),
            )
            .unwrap();
        let cr2 = engine
            .create_change_request_with_meta(
                &proj.id,
                None,
                "Parent Two",
                "Second task",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
                None,
                Some(StudioIssuePriority::Low),
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(cr1.issue_key, "KAN-101");
        assert_eq!(cr2.issue_key, "KAN-102");
        assert_eq!(cr1.priority, StudioIssuePriority::Urgent);
        assert_eq!(cr1.assignee.as_deref(), Some("gameplay-coder"));
        assert_eq!(cr1.origin, StudioTicketOrigin::ProductManager);
        assert_eq!(cr2.origin, StudioTicketOrigin::Operator);
        assert_eq!(cr1.column_id.as_deref(), Some("blocked"));

        let (_, st_a) = engine
            .add_cr_subtask(&proj.id, &cr1.id, "Sub A", None, None, None)
            .unwrap();
        assert_eq!(st_a.role_id, "gameplay-coder");
        let (_, st_b) = engine
            .add_cr_subtask(&proj.id, &cr1.id, "Sub B", Some("dev"), None, None)
            .unwrap();

        let (src, reordered) = engine
            .move_cr_subtask(&proj.id, &st_b.id, &cr1.id, 0)
            .unwrap();
        assert_eq!(src, cr1.id);
        assert_eq!(reordered.sort_order, 0);
        let list_after_reorder = engine.list_cr_subtasks(&proj.id, &cr1.id).unwrap();
        assert_eq!(
            list_after_reorder
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            vec![st_b.id.as_str(), st_a.id.as_str()]
        );

        let (src2, moved) = engine
            .move_cr_subtask(&proj.id, &st_a.id, &cr2.id, 0)
            .unwrap();
        assert_eq!(src2, cr1.id);
        assert_eq!(moved.change_request_id, cr2.id);
        assert_eq!(engine.list_cr_subtasks(&proj.id, &cr1.id).unwrap().len(), 1);
        assert_eq!(engine.list_cr_subtasks(&proj.id, &cr2.id).unwrap().len(), 1);

        let (_, done_st) = engine
            .patch_cr_subtask(
                &proj.id,
                &cr2.id,
                &st_a.id,
                StudioCrSubtaskPatch {
                    title: Some("Sub A Updated".to_string()),
                    status: Some(StudioSubtaskStatus::Completed),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(done_st.title, "Sub A Updated");
        assert_eq!(done_st.status, StudioSubtaskStatus::Completed);
        assert!(done_st.completed_at_ms.is_some());

        assert!(engine.delete_board_column(&proj.id, &custom.id).unwrap());
        let cr1_after = engine
            .get_change_request_detail(&proj.id, &cr1.id)
            .unwrap()
            .0;
        assert!(cr1_after.column_id.is_none());
        assert!(
            cr1_after.history.iter().any(|h| h.kind == "created"),
            "expected created history entry, got {:?}",
            cr1_after.history
        );
        assert!(
            cr1_after
                .history
                .iter()
                .any(|h| h.kind == "subtask_added" && h.summary.contains("Sub A")),
            "expected subtask_added history entry, got {:?}",
            cr1_after.history
        );
        assert!(
            cr1_after.history.iter().any(|h| h.kind == "subtask_moved"),
            "expected subtask_moved history entry, got {:?}",
            cr1_after.history
        );
    }

    #[test]
    fn autonomous_reviewer_loops_fixes_up_to_3_rounds_and_scoped_commits() {
        use crate::board_store::{StudioCrReviewOutcome, StudioReviewVerdict};
        use meerai_store::{StudioAutomationPolicy, StudioReviewAutomationMode};

        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("auto-review-repo");
        let data_dir = tmp.path().join("studio-data");
        init_git_repo(&proj_dir);
        fs::create_dir_all(&data_dir).unwrap();

        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(data_dir),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();

        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Auto Review Demo".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: false,
            })
            .unwrap();

        // Default policy is Autonomous, auto_commit=true, max_review_rounds=3, critic-qa.
        let default_policy = engine.get_project_automation_policy(&proj.id).unwrap();
        assert_eq!(default_policy.mode, StudioReviewAutomationMode::Autonomous);
        assert!(default_policy.auto_commit);
        assert_eq!(default_policy.max_review_rounds, 3);
        assert_eq!(default_policy.reviewer_role, "critic-qa");

        // Leave an unrelated dirty file in the workspace.
        fs::write(proj_dir.join("unrelated.txt"), "do not commit me\n").unwrap();

        let cr = engine
            .create_change_request(
                &proj.id,
                None,
                "Add hero module",
                "Create src/hero.ts",
                vec!["Exports Hero".to_string()],
                Some(StudioExecutionMode::GitWorktree),
            )
            .unwrap();
        let exec = engine
            .execute_change_request(&proj.id, &cr.id, Some(StudioExecutionMode::GitWorktree))
            .unwrap();
        let wt_path = PathBuf::from(exec.worktree_path.as_ref().unwrap());
        fs::create_dir_all(wt_path.join("src")).unwrap();
        fs::write(wt_path.join("src/hero.ts"), "export const hero = 1;\n").unwrap();

        let impl_st = engine
            .list_cr_subtasks(&proj.id, &cr.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        engine.advance_cr_dag_after_subtask(
            &proj.id,
            &cr.id,
            &impl_st.id,
            StudioSubtaskStatus::Completed,
            Some("Created src/hero.ts".to_string()),
            exec.worktree_path.as_deref(),
        );

        let (cr_r1, sts_r1) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
        assert_eq!(cr_r1.status, StudioChangeRequestStatus::InReview);
        assert_eq!(cr_r1.review_round, 1);
        let review1 = sts_r1
            .iter()
            .find(|s| s.kind == StudioSubtaskKind::Review)
            .expect("review subtask round 1");

        // Rich needs-review exposes full CR metadata while in review.
        let nr = engine.list_needs_review(&proj.id).unwrap();
        assert_eq!(nr.change_requests.len(), 1);
        assert_eq!(nr.change_requests[0].issue_key, cr_r1.issue_key);
        assert_eq!(nr.change_requests[0].files_changed, 1);
        assert!(nr.change_requests[0].reviewer_running);

        // Reviewer requests changes -> spawns Fix subtask.
        let _ = engine.update_cr_subtask(
            &proj.id,
            &review1.id,
            StudioCrSubtaskPatch {
                review_outcome: Some(Some(StudioCrReviewOutcome {
                    verdict: StudioReviewVerdict::ChangesRequested,
                    summary: "Missing type export".to_string(),
                    feedback: vec!["Export Hero type".to_string()],
                })),
                ..Default::default()
            },
        );
        engine.advance_cr_dag_after_subtask(
            &proj.id,
            &cr.id,
            &review1.id,
            StudioSubtaskStatus::Completed,
            None,
            exec.worktree_path.as_deref(),
        );
        let (cr_fix1, sts_fix1) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
        assert_eq!(cr_fix1.status, StudioChangeRequestStatus::InProgress);
        let fix1 = sts_fix1
            .iter()
            .find(|s| s.kind == StudioSubtaskKind::Fix)
            .expect("fix subtask round 1");

        // Fix completes -> spawns Review round 2.
        fs::write(
            wt_path.join("src/hero.ts"),
            "export type Hero = { id: number };\nexport const hero: Hero = { id: 1 };\n",
        )
        .unwrap();
        engine.advance_cr_dag_after_subtask(
            &proj.id,
            &cr.id,
            &fix1.id,
            StudioSubtaskStatus::Completed,
            Some("Added Hero type".to_string()),
            exec.worktree_path.as_deref(),
        );
        let (cr_r2, sts_r2) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
        assert_eq!(cr_r2.review_round, 2);
        let review2 = sts_r2
            .iter()
            .rev()
            .find(|s| s.kind == StudioSubtaskKind::Review)
            .expect("review subtask round 2");

        // Review round 2 approves -> auto-applies + scoped auto-commits only src/hero.ts + studio/plan.json.
        let _ = engine.update_cr_subtask(
            &proj.id,
            &review2.id,
            StudioCrSubtaskPatch {
                review_outcome: Some(Some(StudioCrReviewOutcome {
                    verdict: StudioReviewVerdict::Approved,
                    summary: "Looks clean and complete".to_string(),
                    feedback: vec![],
                })),
                ..Default::default()
            },
        );
        engine.advance_cr_dag_after_subtask(
            &proj.id,
            &cr.id,
            &review2.id,
            StudioSubtaskStatus::Completed,
            None,
            exec.worktree_path.as_deref(),
        );

        let (applied, _) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
        assert_eq!(applied.status, StudioChangeRequestStatus::Applied);
        assert_eq!(
            applied.last_review_verdict,
            Some(StudioReviewVerdict::Approved)
        );
        assert!(applied.commit_sha.is_some());
        assert!(proj_dir.join("src/hero.ts").is_file());

        // Verify unrelated.txt stayed uncommitted while src/hero.ts and studio/plan.json are clean.
        let changes = engine.list_project_git_changes(&proj.id).unwrap();
        assert!(changes.entries.iter().any(|e| e.path == "unrelated.txt"));
        assert!(!changes.entries.iter().any(|e| e.path == "src/hero.ts"));
        assert!(
            !changes
                .entries
                .iter()
                .any(|e| e.path == meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH)
        );

        // Now verify max_review_rounds=1 escalates after a single rejection.
        engine
            .update_project_automation_policy(
                &proj.id,
                StudioAutomationPolicy {
                    mode: StudioReviewAutomationMode::Autonomous,
                    auto_commit: true,
                    max_review_rounds: 1,
                    reviewer_role: "critic-qa".to_string(),
                },
            )
            .unwrap();
        let cr2 = engine
            .create_change_request(
                &proj.id,
                None,
                "Second ticket",
                "Check escalation",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        engine
            .execute_change_request(&proj.id, &cr2.id, None)
            .unwrap();
        let st2 = engine
            .list_cr_subtasks(&proj.id, &cr2.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        engine.advance_cr_dag_after_subtask(
            &proj.id,
            &cr2.id,
            &st2.id,
            StudioSubtaskStatus::Completed,
            Some("Done".to_string()),
            None,
        );
        let rev2 = engine
            .list_cr_subtasks(&proj.id, &cr2.id)
            .unwrap()
            .into_iter()
            .find(|s| s.kind == StudioSubtaskKind::Review)
            .unwrap();
        engine.advance_cr_dag_after_subtask(
            &proj.id,
            &cr2.id,
            &rev2.id,
            StudioSubtaskStatus::Completed,
            Some("{\"verdict\":\"request_changes\",\"summary\":\"Still broken\",\"feedback\":[\"Fix it\"]}".to_string()),
            None,
        );
        let escalated = engine
            .get_change_request_detail(&proj.id, &cr2.id)
            .unwrap()
            .0;
        assert_eq!(escalated.status, StudioChangeRequestStatus::InReview);
        assert_eq!(
            escalated.last_review_verdict,
            Some(StudioReviewVerdict::Escalated)
        );
        assert!(
            escalated
                .last_review_summary
                .as_deref()
                .unwrap_or("")
                .contains("Max automated review rounds reached (1/1)")
        );

        // Verify Manual mode skips auto-review.
        engine
            .update_project_automation_policy(
                &proj.id,
                StudioAutomationPolicy {
                    mode: StudioReviewAutomationMode::Manual,
                    auto_commit: false,
                    max_review_rounds: 3,
                    reviewer_role: "critic-qa".to_string(),
                },
            )
            .unwrap();
        let cr3 = engine
            .create_change_request(
                &proj.id,
                None,
                "Manual ticket",
                "No auto review",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        engine
            .execute_change_request(&proj.id, &cr3.id, None)
            .unwrap();
        let st3 = engine
            .list_cr_subtasks(&proj.id, &cr3.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        engine.advance_cr_dag_after_subtask(
            &proj.id,
            &cr3.id,
            &st3.id,
            StudioSubtaskStatus::Completed,
            Some("Done".to_string()),
            None,
        );
        let (cr3_after, sts3_after) = engine.get_change_request_detail(&proj.id, &cr3.id).unwrap();
        assert_eq!(cr3_after.status, StudioChangeRequestStatus::InReview);
        assert_eq!(cr3_after.review_round, 0);
        assert!(
            !sts3_after
                .iter()
                .any(|s| s.kind == StudioSubtaskKind::Review)
        );
    }

    #[test]
    fn resume_active_change_requests_resumes_interrupted_in_progress_and_unreviewed_in_review() {
        use crate::board_store::StudioReviewVerdict;
        use meerai_store::{StudioAutomationPolicy, StudioJobStatus, StudioReviewAutomationMode};

        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("resume-repo");
        let data_dir = tmp.path().join("studio-data");
        init_git_repo(&proj_dir);
        fs::create_dir_all(&data_dir).unwrap();

        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(data_dir),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();

        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Resume Demo".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: false,
            })
            .unwrap();

        let cr_ip = engine
            .create_change_request(
                &proj.id,
                None,
                "Interrupted ticket",
                "Finish hero",
                vec![],
                Some(StudioExecutionMode::GitWorktree),
            )
            .unwrap();
        let exec_ip = engine
            .execute_change_request(&proj.id, &cr_ip.id, Some(StudioExecutionMode::GitWorktree))
            .unwrap();
        let wt_ip = PathBuf::from(exec_ip.worktree_path.as_ref().unwrap());
        fs::write(wt_ip.join("wip.txt"), "partial\n").unwrap();
        let st_ip = engine
            .list_cr_subtasks(&proj.id, &cr_ip.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let old_job_id = st_ip.job_id.clone().unwrap();
        let old_job = engine
            .store()
            .studio()
            .get_job(&old_job_id)
            .unwrap()
            .unwrap();
        let mut params: serde_json::Value = serde_json::from_str(&old_job.params_json).unwrap();
        params["sessionId"] = serde_json::Value::String("sess_prev_123".to_string());
        engine
            .store()
            .studio()
            .update_job(
                &old_job_id,
                meerai_store::StudioGenerationJobPatch {
                    params_json: Some(params.to_string()),
                    status: Some(StudioJobStatus::Running),
                    ..Default::default()
                },
            )
            .unwrap();

        let cr_live = engine
            .create_change_request(
                &proj.id,
                None,
                "Live ticket",
                "Already running",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        engine
            .execute_change_request(&proj.id, &cr_live.id, None)
            .unwrap();
        let st_live = engine
            .list_cr_subtasks(&proj.id, &cr_live.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let live_job_id = st_live.job_id.clone().unwrap();
        engine.mark_job_live(&live_job_id);

        let cr_unrev = engine
            .create_change_request(
                &proj.id,
                None,
                "Unreviewed ticket",
                "Needs review",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        engine
            .store_update_change_request(
                &proj.id,
                &cr_unrev.id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InReview),
                    ..Default::default()
                },
            )
            .unwrap();

        let cr_esc = engine
            .create_change_request(
                &proj.id,
                None,
                "Escalated ticket",
                "Wait for human",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        engine
            .store_update_change_request(
                &proj.id,
                &cr_esc.id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InReview),
                    last_review_verdict: Some(Some(StudioReviewVerdict::Escalated)),
                    last_review_summary: Some(Some("Needs human input".to_string())),
                    ..Default::default()
                },
            )
            .unwrap();

        let cr_appr = engine
            .create_change_request(
                &proj.id,
                None,
                "Approved ticket",
                "Ready to apply and commit",
                vec![],
                Some(StudioExecutionMode::GitWorktree),
            )
            .unwrap();
        let exec_appr = engine
            .execute_change_request(
                &proj.id,
                &cr_appr.id,
                Some(StudioExecutionMode::GitWorktree),
            )
            .unwrap();
        let wt_appr = PathBuf::from(exec_appr.worktree_path.as_ref().unwrap());
        fs::write(wt_appr.join("approved.txt"), "done\n").unwrap();
        fs::write(proj_dir.join("dirty_other.txt"), "keep dirty\n").unwrap();
        let st_appr = engine
            .list_cr_subtasks(&proj.id, &cr_appr.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        engine
            .update_cr_subtask(
                &proj.id,
                &st_appr.id,
                StudioCrSubtaskPatch {
                    status: Some(StudioSubtaskStatus::Completed),
                    ..Default::default()
                },
            )
            .unwrap();
        engine
            .store_update_change_request(
                &proj.id,
                &cr_appr.id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InReview),
                    last_review_verdict: Some(Some(StudioReviewVerdict::Approved)),
                    last_review_summary: Some(Some("Approved earlier".to_string())),
                    ..Default::default()
                },
            )
            .unwrap();

        let report = engine.resume_active_change_requests(&proj.id).unwrap();
        assert_eq!(report.resumed_in_progress, vec![cr_ip.id.clone()]);
        assert_eq!(report.started_reviews, vec![cr_unrev.id.clone()]);
        assert_eq!(report.auto_applied, vec![cr_appr.id.clone()]);

        let old_job_after = engine
            .store()
            .studio()
            .get_job(&old_job_id)
            .unwrap()
            .unwrap();
        assert_eq!(old_job_after.status, StudioJobStatus::Interrupted);

        let st_ip_after = engine
            .list_cr_subtasks(&proj.id, &cr_ip.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let new_job_id = st_ip_after.job_id.unwrap();
        assert_ne!(new_job_id, old_job_id);
        let new_job = engine
            .store()
            .studio()
            .get_job(&new_job_id)
            .unwrap()
            .unwrap();
        assert!(new_job.prompt_text.contains("wip.txt"));
        assert!(
            new_job
                .params_json
                .contains("\"resumeSessionId\":\"sess_prev_123\"")
        );

        let st_live_after = engine
            .list_cr_subtasks(&proj.id, &cr_live.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(st_live_after.job_id.as_deref(), Some(live_job_id.as_str()));

        let esc_after = engine
            .get_change_request_detail(&proj.id, &cr_esc.id)
            .unwrap();
        assert_eq!(esc_after.0.review_round, 0);
        assert!(esc_after.1.is_empty());

        let appr_after = engine
            .get_change_request_detail(&proj.id, &cr_appr.id)
            .unwrap()
            .0;
        assert_eq!(appr_after.status, StudioChangeRequestStatus::Applied);
        assert!(appr_after.commit_sha.is_some());
        let changes = engine.list_project_git_changes(&proj.id).unwrap();
        assert!(changes.entries.iter().any(|e| e.path == "dirty_other.txt"));
        assert!(!changes.entries.iter().any(|e| e.path == "approved.txt"));

        // Manual mode must not auto-review unreviewed In Review tickets.
        engine
            .update_project_automation_policy(
                &proj.id,
                StudioAutomationPolicy {
                    mode: StudioReviewAutomationMode::Manual,
                    auto_commit: false,
                    max_review_rounds: 3,
                    reviewer_role: "critic-qa".to_string(),
                },
            )
            .unwrap();
        let cr_manual = engine
            .create_change_request(
                &proj.id,
                None,
                "Manual in review",
                "Stay manual",
                vec![],
                Some(StudioExecutionMode::CheckpointDirect),
            )
            .unwrap();
        engine
            .store_update_change_request(
                &proj.id,
                &cr_manual.id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InReview),
                    ..Default::default()
                },
            )
            .unwrap();
        let manual_report = engine.resume_active_change_requests(&proj.id).unwrap();
        assert!(!manual_report.started_reviews.contains(&cr_manual.id));
    }
}
