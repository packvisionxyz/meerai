use std::collections::BTreeMap;

use crate::board_store::{
    NewStudioCrSubtask, StudioAttentionReason, StudioChangeRequest, StudioChangeRequestPatch,
    StudioChangeRequestStatus, StudioCrSubtask, StudioCrSubtaskPatch, StudioExecutionMode,
    StudioReviewVerdict, StudioSubtaskKind, StudioSubtaskStatus,
};
use crate::engine::{StudioEngine, StudioEvent};
use crate::workers::{is_studio_board_metadata_path, new_prefixed_subtask_id};
use meerai_host::StudioSessionToolProfile;

pub(crate) const COMPLETION_NUDGE_TITLE: &str = "Complete Remaining Work";

const OPEN_MARKERS: [&str; 10] = [
    "partial",
    "blocked",
    "todo",
    "not ",
    "missing",
    "skipped",
    "pending",
    "fail",
    "incomplete",
    "unmet",
];

pub(crate) fn is_completion_nudge(subtask: &StudioCrSubtask) -> bool {
    subtask.kind == StudioSubtaskKind::Fix && subtask.title == COMPLETION_NUDGE_TITLE
}

fn parse_criterion_line(line: &str) -> Option<(usize, bool)> {
    let trimmed = line.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, '-' | '*' | '•' | '`' | '>' | '#' | '_')
    });
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower.strip_prefix("ac")?;
    let rest = rest.trim_start_matches(['-', ' ', '_']);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let after = &rest[digits.len()..];
    if after.chars().next().is_some_and(char::is_alphanumeric) {
        return None;
    }
    let index: usize = digits.parse().ok()?;
    let is_done = !OPEN_MARKERS.iter().any(|marker| after.contains(marker))
        && !after.contains('❌')
        && !after.contains('⚠');
    Some((index, is_done))
}

pub fn evaluate_change_request_acceptance_criteria(
    cr: &StudioChangeRequest,
    subtasks: &[StudioCrSubtask],
) -> Vec<bool> {
    if cr.acceptance_criteria.is_empty() {
        return Vec::new();
    }
    if cr.status == StudioChangeRequestStatus::Applied
        || cr.last_review_verdict == Some(StudioReviewVerdict::Approved)
    {
        return vec![true; cr.acceptance_criteria.len()];
    }
    let notes: Vec<&str> = subtasks
        .iter()
        .filter(|s| s.kind != StudioSubtaskKind::Review)
        .filter(|s| s.status == StudioSubtaskStatus::Completed)
        .filter_map(|s| s.handoff_note.as_deref())
        .collect();
    evaluate_acceptance_criteria(&cr.acceptance_criteria, &notes)
        .into_iter()
        .map(|(_, done)| done)
        .collect()
}

pub(crate) fn evaluate_acceptance_criteria(
    criteria: &[String],
    notes: &[&str],
) -> Vec<(String, bool)> {
    let mut covered: BTreeMap<usize, bool> = BTreeMap::new();
    for note in notes {
        let mut last: BTreeMap<usize, bool> = BTreeMap::new();
        for line in note.lines() {
            if let Some((index, is_done)) = parse_criterion_line(line) {
                last.insert(index, is_done);
            }
        }
        for (index, is_done) in last {
            let entry = covered.entry(index).or_insert(false);
            *entry = *entry || is_done;
        }
    }
    criteria
        .iter()
        .enumerate()
        .map(|(idx, text)| {
            let done = covered.get(&(idx + 1)).copied().unwrap_or(false);
            (text.clone(), done)
        })
        .collect()
}

pub(crate) fn unmet_criteria(count: usize, notes: &[&str]) -> Vec<usize> {
    let mut covered: BTreeMap<usize, bool> = BTreeMap::new();
    for note in notes {
        let mut last: BTreeMap<usize, bool> = BTreeMap::new();
        for line in note.lines() {
            if let Some((index, is_done)) = parse_criterion_line(line) {
                last.insert(index, is_done);
            }
        }
        for (index, is_done) in last {
            let entry = covered.entry(index).or_insert(false);
            *entry = *entry || is_done;
        }
    }
    (1..=count)
        .filter(|index| !covered.get(index).copied().unwrap_or(false))
        .collect()
}

pub(crate) enum CompletionGate {
    Proceed,
    Held,
}

impl StudioEngine {
    fn changed_files_for_gate(&self, project_id: &str, cr: &StudioChangeRequest) -> Option<usize> {
        let authoritative = (cr.execution_mode == StudioExecutionMode::GitWorktree
            && cr.worktree_path.is_some())
            || cr.base_checkpoint_id.is_some();
        if !authoritative {
            return None;
        }
        self.diff_change_request(project_id, &cr.id, false)
            .ok()
            .map(|diff| {
                diff.files
                    .iter()
                    .filter(|f| !is_studio_board_metadata_path(&f.path))
                    .count()
            })
    }

    pub(crate) fn evaluate_completion_gate(
        &self,
        project_id: &str,
        cr: &StudioChangeRequest,
        subtasks: &[StudioCrSubtask],
        finished: Option<&StudioCrSubtask>,
        finished_note: Option<&str>,
        worktree_path: Option<&str>,
    ) -> CompletionGate {
        if finished.is_some_and(|st| st.kind == StudioSubtaskKind::Fix && !is_completion_nudge(st))
        {
            return CompletionGate::Proceed;
        }
        let impl_subtasks: Vec<&StudioCrSubtask> = subtasks
            .iter()
            .filter(|s| s.kind == StudioSubtaskKind::Implementation)
            .collect();
        let readonly_only_cr = !impl_subtasks.is_empty()
            && impl_subtasks
                .iter()
                .all(|s| self.is_readonly_role(project_id, &s.role_id));
        let no_changes =
            !readonly_only_cr && self.changed_files_for_gate(project_id, cr) == Some(0);
        let unmet = if cr.acceptance_criteria.is_empty() {
            Vec::new()
        } else {
            let mut notes: Vec<&str> = subtasks
                .iter()
                .filter(|s| s.kind != StudioSubtaskKind::Review)
                .filter(|s| s.status == StudioSubtaskStatus::Completed)
                .filter_map(|s| s.handoff_note.as_deref())
                .collect();
            if let Some(note) = finished_note {
                notes.push(note);
            }
            unmet_criteria(cr.acceptance_criteria.len(), &notes)
        };
        if !no_changes && unmet.is_empty() {
            return CompletionGate::Proceed;
        }
        let already_nudged = subtasks.iter().any(is_completion_nudge);
        if already_nudged {
            if no_changes {
                self.pause_for_missing_work(project_id, &cr.id);
                return CompletionGate::Held;
            }
            self.append_cr_log(
                project_id,
                &cr.id,
                "decision",
                "scheduler",
                format!(
                    "Worker report still leaves criteria open ({}); continuing to review",
                    format_indexes(&unmet)
                ),
            );
            return CompletionGate::Proceed;
        }
        match self.dispatch_completion_nudge(
            project_id,
            cr,
            subtasks,
            &unmet,
            no_changes,
            worktree_path,
        ) {
            Ok(()) => CompletionGate::Held,
            Err(err) => {
                self.append_cr_log(
                    project_id,
                    &cr.id,
                    "error",
                    "scheduler",
                    format!("Completion check could not start a follow-up: {err}"),
                );
                if no_changes {
                    self.pause_for_missing_work(project_id, &cr.id);
                    CompletionGate::Held
                } else {
                    CompletionGate::Proceed
                }
            }
        }
    }

    fn dispatch_completion_nudge(
        &self,
        project_id: &str,
        cr: &StudioChangeRequest,
        subtasks: &[StudioCrSubtask],
        unmet: &[usize],
        no_changes: bool,
        worktree_path: Option<&str>,
    ) -> Result<(), crate::error::StudioError> {
        let policy = self.get_project_automation_policy(project_id)?;
        let latest_outcome = subtasks
            .iter()
            .rev()
            .find_map(|s| s.review_outcome.as_ref());
        let role = if latest_outcome.is_some() {
            self.resolve_fix_role(
                project_id,
                cr,
                subtasks,
                latest_outcome,
                &policy.reviewer_role,
            )
        } else {
            subtasks
                .iter()
                .rev()
                .filter(|s| s.kind != StudioSubtaskKind::Review)
                .find(|s| {
                    !matches!(s.role_id.as_str(), "director" | "product-manager")
                        && self
                            .build_worker_session_policy(project_id, &s.role_id)
                            .is_ok_and(|p| {
                                !matches!(
                                    p.tool_profile,
                                    StudioSessionToolProfile::Readonly
                                        | StudioSessionToolProfile::ReadonlySubagent
                                        | StudioSessionToolProfile::Coordinator
                                )
                            })
                })
                .map(|s| s.role_id.clone())
                .unwrap_or_else(|| {
                    self.resolve_fix_role(project_id, cr, subtasks, None, &policy.reviewer_role)
                })
        };
        let resume_sid = subtasks
            .iter()
            .rev()
            .find(|s| s.kind != StudioSubtaskKind::Review && s.role_id == role)
            .and_then(|s| s.job_id.as_deref())
            .and_then(|jid| self.extract_job_session_id(jid));
        let mut parts = vec![meerai_core::prompt::STUDIO_CR_COMPLETION_NUDGE.to_string()];
        if let Some(outcome) = latest_outcome {
            let mut review_block = format!("Summary: {}", outcome.summary);
            if !outcome.feedback.is_empty() {
                let items = outcome
                    .feedback
                    .iter()
                    .map(|f| format!("- {f}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                review_block.push_str(&format!("\nRequired fixes:\n{items}"));
            }
            parts.push(crate::workers::wrap_untrusted_data_source(
                "review-feedback",
                &review_block,
            ));
        }
        if no_changes {
            parts.push("No files changed yet.".to_string());
            if resume_sid.is_none() && !cr.brief.trim().is_empty() {
                let brief: String = cr.brief.trim().chars().take(1500).collect();
                parts.push(format!("Brief:\n{brief}"));
            }
        }
        let open: Vec<String> = if unmet.is_empty() {
            cr.acceptance_criteria
                .iter()
                .enumerate()
                .map(|(i, c)| format!("AC{}: {c}", i + 1))
                .collect()
        } else {
            unmet
                .iter()
                .filter_map(|i| {
                    cr.acceptance_criteria
                        .get(i - 1)
                        .map(|c| format!("AC{i}: {c}"))
                })
                .collect()
        };
        if !open.is_empty() {
            parts.push(format!("Open criteria:\n{}", open.join("\n")));
        }
        let prompt = parts.join("\n\n");
        let st_id = new_prefixed_subtask_id();
        let created = self.create_cr_subtask(
            project_id,
            NewStudioCrSubtask {
                id: st_id,
                change_request_id: cr.id.clone(),
                project_id: project_id.to_string(),
                role_id: role.clone(),
                title: COMPLETION_NUDGE_TITLE.to_string(),
                prompt_text: prompt.clone(),
                depends_on: Vec::new(),
                status: StudioSubtaskStatus::Pending,
                kind: StudioSubtaskKind::Fix,
                sort_order: None,
                job_id: None,
                thread_id: None,
                output_paths: Vec::new(),
                handoff_note: None,
            },
        )?;
        let job = match self.dispatch_cr_subtask_job_with_resume(
            project_id,
            &cr.id,
            &created.id,
            &role,
            &prompt,
            worktree_path,
            true,
            resume_sid.as_deref(),
        ) {
            Ok(job) => job,
            Err(err) => {
                let _ = self.delete_cr_subtask(project_id, &created.id);
                return Err(err);
            }
        };
        let _ = self.update_cr_subtask(
            project_id,
            &created.id,
            StudioCrSubtaskPatch {
                status: Some(StudioSubtaskStatus::Running),
                job_id: Some(Some(job.id.clone())),
                actor: Some("scheduler".to_string()),
                ..Default::default()
            },
        );
        self.append_cr_log(
            project_id,
            &cr.id,
            "decision",
            "scheduler",
            if no_changes {
                format!("Worker finished with no file changes; asked {role} to do the work")
            } else {
                format!(
                    "Worker report leaves criteria open ({}); asked {role} to finish",
                    format_indexes(unmet)
                )
            },
        );
        if tokio::runtime::Handle::try_current().is_ok() {
            self.spawn_job_execution(project_id.to_string(), job.id);
        }
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr.id.clone(),
            status: StudioChangeRequestStatus::InProgress.as_str().to_string(),
        });
        Ok(())
    }

    fn pause_for_missing_work(&self, project_id: &str, cr_id: &str) {
        let _ = self.store_update_change_request(
            project_id,
            cr_id,
            StudioChangeRequestPatch {
                status: Some(StudioChangeRequestStatus::Paused),
                attention_reason: Some(Some(StudioAttentionReason::WorkIncomplete)),
                column_id: Some(None),
                actor: Some("scheduler".to_string()),
                ..Default::default()
            },
        );
        self.append_cr_log(
            project_id,
            cr_id,
            "error",
            "scheduler",
            "Worker produced no file changes after a follow-up; paused. Continue with guidance or cancel the ticket",
        );
        let _ = self.store_append_cr_history(
            project_id,
            cr_id,
            "scheduler",
            "paused",
            "No file changes after worker follow-up",
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr_id.to_string(),
            status: StudioChangeRequestStatus::Paused.as_str().to_string(),
        });
        self.try_start_next_queued_cr(project_id);
    }
}

fn format_indexes(indexes: &[usize]) -> String {
    if indexes.is_empty() {
        return "no report".to_string();
    }
    indexes
        .iter()
        .map(|i| format!("AC{i}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unmet_criteria_reads_worker_report_lines() {
        let note = "Summary\n- AC1: done — src/a.rs\n**AC2**: partial, tests missing\nAC 3 - Done\nAC4: ❌";
        assert_eq!(unmet_criteria(5, &[note]), vec![2, 4, 5]);
        assert_eq!(unmet_criteria(2, &[note, "AC2: done"]), Vec::<usize>::new());
        assert_eq!(
            unmet_criteria(1, &["Acceptance criteria are met."]),
            vec![1]
        );
    }
}
