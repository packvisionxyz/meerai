use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

use crate::connector::{
    ConnectorManifest, ConnectorPackRef, connector_assets_dir, load_workspace_connector,
    normalize_connector_manifest, save_workspace_connector, workspace_connectors_dir,
};

#[derive(Clone, Copy, Debug)]
pub struct ConnectorPackFile {
    pub rel_path: &'static str,
    pub contents: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectorPackRuntime {
    Uv,
}

impl ConnectorPackRuntime {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Uv => "uv",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ConnectorPackSpec {
    pub id: &'static str,
    pub version: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub runtime: ConnectorPackRuntime,
    pub manifest_yaml: &'static str,
    pub files: &'static [ConnectorPackFile],
}

const TELEGRAM_FILES: &[ConnectorPackFile] = &[
    ConnectorPackFile {
        rel_path: "requirements.txt",
        contents: include_str!("../packs/connectors/telegram/requirements.txt"),
    },
    ConnectorPackFile {
        rel_path: "extensions_runtime.py",
        contents: include_str!("../packs/connectors/telegram/extensions_runtime.py"),
    },
    ConnectorPackFile {
        rel_path: "server.py",
        contents: include_str!("../packs/connectors/telegram/server.py"),
    },
];

const OFFICIAL_CONNECTOR_PACKS: &[ConnectorPackSpec] = &[ConnectorPackSpec {
    id: "telegram",
    version: "1.0.0",
    title: "Telegram",
    description: "Official Telegram bridge (uv + python-telegram-bot) for alerts, inline approvals, and orchestrator chat.",
    runtime: ConnectorPackRuntime::Uv,
    manifest_yaml: include_str!("../packs/connectors/telegram/manifest.yml"),
    files: TELEGRAM_FILES,
}];

pub fn official_connector_packs() -> &'static [ConnectorPackSpec] {
    OFFICIAL_CONNECTOR_PACKS
}

pub fn find_connector_pack(id: &str) -> Option<&'static ConnectorPackSpec> {
    let needle = id.trim().to_ascii_lowercase();
    OFFICIAL_CONNECTOR_PACKS
        .iter()
        .find(|pack| pack.id == needle)
}

pub fn pack_needs_update(
    workspace: &Path,
    pack: &ConnectorPackSpec,
    installed: &ConnectorManifest,
) -> bool {
    if installed.pack.as_ref().map(|p| p.version.as_str()) != Some(pack.version) {
        return true;
    }
    let assets_dir = connector_assets_dir(workspace, pack.id);
    pack.files.iter().any(|file| {
        let dest = assets_dir.join(file.rel_path);
        fs::read(&dest).ok().as_deref() != Some(file.contents.as_bytes())
    })
}

fn ensure_not_symlink(path: &Path) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        ensure!(
            !meta.file_type().is_symlink(),
            "refusing symlink path {}",
            path.display()
        );
    }
    Ok(())
}

pub fn install_connector_pack(
    workspace: &Path,
    pack: &ConnectorPackSpec,
    overwrite: bool,
) -> Result<ConnectorManifest> {
    let connectors_dir = workspace_connectors_dir(workspace);
    ensure_not_symlink(&connectors_dir)?;

    let yml_path = connectors_dir.join(format!("{}.yml", pack.id));
    let yaml_path = connectors_dir.join(format!("{}.yaml", pack.id));
    ensure_not_symlink(&yml_path)?;
    ensure_not_symlink(&yaml_path)?;

    let exists = yml_path.exists() || yaml_path.exists();
    if exists && !overwrite {
        bail!(
            "connector '{}' already exists in this workspace; set overwrite=true to update",
            pack.id
        );
    }

    let existing = if exists {
        load_workspace_connector(workspace, pack.id).ok().flatten()
    } else {
        None
    };

    let assets_dir = connector_assets_dir(workspace, pack.id);
    if let Ok(meta) = fs::symlink_metadata(&assets_dir) {
        ensure!(
            !meta.file_type().is_symlink() && meta.is_dir(),
            "connector asset path {} must be a real directory",
            assets_dir.display()
        );
    }

    let mut manifest: ConnectorManifest =
        serde_yaml::from_str(pack.manifest_yaml).context("parse official pack manifest")?;
    manifest.id = pack.id.to_string();
    manifest.pack = Some(ConnectorPackRef {
        id: pack.id.to_string(),
        version: pack.version.to_string(),
    });
    if let Some(prev) = existing {
        manifest.enabled = prev.enabled;
        manifest.inbound.target_agent = prev.inbound.target_agent;
    }

    let normalized = normalize_connector_manifest(manifest)?;

    fs::create_dir_all(&assets_dir).with_context(|| format!("create {}", assets_dir.display()))?;
    for file in pack.files {
        let dest = assets_dir.join(file.rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
        }
        ensure_not_symlink(&dest)?;
        fs::write(&dest, file.contents).with_context(|| format!("write {}", dest.display()))?;
    }

    save_workspace_connector(workspace, &normalized)?;
    if overwrite && pack.runtime == ConnectorPackRuntime::Uv {
        for stale in ["uv.lock", "pyproject.toml"] {
            if pack.files.iter().any(|f| f.rel_path == stale) {
                continue;
            }
            let stale_path = assets_dir.join(stale);
            if fs::symlink_metadata(&stale_path)
                .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_file())
            {
                let _ = fs::remove_file(&stale_path);
            }
        }
    }
    if yaml_path.exists() && yml_path.exists() {
        let _ = fs::remove_file(&yaml_path);
    }
    Ok(normalized)
}
