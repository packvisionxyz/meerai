use std::fs;
use std::path::{Component, Path};

use meerai_store::{NewStudioProjectLink, StudioProjectLink};
use meerai_studio_core::kernel::sha256_hex;

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::indexer::{is_sensitive_rel_path, resolve_safe_path};

impl StudioEngine {
    pub fn create_project_link(
        &self,
        project_id: &str,
        linked_project_id: &str,
        alias: &str,
        allowed_roots: Vec<String>,
        pinned_sha256: Option<String>,
    ) -> Result<StudioProjectLink, StudioError> {
        let alias = alias.trim();
        if alias.is_empty()
            || !alias
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(StudioError::InvalidInput(
                "link alias must match [a-zA-Z0-9_-]+".to_string(),
            ));
        }
        if project_id == linked_project_id {
            return Err(StudioError::InvalidInput(
                "project cannot link to itself".to_string(),
            ));
        }
        let _ = self.get_project(project_id)?;
        let _ = self.get_project(linked_project_id)?;

        let mut normalized_roots = Vec::with_capacity(allowed_roots.len());
        for root in allowed_roots {
            let clean = normalize_rel_prefix(&root)?;
            if !clean.is_empty() {
                normalized_roots.push(clean);
            }
        }
        if normalized_roots.is_empty() {
            return Err(StudioError::InvalidInput(
                "allowed_roots must include at least one relative directory".to_string(),
            ));
        }

        let pinned = pinned_sha256
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let link = self
            .store()
            .studio()
            .upsert_project_link(NewStudioProjectLink {
                project_id: project_id.to_string(),
                linked_project_id: linked_project_id.to_string(),
                alias: alias.to_string(),
                allowed_roots: normalized_roots,
                pinned_sha256: pinned,
            })?;
        self.emit(StudioEvent::ProjectLinkUpdated {
            project_id: project_id.to_string(),
            alias: link.alias.clone(),
        });
        Ok(link)
    }

    pub fn list_project_links(
        &self,
        project_id: &str,
    ) -> Result<Vec<StudioProjectLink>, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(self.store().studio().list_project_links(project_id)?)
    }

    pub fn delete_project_link(&self, project_id: &str, alias: &str) -> Result<bool, StudioError> {
        let _ = self.get_project(project_id)?;
        let deleted = self
            .store()
            .studio()
            .delete_project_link(project_id, alias)?;
        if deleted {
            self.emit(StudioEvent::ProjectLinkUpdated {
                project_id: project_id.to_string(),
                alias: alias.to_string(),
            });
        }
        Ok(deleted)
    }

    pub fn read_linked_asset_readonly(
        &self,
        project_id: &str,
        alias: &str,
        rel_path: &str,
    ) -> Result<Vec<u8>, StudioError> {
        let links = self.list_project_links(project_id)?;
        let link = links
            .into_iter()
            .find(|l| l.alias == alias)
            .ok_or_else(|| StudioError::NotFound(format!("project link '{alias}'")))?;
        let clean_rel = normalize_rel_prefix(rel_path)?;
        if clean_rel.is_empty() {
            return Err(StudioError::InvalidInput(
                "rel_path must not be empty".to_string(),
            ));
        }
        let allowed = link
            .allowed_roots
            .iter()
            .any(|root| path_within_root(&clean_rel, root));
        if !allowed {
            return Err(StudioError::Forbidden(format!(
                "path '{clean_rel}' is outside allowed_roots for link '{alias}'"
            )));
        }
        let linked = self.get_project(&link.linked_project_id)?;
        let safe = resolve_safe_path(&linked.root_path, &clean_rel)?;
        let bytes = fs::read(&safe.path)?;
        if let Some(expected_sha) = link.pinned_sha256.as_deref() {
            let actual = sha256_hex(&bytes);
            if actual != expected_sha {
                return Err(StudioError::Conflict(format!(
                    "linked asset '{clean_rel}' sha256 mismatch: expected {expected_sha}, got {actual}"
                )));
            }
        }
        Ok(bytes)
    }
}

fn normalize_rel_prefix(raw: &str) -> Result<String, StudioError> {
    let trimmed = raw.trim().replace('\\', "/");
    let trimmed = trimmed.trim_start_matches("./").trim_end_matches('/');
    if trimmed.contains('\0') || is_sensitive_rel_path(trimmed) {
        return Err(StudioError::Forbidden(
            "sensitive or invalid linked path is forbidden".to_string(),
        ));
    }
    let path = Path::new(trimmed);
    if path.is_absolute()
        || path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(StudioError::Forbidden(
            "path traversal in linked path is forbidden".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn path_within_root(rel_path: &str, allowed_root: &str) -> bool {
    rel_path == allowed_root
        || rel_path
            .strip_prefix(allowed_root)
            .is_some_and(|rest| rest.starts_with('/'))
}
