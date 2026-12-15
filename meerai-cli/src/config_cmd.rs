use std::fs;
use std::io::{self, Write};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::settings::{AppSettings, load_user_settings, save_user_settings};
use meerai_core::env::display_path;
use meerai_providers::secrets::open_vault_for_store_with_env;
use meerai_providers::wireguard::import_config;
use serde_yaml::Value;

use crate::cli::{ConfigCommand, WireGuardImport};

pub(crate) fn run(profile: RuntimeProfile, command: &ConfigCommand) -> Result<()> {
    let paths = RuntimePaths::resolve(profile);
    let store = paths.open_store()?;
    match command {
        ConfigCommand::Export => {
            let settings = load_user_settings(&store)?;
            let yaml =
                serde_yaml::to_string(&settings).context("serialize user settings as YAML")?;
            io::stdout().lock().write_all(yaml.as_bytes())?;
        }
        ConfigCommand::Import(path) => {
            let yaml = fs::read_to_string(path)
                .with_context(|| format!("read config YAML from {}", path.display()))?;
            let settings = parse_yaml(&yaml, path)?;
            save_user_settings(&store, &settings)
                .with_context(|| format!("import user settings from {}", path.display()))?;
        }
        ConfigCommand::ImportWireGuard { path, mode } => {
            let vault = open_vault_for_store_with_env(store, paths.passphrase_env());
            let public_key = import_config(&vault, path, *mode == WireGuardImport::Replace)?;
            let policy = paths
                .config_dir
                .map(|dir| display_path(&dir.join("config.yml")))
                .unwrap_or_else(|| format!("the {} profile's config.yml", profile.label()));
            writeln!(io::stdout().lock(), "{public_key}")?;
            eprintln!(
                "Saved WireGuard configuration in the {} vault. Printed the client public key.\nTo enable it, set `llm_network: {{ mode: wireguard }}` in {policy} and restart meerai.",
                profile.label()
            );
        }
        ConfigCommand::RemoveWireGuard => {
            let vault = open_vault_for_store_with_env(store, paths.passphrase_env());
            if vault.remove_wireguard_config()? {
                eprintln!(
                    "Removed WireGuard configuration from the {} vault. Restart meerai to close active tunnels. WireGuard mode will block inference until you import a configuration or change config.yml.",
                    profile.label()
                );
            } else {
                eprintln!(
                    "No WireGuard configuration in the {} vault.",
                    profile.label()
                );
            }
        }
    }
    Ok(())
}

fn parse_yaml(yaml: &str, path: &Path) -> Result<AppSettings> {
    let value: Value = serde_yaml::from_str(yaml).map_err(|err| match err.location() {
        Some(location) => anyhow!(
            "invalid config YAML in {} at line {}, column {}",
            path.display(),
            location.line(),
            location.column()
        ),
        None => anyhow!("invalid config YAML in {}", path.display()),
    })?;
    if !value.is_mapping() {
        bail!("expected a user settings mapping in {}", path.display());
    }
    serde_yaml::from_value(value)
        .map_err(|_| anyhow!("invalid user settings in {}", path.display()))
}
