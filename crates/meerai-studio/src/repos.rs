use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use meerai_host::StudioSessionToolProfile;
use meerai_policy::{DirAccessLevel, DirPermissionRule};
use meerai_store::{StudioProjectRepoMount, StudioRepoAccessMode, UpsertStudioProjectRepoMount};
use meerai_studio_core::kernel::{
    STUDIO_AGENTS_MD_REL_PATH, STUDIO_MANIFEST_REL_PATH, StudioManifestRepoSpec,
    StudioRepoDefaultAccess, default_issue_key_prefix, render_manifest_jsonc, validate_repo_alias,
};
use serde::{Deserialize, Serialize};

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

const MAX_REPO_AGENTS_MD_BYTES: usize = 32 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioProjectRepoView {
    pub alias: String,
    pub issue_key_prefix: Option<String>,
    pub role: Option<String>,
    pub depends_on: Vec<String>,
    pub verify_commands: Vec<String>,
    pub default_access: StudioRepoDefaultAccess,
    pub bound: bool,
    pub declared_in_manifest: bool,
    pub root_path: Option<String>,
    pub access_mode: StudioRepoAccessMode,
    pub exists_on_disk: bool,
    pub is_git_repo: bool,
    pub default_branch: Option<String>,
    pub has_agents_md: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioRepoTicketCounts {
    pub planned: u32,
    pub blocked: u32,
    pub queued: u32,
    pub in_progress: u32,
    pub in_review: u32,
    pub applied: u32,
    pub total: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioRepoGraphNode {
    pub alias: String,
    pub is_primary: bool,
    pub issue_key_prefix: Option<String>,
    pub role: Option<String>,
    pub bound: bool,
    pub access_mode: StudioRepoAccessMode,
    pub exists_on_disk: bool,
    pub is_git_repo: bool,
    pub has_agents_md: bool,
    pub depends_on: Vec<String>,
    pub ticket_counts: StudioRepoTicketCounts,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioRepoGraphEdge {
    pub from_alias: String,
    pub to_alias: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCrossRepoTicketLink {
    pub from_cr_id: String,
    pub from_issue_key: String,
    pub from_repo: String,
    pub from_status: String,
    pub to_cr_id: String,
    pub to_issue_key: String,
    pub to_repo: String,
    pub to_status: String,
    pub satisfied: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioRepoImpactWarning {
    pub upstream_repo: String,
    pub upstream_cr_id: String,
    pub upstream_issue_key: String,
    pub upstream_status: String,
    pub affected_repos: Vec<String>,
    pub affected_ticket_keys: Vec<String>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioRepoGraph {
    pub project_id: String,
    pub nodes: Vec<StudioRepoGraphNode>,
    pub repo_edges: Vec<StudioRepoGraphEdge>,
    pub ticket_links: Vec<StudioCrossRepoTicketLink>,
    pub impact_warnings: Vec<StudioRepoImpactWarning>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindStudioRepoInput {
    pub alias: String,
    pub root_path: PathBuf,
    pub access_mode: StudioRepoAccessMode,
    pub issue_key_prefix: Option<String>,
    pub role: Option<String>,
    pub depends_on: Vec<String>,
    pub verify_commands: Vec<String>,
    pub save_to_manifest: bool,
}

fn default_access_from_mode(mode: StudioRepoAccessMode) -> StudioRepoDefaultAccess {
    match mode {
        StudioRepoAccessMode::None => StudioRepoDefaultAccess::None,
        StudioRepoAccessMode::ReadOnly => StudioRepoDefaultAccess::ReadOnly,
        StudioRepoAccessMode::ReadWrite => StudioRepoDefaultAccess::ReadWrite,
    }
}

fn normalize_optional_prefix(
    raw: Option<&str>,
    alias: &str,
) -> Result<Option<String>, StudioError> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let upper = raw.to_ascii_uppercase();
    if !(2..=10).contains(&upper.len()) || !upper.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(StudioError::InvalidInput(format!(
            "issue_key_prefix for repo '{alias}' must be 2..=10 ASCII letters"
        )));
    }
    Ok(Some(upper))
}

fn normalize_string_list(items: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for item in items {
        let trimmed = item.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn build_repo_view(
    alias: String,
    spec: Option<&StudioManifestRepoSpec>,
    mount: Option<&StudioProjectRepoMount>,
) -> StudioProjectRepoView {
    let (exists_on_disk, is_git_repo, default_branch, has_agents_md) = match mount {
        Some(m) => {
            let path = Path::new(&m.root_path);
            let exists = path.is_dir();
            if exists {
                let git = meerai_host::is_git_repo(path);
                let branch = if git {
                    meerai_host::current_branch(path)
                } else {
                    None
                };
                let agents = path.join(STUDIO_AGENTS_MD_REL_PATH).is_file();
                (true, git, branch, agents)
            } else {
                (false, m.is_git_repo, m.default_branch.clone(), false)
            }
        }
        None => (false, false, None, false),
    };
    StudioProjectRepoView {
        alias,
        issue_key_prefix: spec.and_then(|s| s.issue_key_prefix.clone()),
        role: spec.and_then(|s| s.role.clone()),
        depends_on: spec.map(|s| s.depends_on.clone()).unwrap_or_default(),
        verify_commands: spec.map(|s| s.verify_commands.clone()).unwrap_or_default(),
        default_access: spec
            .map(|s| s.default_access)
            .unwrap_or(StudioRepoDefaultAccess::ReadOnly),
        bound: mount.is_some(),
        declared_in_manifest: spec.is_some(),
        root_path: mount.map(|m| m.root_path.clone()),
        access_mode: mount
            .map(|m| m.access_mode)
            .unwrap_or(StudioRepoAccessMode::None),
        exists_on_disk,
        is_git_repo,
        default_branch,
        has_agents_md,
    }
}

impl StudioEngine {
    pub fn list_project_repos(
        &self,
        project_id: &str,
    ) -> Result<Vec<StudioProjectRepoView>, StudioError> {
        let _ = self.get_project(project_id)?;
        let manifest_repos = self
            .read_manifest(project_id)
            .map(|doc| doc.manifest.repositories)
            .unwrap_or_default();
        let mounts = self.store().studio().list_project_repos(project_id)?;

        let mut specs_by_alias: BTreeMap<String, &StudioManifestRepoSpec> = BTreeMap::new();
        for spec in &manifest_repos {
            specs_by_alias.insert(spec.alias.clone(), spec);
        }
        let mut mounts_by_alias: BTreeMap<String, &StudioProjectRepoMount> = BTreeMap::new();
        for mount in &mounts {
            mounts_by_alias.insert(mount.alias.clone(), mount);
        }

        let mut aliases: BTreeSet<String> = BTreeSet::new();
        aliases.extend(specs_by_alias.keys().cloned());
        aliases.extend(mounts_by_alias.keys().cloned());

        Ok(aliases
            .into_iter()
            .map(|alias| {
                build_repo_view(
                    alias.clone(),
                    specs_by_alias.get(&alias).copied(),
                    mounts_by_alias.get(&alias).copied(),
                )
            })
            .collect())
    }

    pub fn bind_project_repo(
        &self,
        project_id: &str,
        input: BindStudioRepoInput,
    ) -> Result<StudioProjectRepoView, StudioError> {
        let project = self.get_project(project_id)?;
        let alias = validate_repo_alias(&input.alias)
            .map_err(|err| StudioError::InvalidInput(err.to_string()))?;
        if input.root_path.as_os_str().is_empty() {
            return Err(StudioError::InvalidInput(
                "repository root_path must not be empty".to_string(),
            ));
        }
        let canonical_repo = fs::canonicalize(&input.root_path).map_err(|err| {
            StudioError::InvalidInput(format!(
                "invalid repository path '{}': {err}",
                input.root_path.display()
            ))
        })?;
        if !canonical_repo.is_dir() {
            return Err(StudioError::InvalidInput(format!(
                "repository path '{}' is not a directory",
                canonical_repo.display()
            )));
        }
        let canonical_primary = fs::canonicalize(&project.root_path)
            .unwrap_or_else(|_| PathBuf::from(&project.root_path));
        if canonical_repo == canonical_primary {
            return Err(StudioError::InvalidInput(
                "repository path cannot match the primary project root".to_string(),
            ));
        }
        let existing_mounts = self.store().studio().list_project_repos(project_id)?;
        for other in &existing_mounts {
            if other.alias == alias {
                continue;
            }
            let other_canon = fs::canonicalize(&other.root_path)
                .unwrap_or_else(|_| PathBuf::from(&other.root_path));
            if other_canon == canonical_repo {
                return Err(StudioError::Conflict(format!(
                    "directory '{}' is already mounted as '{}'",
                    canonical_repo.display(),
                    other.alias
                )));
            }
        }

        let is_git_repo = meerai_host::is_git_repo(&canonical_repo);
        let default_branch = if is_git_repo {
            meerai_host::current_branch(&canonical_repo)
        } else {
            None
        };
        let normalized_prefix =
            normalize_optional_prefix(input.issue_key_prefix.as_deref(), &alias)?;
        let saved_mount =
            self.store()
                .studio()
                .upsert_project_repo(UpsertStudioProjectRepoMount {
                    project_id: project_id.to_string(),
                    alias: alias.clone(),
                    root_path: canonical_repo.to_string_lossy().to_string(),
                    access_mode: input.access_mode,
                    is_git_repo,
                    default_branch,
                })?;

        let mut manifest_spec = None;
        if input.save_to_manifest
            && let Ok(mut doc) = self.read_manifest(project_id)
        {
            let primary_prefix = doc.manifest.issue_key_prefix.to_ascii_uppercase();
            let chosen_prefix = normalized_prefix.clone().or_else(|| {
                doc.manifest
                    .repositories
                    .iter()
                    .find(|r| r.alias == alias)
                    .and_then(|r| r.issue_key_prefix.clone())
            });
            let chosen_prefix = chosen_prefix.or_else(|| Some(default_issue_key_prefix(&alias)));
            if let Some(ref pfx) = chosen_prefix {
                if !primary_prefix.is_empty() && pfx.eq_ignore_ascii_case(&primary_prefix) {
                    return Err(StudioError::Conflict(format!(
                        "issue_key_prefix '{pfx}' conflicts with primary project prefix"
                    )));
                }
                if doc.manifest.repositories.iter().any(|r| {
                    r.alias != alias
                        && r.issue_key_prefix
                            .as_deref()
                            .is_some_and(|existing| existing.eq_ignore_ascii_case(pfx))
                }) {
                    return Err(StudioError::Conflict(format!(
                        "issue_key_prefix '{pfx}' is already used by another repository"
                    )));
                }
            }
            let depends_on = normalize_string_list(input.depends_on)
                .into_iter()
                .filter(|d| d != &alias)
                .collect();
            let verify_commands = normalize_string_list(input.verify_commands);
            let spec = StudioManifestRepoSpec {
                alias: alias.clone(),
                issue_key_prefix: chosen_prefix,
                role: input
                    .role
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned),
                default_access: default_access_from_mode(input.access_mode),
                depends_on,
                verify_commands,
            };
            if let Some(existing) = doc
                .manifest
                .repositories
                .iter_mut()
                .find(|r| r.alias == alias)
            {
                *existing = spec.clone();
            } else {
                doc.manifest.repositories.push(spec.clone());
            }
            let rendered = render_manifest_jsonc(&doc.manifest)?;
            write_file_atomic(
                &Path::new(&project.root_path).join(STUDIO_MANIFEST_REL_PATH),
                rendered.as_bytes(),
            )?;
            manifest_spec = Some(spec);
        } else if let Ok(doc) = self.read_manifest(project_id) {
            manifest_spec = doc
                .manifest
                .repositories
                .into_iter()
                .find(|r| r.alias == alias);
        }

        self.emit(StudioEvent::ProjectUpdated {
            project_id: project_id.to_string(),
        });
        Ok(build_repo_view(
            alias,
            manifest_spec.as_ref(),
            Some(&saved_mount),
        ))
    }

    pub fn unbind_project_repo(
        &self,
        project_id: &str,
        alias: &str,
        remove_from_manifest: bool,
    ) -> Result<bool, StudioError> {
        let project = self.get_project(project_id)?;
        let clean_alias =
            validate_repo_alias(alias).map_err(|err| StudioError::InvalidInput(err.to_string()))?;
        let deleted = self
            .store()
            .studio()
            .delete_project_repo(project_id, &clean_alias)?;
        let mut removed_manifest = false;
        if remove_from_manifest && let Ok(mut doc) = self.read_manifest(project_id) {
            let before = doc.manifest.repositories.len();
            doc.manifest.repositories.retain(|r| r.alias != clean_alias);
            if doc.manifest.repositories.len() != before {
                let rendered = render_manifest_jsonc(&doc.manifest)?;
                write_file_atomic(
                    &Path::new(&project.root_path).join(STUDIO_MANIFEST_REL_PATH),
                    rendered.as_bytes(),
                )?;
                removed_manifest = true;
            }
        }
        if deleted || removed_manifest {
            self.emit(StudioEvent::ProjectUpdated {
                project_id: project_id.to_string(),
            });
        }
        Ok(deleted || removed_manifest)
    }

    pub fn resolve_project_root_for_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
        require_write: bool,
    ) -> Result<PathBuf, StudioError> {
        let project = self.get_project(project_id)?;
        let Some(raw) = repo_alias.map(str::trim).filter(|s| !s.is_empty()) else {
            return fs::canonicalize(&project.root_path)
                .map_err(|err| StudioError::Io(err.to_string()));
        };
        if raw.eq_ignore_ascii_case("primary") {
            return fs::canonicalize(&project.root_path)
                .map_err(|err| StudioError::Io(err.to_string()));
        }
        let alias =
            validate_repo_alias(raw).map_err(|err| StudioError::InvalidInput(err.to_string()))?;
        let mount = self
            .store()
            .studio()
            .get_project_repo(project_id, &alias)?
            .ok_or_else(|| {
                StudioError::NotFound(format!("repository '{alias}' is not bound locally"))
            })?;
        if mount.access_mode == StudioRepoAccessMode::None {
            return Err(StudioError::Forbidden(format!(
                "repository '{alias}' access mode is set to 'none'"
            )));
        }
        if require_write && mount.access_mode != StudioRepoAccessMode::ReadWrite {
            return Err(StudioError::Forbidden(format!(
                "repository '{alias}' is mounted read-only"
            )));
        }
        let canon = fs::canonicalize(&mount.root_path).map_err(|err| {
            StudioError::NotFound(format!(
                "repository '{alias}' path '{}' is unavailable: {err}",
                mount.root_path
            ))
        })?;
        if !canon.is_dir() {
            return Err(StudioError::NotFound(format!(
                "repository '{alias}' path '{}' is not a directory",
                canon.display()
            )));
        }
        Ok(canon)
    }

    pub fn read_repo_agents_md(
        &self,
        project_id: &str,
        alias: &str,
    ) -> Result<Option<String>, StudioError> {
        let root = self.resolve_project_root_for_repo(project_id, Some(alias), false)?;
        let path = root.join(STUDIO_AGENTS_MD_REL_PATH);
        if !path.is_file() {
            return Ok(None);
        }
        let canon = fs::canonicalize(&path)?;
        if !canon.starts_with(&root) {
            return Err(StudioError::Forbidden(format!(
                "AGENTS.md in repository '{alias}' escapes repository root"
            )));
        }
        let raw = fs::read_to_string(&canon)?;
        if raw.trim().is_empty() {
            return Ok(None);
        }
        let capped = if raw.len() > MAX_REPO_AGENTS_MD_BYTES {
            let mut end = MAX_REPO_AGENTS_MD_BYTES;
            while !raw.is_char_boundary(end) {
                end -= 1;
            }
            format!(
                "{}\n\n[truncated: {} bytes omitted]",
                &raw[..end],
                raw.len() - end
            )
        } else {
            raw
        };
        Ok(Some(meerai_agents::screen::screen_untrusted_text(
            &format!("{alias}/{STUDIO_AGENTS_MD_REL_PATH}"),
            &capped,
        )))
    }

    pub fn build_repo_extra_roots(
        &self,
        project_id: &str,
        tool_profile: StudioSessionToolProfile,
        target_repo_alias: Option<&str>,
    ) -> Vec<DirPermissionRule> {
        self.build_repo_extra_roots_scoped(project_id, tool_profile, target_repo_alias, &[])
    }

    pub fn build_repo_extra_roots_scoped(
        &self,
        project_id: &str,
        tool_profile: StudioSessionToolProfile,
        target_repo_alias: Option<&str>,
        role_repo_scope: &[String],
    ) -> Vec<DirPermissionRule> {
        let Ok(repos) = self.list_project_repos(project_id) else {
            return Vec::new();
        };
        let target = target_repo_alias
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("primary"))
            .map(|s| s.to_ascii_lowercase());
        let scope_set: BTreeSet<String> = role_repo_scope
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let allowed_deps: BTreeSet<String> = match target.as_deref() {
            Some(target_alias) => repos
                .iter()
                .find(|r| r.alias == target_alias)
                .map(|r| r.depends_on.iter().cloned().collect())
                .unwrap_or_default(),
            None => BTreeSet::new(),
        };
        let mut out = Vec::new();
        for repo in repos {
            if !repo.bound || !repo.exists_on_disk || repo.access_mode == StudioRepoAccessMode::None
            {
                continue;
            }
            let Some(root_str) = repo.root_path.as_deref() else {
                continue;
            };
            let in_role_scope = scope_set.is_empty() || scope_set.contains(&repo.alias);
            let level = match target.as_deref() {
                Some(target_alias) if repo.alias == target_alias => {
                    if !in_role_scope {
                        DirAccessLevel::Read
                    } else if !matches!(
                        tool_profile,
                        StudioSessionToolProfile::Readonly
                            | StudioSessionToolProfile::ReadonlySubagent
                            | StudioSessionToolProfile::Coordinator
                    ) && repo.access_mode == StudioRepoAccessMode::ReadWrite
                    {
                        DirAccessLevel::ReadWrite
                    } else {
                        DirAccessLevel::Read
                    }
                }
                Some(_) if allowed_deps.contains(&repo.alias) => DirAccessLevel::Read,
                Some(_) => continue,
                None => {
                    if !in_role_scope {
                        continue;
                    }
                    if !matches!(
                        tool_profile,
                        StudioSessionToolProfile::Readonly
                            | StudioSessionToolProfile::ReadonlySubagent
                            | StudioSessionToolProfile::Coordinator
                    ) && repo.access_mode == StudioRepoAccessMode::ReadWrite
                    {
                        DirAccessLevel::ReadWrite
                    } else {
                        DirAccessLevel::Read
                    }
                }
            };
            out.push(DirPermissionRule {
                path: PathBuf::from(root_str),
                level,
            });
        }
        out
    }

    pub fn get_project_repo_graph(&self, project_id: &str) -> Result<StudioRepoGraph, StudioError> {
        let project = self.get_project(project_id)?;
        let primary_prefix = self
            .read_manifest(project_id)
            .ok()
            .map(|d| d.manifest.issue_key_prefix)
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| default_issue_key_prefix(&project.name));
        let primary_root = Path::new(&project.root_path);
        let primary_exists = primary_root.is_dir();
        let primary_git = primary_exists && meerai_host::is_git_repo(primary_root);
        let primary_agents =
            primary_exists && primary_root.join(STUDIO_AGENTS_MD_REL_PATH).is_file();

        let repos = self.list_project_repos(project_id)?;
        let crs = self.list_change_requests(project_id, None, None)?;

        let mut counts_by_repo: BTreeMap<String, StudioRepoTicketCounts> = BTreeMap::new();
        for cr in &crs {
            let entry = counts_by_repo
                .entry(cr.effective_repo_alias().to_string())
                .or_default();
            entry.total += 1;
            match cr.status {
                crate::board_store::StudioChangeRequestStatus::Planned
                | crate::board_store::StudioChangeRequestStatus::Draft => entry.planned += 1,
                crate::board_store::StudioChangeRequestStatus::Blocked => entry.blocked += 1,
                crate::board_store::StudioChangeRequestStatus::Queued => entry.queued += 1,
                crate::board_store::StudioChangeRequestStatus::InProgress => entry.in_progress += 1,
                crate::board_store::StudioChangeRequestStatus::InReview => entry.in_review += 1,
                crate::board_store::StudioChangeRequestStatus::Applied => entry.applied += 1,
                _ => {}
            }
        }

        let mut nodes = vec![StudioRepoGraphNode {
            alias: "primary".to_string(),
            is_primary: true,
            issue_key_prefix: Some(primary_prefix),
            role: Some("primary".to_string()),
            bound: true,
            access_mode: StudioRepoAccessMode::ReadWrite,
            exists_on_disk: primary_exists,
            is_git_repo: primary_git,
            has_agents_md: primary_agents,
            depends_on: Vec::new(),
            ticket_counts: counts_by_repo.remove("primary").unwrap_or_default(),
        }];

        let mut repo_edges = Vec::new();
        let mut downstream_by_upstream: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for repo in &repos {
            for dep in &repo.depends_on {
                repo_edges.push(StudioRepoGraphEdge {
                    from_alias: repo.alias.clone(),
                    to_alias: dep.clone(),
                });
                downstream_by_upstream
                    .entry(dep.clone())
                    .or_default()
                    .insert(repo.alias.clone());
            }
            nodes.push(StudioRepoGraphNode {
                alias: repo.alias.clone(),
                is_primary: false,
                issue_key_prefix: repo.issue_key_prefix.clone(),
                role: repo.role.clone(),
                bound: repo.bound,
                access_mode: repo.access_mode,
                exists_on_disk: repo.exists_on_disk,
                is_git_repo: repo.is_git_repo,
                has_agents_md: repo.has_agents_md,
                depends_on: repo.depends_on.clone(),
                ticket_counts: counts_by_repo.remove(&repo.alias).unwrap_or_default(),
            });
        }

        let mut ticket_links = Vec::new();
        let mut downstream_tickets_by_upstream_cr: BTreeMap<
            String,
            (BTreeSet<String>, BTreeSet<String>),
        > = BTreeMap::new();
        for cr in &crs {
            let from_repo = cr.effective_repo_alias();
            for dep_ref in &cr.depends_on {
                let Some(dep_cr) = crs
                    .iter()
                    .find(|c| c.id == *dep_ref || c.issue_key.eq_ignore_ascii_case(dep_ref))
                else {
                    continue;
                };
                let to_repo = dep_cr.effective_repo_alias();
                if from_repo == to_repo {
                    continue;
                }
                let satisfied =
                    dep_cr.status == crate::board_store::StudioChangeRequestStatus::Applied;
                ticket_links.push(StudioCrossRepoTicketLink {
                    from_cr_id: cr.id.clone(),
                    from_issue_key: cr.issue_key.clone(),
                    from_repo: from_repo.to_string(),
                    from_status: cr.status.as_str().to_string(),
                    to_cr_id: dep_cr.id.clone(),
                    to_issue_key: dep_cr.issue_key.clone(),
                    to_repo: to_repo.to_string(),
                    to_status: dep_cr.status.as_str().to_string(),
                    satisfied,
                });
                if !satisfied {
                    let entry = downstream_tickets_by_upstream_cr
                        .entry(dep_cr.id.clone())
                        .or_default();
                    entry.0.insert(from_repo.to_string());
                    entry.1.insert(cr.issue_key.clone());
                }
            }
        }

        let mut impact_warnings = Vec::new();
        for cr in &crs {
            if !matches!(
                cr.status,
                crate::board_store::StudioChangeRequestStatus::Queued
                    | crate::board_store::StudioChangeRequestStatus::InProgress
                    | crate::board_store::StudioChangeRequestStatus::InReview
            ) {
                continue;
            }
            let upstream_repo = cr.effective_repo_alias();
            let mut affected_repos: BTreeSet<String> = downstream_by_upstream
                .get(upstream_repo)
                .cloned()
                .unwrap_or_default();
            let mut affected_ticket_keys: BTreeSet<String> = BTreeSet::new();
            if let Some((linked_repos, linked_keys)) = downstream_tickets_by_upstream_cr.get(&cr.id)
            {
                affected_repos.extend(linked_repos.iter().cloned());
                affected_ticket_keys.extend(linked_keys.iter().cloned());
            }
            affected_repos.remove(upstream_repo);
            if affected_repos.is_empty() && affected_ticket_keys.is_empty() {
                continue;
            }
            let repos_vec: Vec<String> = affected_repos.into_iter().collect();
            let tickets_vec: Vec<String> = affected_ticket_keys.into_iter().collect();
            let message = if tickets_vec.is_empty() {
                format!(
                    "{} ({}) is {} in upstream repo '{}'; downstream repo(s) {} depend on it.",
                    cr.issue_key,
                    cr.title,
                    cr.status.as_str(),
                    upstream_repo,
                    repos_vec.join(", ")
                )
            } else {
                format!(
                    "{} ({}) is {} in upstream repo '{}'; downstream repo(s) {} and ticket(s) {} depend on it.",
                    cr.issue_key,
                    cr.title,
                    cr.status.as_str(),
                    upstream_repo,
                    repos_vec.join(", "),
                    tickets_vec.join(", ")
                )
            };
            impact_warnings.push(StudioRepoImpactWarning {
                upstream_repo: upstream_repo.to_string(),
                upstream_cr_id: cr.id.clone(),
                upstream_issue_key: cr.issue_key.clone(),
                upstream_status: cr.status.as_str().to_string(),
                affected_repos: repos_vec,
                affected_ticket_keys: tickets_vec,
                message,
            });
        }

        Ok(StudioRepoGraph {
            project_id: project_id.to_string(),
            nodes,
            repo_edges,
            ticket_links,
            impact_warnings,
        })
    }

    pub fn format_project_repos_prompt(
        &self,
        project_id: &str,
        target_repo_alias: Option<&str>,
    ) -> Option<String> {
        let repos = self.list_project_repos(project_id).ok()?;
        if repos.is_empty() {
            return None;
        }
        let target = target_repo_alias
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("primary"))
            .map(|s| s.to_ascii_lowercase());
        let allowed_deps: BTreeSet<String> = match target.as_deref() {
            Some(target_alias) => repos
                .iter()
                .find(|r| r.alias == target_alias)
                .map(|r| r.depends_on.iter().cloned().collect())
                .unwrap_or_default(),
            None => BTreeSet::new(),
        };
        let mut lines = vec!["## Attached Repositories".to_string()];
        for repo in repos {
            if let Some(target_alias) = target.as_deref()
                && repo.alias != target_alias
                && !allowed_deps.contains(&repo.alias)
            {
                continue;
            }
            let prefix = repo
                .issue_key_prefix
                .as_deref()
                .map(|p| format!(", prefix: {p}"))
                .unwrap_or_default();
            let deps = if repo.depends_on.is_empty() {
                String::new()
            } else {
                format!(", depends_on: {}", repo.depends_on.join(", "))
            };
            let agents_note = if repo.has_agents_md {
                ", has AGENTS.md"
            } else {
                ""
            };
            if repo.bound && repo.exists_on_disk {
                let effective = match target.as_deref() {
                    Some(t) if repo.alias != t => "read_only (dependency)",
                    _ => repo.access_mode.as_str(),
                };
                lines.push(format!(
                    "- `{}` [access: {effective}{prefix}{deps}{agents_note}] -> `{}`",
                    repo.alias,
                    repo.root_path.as_deref().unwrap_or("")
                ));
            } else {
                lines.push(format!(
                    "- `{}` [status: unmapped{prefix}{deps}]",
                    repo.alias
                ));
            }
        }
        lines.push(
            "- Keep each repository's coding standards, linters, and `AGENTS.md` isolated to that repository.".to_string(),
        );
        Some(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{SessionOpener, SessionRegistry};
    use meerai_store::{Store, StudioModule};

    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};

    struct DummyOpener;

    #[async_trait::async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> anyhow::Result<Vec<meerai_session::SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(
            &self,
            _id: &meerai_session::SessionId,
        ) -> anyhow::Result<meerai_host::OpenedSession> {
            anyhow::bail!("unused")
        }
        async fn create_session(&self) -> anyhow::Result<meerai_host::OpenedSession> {
            anyhow::bail!("unused")
        }
        async fn fork_session(
            &self,
            _id: &meerai_session::SessionId,
            _turn_id: &meerai_agents::TurnId,
        ) -> anyhow::Result<meerai_host::OpenedSession> {
            anyhow::bail!("unused")
        }
        async fn delete_session(&self, _id: &meerai_session::SessionId) -> anyhow::Result<bool> {
            Ok(false)
        }
    }

    #[test]
    fn binds_repos_isolates_roots_and_guards_agents_md() {
        let tmp = tempfile::tempdir().unwrap();
        let primary_dir = tmp.path().join("meta");
        let api_dir = tmp.path().join("svc-api");
        let contracts_dir = tmp.path().join("pkg-contracts");
        let unrelated_dir = tmp.path().join("app-unrelated");
        let data_dir = tmp.path().join("data");
        for dir in [
            &primary_dir,
            &api_dir,
            &contracts_dir,
            &unrelated_dir,
            &data_dir,
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(api_dir.join("AGENTS.md"), "# API rules\nAPI_RULE_OK\n").unwrap();

        let outside = tmp.path().join("secret.md");
        fs::write(&outside, "LEAK").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, contracts_dir.join("AGENTS.md")).unwrap();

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
                name: "OrgStudio".to_string(),
                root_path: primary_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Dev]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let contracts = engine
            .bind_project_repo(
                &proj.id,
                BindStudioRepoInput {
                    alias: "contracts".to_string(),
                    root_path: contracts_dir.clone(),
                    access_mode: StudioRepoAccessMode::ReadOnly,
                    issue_key_prefix: Some("CON".to_string()),
                    role: Some("schemas".to_string()),
                    depends_on: Vec::new(),
                    verify_commands: Vec::new(),
                    save_to_manifest: true,
                },
            )
            .unwrap();
        assert!(contracts.bound);
        assert_eq!(contracts.access_mode, StudioRepoAccessMode::ReadOnly);

        let api = engine
            .bind_project_repo(
                &proj.id,
                BindStudioRepoInput {
                    alias: "api".to_string(),
                    root_path: api_dir.clone(),
                    access_mode: StudioRepoAccessMode::ReadWrite,
                    issue_key_prefix: Some("API".to_string()),
                    role: Some("backend".to_string()),
                    depends_on: vec!["contracts".to_string()],
                    verify_commands: vec!["cargo test".to_string()],
                    save_to_manifest: true,
                },
            )
            .unwrap();
        assert!(api.has_agents_md);

        engine
            .bind_project_repo(
                &proj.id,
                BindStudioRepoInput {
                    alias: "other".to_string(),
                    root_path: unrelated_dir.clone(),
                    access_mode: StudioRepoAccessMode::ReadWrite,
                    issue_key_prefix: Some("OTH".to_string()),
                    role: None,
                    depends_on: Vec::new(),
                    verify_commands: Vec::new(),
                    save_to_manifest: true,
                },
            )
            .unwrap();

        let manifest_raw = fs::read_to_string(primary_dir.join(STUDIO_MANIFEST_REL_PATH)).unwrap();
        assert!(manifest_raw.contains("\"alias\": \"api\""));
        assert!(!manifest_raw.contains(&api_dir.to_string_lossy().to_string()));

        let api_canon = fs::canonicalize(&api_dir).unwrap();
        let contracts_canon = fs::canonicalize(&contracts_dir).unwrap();
        let other_canon = fs::canonicalize(&unrelated_dir).unwrap();

        let targeted =
            engine.build_repo_extra_roots(&proj.id, StudioSessionToolProfile::Full, Some("api"));
        assert_eq!(targeted.len(), 2);
        assert!(
            targeted
                .iter()
                .any(|r| r.path == api_canon && r.level == DirAccessLevel::ReadWrite)
        );
        assert!(
            targeted
                .iter()
                .any(|r| r.path == contracts_canon && r.level == DirAccessLevel::Read)
        );
        assert!(!targeted.iter().any(|r| r.path == other_canon));

        let ro_clamped = engine.build_repo_extra_roots(
            &proj.id,
            StudioSessionToolProfile::Readonly,
            Some("api"),
        );
        assert!(ro_clamped.iter().all(|r| r.level == DirAccessLevel::Read));

        let api_agents = engine
            .read_repo_agents_md(&proj.id, "api")
            .unwrap()
            .unwrap();
        assert!(api_agents.contains("API_RULE_OK"));
        #[cfg(unix)]
        assert!(matches!(
            engine.read_repo_agents_md(&proj.id, "contracts"),
            Err(StudioError::Forbidden(_))
        ));

        assert!(engine.unbind_project_repo(&proj.id, "other", true).unwrap());
        assert!(unrelated_dir.is_dir());
        assert!(
            !engine
                .list_project_repos(&proj.id)
                .unwrap()
                .iter()
                .any(|r| r.alias == "other")
        );
    }

    #[test]
    fn multi_repo_tickets_cross_repo_deps_commits_and_graph() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");
        let primary_dir = tmp.path().join("primary");
        let api_dir = tmp.path().join("api-repo");
        let web_dir = tmp.path().join("web-repo");
        fs::create_dir_all(&primary_dir).unwrap();
        fs::create_dir_all(&api_dir).unwrap();
        fs::create_dir_all(&web_dir).unwrap();
        fs::write(api_dir.join("AGENTS.md"), "API_ONLY_CONVENTION\n").unwrap();
        fs::write(web_dir.join("AGENTS.md"), "WEB_ONLY_CONVENTION\n").unwrap();

        let init_git = |dir: &Path| {
            let status = std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(dir)
                .status()
                .unwrap();
            assert!(status.success());
            for (k, v) in [
                ("user.name", "Test User"),
                ("user.email", "test@example.com"),
            ] {
                assert!(
                    std::process::Command::new("git")
                        .args(["config", k, v])
                        .current_dir(dir)
                        .status()
                        .unwrap()
                        .success()
                );
            }
            fs::write(dir.join("README.md"), "init\n").unwrap();
            assert!(
                std::process::Command::new("git")
                    .args(["add", "README.md"])
                    .current_dir(dir)
                    .status()
                    .unwrap()
                    .success()
            );
            assert!(
                std::process::Command::new("git")
                    .args(["commit", "-q", "-m", "chore: init"])
                    .current_dir(dir)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        init_git(&primary_dir);
        init_git(&api_dir);
        init_git(&web_dir);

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
                name: "OrgApp".to_string(),
                root_path: primary_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Dev]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        engine
            .bind_project_repo(
                &proj.id,
                BindStudioRepoInput {
                    alias: "api".to_string(),
                    root_path: api_dir.clone(),
                    access_mode: StudioRepoAccessMode::ReadWrite,
                    issue_key_prefix: Some("API".to_string()),
                    role: Some("backend".to_string()),
                    depends_on: Vec::new(),
                    verify_commands: vec!["true".to_string()],
                    save_to_manifest: true,
                },
            )
            .unwrap();
        engine
            .bind_project_repo(
                &proj.id,
                BindStudioRepoInput {
                    alias: "web".to_string(),
                    root_path: web_dir.clone(),
                    access_mode: StudioRepoAccessMode::ReadWrite,
                    issue_key_prefix: Some("WEB".to_string()),
                    role: Some("frontend".to_string()),
                    depends_on: vec!["api".to_string()],
                    verify_commands: Vec::new(),
                    save_to_manifest: true,
                },
            )
            .unwrap();

        let primary_cr = engine
            .create_change_request_in_repo(
                &proj.id,
                None,
                None,
                "Primary docs",
                "Primary ticket",
                vec![],
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        let api_cr = engine
            .create_change_request_in_repo(
                &proj.id,
                None,
                Some("api".to_string()),
                "Add endpoint",
                "Backend change",
                vec![],
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        let web_cr = engine
            .create_change_request_in_repo(
                &proj.id,
                None,
                Some("web".to_string()),
                "Consume endpoint",
                "Frontend integration",
                vec![],
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();

        assert!(primary_cr.issue_key.ends_with("-1"));
        assert_eq!(api_cr.issue_key, "API-1");
        assert_eq!(web_cr.issue_key, "WEB-1");

        let web_cr = engine
            .update_change_request(
                &proj.id,
                &web_cr.id,
                crate::board_store::StudioChangeRequestPatch {
                    depends_on: Some(vec![api_cr.issue_key.clone()]),
                    ..Default::default()
                },
            )
            .unwrap();

        let all_before = engine.list_change_requests(&proj.id, None, None).unwrap();
        let unmet_before = crate::change_requests::unmet_cr_dependencies(&all_before, &web_cr);
        assert_eq!(unmet_before, vec!["API-1".to_string()]);

        let api_prompt = engine
            .resolve_acp_role_prompt_for_repo(&proj.id, "director", Some("api"))
            .unwrap();
        assert!(api_prompt.contains("API_ONLY_CONVENTION"));
        assert!(!api_prompt.contains("WEB_ONLY_CONVENTION"));

        engine
            .update_change_request(
                &proj.id,
                &api_cr.id,
                crate::board_store::StudioChangeRequestPatch {
                    status: Some(crate::board_store::StudioChangeRequestStatus::InProgress),
                    ..Default::default()
                },
            )
            .unwrap();

        let graph_active = engine.get_project_repo_graph(&proj.id).unwrap();
        assert!(
            graph_active
                .repo_edges
                .iter()
                .any(|e| e.from_alias == "web" && e.to_alias == "api")
        );
        assert!(
            graph_active
                .ticket_links
                .iter()
                .any(|l| l.from_issue_key == "WEB-1" && l.to_issue_key == "API-1" && !l.satisfied)
        );
        assert!(
            graph_active
                .impact_warnings
                .iter()
                .any(|w| w.upstream_issue_key == "API-1"
                    && w.affected_repos.contains(&"web".to_string())
                    && w.affected_ticket_keys.contains(&"WEB-1".to_string()))
        );

        fs::write(api_dir.join("endpoint.txt"), "ok\n").unwrap();
        let api_changes = engine
            .list_project_git_changes_in_repo(&proj.id, Some("api"))
            .unwrap();
        assert!(api_changes.is_git_repo);
        assert!(api_changes.entries.iter().any(|e| e.path == "endpoint.txt"));
        let commit_report = engine
            .commit_project_git_changes_in_repo(
                &proj.id,
                Some("api"),
                "feat(api): add endpoint (API-1)",
                Some(&["endpoint.txt".to_string()]),
            )
            .unwrap()
            .unwrap();
        assert_eq!(commit_report.files_committed, 1);

        let api_loaded = engine
            .list_change_requests(&proj.id, None, None)
            .unwrap()
            .into_iter()
            .find(|c| c.id == api_cr.id)
            .unwrap();
        assert!(
            api_loaded
                .commits
                .iter()
                .any(|c| c.sha == commit_report.commit_oid)
        );
        assert!(!api_dir.join("studio/plan.json").exists());

        engine
            .update_change_request(
                &proj.id,
                &api_cr.id,
                crate::board_store::StudioChangeRequestPatch {
                    status: Some(crate::board_store::StudioChangeRequestStatus::Applied),
                    ..Default::default()
                },
            )
            .unwrap();

        let all_after = engine.list_change_requests(&proj.id, None, None).unwrap();
        assert!(crate::change_requests::unmet_cr_dependencies(&all_after, &web_cr).is_empty());

        let graph_done = engine.get_project_repo_graph(&proj.id).unwrap();
        assert!(
            graph_done
                .ticket_links
                .iter()
                .any(|l| l.from_issue_key == "WEB-1" && l.to_issue_key == "API-1" && l.satisfied)
        );
        assert!(graph_done.impact_warnings.is_empty());
    }
}
