use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use meerai_studio_core::kernel::{
    STUDIO_CONSTITUTION_REL_PATH, STUDIO_MANIFEST_REL_PATH, StudioManifest, StudioTemplate,
    render_manifest_jsonc, sha256_hex,
};

use crate::error::StudioError;

pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), StudioError> {
    let parent = path.parent().ok_or_else(|| {
        StudioError::Io(format!("missing parent directory for {}", path.display()))
    })?;
    fs::create_dir_all(parent)?;
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|err| StudioError::Internal(err.to_string()))?;
    let suffix: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("studio.tmp");
    let tmp_path = parent.join(format!(".{file_name}.{suffix}.tmp"));
    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(StudioError::Io(err.to_string()));
    }
    Ok(())
}

pub fn ensure_scaffold_files(
    root: &Path,
    template: &StudioTemplate,
    manifest: &StudioManifest,
) -> Result<Option<String>, StudioError> {
    let manifest_path = root.join(STUDIO_MANIFEST_REL_PATH);
    if !manifest_path.exists() {
        let rendered = render_manifest_jsonc(manifest)?;
        write_file_atomic(&manifest_path, rendered.as_bytes())?;
    }
    let constitution_path = root.join(STUDIO_CONSTITUTION_REL_PATH);
    if !constitution_path.exists() {
        write_file_atomic(
            &constitution_path,
            template.constitution_markdown.as_bytes(),
        )?;
    }
    read_manifest_sha256(root)
}

pub fn read_manifest_sha256(root: &Path) -> Result<Option<String>, StudioError> {
    let path = manifest_path(root);
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(&path)?;
    Ok(Some(sha256_hex(&bytes)))
}

pub fn manifest_path(root: &Path) -> PathBuf {
    root.join(STUDIO_MANIFEST_REL_PATH)
}

pub fn new_project_id() -> Result<String, StudioError> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|err| StudioError::Internal(err.to_string()))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("stu_{hex}"))
}
