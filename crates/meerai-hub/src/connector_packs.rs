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

#[derive(Clone, Copy, Debug)]
pub struct ConnectorPackSpec {
    pub id: &'static str,
    pub version: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub runtime: &'static str,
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
    runtime: "uv",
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
    if overwrite && pack.runtime == "uv" {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connector::connector_sha256;
    use tempfile::TempDir;

    #[test]
    fn official_packs_parse_and_install_cleanly() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("ws");
        fs::create_dir_all(&ws).unwrap();

        let pack = find_connector_pack("telegram").expect("telegram pack");
        let installed = install_connector_pack(&ws, pack, false).unwrap();
        assert_eq!(installed.id, "telegram");
        assert_eq!(
            installed.pack,
            Some(ConnectorPackRef {
                id: "telegram".to_string(),
                version: "1.0.0".to_string(),
            })
        );
        assert!(!pack_needs_update(&ws, pack, &installed));
        assert!(ws.join(".meerai/connectors/telegram.yml").is_file());
        assert!(
            ws.join(".meerai/connectors/telegram/requirements.txt")
                .is_file()
        );
        assert!(ws.join(".meerai/connectors/telegram/server.py").is_file());
        assert!(connector_sha256(&ws, "telegram").is_some());

        assert!(install_connector_pack(&ws, pack, false).is_err());

        fs::write(ws.join(".meerai/connectors/telegram/uv.lock"), "lock").unwrap();
        fs::write(ws.join(".meerai/connectors/telegram/server.py"), "stale").unwrap();
        assert!(pack_needs_update(&ws, pack, &installed));

        let mut customized = installed;
        customized.enabled = false;
        customized.inbound.target_agent = Some("custom-agent".to_string());
        save_workspace_connector(&ws, &customized).unwrap();

        let updated = install_connector_pack(&ws, pack, true).unwrap();
        assert!(!updated.enabled);
        assert_eq!(
            updated.inbound.target_agent.as_deref(),
            Some("custom-agent")
        );
        assert!(!ws.join(".meerai/connectors/telegram/uv.lock").exists());
        assert!(!pack_needs_update(&ws, pack, &updated));

        let hash_before_ext = connector_sha256(&ws, "telegram").unwrap();
        let ext_yml = ws.join(".meerai/connectors/telegram/extensions.yml");
        let ext_dir = ws.join(".meerai/connectors/telegram/extensions");
        fs::create_dir_all(&ext_dir).unwrap();
        let ext_py = ext_dir.join("01_custom.py");
        fs::write(&ext_yml, "version: 1\n").unwrap();
        fs::write(&ext_py, "EXT_API_VERSION = 1\n").unwrap();

        let hash_after_ext = connector_sha256(&ws, "telegram").unwrap();
        assert_ne!(hash_before_ext, hash_after_ext);
        assert!(!pack_needs_update(&ws, pack, &updated));

        let upgraded = install_connector_pack(&ws, pack, true).unwrap();
        assert_eq!(fs::read_to_string(&ext_yml).unwrap(), "version: 1\n");
        assert_eq!(
            fs::read_to_string(&ext_py).unwrap(),
            "EXT_API_VERSION = 1\n"
        );
        assert!(!pack_needs_update(&ws, pack, &upgraded));
    }
}
