use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{
    AmendRunRequest, ContinueRunRequest, HubParkedReason, HubRunOrigin, HubRunState,
};

use crate::state::{HubRunPromptForm, hub_run_state_label, open_hub_session};
use crate::store::StoreHandle;
use crate::text::TextBuffer;

#[derive(Clone, PartialEq, Eq)]
enum RunFormKey {
    Amend(String),
    Continue(String),
}

#[component]
pub fn HubRunsSection(store: StoreHandle) -> impl IntoView {
    let runs_memo = Memo::new(move |_| {
        store.with(|s| {
            let form_key = match &s.hub.run_prompt_form {
                Some(HubRunPromptForm::Amend { run_id, .. }) => {
                    Some(RunFormKey::Amend(run_id.clone()))
                }
                Some(HubRunPromptForm::Continue { run_id, .. }) => {
                    Some(RunFormKey::Continue(run_id.clone()))
                }
                _ => None,
            };
            (s.hub.runs.clone(), s.hub.agents.clone(), form_key)
        })
    });

    view! {
        <div class="hub-subsection">
            <div class="hub-subsection-head">
                <h4>"Runs"</h4>
            </div>

            {move || {
                let (runs, agents, form_key) = runs_memo.get();
                view! {
                    <>
                        {match form_key {
                            Some(RunFormKey::Amend(run_id)) => {
                                let (steer_val, mode_val) = store.with(|s| match &s.hub.run_prompt_form {
                                    Some(HubRunPromptForm::Amend { steer, approval_mode, .. }) => {
                                        (steer.text.clone(), approval_mode.clone())
                                    }
                                    _ => (String::new(), String::new()),
                                });
                                Some(view! {
                                    <div class="hub-card">
                                        <h4>{format!("Amend run {run_id}")}</h4>
                                        <label class="hub-label">"Steering instruction"</label>
                                        <textarea
                                            class="input multiline"
                                            rows="2"
                                            prop:value=steer_val
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                store.update(|s| {
                                                    if let Some(HubRunPromptForm::Amend { steer, .. }) = &mut s.hub.run_prompt_form {
                                                        steer.replace_text(v);
                                                    }
                                                });
                                            }
                                        ></textarea>
                                        <label class="hub-label">"Approval mode"</label>
                                        <select
                                            class="input"
                                            on:change=move |ev| {
                                                let v = event_target_value(&ev);
                                                store.update(|s| {
                                                    if let Some(HubRunPromptForm::Amend { approval_mode, .. }) = &mut s.hub.run_prompt_form {
                                                        *approval_mode = v;
                                                    }
                                                });
                                            }
                                        >
                                            <option value="" prop:selected=mode_val.is_empty()>"Unchanged"</option>
                                            <option value="ask" prop:selected=mode_val == "ask">"ask"</option>
                                            <option value="auto" prop:selected=mode_val == "auto">"auto"</option>
                                            <option value="plan" prop:selected=mode_val == "plan">"plan"</option>
                                        </select>
                                        <div class="hub-form-actions">
                                            <button
                                                type="button"
                                                class="btn small primary"
                                                on:click=move |_| {
                                                    let (steer_val, mode_val) = store.with(|s| match &s.hub.run_prompt_form {
                                                        Some(HubRunPromptForm::Amend { steer, approval_mode, .. }) => {
                                                            (steer.text.trim().to_owned(), approval_mode.clone())
                                                        }
                                                        _ => (String::new(), String::new()),
                                                    });
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_amend_run(run_id.clone(), AmendRunRequest {
                                                            steer: (!steer_val.is_empty()).then_some(steer_val),
                                                            approval_mode: (!mode_val.is_empty()).then_some(mode_val),
                                                            max_session_tokens: None,
                                                            max_cost_usd: None,
                                                        });
                                                    }
                                                }
                                            >
                                                "Apply"
                                            </button>
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| store.update(|s| s.hub.run_prompt_form = None)
                                            >
                                                "Cancel"
                                            </button>
                                        </div>
                                    </div>
                                }.into_any())
                            }
                            Some(RunFormKey::Continue(run_id)) => {
                                let prompt_val = store.with(|s| match &s.hub.run_prompt_form {
                                    Some(HubRunPromptForm::Continue { prompt, .. }) => prompt.text.clone(),
                                    _ => String::new(),
                                });
                                Some(view! {
                                    <div class="hub-card">
                                        <h4>{format!("Continue run {run_id}")}</h4>
                                        <textarea
                                            class="input multiline"
                                            rows="2"
                                            placeholder="Follow-up prompt..."
                                            prop:value=prompt_val
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                store.update(|s| {
                                                    if let Some(HubRunPromptForm::Continue { prompt, .. }) = &mut s.hub.run_prompt_form {
                                                        prompt.replace_text(v);
                                                    }
                                                });
                                            }
                                        ></textarea>
                                        <div class="hub-form-actions">
                                            <button
                                                type="button"
                                                class="btn small primary"
                                                on:click=move |_| {
                                                    let text = store.with(|s| match &s.hub.run_prompt_form {
                                                        Some(HubRunPromptForm::Continue { prompt, .. }) => prompt.text.trim().to_owned(),
                                                        _ => String::new(),
                                                    });
                                                    if text.is_empty() {
                                                        return;
                                                    }
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_continue_run(run_id.clone(), ContinueRunRequest {
                                                            prompt: text,
                                                            inspected: false,
                                                            inspection_note: None,
                                                        });
                                                    }
                                                }
                                            >
                                                "Continue"
                                            </button>
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| store.update(|s| s.hub.run_prompt_form = None)
                                            >
                                                "Cancel"
                                            </button>
                                        </div>
                                    </div>
                                }.into_any())
                            }
                            None => None::<AnyView>,
                        }}

                        <div class="hub-grid">
                            {if runs.is_empty() {
                                view! { <div class="hub-empty">"No runs recorded yet."</div> }.into_any()
                            } else {
                                runs.into_iter().map(|run| {
                                    let agent_name = agents
                                        .iter()
                                        .find(|a| a.id == run.agent_id)
                                        .map(|a| a.name.clone())
                                        .unwrap_or_else(|| run.agent_id.clone());
                                    let rid_stop = run.id.clone();
                                    let rid_amend = run.id.clone();
                                    let rid_cont = run.id.clone();
                                    let sid_open = run.session_id.clone();
                                    let is_active = matches!(run.state, HubRunState::Queued | HubRunState::Running | HubRunState::Parked);
                                    let can_amend = run.state == HubRunState::Running;
                                    let can_continue = matches!(
                                        run.state,
                                        HubRunState::Done | HubRunState::Failed | HubRunState::Cancelled | HubRunState::Interrupted
                                    );
                                    let origin_label = match run.origin {
                                        HubRunOrigin::Manual => "manual",
                                        HubRunOrigin::Schedule => "schedule",
                                        HubRunOrigin::Webhook => "webhook",
                                        HubRunOrigin::Chain => "chain",
                                    };
                                    let parked = run.parked_reason.map(|r| match r {
                                        HubParkedReason::Approval => "approval",
                                        HubParkedReason::Question => "question",
                                    });
                                    view! {
                                        <article class="hub-card">
                                            <div class="hub-card-head">
                                                <div>
                                                    <strong>{agent_name}</strong>
                                                    <span class="hub-badge">{origin_label}</span>
                                                    <span
                                                        class="hub-badge"
                                                        class:ok=run.state == HubRunState::Done || run.state == HubRunState::Running
                                                        class:warn=run.state == HubRunState::Parked || run.state == HubRunState::Queued
                                                        class:error=run.state == HubRunState::Failed || run.state == HubRunState::Interrupted
                                                    >
                                                        {hub_run_state_label(run.state)}
                                                    </span>
                                                    {parked.map(|p| view! { <span class="hub-badge warn">{format!("parked: {p}")}</span> })}
                                                </div>
                                                {run.est_cost_usd.map(|c| view! {
                                                    <span class="hub-muted">{format!("${c:.4}")}</span>
                                                })}
                                            </div>
                                            <p class="hub-card-desc">{run.prompt}</p>
                                            {run.error.map(|e| view! { <div class="hub-entry error">{e}</div> })}
                                            <div class="hub-card-actions">
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| {
                                                        store.update(|s| open_hub_session(s, sid_open.clone()));
                                                        if let Some(transport) = crate::transport::current() {
                                                            transport.hub_fetch_session_events(sid_open.clone(), None);
                                                        }
                                                    }
                                                >
                                                    "Inspect session"
                                                </button>
                                                {is_active.then(|| view! {
                                                    <button
                                                        type="button"
                                                        class="btn small danger"
                                                        on:click=move |_| {
                                                            if let Some(transport) = crate::transport::current() {
                                                                transport.hub_stop_run(rid_stop.clone());
                                                            }
                                                        }
                                                    >
                                                        "Stop"
                                                    </button>
                                                })}
                                                {can_amend.then(|| view! {
                                                    <button
                                                        type="button"
                                                        class="btn small"
                                                        on:click=move |_| store.update(|s| {
                                                            s.hub.run_prompt_form = Some(HubRunPromptForm::Amend {
                                                                run_id: rid_amend.clone(),
                                                                steer: TextBuffer::new(""),
                                                                approval_mode: String::new(),
                                                            });
                                                        })
                                                    >
                                                        "Amend"
                                                    </button>
                                                })}
                                                {can_continue.then(|| view! {
                                                    <button
                                                        type="button"
                                                        class="btn small"
                                                        on:click=move |_| store.update(|s| {
                                                            s.hub.run_prompt_form = Some(HubRunPromptForm::Continue {
                                                                run_id: rid_cont.clone(),
                                                                prompt: TextBuffer::new(""),
                                                            });
                                                        })
                                                    >
                                                        "Continue"
                                                    </button>
                                                })}
                                            </div>
                                        </article>
                                    }
                                }).collect_view().into_any()
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}
