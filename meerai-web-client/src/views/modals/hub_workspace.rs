use super::*;
use meerai_web_protocol::hub::{
    CreateWorkspaceRequest, GenerateInstructionsRequest, HubDirPermissionDto, HubWorkspaceDirDto,
};

use crate::state::{HubWizardStep, model_combo_options, provider_combo_options};
use crate::views::combobox::AutocompleteSelect;

#[component]
pub(super) fn HubWorkspaceCreateModal(store: StoreHandle) -> impl IntoView {
    let step_memo = Memo::new(move |_| store.with(|s| s.hub.workspace_form.step));

    let body = view! {
        <div class="modal-form">
            {move || {
                let step = step_memo.get();
                view! {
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
                }
            }}
            {move || match step_memo.get() {
                HubWizardStep::Identity => identity_panel(store),
                HubWizardStep::Directories => directories_panel(store),
                HubWizardStep::Orchestrator => orchestrator_panel(store),
            }}
        </div>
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
                let step = step_memo.get();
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

fn identity_panel(store: StoreHandle) -> AnyView {
    let name_sig = Signal::derive(move || store.with(|s| s.hub.workspace_form.name.text.clone()));
    let path_sig = Signal::derive(move || store.with(|s| s.hub.workspace_form.path.text.clone()));
    let prov_sig = Signal::derive(move || {
        store.with(|s| s.hub.workspace_form.provider.clone().unwrap_or_default())
    });
    let model_sig = Signal::derive(move || {
        store.with(|s| s.hub.workspace_form.model.clone().unwrap_or_default())
    });

    let prov_options = Signal::derive(move || {
        store.with(|s| {
            provider_combo_options(
                s.hub.providers.as_ref(),
                s.hub.workspace_form.provider.as_deref(),
                Some("Inherit Hub default"),
            )
        })
    });
    let model_options = Signal::derive(move || {
        store.with(|s| {
            let sel_prov = s
                .hub
                .workspace_form
                .provider
                .as_deref()
                .filter(|p| !p.is_empty());
            let host_default = s
                .hub
                .providers
                .as_ref()
                .and_then(|p| p.default_provider.as_deref());
            model_combo_options(
                s.hub.providers.as_ref(),
                sel_prov.or(host_default),
                Some("Provider default"),
            )
        })
    });

    view! {
        <>
            <label class="field">
                <span class="field-label">"Workspace name"</span>
                <input
                    class="input"
                    placeholder="acme-platform"
                    prop:value=move || name_sig.get()
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        store.update(|s| s.hub.workspace_form.name.replace_text(v));
                    }
                />
            </label>
            <div class="field">
                <span class="field-label">"Workspace directory"</span>
                <div class="hub-inline-add">
                    <input
                        class="input"
                        placeholder="/path/to/repo"
                        prop:value=move || path_sig.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.workspace_form.path.replace_text(v));
                        }
                    />
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| {
                            let initial = store.with(|s| s.hub.workspace_form.path.text.clone());
                            super::trigger_dir_browser(
                                store,
                                crate::state::HubDirPickerTarget::WorkspaceRoot,
                                initial,
                            );
                        }
                    >
                        "Browse…"
                    </button>
                </div>
            </div>
            <div class="hint">
                {move || {
                    let dir = store.with(|s| s.hub.workspace_form.path.text().trim().to_owned());
                    if dir.is_empty() {
                        "Project files load from the workspace directory. The config directory is <workspace>/.meerai.".to_owned()
                    } else {
                        format!("Config and skills directory: {}/.meerai (created with a starter instructions.md)", dir.trim_end_matches('/'))
                    }
                }}
            </div>
            <div class="field">
                <span class="field-label">"Default provider"</span>
                <AutocompleteSelect
                    aria_label="Default provider"
                    value=prov_sig
                    options=prov_options
                    allow_custom=false
                    on_select=Callback::new(move |v: String| {
                        store.update(|s| {
                            s.hub.workspace_form.provider = (!v.trim().is_empty()).then_some(v);
                            s.hub.workspace_form.model = None;
                        });
                    })
                />
            </div>
            <div class="field">
                <span class="field-label">"Default model"</span>
                <AutocompleteSelect
                    aria_label="Default model"
                    value=model_sig
                    options=model_options
                    allow_custom=true
                    commit_custom_on_blur=true
                    on_select=Callback::new(move |v: String| {
                        store.update(|s| {
                            let trimmed = v.trim().to_owned();
                            s.hub.workspace_form.model = (!trimmed.is_empty()).then_some(trimmed);
                        });
                    })
                />
            </div>
        </>
    }
    .into_any()
}

fn directories_panel(store: StoreHandle) -> AnyView {
    let dirs_memo = Memo::new(move |_| store.with(|s| s.hub.workspace_form.dirs.clone()));

    view! {
        <>
            <div class="hint">
                "Add external working directories outside the workspace root where workers perform work, store task data, and keep reusable or removable temp scripts. Never scanned for MCP servers, subagents, or tools."
            </div>
            <div class="wizard-dir-list">
                {move || {
                    dirs_memo
                        .get()
                        .into_iter()
                        .enumerate()
                        .map(|(index, dir)| {
                            let path = dir.path.text.clone();
                            let editable = dir.permission == HubDirPermissionDto::Edit;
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
                                    <button
                                        type="button"
                                        class="btn"
                                        on:click=move |_| {
                                            let initial = store.with(|s| {
                                                s.hub
                                                    .workspace_form
                                                    .dirs
                                                    .get(index)
                                                    .map(|d| d.path.text.clone())
                                                    .unwrap_or_default()
                                            });
                                            super::trigger_dir_browser(
                                                store,
                                                crate::state::HubDirPickerTarget::WizardExternalDir(index),
                                                initial,
                                            );
                                        }
                                    >
                                        "Browse…"
                                    </button>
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
                        .collect_view()
                }}
            </div>
            <button
                class="btn"
                on:click=move |_| store.update(|s| s.hub.workspace_form.add_dir())
            >
                "Add directory"
            </button>
        </>
    }
    .into_any()
}

fn orchestrator_panel(store: StoreHandle) -> AnyView {
    let prompt_sig = Signal::derive(move || {
        store.with(|s| s.hub.workspace_form.orchestrator_prompt.text.clone())
    });
    let instructions_sig = Signal::derive(move || {
        store.with(|s| s.hub.workspace_form.orchestrator_instructions.text.clone())
    });
    let generating_sig = Signal::derive(move || store.with(|s| s.hub.workspace_form.generating));
    let generation_error_sig =
        Signal::derive(move || store.with(|s| s.hub.workspace_form.generation_error.clone()));

    let orch_prov_sig = Signal::derive(move || {
        store.with(|s| {
            s.hub
                .workspace_form
                .orchestrator_provider
                .clone()
                .unwrap_or_default()
        })
    });
    let orch_model_sig = Signal::derive(move || {
        store.with(|s| {
            s.hub
                .workspace_form
                .orchestrator_model
                .clone()
                .unwrap_or_default()
        })
    });

    let prov_options = Signal::derive(move || {
        store.with(|s| {
            provider_combo_options(
                s.hub.providers.as_ref(),
                s.hub.workspace_form.orchestrator_provider.as_deref(),
                Some("Use workspace default"),
            )
        })
    });
    let model_options = Signal::derive(move || {
        store.with(|s| {
            let orch_prov = s
                .hub
                .workspace_form
                .orchestrator_provider
                .as_deref()
                .filter(|p| !p.is_empty());
            let ws_prov = s
                .hub
                .workspace_form
                .provider
                .as_deref()
                .filter(|p| !p.is_empty());
            let host_default = s
                .hub
                .providers
                .as_ref()
                .and_then(|p| p.default_provider.as_deref());
            model_combo_options(
                s.hub.providers.as_ref(),
                orch_prov.or(ws_prov).or(host_default),
                Some("Use workspace default"),
            )
        })
    });

    view! {
        <>
            <label class="field">
                <span class="field-label">"What should this orchestrator do?"</span>
                <textarea
                    class="input"
                    rows="3"
                    placeholder="Ship the billing migration and keep the API stable."
                    prop:value=move || prompt_sig.get()
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        store.update(|s| s.hub.workspace_form.orchestrator_prompt.replace_text(v));
                    }
                ></textarea>
            </label>
            <button
                class="btn"
                disabled=move || generating_sig.get()
                on:click=move |_| generate(store)
            >
                {move || if generating_sig.get() { "Writing instructions..." } else { "Write instructions" }}
            </button>
            {move || generation_error_sig.get().map(|err| view! {
                <div class="banner error">{err}</div>
            })}
            <label class="field">
                <span class="field-label">"Initial instructions"</span>
                <textarea
                    class="input"
                    rows="8"
                    placeholder="Draft the orchestrator instructions, or let the model write them."
                    prop:value=move || instructions_sig.get()
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        store.update(|s| {
                            s.hub.workspace_form.orchestrator_instructions.replace_text(v);
                        });
                    }
                ></textarea>
            </label>
            <div class="field">
                <span class="field-label">"Orchestrator provider"</span>
                <AutocompleteSelect
                    aria_label="Orchestrator provider"
                    value=orch_prov_sig
                    options=prov_options
                    allow_custom=false
                    on_select=Callback::new(move |v: String| {
                        store.update(|s| {
                            s.hub.workspace_form.orchestrator_provider =
                                (!v.trim().is_empty()).then_some(v);
                            s.hub.workspace_form.orchestrator_model = None;
                        });
                    })
                />
            </div>
            <div class="field">
                <span class="field-label">"Orchestrator model"</span>
                <AutocompleteSelect
                    aria_label="Orchestrator model"
                    value=orch_model_sig
                    options=model_options
                    allow_custom=true
                    commit_custom_on_blur=true
                    on_select=Callback::new(move |v: String| {
                        store.update(|s| {
                            let trimmed = v.trim().to_owned();
                            s.hub.workspace_form.orchestrator_model =
                                (!trimmed.is_empty()).then_some(trimmed);
                        });
                    })
                />
            </div>
        </>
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
            provider: form.orchestrator_provider.or(form.provider),
            model: form.orchestrator_model.or(form.model),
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
    if name.is_empty() || path.is_empty() {
        store.update(|s| {
            s.hub.error = Some("Workspace name and directory are required".to_owned());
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
    let provider = form.orchestrator_provider.or(form.provider);
    let model = form.orchestrator_model.or(form.model);
    if let Some(transport) = crate::transport::current() {
        transport.hub_create_workspace(CreateWorkspaceRequest {
            name,
            path,
            provider,
            model,
            dirs,
            orchestrator_instructions: (!instructions.is_empty()).then_some(instructions),
        });
    }
}
