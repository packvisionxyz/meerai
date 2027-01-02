use std::path::{Path, PathBuf};

use globset::{GlobBuilder, GlobMatcher};
use meerai_core::env::home_dir;

use crate::rule::{ActionSelector, PermissionAction};

pub(crate) const MATCH_ALL: &str = "*";

pub(crate) fn is_path_action(action: PermissionAction) -> bool {
    matches!(
        action,
        PermissionAction::Read | PermissionAction::Edit | PermissionAction::ExternalDirectory
    )
}

#[derive(Debug)]
pub(crate) struct Candidate<'a> {
    action: PermissionAction,
    raw: &'a str,
    path: String,
}

impl<'a> Candidate<'a> {
    pub(crate) fn new(action: PermissionAction, resource: &'a str, workspace_root: &Path) -> Self {
        let path = if is_path_action(action) {
            normalize_path(workspace_root, resource)
        } else {
            resource.to_string()
        };
        Self {
            action,
            raw: resource,
            path,
        }
    }

    pub(crate) fn action(&self) -> PermissionAction {
        self.action
    }

    fn path(&self) -> &str {
        &self.path
    }

    fn basename(&self) -> &str {
        match self.path.rsplit_once('/') {
            Some((_, basename)) => basename,
            None => &self.path,
        }
    }

    fn text(&self) -> &str {
        self.raw
    }
}

#[derive(Clone, Debug)]
pub(crate) enum PathGlob {
    FullPath(GlobMatcher),
    Basename(GlobMatcher),
}

#[derive(Clone, Debug)]
pub(crate) enum ResourcePattern {
    MatchAll,
    Compiled {
        path: Option<PathGlob>,
        text: Option<GlobMatcher>,
    },
}

impl ResourcePattern {
    pub(crate) fn compile(
        selector: ActionSelector,
        workspace_root: &Path,
        pattern: &str,
    ) -> Result<Self, String> {
        if pattern == MATCH_ALL {
            return Ok(Self::MatchAll);
        }

        let mut needs_path = false;
        let mut needs_text = false;
        for action in PermissionAction::ALL {
            if selector.matches(action) {
                if is_path_action(action) {
                    needs_path = true;
                } else {
                    needs_text = true;
                }
            }
        }

        let path = if needs_path {
            let normalized = normalize_path(workspace_root, pattern);
            if normalized.contains('/') {
                Some(PathGlob::FullPath(compile_glob(&normalized, true)?))
            } else {
                Some(PathGlob::Basename(compile_glob(&normalized, true)?))
            }
        } else {
            None
        };
        let text = if needs_text {
            Some(compile_glob(pattern, false)?)
        } else {
            None
        };

        Ok(Self::Compiled { path, text })
    }

    pub(crate) fn matches(&self, candidate: &Candidate<'_>) -> bool {
        match self {
            Self::MatchAll => true,
            Self::Compiled { path, text } => {
                if is_path_action(candidate.action()) {
                    return match path {
                        Some(PathGlob::FullPath(glob)) => glob.is_match(candidate.path()),
                        Some(PathGlob::Basename(glob)) => glob.is_match(candidate.basename()),
                        None => false,
                    };
                }
                text.as_ref()
                    .is_some_and(|glob| glob.is_match(candidate.text()))
            }
        }
    }
}

fn compile_glob(pattern: &str, literal_separator: bool) -> Result<GlobMatcher, String> {
    GlobBuilder::new(pattern)
        .literal_separator(literal_separator)
        .backslash_escape(false)
        .build()
        .map(|glob| glob.compile_matcher())
        .map_err(|error| format!("invalid glob pattern {pattern:?}: {error}"))
}

pub(crate) fn normalize_path(workspace_root: &Path, resource: &str) -> String {
    let expanded = expand_home(resource);
    let path = PathBuf::from(&expanded);
    let stripped = path
        .strip_prefix(workspace_root)
        .map(Path::to_path_buf)
        .unwrap_or(path);
    let normalized = stripped.to_string_lossy().replace('\\', "/");
    match normalized.strip_prefix("./") {
        Some(rest) => rest.to_string(),
        None => normalized,
    }
}

fn expand_home(resource: &str) -> String {
    if resource == "~" {
        return home_dir()
            .map(|home| home.to_string_lossy().into_owned())
            .unwrap_or_else(|| resource.to_string());
    }
    match resource.strip_prefix("~/") {
        Some(rest) => home_dir()
            .map(|home| home.join(rest).to_string_lossy().into_owned())
            .unwrap_or_else(|| resource.to_string()),
        None => resource.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path_candidate(root: &str, resource: &'static str) -> Candidate<'static> {
        Candidate::new(PermissionAction::Read, resource, Path::new(root))
    }

    fn path_pattern(root: &str, pattern: &str) -> ResourcePattern {
        ResourcePattern::compile(
            ActionSelector::Action(PermissionAction::Read),
            Path::new(root),
            pattern,
        )
        .unwrap()
    }

    #[test]
    fn star_does_not_cross_directories() {
        let pattern = path_pattern(".", "src/*.rs");
        assert!(pattern.matches(&path_candidate(".", "src/main.rs")));
        assert!(!pattern.matches(&path_candidate(".", "src/nested/main.rs")));
    }

    #[test]
    fn double_star_crosses_directories() {
        let pattern = path_pattern(".", "src/**");
        assert!(pattern.matches(&path_candidate(".", "src/main.rs")));
        assert!(pattern.matches(&path_candidate(".", "src/nested/deep/main.rs")));
        assert!(!pattern.matches(&path_candidate(".", "tests/main.rs")));
    }
}
