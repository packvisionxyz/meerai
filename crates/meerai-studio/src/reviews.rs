use meerai_store::{
    NewStudioReview, NewStudioReviewComment, StudioAnchorKind, StudioAuthorKind, StudioReview,
    StudioReviewComment, StudioReviewSeverity, StudioReviewStatus,
};
use meerai_studio_core::extended::{PixelDiffReport, compute_rgba8_pixel_diff};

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
        let review = self.store().studio().create_review(NewStudioReview {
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

    pub fn list_reviews(
        &self,
        project_id: &str,
        status: Option<StudioReviewStatus>,
    ) -> Result<Vec<StudioReview>, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(self.store().studio().list_reviews(project_id, status)?)
    }

    pub fn update_review_status(
        &self,
        project_id: &str,
        review_id: &str,
        status: StudioReviewStatus,
    ) -> Result<StudioReview, StudioError> {
        let _ = self.get_project(project_id)?;
        let existing = self
            .store()
            .studio()
            .get_review(review_id)?
            .ok_or_else(|| StudioError::NotFound(format!("review '{review_id}'")))?;
        if existing.project_id != project_id {
            return Err(StudioError::Forbidden(
                "review does not belong to project".to_string(),
            ));
        }
        let updated = self
            .store()
            .studio()
            .update_review_status(review_id, status)?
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
            .store()
            .studio()
            .get_review(review_id)?
            .ok_or_else(|| StudioError::NotFound(format!("review '{review_id}'")))?;
        if existing.project_id != project_id {
            return Err(StudioError::Forbidden(
                "review does not belong to project".to_string(),
            ));
        }
        let body = body.trim();
        if body.is_empty() {
            return Err(StudioError::InvalidInput(
                "comment body must not be empty".to_string(),
            ));
        }
        let id = new_prefixed_id("cmt")?;
        let comment = self
            .store()
            .studio()
            .add_review_comment(NewStudioReviewComment {
                id,
                review_id: review_id.to_string(),
                author_kind,
                body: body.to_string(),
            })?;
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
        let existing = self
            .store()
            .studio()
            .get_review(review_id)?
            .ok_or_else(|| StudioError::NotFound(format!("review '{review_id}'")))?;
        if existing.project_id != project_id {
            return Err(StudioError::Forbidden(
                "review does not belong to project".to_string(),
            ));
        }
        Ok(self.store().studio().list_review_comments(review_id)?)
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
