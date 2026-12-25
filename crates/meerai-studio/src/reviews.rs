use meerai_studio_core::extended::{PixelDiffReport, compute_rgba8_pixel_diff};

use crate::board_store::{
    NewStudioReview, NewStudioReviewComment, StudioAnchorKind, StudioAuthorKind, StudioReview,
    StudioReviewComment, StudioReviewSeverity, StudioReviewStatus,
};
use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

impl StudioEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn create_review(
        &self,
        project_id: &str,
        asset_id: &str,
        snapshot_id: Option<String>,
        title: &str,
        severity: StudioReviewSeverity,
        anchor_kind: StudioAnchorKind,
        anchor_json: &str,
    ) -> Result<StudioReview, StudioError> {
        let _ = self.get_project(project_id)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "review title must not be empty".to_string(),
            ));
        }
        if let Some(sid) = snapshot_id.as_deref() {
            let snap = self
                .store()
                .studio()
                .get_snapshot(sid)?
                .ok_or_else(|| StudioError::NotFound(format!("snapshot '{sid}'")))?;
            if snap.project_id != project_id {
                return Err(StudioError::Forbidden(
                    "snapshot does not belong to project".to_string(),
                ));
            }
        }
        let id = new_prefixed_id("rev")?;
        let review = self.store_create_review(NewStudioReview {
            id,
            project_id: project_id.to_string(),
            asset_id: asset_id.to_string(),
            snapshot_id,
            title: title.to_string(),
            severity,
            anchor_kind,
            anchor_json: anchor_json.to_string(),
        })?;
        self.emit(StudioEvent::ReviewCreated {
            project_id: project_id.to_string(),
            review_id: review.id.clone(),
        });
        Ok(review)
    }

    pub fn get_review(
        &self,
        project_id: &str,
        review_id: &str,
    ) -> Result<Option<StudioReview>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_get_review(project_id, review_id)
    }

    pub fn list_reviews(
        &self,
        project_id: &str,
        status: Option<StudioReviewStatus>,
    ) -> Result<Vec<StudioReview>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_list_reviews(project_id, status)
    }

    pub fn update_review_status(
        &self,
        project_id: &str,
        review_id: &str,
        status: StudioReviewStatus,
    ) -> Result<StudioReview, StudioError> {
        let _ = self.get_project(project_id)?;
        let updated = self
            .store_update_review_status(project_id, review_id, status)?
            .ok_or_else(|| StudioError::NotFound(format!("review '{review_id}'")))?;
        self.emit(StudioEvent::ReviewUpdated {
            project_id: project_id.to_string(),
            review_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }

    pub fn add_review_comment(
        &self,
        project_id: &str,
        review_id: &str,
        author_kind: StudioAuthorKind,
        body: &str,
    ) -> Result<StudioReviewComment, StudioError> {
        let _ = self.get_project(project_id)?;
        let existing = self
            .store_get_review(project_id, review_id)?
            .ok_or_else(|| StudioError::NotFound(format!("review '{review_id}'")))?;
        let body = body.trim();
        if body.is_empty() {
            return Err(StudioError::InvalidInput(
                "comment body must not be empty".to_string(),
            ));
        }
        let id = new_prefixed_id("cmt")?;
        let comment = self
            .store_add_review_comment(
                project_id,
                NewStudioReviewComment {
                    id,
                    review_id: review_id.to_string(),
                    author_kind,
                    body: body.to_string(),
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("review '{review_id}'")))?;
        self.emit(StudioEvent::ReviewUpdated {
            project_id: project_id.to_string(),
            review_id: review_id.to_string(),
            status: existing.status.as_str().to_string(),
        });
        Ok(comment)
    }

    pub fn list_review_comments(
        &self,
        project_id: &str,
        review_id: &str,
    ) -> Result<Vec<StudioReviewComment>, StudioError> {
        let _ = self.get_project(project_id)?;
        let _ = self
            .store_get_review(project_id, review_id)?
            .ok_or_else(|| StudioError::NotFound(format!("review '{review_id}'")))?;
        self.store_list_review_comments(project_id, review_id)
    }

    pub fn diff_snapshots_rgba8(
        &self,
        project_id: &str,
        width: u32,
        height: u32,
        baseline_rgba: &[u8],
        candidate_rgba: &[u8],
        threshold: u8,
    ) -> Result<PixelDiffReport, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(compute_rgba8_pixel_diff(
            width,
            height,
            baseline_rgba,
            candidate_rgba,
            threshold,
        )?)
    }
}

fn new_prefixed_id(prefix: &str) -> Result<String, StudioError> {
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| StudioError::Internal(e.to_string()))?;
    let hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{prefix}_{hex}"))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;
    use meerai_studio_core::kernel::STUDIO_REVIEWS_REL_PATH;

    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn create_session(&self) -> Result<OpenedSession> {
            anyhow::bail!("unused")
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            anyhow::bail!("unused")
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            anyhow::bail!("unused")
        }
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    #[test]
    fn reviews_json_is_git_portable_and_survives_fresh_database_reopen() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("proj");
        let make_engine = || {
            StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(tmp.path().join("data")),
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
                name: "Review Portable".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let rev = engine1
            .create_review(
                &proj1.id,
                "asset-hero",
                None,
                "Fix shadow seam",
                StudioReviewSeverity::Major,
                StudioAnchorKind::Camera3d,
                r#"{"cam":"hero"}"#,
            )
            .unwrap();
        let _ = engine1
            .add_review_comment(
                &proj1.id,
                &rev.id,
                StudioAuthorKind::Operator,
                "Check rim light",
            )
            .unwrap();
        let _ = engine1
            .update_review_status(&proj1.id, &rev.id, StudioReviewStatus::Approved)
            .unwrap();

        let raw = fs::read_to_string(proj_dir.join(STUDIO_REVIEWS_REL_PATH)).unwrap();
        assert!(!raw.contains("projectId"));
        assert!(!raw.contains("sessionId"));

        let engine2 = make_engine();
        let proj2 = engine2
            .create_project(CreateStudioProjectInput {
                name: "Review Portable".to_string(),
                root_path: proj_dir,
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: false,
            })
            .unwrap();
        let reviews = engine2.list_reviews(&proj2.id, None).unwrap();
        assert_eq!(reviews.len(), 1);
        assert_eq!(reviews[0].id, rev.id);
        assert_eq!(reviews[0].status, StudioReviewStatus::Approved);
        assert_eq!(reviews[0].project_id, proj2.id);
        let comments = engine2.list_review_comments(&proj2.id, &rev.id).unwrap();
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].body, "Check rim light");
    }
}
