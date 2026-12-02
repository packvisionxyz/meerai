use super::*;
use meerai_web_protocol::hub::{
    CreateWorkspaceRequest, GenerateInstructionsRequest, HubDirPermissionDto, HubWorkspaceDirDto,
};

use crate::state::HubWizardStep;

#[component]
pub(super) fn HubWorkspaceCreateModal(store: StoreHandle) -> impl IntoView {
    let form_memo = Memo::new(move |_| store.with(|s| s.hub.workspace_form.clone()));

    let body = view! {
        {move || {
            let form = form_memo.get();
            let providers = store.with(|s| s.hub.providers.clone());
            let prov_list = providers.as_ref().map(|p| p.providers.clone()).unwrap_or_default();
            let sel_prov = form.provider.clone().unwrap_or_default();
            let sel_model = form.model.clone().unwrap_or_default();
            let model_list = providers
                .as_ref()
                .map(|p| {
                    p.models
                        .iter()
                        .filter(|m| sel_prov.is_empty() || m.provider == sel_prov)
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let step = form.step;

            let stepper = view! {
                <ol class="wizard-steps">
                    {HubWizardStep::ALL.into_iter().map(|entry| {
                        let reached = entry.index() <= step.index();
                        let active = entry == step;
                        view! {
                            <li class="wizard-step" class:reached=reached class:active=active>
                                <span class="wizard-step-index">{entry.index() + 1}</span>
                                <span class="wizard-step-label">{entry.label()}</span>
                            </li>
                        }
                    }).collect_view()}
                </ol>
            };

            let panel = match step {
                HubWizardStep::Identity => identity_panel(store, &form, &prov_list, &model_list, &sel_prov, &sel_model),
                HubWizardStep::Directories => directories_panel(store, &form),
                HubWizardStep::Orchestrator => orchestrator_panel(store, &form, &prov_list, &model_list, &sel_prov),
            };

            view! {
                <div class="modal-form">
                    {stepper}
                    {panel}
                </div>
            }
        }}
    }
    .into_any();

    let actions = view! {
        <button
            class="btn"
            prop:disabled=move || store.with(|s| s.hub.workspace_form.step == HubWizardStep::Identity)
            on:click=move |_| store.update(|s| {
                let step = s.hub.workspace_form.step.previous();
                s.hub.workspace_form.step = step;
            })
        >
            "Back"
        </button>
        <button
            class="btn primary"
            prop:disabled=move || !store.with(|s| s.hub.workspace_form.can_advance())
            on:click=move |_| advance_or_create(store)
        >
            {move || {
                let step = store.with(|s| s.hub.workspace_form.step);
                if step == HubWizardStep::Orchestrator {
                    "Create workspace"
                } else {
                    "Next"
                }
            }}
        </button>
        <button class="btn" on:click=move |_| store.update(|s| s.modal = None)>
            "Cancel"
        </button>
    }
    .into_any();

    shell("New workspace", store, body, actions)
}

fn identity_panel(
    store: StoreHandle,
    form: &crate::state::HubWorkspaceForm,
    prov_list: &[meerai_web_protocol::providers::ProviderItemDto],
    model_list: &[meerai_web_protocol::providers::ModelItemDto],
    sel_prov: &str,
    sel_model: &str,
) -> AnyView {
    let name = form.name.text.clone();
    let path = form.path.text.clone();
    let root_dir = form.root_dir.text.clone();
    let sel_prov = sel_prov.to_owned();
    let sel_model = sel_model.to_owned();
    let prov_list = prov_list.to_vec();
    let model_list = model_list.to_vec();
    view! {
        <label class="field">
            <span class="field-label">"Workspace name"</span>
            <input
                class="input"
                placeholder="acme-platform"
                prop:value=name
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| s.hub.workspace_form.name.replace_text(v));
                }
            />
        </label>
        <label class="field">
            <span class="field-label">"Workspace directory"</span>
            <input
                class="input"
                placeholder="/path/to/repo"
                prop:value=path
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| s.hub.workspace_form.path.replace_text(v));
                }
            />
        </label>
        <label class="field">
            <span class="field-label">"Config and skills directory"</span>
            <input
                class="input"
                placeholder="/path/to/repo/.meerai"
                prop:value=root_dir
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| s.hub.workspace_form.root_dir.replace_text(v));
                }
            />
        </label>
        <div class="hint">
            "Workspace config, skills, and project files live here as plain files. The Hub database stays in the app data directory."
        </div>
        <label class="field">
            <span class="field-label">"Default provider"</span>
            <select
                class="input"
                on:change=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        s.hub.workspace_form.provider = (!v.is_empty()).then_some(v);
                        s.hub.workspace_form.model = None;
                    });
                }
            >
                <option value="" prop:selected=sel_prov.is_empty()>
                    "Inherit Hub default"
                </option>
                {prov_list.into_iter().map(|p| {
                    let pid = p.id.clone();
                    let selected = sel_prov == pid;
                    view! {
                        <option value=pid prop:selected=selected>
                            {format!("{} ({})", p.display_name, p.status_badge)}
                        </option>
                    }
                }).collect_view()}
            </select>
        </label>
        <label class="field">
            <span class="field-label">"Default model"</span>
            <select
                class="input"
                on:change=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        s.hub.workspace_form.model = (!v.is_empty()).then_some(v);
                    });
                }
            >
                <option value="" prop:selected=sel_model.is_empty()>
                    "Provider default"
                </option>
                {model_list.into_iter().map(|m| {
                    let mid = m.id.clone();
                    let selected = sel_model == mid;
                    view! {
                        <option value=mid prop:selected=selected>
                            {format!("{}/{}", m.provider, m.display_name)}
                        </option>
                    }
                }).collect_view()}
            </select>
        </label>
    }
    .into_any()
}

fn directories_panel(store: StoreHandle, form: &crate::state::HubWorkspaceForm) -> AnyView {
    let dirs = form.dirs.clone();
    let rows = dirs
        .into_iter()
        .enumerate()
        .map(|(index, dir)| {
            let path = dir.path.text.clone();
            let permission = dir.permission;
            let editable = permission == HubDirPermissionDto::Edit;
            view! {
                <div class="wizard-dir-row">
                    <input
                        class="input"
                        placeholder="/path/to/dir"
                        prop:value=path
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                if let Some(dir) = s.hub.workspace_form.dirs.get_mut(index) {
                                    dir.path.replace_text(v);
                                }
                            });
                        }
                    />
                    <select
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            let next = if v == "edit" {
                                HubDirPermissionDto::Edit
                            } else {
                                HubDirPermissionDto::Read
                            };
                            store.update(|s| {
                                if let Some(dir) = s.hub.workspace_form.dirs.get_mut(index) {
                                    dir.permission = next;
                                }
                            });
                        }
                    >
                        <option value="read" prop:selected=!editable>"Read"</option>
                        <option value="edit" prop:selected=editable>"Read and edit"</option>
                    </select>
                    <button
                        class="btn"
                        on:click=move |_| store.update(|s| {
                            s.hub.workspace_form.remove_dir(index);
                        })
                    >
                        "Remove"
                    </button>
                </div>
            }
        })
        .collect_view();

    view! {
        <div class="hint">
            "Add extra directories this workspace may read or edit. The workspace directory is always included."
        </div>
        <div class="wizard-dir-list">{rows}</div>
        <button
            class="btn"
            on:click=move |_| store.update(|s| s.hub.workspace_form.add_dir())
        >
            "Add directory"
        </button>
    }
    .into_any()
}

fn orchestrator_panel(
    store: StoreHandle,
    form: &crate::state::HubWorkspaceForm,
    prov_list: &[meerai_web_protocol::providers::ProviderItemDto],
    model_list: &[meerai_web_protocol::providers::ModelItemDto],
    sel_prov: &str,
) -> AnyView {
    let prompt = form.orchestrator_prompt.text.clone();
    let instructions = form.orchestrator_instructions.text.clone();
    let generating = form.generating;
    let generation_error = form.generation_error.clone();
    let sel_model = form.model.clone().unwrap_or_default();
    let sel_prov = sel_prov.to_owned();
    let prov_list = prov_list.to_vec();
    let model_list = model_list.to_vec();

    view! {
        <label class="field">
            <span class="field-label">"What should this orchestrator do?"</span>
            <textarea
                class="input"
                rows="3"
                placeholder="Ship the billing migration and keep the API stable."
                prop:value=prompt
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| s.hub.workspace_form.orchestrator_prompt.replace_text(v));
                }
            ></textarea>
        </label>
        <button
            class="btn"
            disabled=generating
            on:click=move |_| generate(store)
        >
            {if generating { "Writing instructions..." } else { "Write instructions" }}
        </button>
        {generation_error.map(|err| view! {
            <div class="hub-error">{err}</div>
        })}
        <label class="field">
            <span class="field-label">"Initial instructions"</span>
            <textarea
                class="input"
                rows="8"
                placeholder="Draft the orchestrator instructions, or let the model write them."
                prop:value=instructions
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        s.hub.workspace_form.orchestrator_instructions.replace_text(v);
                    });
                }
            ></textarea>
        </label>
        <label class="field">
            <span class="field-label">"Orchestrator provider"</span>
            <select
                class="input"
                on:change=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        s.hub.workspace_form.provider = (!v.is_empty()).then_some(v);
                    });
                }
            >
                <option value="" prop:selected=sel_prov.is_empty()>
                    "Workspace default"
                </option>
                {prov_list.into_iter().map(|p| {
                    let pid = p.id.clone();
                    let selected = sel_prov == pid;
                    view! {
                        <option value=pid prop:selected=selected>
                            {format!("{} ({})", p.display_name, p.status_badge)}
                        </option>
                    }
                }).collect_view()}
            </select>
        </label>
        <label class="field">
            <span class="field-label">"Orchestrator model"</span>
            <select
                class="input"
                on:change=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        s.hub.workspace_form.model = (!v.is_empty()).then_some(v);
                    });
                }
            >
                <option value="" prop:selected=sel_model.is_empty()>
                    "Workspace default"
                </option>
                {model_list.into_iter().map(|m| {
                    let mid = m.id.clone();
                    let selected = sel_model == mid;
                    view! {
                        <option value=mid prop:selected=selected>
                            {format!("{}/{}", m.provider, m.display_name)}
                        </option>
                    }
                }).collect_view()}
            </select>
        </label>
    }
    .into_any()
}

fn generate(store: StoreHandle) {
    let form = store.with(|s| s.hub.workspace_form.clone());
    let prompt = form.orchestrator_prompt.text.trim().to_owned();
    if prompt.is_empty() {
        store.update(|s| {
            s.hub.workspace_form.generation_error = Some("Describe the mission first.".to_owned());
        });
        return;
    }
    if let Some(transport) = crate::transport::current() {
        transport.hub_generate_instructions(GenerateInstructionsRequest {
            prompt,
            provider: form.provider.clone(),
            model: form.model.clone(),
            workspace: Some(form.path.text.trim().to_owned()).filter(|value| !value.is_empty()),
        });
    }
}

fn advance_or_create(store: StoreHandle) {
    let form = store.with(|s| s.hub.workspace_form.clone());
    if form.step != HubWizardStep::Orchestrator {
        store.update(|s| {
            s.hub.workspace_form.step = s.hub.workspace_form.step.next();
        });
        return;
    }
    let name = form.name.text.trim().to_owned();
    let path = form.path.text.trim().to_owned();
    let root_dir = form.root_dir.text.trim().to_owned();
    if name.is_empty() || path.is_empty() || root_dir.is_empty() {
        store.update(|s| {
            s.hub.error =
                Some("Workspace name, directory, and config directory are required".to_owned());
            s.hub.workspace_form.step = HubWizardStep::Identity;
        });
        return;
    }
    let mut dirs: Vec<HubWorkspaceDirDto> = form
        .dirs
        .iter()
        .filter(|dir| !dir.path.text().trim().is_empty())
        .map(|dir| HubWorkspaceDirDto {
            path: dir.path.text().trim().to_owned(),
            permission: dir.permission,
        })
        .collect();
    if !dirs.iter().any(|dir| dir.path == path) {
        dirs.insert(
            0,
            HubWorkspaceDirDto {
                path: path.clone(),
                permission: HubDirPermissionDto::Edit,
            },
        );
    }
    let instructions = form.orchestrator_instructions.text.trim().to_owned();
    if let Some(transport) = crate::transport::current() {
        transport.hub_create_workspace(CreateWorkspaceRequest {
            name,
            path,
            root_dir,
            provider: form.provider.clone(),
            model: form.model.clone(),
            dirs,
            orchestrator_instructions: (!instructions.is_empty()).then_some(instructions),
        });
    }
}
