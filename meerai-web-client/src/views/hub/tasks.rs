use leptos::prelude::*;
use meerai_web_protocol::hub::{HubAgentDto, HubTaskStatus, UpsertTaskRequest};

use crate::state::{hub_task_status_label, open_edit_task_form, open_new_task_form};
use crate::store::StoreHandle;

#[component]
pub fn HubTasksSection(store: StoreHandle) -> impl IntoView {
    let tasks_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.selected_workspace.clone(),
                s.hub.tasks.clone(),
                s.hub.agents.clone(),
            )
        })
    });
    let form_open_memo = Memo::new(move |_| store.with(|s| s.hub.task_form.open));

    view! {
        <div class="hub-subsection">
            <div class="hub-subsection-head">
                <h4>"Task board"</h4>
                {move || {
                    let has_ws = tasks_memo.get().0.is_some();
                    has_ws.then(|| view! {
                        <button
                            type="button"
                            class="btn primary small"
                            on:click=move |_| store.update(open_new_task_form)
                        >
                            "+ New task"
                        </button>
                    })
                }}
            </div>

            {move || {
                let (ws, tasks, agents) = tasks_memo.get();
                let Some(workspace) = ws else {
                    return view! { <div class="hub-empty">"Select a workspace first."</div> }.into_any();
                };
                let filtered: Vec<_> = tasks.into_iter().filter(|t| t.workspace == workspace).collect();
                let ws_agents: Vec<_> = agents.into_iter().filter(|a| a.workspace == workspace).collect();
                let ws_for_form = workspace;
                let ws_agents_form = ws_agents.clone();

                view! {
                    <>
                        {move || form_open_memo.get().then(|| {
                            render_task_form(store, ws_for_form.clone(), ws_agents_form.clone())
                        })}

                        <div class="hub-grid">
                            {if filtered.is_empty() {
                                view! { <div class="hub-empty">"No tasks yet."</div> }.into_any()
                            } else {
                                filtered.into_iter().map(|task| {
                                    let assignee_name = task
                                        .assigned_agent_id
                                        .as_ref()
                                        .and_then(|id| ws_agents.iter().find(|a| &a.id == id))
                                        .map(|a| a.name.clone())
                                        .unwrap_or_else(|| "Unassigned".to_owned());
                                    let edit_task = task.clone();
                                    let toggle_task = task.clone();
                                    let delete_id = task.id.clone();
                                    let is_done = matches!(task.status, HubTaskStatus::Done | HubTaskStatus::Cancelled);
                                    let next_status = if is_done {
                                        HubTaskStatus::Open
                                    } else {
                                        HubTaskStatus::Done
                                    };
                                    let toggle_label = if is_done { "Reopen" } else { "Mark done" };
                                    let goal_opt = (!task.goal.trim().is_empty()).then_some(task.goal);
                                    let summary_opt = task.summary.filter(|s| !s.trim().is_empty());
                                    view! {
                                        <article class="hub-card">
                                            <div class="hub-card-head hub-task-card-head">
                                                <strong>{task.title}</strong>
                                                <span
                                                    class="hub-badge"
                                                    class:ok=task.status == HubTaskStatus::Done
                                                    class:warn=task.status == HubTaskStatus::Blocked
                                                >
                                                    {hub_task_status_label(task.status)}
                                                </span>
                                            </div>
                                            {goal_opt.map(|goal| {
                                                let goal_title = goal.clone();
                                                view! {
                                                    <p class="hub-card-desc" title=goal_title>{goal}</p>
                                                }
                                            })}
                                            <div class="hub-card-meta">
                                                <span>{format!("Assignee: {assignee_name}")}</span>
                                            </div>
                                            {summary_opt.map(|summary| {
                                                let summary_title = summary.clone();
                                                view! {
                                                    <p class="hub-card-desc hub-card-summary" title=summary_title>{summary}</p>
                                                }
                                            })}
                                            <div class="hub-card-actions">
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| store.update(|s| open_edit_task_form(s, &edit_task))
                                                >
                                                    "Edit"
                                                </button>
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| {
                                                        if let Some(transport) = crate::transport::current() {
                                                            transport.hub_upsert_task(UpsertTaskRequest {
                                                                id: Some(toggle_task.id.clone()),
                                                                workspace: toggle_task.workspace.clone(),
                                                                title: toggle_task.title.clone(),
                                                                goal: toggle_task.goal.clone(),
                                                                status: Some(next_status),
                                                                assigned_agent_id: None,
                                                                active_run_id: None,
                                                                summary: None,
                                                            });
                                                        }
                                                    }
                                                >
                                                    {toggle_label}
                                                </button>
                                                <button
                                                    type="button"
                                                    class="btn small danger hub-action-end"
                                                    on:click=move |_| {
                                                        if let Some(transport) = crate::transport::current() {
                                                            transport.hub_delete_task(delete_id.clone());
                                                        }
                                                    }
                                                >
                                                    "Delete"
                                                </button>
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

fn render_task_form(
    store: StoreHandle,
    workspace: String,
    ws_agents: Vec<HubAgentDto>,
) -> impl IntoView {
    let task_id_memo = Memo::new(move |_| store.with(|s| s.hub.task_form.task_id.clone()));
    let title_memo = Memo::new(move |_| store.with(|s| s.hub.task_form.title.text.clone()));
    let goal_memo = Memo::new(move |_| store.with(|s| s.hub.task_form.goal.text.clone()));
    let status_memo = Memo::new(move |_| store.with(|s| s.hub.task_form.status));
    let assignee_memo = Memo::new(move |_| {
        store.with(|s| {
            s.hub
                .task_form
                .assigned_agent_id
                .clone()
                .unwrap_or_default()
        })
    });

    view! {
        <div class="hub-card hub-form-grid">
            <h4>{move || if task_id_memo.get().is_some() { "Edit task" } else { "New task" }}</h4>
            <label class="hub-label">"Title"</label>
            <input
                type="text"
                class="input"
                placeholder="Short task title..."
                prop:value=move || title_memo.get()
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| s.hub.task_form.title.replace_text(v));
                }
            />
            <label class="hub-label">"Goal"</label>
            <textarea
                class="input multiline"
                rows="3"
                placeholder="Describe expected outcome and constraints..."
                prop:value=move || goal_memo.get()
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| s.hub.task_form.goal.replace_text(v));
                }
            ></textarea>
            <div class="hub-fields-2">
                <div>
                    <label class="hub-label">"Status"</label>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.task_form.status = match v.as_str() {
                                    "in_progress" => HubTaskStatus::InProgress,
                                    "blocked" => HubTaskStatus::Blocked,
                                    "done" => HubTaskStatus::Done,
                                    "cancelled" => HubTaskStatus::Cancelled,
                                    _ => HubTaskStatus::Open,
                                };
                            });
                        }
                    >
                        <option value="open" prop:selected=move || status_memo.get() == HubTaskStatus::Open>"Open"</option>
                        <option value="in_progress" prop:selected=move || status_memo.get() == HubTaskStatus::InProgress>"In progress"</option>
                        <option value="blocked" prop:selected=move || status_memo.get() == HubTaskStatus::Blocked>"Blocked"</option>
                        <option value="done" prop:selected=move || status_memo.get() == HubTaskStatus::Done>"Done"</option>
                        <option value="cancelled" prop:selected=move || status_memo.get() == HubTaskStatus::Cancelled>"Cancelled"</option>
                    </select>
                </div>
                <div>
                    <label class="hub-label">"Assignee"</label>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.task_form.assigned_agent_id = (!v.is_empty()).then_some(v);
                            });
                        }
                    >
                        <option value="" prop:selected=move || assignee_memo.get().is_empty()>"Unassigned"</option>
                        {ws_agents.into_iter().map(|a| {
                            let aid = a.id.clone();
                            let aid_cmp = aid.clone();
                            view! {
                                <option
                                    value=aid
                                    prop:selected=move || assignee_memo.get() == aid_cmp
                                >
                                    {a.name}
                                </option>
                            }
                        }).collect_view()}
                    </select>
                </div>
            </div>
            <div class="hub-form-actions">
                <button
                    type="button"
                    class="btn small primary"
                    disabled=move || title_memo.get().trim().is_empty()
                    on:click=move |_| {
                        let form = store.with(|s| s.hub.task_form.clone());
                        let title = form.title.text.trim().to_owned();
                        if title.is_empty() {
                            store.update(|s| s.hub.error = Some("Task title is required".to_owned()));
                            return;
                        }
                        if let Some(transport) = crate::transport::current() {
                            transport.hub_upsert_task(UpsertTaskRequest {
                                id: form.task_id,
                                workspace: workspace.clone(),
                                title,
                                goal: form.goal.text,
                                status: Some(form.status),
                                assigned_agent_id: Some(form.assigned_agent_id),
                                active_run_id: None,
                                summary: None,
                            });
                        }
                    }
                >
                    "Save task"
                </button>
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| store.update(|s| s.hub.task_form.open = false)
                >
                    "Cancel"
                </button>
            </div>
        </div>
    }
}
