use meerai_policy::{ActionSelector, Effect, PermissionAction, PermissionRule, ToolPermissionRule};
use meerai_store::{HubAgentCapabilities, HubPermissionLevel};

pub const MCP_SEARCH_ALL_RESOURCE: &str = "_all/mcp-search";

pub struct CompiledHubCapabilities {
    pub agent_rules: Vec<PermissionRule>,
    pub capability_allows: Vec<PermissionRule>,
    pub tool_rules: Vec<ToolPermissionRule>,
}

pub fn compile_hub_capability_rules(caps: &HubAgentCapabilities) -> CompiledHubCapabilities {
    let mut agent_rules = Vec::new();
    let mut capability_allows = Vec::new();

    for grant in &caps.mcp_servers {
        let resource = if grant.server == "*" {
            "*/*".to_string()
        } else {
            format!("{}/*", grant.server)
        };
        push_rule(
            &mut agent_rules,
            &mut capability_allows,
            ActionSelector::Action(PermissionAction::Mcp),
            resource,
            grant.permission,
        );
    }

    let has_allow = caps
        .mcp_servers
        .iter()
        .any(|g| g.permission == HubPermissionLevel::Allow);
    let has_ask = caps
        .mcp_servers
        .iter()
        .any(|g| g.permission == HubPermissionLevel::Ask);
    let has_wildcard_allow = caps
        .mcp_servers
        .iter()
        .any(|g| g.server == "*" && g.permission == HubPermissionLevel::Allow);
    if has_allow && !has_ask && !has_wildcard_allow {
        capability_allows.push(PermissionRule {
            action: ActionSelector::Action(PermissionAction::Mcp),
            resource: MCP_SEARCH_ALL_RESOURCE.to_string(),
            effect: Effect::Allow,
        });
    }

    for grant in &caps.subagents {
        push_rule(
            &mut agent_rules,
            &mut capability_allows,
            ActionSelector::Action(PermissionAction::Subagent),
            grant.agent_type.clone(),
            grant.permission,
        );
    }

    let tool_rules = caps
        .tools
        .iter()
        .map(|grant| ToolPermissionRule {
            pattern: grant.tool.clone(),
            effect: match grant.permission {
                HubPermissionLevel::Deny => Effect::Deny,
                HubPermissionLevel::Ask => Effect::Ask,
                HubPermissionLevel::Allow => Effect::Allow,
            },
        })
        .collect();

    CompiledHubCapabilities {
        agent_rules,
        capability_allows,
        tool_rules,
    }
}

fn push_rule(
    agent_rules: &mut Vec<PermissionRule>,
    capability_allows: &mut Vec<PermissionRule>,
    action: ActionSelector,
    resource: String,
    permission: HubPermissionLevel,
) {
    match permission {
        HubPermissionLevel::Deny => agent_rules.push(PermissionRule {
            action,
            resource,
            effect: Effect::Deny,
        }),
        HubPermissionLevel::Ask => agent_rules.push(PermissionRule {
            action,
            resource,
            effect: Effect::Ask,
        }),
        HubPermissionLevel::Allow => capability_allows.push(PermissionRule {
            action,
            resource,
            effect: Effect::Allow,
        }),
    }
}
