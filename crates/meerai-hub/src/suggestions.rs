use std::env;
use std::path::{Path, PathBuf};

use meerai_core::env::find_binary_in_path;
use meerai_mcp::{McpTransport, load_workspace_only_config};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionCategory {
    Runtime,
    Mcp,
    CodingAgent,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToolSuggestionItem {
    pub id: String,
    pub name: String,
    pub category: SuggestionCategory,
    pub installed: bool,
    pub status_detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    pub install_hint: String,
    pub usage_note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CodingQuestionHint {
    pub header: String,
    pub question: String,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToolSuggestionReport {
    pub workspace: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub suggestions: Vec<ToolSuggestionItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coding_question_hint: Option<CodingQuestionHint>,
    pub user_message: String,
    pub notification_summary: String,
}

struct BuiltinSpec {
    id: &'static str,
    name: &'static str,
    category: SuggestionCategory,
    aliases: &'static [&'static str],
    source_url: Option<&'static str>,
    install_hint: &'static str,
    usage_note: &'static str,
}

const BUILTIN_SPECS: &[BuiltinSpec] = &[
    BuiltinSpec {
        id: "nodejs",
        name: "Node.js (node / npm / npx)",
        category: SuggestionCategory::Runtime,
        aliases: &["node", "nodejs", "npm", "npx", "js", "javascript", "ts"],
        source_url: Some("https://nodejs.org/"),
        install_hint: "Install Node.js LTS via nvm (`nvm install --lts`), Homebrew (`brew install node`), or https://nodejs.org/.",
        usage_note: "Required for JavaScript/TypeScript tooling and npx-based stdio MCP servers.",
    },
    BuiltinSpec {
        id: "nvm",
        name: "nvm (Node Version Manager)",
        category: SuggestionCategory::Runtime,
        aliases: &["nvm", "node-version"],
        source_url: Some("https://github.com/nvm-sh/nvm"),
        install_hint: "Install nvm (`curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.41.0/install.sh | bash` or `brew install nvm`), then run `nvm install --lts`.",
        usage_note: "Manages multiple Node.js versions cleanly per project.",
    },
    BuiltinSpec {
        id: "uv",
        name: "uv / uvx (Python package & tool runner)",
        category: SuggestionCategory::Runtime,
        aliases: &["uv", "uvx", "python", "pip"],
        source_url: Some("https://docs.astral.sh/uv/"),
        install_hint: "Install uv (`curl -LsSf https://astral.sh/uv/install.sh | sh` or `brew install uv`).",
        usage_note: "Fast Python project manager (`uv run`) and `uvx` runner for workspace tools and MCP servers.",
    },
    BuiltinSpec {
        id: "bun",
        name: "Bun (JS/TS runtime & package manager)",
        category: SuggestionCategory::Runtime,
        aliases: &["bun", "bunx", "ts", "typescript", "js", "javascript"],
        source_url: Some("https://bun.sh/"),
        install_hint: "Install Bun (`curl -fsSL https://bun.sh/install | bash` or `brew install oven-sh/tap/bun`).",
        usage_note: "Fast TypeScript/JavaScript project runner, package manager, and `bunx` tool runner.",
    },
    BuiltinSpec {
        id: "browse",
        name: "browse MCP server",
        category: SuggestionCategory::Mcp,
        aliases: &["browse", "browser", "anomalyco/browse", "mcp"],
        source_url: Some("https://github.com/anomalyco/browse"),
        install_hint: "Install and configure the `browse` MCP server from https://github.com/anomalyco/browse, then add it in Hub Workspace -> MCP Servers (or `.meerai/mcp.json`) and trust workspace MCP.",
        usage_note: "Provides browser automation and live web inspection tools via MCP.",
    },
    BuiltinSpec {
        id: "coding",
        name: "Coding execution (implementer worker + ACP agents)",
        category: SuggestionCategory::CodingAgent,
        aliases: &[
            "coding", "code", "acp", "agy", "claude", "codex", "opencode", "worker",
        ],
        source_url: None,
        install_hint: "Delegate coding to an `implementer` worker (`hub-assign` with `worker_type: \"implementer\"`). That implementer can edit directly or drive and manage ACP coding agents (`agy`, `claude`, `codex`) via `acp-run` (requiring `claude-agent-acp` / `codex-acp` or `npx` for Claude/Codex).",
        usage_note: "`acp-run` supports `agy`, `claude`, and `codex` presets; the `implementer` worker chooses and manages direct coding vs ACP delegation.",
    },
];

pub fn build_tool_suggestions(
    workspace: &Path,
    queries: &[String],
    reason: Option<&str>,
) -> ToolSuggestionReport {
    build_tool_suggestions_with_data_dir(workspace, None, queries, reason)
}

pub fn build_tool_suggestions_with_data_dir(
    workspace: &Path,
    data_dir: Option<&Path>,
    queries: &[String],
    reason: Option<&str>,
) -> ToolSuggestionReport {
    let base_path = env::var_os("PATH");
    let merged_path =
        meerai_host::binaries::build_workspace_path_env(workspace, data_dir, base_path.as_deref())
            .map(std::ffi::OsString::from);
    let nvm_dir = env::var_os("NVM_DIR").map(PathBuf::from);
    let home_dir = env::var_os("HOME").map(PathBuf::from);
    build_tool_suggestions_with_env(
        workspace,
        queries,
        reason,
        merged_path.as_deref().or(base_path.as_deref()),
        nvm_dir.as_deref(),
        home_dir.as_deref(),
    )
}

pub(crate) fn build_tool_suggestions_with_env(
    workspace: &Path,
    queries: &[String],
    reason: Option<&str>,
    path_env: Option<&std::ffi::OsStr>,
    nvm_dir: Option<&Path>,
    home_dir: Option<&Path>,
) -> ToolSuggestionReport {
    let normalized_queries: Vec<String> = queries
        .iter()
        .map(|q| q.trim().to_ascii_lowercase())
        .filter(|q| !q.is_empty())
        .collect();
    let include_all =
        normalized_queries.is_empty() || normalized_queries.iter().any(|q| q == "all");

    let mut items = Vec::new();
    let mut matched_ids = Vec::new();
    let mut custom_queries = Vec::new();

    if include_all {
        for spec in BUILTIN_SPECS {
            matched_ids.push(spec.id);
            items.push(evaluate_builtin(
                spec, workspace, path_env, nvm_dir, home_dir,
            ));
        }
    } else {
        for query in &normalized_queries {
            let mut query_matched = false;
            for spec in BUILTIN_SPECS {
                if spec_matches(spec, query) {
                    query_matched = true;
                    if !matched_ids.contains(&spec.id) {
                        matched_ids.push(spec.id);
                        items.push(evaluate_builtin(
                            spec, workspace, path_env, nvm_dir, home_dir,
                        ));
                    }
                }
            }
            if !query_matched {
                custom_queries.push(query.clone());
            }
        }
        for custom in custom_queries {
            let found = find_binary_in_path(&custom, path_env);
            let status_detail = match &found {
                Some(path) => format!("found on PATH: {}", path.display()),
                None => format!("'{custom}' not found on PATH"),
            };
            items.push(ToolSuggestionItem {
                id: custom.clone(),
                name: custom.clone(),
                category: SuggestionCategory::Custom,
                installed: found.is_some(),
                status_detail,
                source_url: None,
                install_hint: format!(
                    "Ask the user to install or configure `{custom}` on the host if needed for this workspace."
                ),
                usage_note: "Custom tool or dependency requested by the orchestrator.".to_string(),
            });
        }
    }

    let coding_question_hint = matched_ids.contains(&"coding").then(|| CodingQuestionHint {
        header: "Coding agent".to_string(),
        question: "How should the implementer handle coding work in this workspace?".to_string(),
        options: vec![
            "Implement directly".to_string(),
            "Use ACP (agy)".to_string(),
            "Use ACP (claude)".to_string(),
            "Use ACP (codex)".to_string(),
        ],
    });

    let trimmed_reason = reason
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let user_message = format_user_message(
        trimmed_reason.as_deref(),
        &items,
        coding_question_hint.as_ref(),
    );
    let notification_summary = format_notification_summary(trimmed_reason.as_deref(), &items);

    ToolSuggestionReport {
        workspace: workspace.to_string_lossy().to_string(),
        reason: trimmed_reason,
        suggestions: items,
        coding_question_hint,
        user_message,
        notification_summary,
    }
}

fn spec_matches(spec: &BuiltinSpec, query: &str) -> bool {
    if spec.id == query || spec.aliases.contains(&query) {
        return true;
    }
    spec.name.to_ascii_lowercase().contains(query)
        || spec.usage_note.to_ascii_lowercase().contains(query)
        || spec
            .source_url
            .is_some_and(|url| url.to_ascii_lowercase().contains(query))
}

fn evaluate_builtin(
    spec: &BuiltinSpec,
    workspace: &Path,
    path_env: Option<&std::ffi::OsStr>,
    nvm_dir: Option<&Path>,
    home_dir: Option<&Path>,
) -> ToolSuggestionItem {
    let (installed, status_detail) = match spec.id {
        "nodejs" => {
            let node = find_binary_in_path("node", path_env);
            let npm = find_binary_in_path("npm", path_env);
            let npx = find_binary_in_path("npx", path_env);
            match node {
                Some(path) => {
                    let extras = [
                        npm.is_some().then_some("npm"),
                        npx.is_some().then_some("npx"),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>();
                    let extra_note = if extras.is_empty() {
                        String::new()
                    } else {
                        format!(" ({} available)", extras.join(", "))
                    };
                    (
                        true,
                        format!("found node at {}{}", path.display(), extra_note),
                    )
                }
                None => (false, "node not found on PATH".to_string()),
            }
        }
        "nvm" => {
            if let Some(bin) = find_binary_in_path("nvm", path_env) {
                (true, format!("found nvm at {}", bin.display()))
            } else if let Some(script) = find_nvm_script(nvm_dir, home_dir) {
                (true, format!("found nvm script at {}", script.display()))
            } else {
                (false, "nvm not found on PATH or in ~/.nvm".to_string())
            }
        }
        "uv" => {
            let uv = find_binary_in_path("uv", path_env);
            let uvx = find_binary_in_path("uvx", path_env);
            match uv {
                Some(path) => {
                    let uvx_note = if uvx.is_some() {
                        " (uvx available)"
                    } else {
                        ""
                    };
                    (true, format!("found uv at {}{}", path.display(), uvx_note))
                }
                None => (false, "uv not found on PATH".to_string()),
            }
        }
        "bun" => {
            let bun = find_binary_in_path("bun", path_env);
            let bunx = find_binary_in_path("bunx", path_env);
            match bun {
                Some(path) => {
                    let bunx_note = if bunx.is_some() {
                        " (bunx available)"
                    } else {
                        ""
                    };
                    (
                        true,
                        format!("found bun at {}{}", path.display(), bunx_note),
                    )
                }
                None => (false, "bun not found on PATH".to_string()),
            }
        }
        "browse" => check_browse_mcp(workspace),
        "coding" => check_coding_agents(path_env),
        _ => (false, "not checked".to_string()),
    };

    ToolSuggestionItem {
        id: spec.id.to_string(),
        name: spec.name.to_string(),
        category: spec.category,
        installed,
        status_detail,
        source_url: spec.source_url.map(ToOwned::to_owned),
        install_hint: spec.install_hint.to_string(),
        usage_note: spec.usage_note.to_string(),
    }
}

fn check_browse_mcp(workspace: &Path) -> (bool, String) {
    let (cfg, _, _, sources) = load_workspace_only_config(workspace);
    let found = cfg.servers.iter().find(|server| {
        if server.name.eq_ignore_ascii_case("browse") {
            return true;
        }
        match &server.transport {
            McpTransport::Stdio { command, args, .. } => {
                command.to_ascii_lowercase().contains("browse")
                    || args
                        .iter()
                        .any(|arg| arg.to_ascii_lowercase().contains("anomalyco/browse"))
            }
            McpTransport::Http { url, .. } => url.to_ascii_lowercase().contains("browse"),
            McpTransport::Unsupported { .. } => false,
        }
    });
    match found {
        Some(server) => {
            let src = sources
                .get(&server.name)
                .copied()
                .unwrap_or("workspace MCP");
            if server.enabled {
                (true, format!("configured in {src} as '{}'", server.name))
            } else {
                (
                    false,
                    format!("configured in {src} as '{}' but disabled", server.name),
                )
            }
        }
        None => (
            false,
            "browse MCP server is not configured in .meerai/mcp.json or .mcp.json".to_string(),
        ),
    }
}

fn check_coding_agents(path_env: Option<&std::ffi::OsStr>) -> (bool, String) {
    let mut found = Vec::new();
    for bin in [
        "agy",
        "claude-agent-acp",
        "claude-code-acp",
        "codex-acp",
        "claude",
        "codex",
        "npx",
    ] {
        if find_binary_in_path(bin, path_env).is_some() {
            found.push(bin);
        }
    }
    if found.is_empty() {
        (
            false,
            "no ACP binaries (agy, claude-agent-acp, claude-code-acp, codex-acp, npx) found on PATH; implementer workers can still code directly or install node/ACP adapters".to_string(),
        )
    } else {
        (
            true,
            format!(
                "detected on PATH: {}; `acp-run` supports `agy`, `claude`, and `codex` (managed by `implementer` workers)",
                found.join(", ")
            ),
        )
    }
}

fn find_nvm_script(nvm_dir: Option<&Path>, home_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = nvm_dir {
        let candidate = dir.join("nvm.sh");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(home) = home_dir {
        let candidate = home.join(".nvm").join("nvm.sh");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn format_user_message(
    reason: Option<&str>,
    items: &[ToolSuggestionItem],
    coding_hint: Option<&CodingQuestionHint>,
) -> String {
    let mut out = String::from("Suggested setup / tooling options:\n");
    if let Some(reason) = reason {
        out.push_str(&format!("\nReason: {reason}\n"));
    }
    for item in items {
        let status = if item.installed {
            "available"
        } else {
            "missing / not configured"
        };
        out.push_str(&format!(
            "\n- **{}** (`{status}` — {}): {}",
            item.name, item.status_detail, item.install_hint
        ));
        if let Some(url) = &item.source_url {
            out.push_str(&format!(" ({url})"));
        }
    }
    if let Some(hint) = coding_hint {
        out.push_str(&format!(
            "\n\nCoding choice prompt: {} Options: {}",
            hint.question,
            hint.options.join(" | ")
        ));
    }
    out
}

fn format_notification_summary(reason: Option<&str>, items: &[ToolSuggestionItem]) -> String {
    let names: Vec<String> = items
        .iter()
        .map(|item| {
            if item.installed {
                format!("{} (ready)", item.id)
            } else {
                format!("{} (install/setup suggested)", item.id)
            }
        })
        .collect();
    match reason {
        Some(reason) => format!("{reason} — {}", names.join(", ")),
        None => format!("Setup suggestions: {}", names.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn catalog_covers_nodejs_uv_nvm_browse_mcp_and_coding_acp() {
        let dir = TempDir::new().unwrap();
        let report = build_tool_suggestions_with_env(
            dir.path(),
            &[],
            Some("Bootstrap workspace tooling"),
            None,
            None,
            None,
        );
        let ids: Vec<&str> = report.suggestions.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["nodejs", "nvm", "uv", "bun", "browse", "coding"]);
        let browse = report
            .suggestions
            .iter()
            .find(|s| s.id == "browse")
            .unwrap();
        assert!(!browse.installed);
        assert_eq!(
            browse.source_url.as_deref(),
            Some("https://github.com/anomalyco/browse")
        );
        let coding = report
            .suggestions
            .iter()
            .find(|s| s.id == "coding")
            .unwrap();
        assert!(coding.install_hint.contains("agy"));
        assert!(coding.install_hint.contains("claude"));
        assert!(coding.install_hint.contains("codex"));
        assert!(coding.install_hint.contains("implementer"));
        assert!(report.coding_question_hint.is_some());
    }

    #[test]
    fn detects_binaries_nvm_script_and_configured_browse_mcp() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        for name in ["node", "uv", "bun", "agy", "claude"] {
            fs::write(bin_dir.join(name), "#!/bin/sh\n").unwrap();
        }
        let nvm_dir = dir.path().join(".nvm");
        fs::create_dir_all(&nvm_dir).unwrap();
        fs::write(nvm_dir.join("nvm.sh"), "# nvm").unwrap();

        let meerai_dir = dir.path().join(".meerai");
        fs::create_dir_all(&meerai_dir).unwrap();
        fs::write(
            meerai_dir.join("mcp.json"),
            r#"{"mcpServers":{"browse":{"type":"local","command":"npx","args":["github:anomalyco/browse"],"enabled":true}}}"#,
        )
        .unwrap();

        let path_os = env::join_paths([&bin_dir]).unwrap();
        let report = build_tool_suggestions_with_env(
            dir.path(),
            &[
                "node".to_string(),
                "nvm".to_string(),
                "uv".to_string(),
                "bun".to_string(),
                "browse".to_string(),
                "acp".to_string(),
            ],
            None,
            Some(path_os.as_os_str()),
            Some(&nvm_dir),
            Some(dir.path()),
        );
        assert_eq!(report.suggestions.len(), 6);
        assert!(report.suggestions.iter().all(|item| item.installed));
        let coding = report
            .suggestions
            .iter()
            .find(|s| s.id == "coding")
            .unwrap();
        assert!(coding.status_detail.contains("agy"));
        assert!(coding.status_detail.contains("claude"));
    }

    #[test]
    fn supports_custom_tool_queries_outside_builtin_catalog() {
        let dir = TempDir::new().unwrap();
        let report = build_tool_suggestions_with_env(
            dir.path(),
            &["docker".to_string()],
            Some("Container build"),
            None,
            None,
            None,
        );
        assert_eq!(report.suggestions.len(), 1);
        assert_eq!(report.suggestions[0].id, "docker");
        assert_eq!(report.suggestions[0].category, SuggestionCategory::Custom);
        assert!(!report.suggestions[0].installed);
        assert!(report.user_message.contains("docker"));
        assert!(report.notification_summary.contains("Container build"));
    }

    #[test]
    fn check_coding_agents_detects_claude_code_acp() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let exe = bin_dir.join("claude-code-acp");
        fs::write(&exe, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&exe).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&exe, perms).unwrap();
        }
        let path_os = env::join_paths([&bin_dir]).unwrap();
        let (installed, detail) = check_coding_agents(Some(path_os.as_os_str()));
        assert!(installed);
        assert!(detail.contains("claude-code-acp"));
    }
}
