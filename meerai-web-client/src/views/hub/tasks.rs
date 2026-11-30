use leptos::prelude::*;
use meerai_web_protocol::hub::{HubTaskStatus, UpsertTaskRequest};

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
                s.hub.task_form.open,
            )
        })
    });

    view! {
        <div class="hub-subsection">
            <div class="hub-subsection-head">
                <h4>"Task board"</h4>
                <button
                    type="button"
                    class="btn primary small"
                    on:click=move |_| store.update(open_new_task_form)
                >
                    "+ New task"
                </button>
            </div>

            {move || {
                let (ws, tasks, agents, form_open) = tasks_memo.get();
                let Some(workspace) = ws else {
                    return view! { <div class="hub-empty">"Select a workspace first."</div> }.into_any();
                };
                let filtered: Vec<_> = tasks.into_iter().filter(|t| t.workspace == workspace).collect();
                let ws_agents: Vec<_> = agents.into_iter().filter(|a| a.workspace == workspace).collect();

                view! {
                    <>
                        {form_open.then(|| {
                            let f = store.with(|s| s.hub.task_form.clone());
                            let sel_agent = f.assigned_agent_id.clone().unwrap_or_default();
                            view! {
                                <div class="hub-card hub-form-grid">
                                    <h4>{if f.task_id.is_some() { "Edit task" } else { "New task" }}</h4>
                                    <label class="hub-label">"Title"</label>
                                    <input
                                        type="text"
                                        class="input"
                                        prop:value=f.title.text
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| s.hub.task_form.title.replace_text(v));
                                        }
                                    />
                                    <label class="hub-label">"Goal"</label>
                                    <textarea
                                        class="input multiline"
                                        rows="3"
                                        prop:value=f.goal.text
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
                                                <option value="open" prop:selected=f.status == HubTaskStatus::Open>"Open"</option>
                                                <option value="in_progress" prop:selected=f.status == HubTaskStatus::InProgress>"In progress"</option>
                                                <option value="blocked" prop:selected=f.status == HubTaskStatus::Blocked>"Blocked"</option>
                                                <option value="done" prop:selected=f.status == HubTaskStatus::Done>"Done"</option>
                                                <option value="cancelled" prop:selected=f.status == HubTaskStatus::Cancelled>"Cancelled"</option>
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
                                                <option value="" prop:selected=sel_agent.is_empty()>"Unassigned"</option>
                                                {ws_agents.iter().map(|a| {
                                                    let aid = a.id.clone();
                                                    let sel = sel_agent == aid;
                                                    view! { <option value=aid prop:selected=sel>{a.name.clone()}</option> }
                                                }).collect_view()}
                                            </select>
                                        </div>
                                    </div>
                                    <div class="hub-form-actions">
                                        <button
                                            type="button"
                                            class="btn small primary"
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
                                    view! {
                                        <article class="hub-card">
                                            <div class="hub-card-head">
                                                <strong>{task.title}</strong>
                                                <span class="hub-badge">{hub_task_status_label(task.status)}</span>
                                            </div>
                                            {(!task.goal.trim().is_empty()).then(|| view! {
                                                <p class="hub-card-desc">{task.goal}</p>
                                            })}
                                            <div class="hub-card-meta">
                                                <span>{format!("Assignee: {assignee_name}")}</span>
                                                {task.summary.map(|s| view! { <span>{s}</span> })}
                                            </div>
                                            <div class="hub-card-actions">
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| store.update(|s| open_edit_task_form(s, &edit_task))
                                                >
                                                    "Edit"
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
