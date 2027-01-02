use meerai_core::prompt::{LOOP_BUDGET_SPENT, LOOP_INACTIVE};
use meerai_core::{EffectClass, ToolDefinition, ToolError, ToolOutput, async_trait};
use meerai_session::loop_state::{LoopItem, LoopItemStatus, LoopPhase, MAX_LOOP_ITEMS};
use serde::Deserialize;

use crate::loop_engine::{LoopHandle, cap_text, render};

pub const LOOP_PLAN: &str = "loop-plan";
pub const LOOP_ACT: &str = "loop-act";
pub const LOOP_OBSERVE: &str = "loop-observe";
pub const LOOP_ADJUST: &str = "loop-adjust";
pub const LOOP_STATUS: &str = "loop-status";

const MAX_TEXT_CHARS: usize = 1_000;
const MAX_OBSERVATION_CHARS: usize = 600;

pub struct LoopToolset {
    state: LoopHandle,
}

impl LoopToolset {
    pub fn new(state: LoopHandle) -> Self {
        Self { state }
    }

    fn plan(&self, args: PlanArgs) -> ToolOutput {
        let objective = args.objective.trim();
        if objective.is_empty() {
            return ToolOutput::Fail("loop-plan needs a non-empty objective".to_string());
        }
        if args.items.is_empty() {
            return ToolOutput::Fail("loop-plan needs at least one item".to_string());
        }
        let mut state = self.state.lock();
        state.objective = Some(cap_text(objective, MAX_TEXT_CHARS));
        state.done_when = normalized_list(args.done_when);
        state.constraints = normalized_list(args.constraints);
        let mut existing = std::mem::take(&mut state.items);
        let mut next_id = existing.iter().map(|item| item.id).max().unwrap_or(0);
        let mut items = Vec::new();
        for arg in args.items.into_iter().take(MAX_LOOP_ITEMS) {
            let reused = match arg.id {
                Some(id) => existing.iter().position(|item| item.id == id),
                None => (!existing.is_empty()).then_some(0),
            };
            match reused {
                Some(index) => {
                    let mut item = existing.remove(index);
                    item.text = cap_text(arg.text.trim(), MAX_TEXT_CHARS);
                    item.expect = normalized_text(arg.expect);
                    items.push(item);
                }
                None => {
                    next_id += 1;
                    items.push(new_item(next_id, arg));
                }
            }
        }
        state.items = items;
        state.current = state
            .items
            .iter()
            .find(|item| item.status != LoopItemStatus::Done)
            .map(|item| item.id);
        state.phase = if state.current.is_some() {
            LoopPhase::Act
        } else {
            LoopPhase::Plan
        };
        state.rounds = 0;
        state.pending_turn = false;
        ToolOutput::Text(render(&state))
    }

    fn act(&self, args: ActArgs) -> ToolOutput {
        let mut state = self.state.lock();
        if !state.active() {
            return ToolOutput::Fail("no active loop; call loop-plan first".to_string());
        }
        if state.phase != LoopPhase::Act {
            return ToolOutput::Fail(format!(
                "loop-act runs in the act phase; the loop is in the {} phase",
                state.phase.label()
            ));
        }
        let Some(id) = args.item_id.or(state.current) else {
            return ToolOutput::Fail("no current item; call loop-plan".to_string());
        };
        if state.current != Some(id) {
            return ToolOutput::Fail(format!(
                "item {id} is not the current item; the current item is {}",
                state.current.unwrap_or_default()
            ));
        }
        let action = args.action.trim();
        if action.is_empty() {
            return ToolOutput::Fail("loop-act needs a non-empty action".to_string());
        }
        let expect = args
            .expect
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| cap_text(text, MAX_TEXT_CHARS));
        let Some(index) = state.items.iter().position(|item| item.id == id) else {
            return ToolOutput::Fail(format!("unknown item id {id}"));
        };
        state.items[index].action = Some(cap_text(action, MAX_TEXT_CHARS));
        if let Some(expect) = expect {
            state.items[index].expect = Some(expect);
        }
        state.phase = LoopPhase::Observe;
        ToolOutput::Text(render(&state))
    }

    fn observe(&self, args: ObserveArgs) -> ToolOutput {
        let mut state = self.state.lock();
        if state.phase != LoopPhase::Observe {
            return ToolOutput::Fail(format!(
                "loop-observe runs in the observe phase; the loop is in the {} phase",
                state.phase.label()
            ));
        }
        let Some(id) = args.item_id.or(state.current) else {
            return ToolOutput::Fail("no current item; call loop-plan".to_string());
        };
        let observation = args.observation.trim();
        if observation.is_empty() {
            return ToolOutput::Fail(
                "loop-observe needs the raw observation, not an empty result".to_string(),
            );
        }
        let Some(index) = state.items.iter().position(|item| item.id == id) else {
            return ToolOutput::Fail(format!("unknown item id {id}"));
        };
        state.items[index].observation = Some(cap_text(observation, MAX_OBSERVATION_CHARS));
        state.phase = LoopPhase::Adjust;
        ToolOutput::Text(render(&state))
    }

    fn adjust(&self, args: AdjustArgs) -> ToolOutput {
        let Some(status) = LoopItemStatus::parse(&args.status) else {
            return ToolOutput::Fail(format!(
                "unknown status '{}'; use done, failed, or open",
                args.status
            ));
        };
        let mut state = self.state.lock();
        if state.phase != LoopPhase::Adjust {
            return ToolOutput::Fail(format!(
                "loop-adjust runs in the adjust phase; the loop is in the {} phase",
                state.phase.label()
            ));
        }
        let Some(id) = args.item_id.or(state.current) else {
            return ToolOutput::Fail("no current item; call loop-plan".to_string());
        };
        let Some(index) = state.items.iter().position(|item| item.id == id) else {
            return ToolOutput::Fail(format!("unknown item id {id}"));
        };
        if state.items[index].observation.is_none() {
            return ToolOutput::Fail(
                "record the observation with loop-observe before you adjust the item".to_string(),
            );
        }
        state.items[index].status = status;
        let base = state.items.iter().map(|item| item.id).max().unwrap_or(0);
        for (offset, added) in args.add.into_iter().take(MAX_LOOP_ITEMS).enumerate() {
            if state.items.len() >= MAX_LOOP_ITEMS {
                break;
            }
            state.items.push(new_item(base + 1 + offset as u32, added));
        }
        match status {
            LoopItemStatus::Done => {
                state.current = state
                    .items
                    .iter()
                    .find(|item| item.status != LoopItemStatus::Done)
                    .map(|item| item.id);
                state.phase = if state.current.is_some() {
                    LoopPhase::Act
                } else {
                    LoopPhase::Plan
                };
            }
            LoopItemStatus::Open => {
                state.current = Some(id);
                state.phase = LoopPhase::Act;
            }
            LoopItemStatus::Failed => {
                state.current = Some(id);
                state.phase = LoopPhase::Plan;
            }
        }
        ToolOutput::Text(render(&state))
    }

    fn status(&self) -> ToolOutput {
        let state = self.state.lock();
        if !state.active() {
            return ToolOutput::Text(LOOP_INACTIVE.to_string());
        }
        let mut text = render(&state);
        if crate::loop_engine::exhausted(&state) {
            text.push('\n');
            text.push_str(LOOP_BUDGET_SPENT);
            text.push('\n');
        }
        ToolOutput::Text(text)
    }
}

#[async_trait]
impl meerai_core::Toolset for LoopToolset {
    fn name(&self) -> String {
        "loop".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![
            ToolDefinition {
                r#type: "function".to_string(),
                name: LOOP_PLAN.to_string(),
                description: "Plan phase. Store the objective, done condition, constraints, and \
                              ordered items. Replaces the previous plan."
                    .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "objective": {
                            "type": "string",
                            "description": "The outcome in one sentence"
                        },
                        "done_when": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "Observable results that prove completion"
                        },
                        "constraints": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "Frozen decisions, owned resources, and budgets"
                        },
                        "items": {
                            "type": "array",
                            "description": "Ordered work items",
                            "minItems": 1,
                            "maxItems": 8,
                            "items": {
                                "type": "object",
                                "properties": {
                                    "id": {
                                        "type": "integer",
                                        "description": "Existing item id to keep its evidence"
                                    },
                                    "text": {
                                        "type": "string",
                                        "description": "One action"
                                    },
                                    "expect": {
                                        "type": "string",
                                        "description": "One observable result"
                                    }
                                },
                                "required": ["text"]
                            }
                        }
                    },
                    "required": ["objective", "items"],
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: LOOP_ACT.to_string(),
                description: "Act phase. Record the action on the current item.".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "item_id": {
                            "type": "integer",
                            "description": "Item id; defaults to the current item"
                        },
                        "action": {
                            "type": "string",
                            "description": "What you did, in one or two sentences"
                        },
                        "expect": {
                            "type": "string",
                            "description": "The observation that would confirm the action"
                        }
                    },
                    "required": ["action"],
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: LOOP_OBSERVE.to_string(),
                description: "Observe phase. Record the raw observation for the current item."
                    .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "item_id": {
                            "type": "integer",
                            "description": "Item id; defaults to the current item"
                        },
                        "observation": {
                            "type": "string",
                            "description": "Raw evidence, not a summary"
                        }
                    },
                    "required": ["observation"],
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: LOOP_ADJUST.to_string(),
                description: "Adjust phase. Judge the observation and set the item status."
                    .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "item_id": {
                            "type": "integer",
                            "description": "Item id; defaults to the current item"
                        },
                        "status": {
                            "type": "string",
                            "enum": ["done", "failed", "open"],
                            "description": "done completes the item"
                        },
                        "add": {
                            "type": "array",
                            "description": "New items discovered during the observation",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "text": { "type": "string", "description": "One action" },
                                    "expect": { "type": "string", "description": "One observable result" }
                                },
                                "required": ["text"],
                                "additionalProperties": false
                            }
                        }
                    },
                    "required": ["status"],
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: LOOP_STATUS.to_string(),
                description:
                    "Read the active loop, the current phase, and the items. Use it after \
                              compaction or when you resume a session."
                        .to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }),
            },
        ]
    }

    fn contain(&self, fn_name: &str) -> bool {
        LoopTool::from_name(fn_name).is_some()
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        false
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        match LoopTool::from_name(fn_name) {
            Some(LoopTool::Plan) => Ok(self.plan(serde_json::from_str(args)?)),
            Some(LoopTool::Act) => Ok(self.act(serde_json::from_str(args)?)),
            Some(LoopTool::Observe) => Ok(self.observe(serde_json::from_str(args)?)),
            Some(LoopTool::Adjust) => Ok(self.adjust(serde_json::from_str(args)?)),
            Some(LoopTool::Status) => Ok(self.status()),
            None => Err(ToolError::InvalidFunctionName(fn_name.to_string())),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoopTool {
    Plan,
    Act,
    Observe,
    Adjust,
    Status,
}

impl LoopTool {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            LOOP_PLAN => Some(Self::Plan),
            LOOP_ACT => Some(Self::Act),
            LOOP_OBSERVE => Some(Self::Observe),
            LOOP_ADJUST => Some(Self::Adjust),
            LOOP_STATUS => Some(Self::Status),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct PlanArgs {
    objective: String,
    #[serde(default)]
    done_when: Vec<String>,
    #[serde(default)]
    constraints: Vec<String>,
    #[serde(default)]
    items: Vec<ItemArg>,
}

#[derive(Debug, Deserialize)]
struct ActArgs {
    #[serde(default)]
    item_id: Option<u32>,
    action: String,
    #[serde(default)]
    expect: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ObserveArgs {
    #[serde(default)]
    item_id: Option<u32>,
    observation: String,
}

#[derive(Debug, Deserialize)]
struct AdjustArgs {
    #[serde(default)]
    item_id: Option<u32>,
    status: String,
    #[serde(default)]
    add: Vec<ItemArg>,
}

#[derive(Debug, Deserialize)]
struct ItemArg {
    #[serde(default)]
    id: Option<u32>,
    text: String,
    #[serde(default)]
    expect: Option<String>,
}

fn new_item(id: u32, item: ItemArg) -> LoopItem {
    LoopItem {
        id,
        text: cap_text(item.text.trim(), MAX_TEXT_CHARS),
        expect: normalized_text(item.expect),
        status: LoopItemStatus::Open,
        action: None,
        observation: None,
    }
}

fn normalized_text(text: Option<String>) -> Option<String> {
    text.as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| cap_text(text, MAX_TEXT_CHARS))
}

fn normalized_list(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .take(MAX_LOOP_ITEMS)
        .collect()
}
