use std::collections::BTreeMap;

use meerai_studio_core::design::{
    DesignAuditReport, DesignCodegenTarget, WcagTarget, audit_design, export_design_code,
    export_tokens_code, parse_design_doc, parse_design_tokens,
};
use meerai_studio_core::screen::{
    ComputedScreenLayout, export_threejs_canvas_ui, layout_screen, parse_screen_doc,
};

use crate::engine::StudioEngine;
use crate::error::StudioError;

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenLayoutOutput {
    pub layout: ComputedScreenLayout,
    pub threejs_canvas_ui_code: String,
}

impl StudioEngine {
    pub fn export_design_tokens(
        &self,
        project_id: &str,
        target: DesignCodegenTarget,
        asset_id: Option<&str>,
        raw_tokens: Option<&str>,
    ) -> Result<String, StudioError> {
        let _ = self.get_project(project_id)?;
        let raw = self.load_design_source(project_id, asset_id, raw_tokens, "design tokens")?;
        let tokens = parse_design_tokens(&raw)?;
        Ok(export_tokens_code(&tokens, target))
    }

    pub fn audit_design_doc(
        &self,
        project_id: &str,
        wcag_target: WcagTarget,
        design_asset_id: Option<&str>,
        raw_design: Option<&str>,
        tokens_asset_id: Option<&str>,
        raw_tokens: Option<&str>,
    ) -> Result<DesignAuditReport, StudioError> {
        let _ = self.get_project(project_id)?;
        let design_raw =
            self.load_design_source(project_id, design_asset_id, raw_design, "design doc")?;
        let doc = parse_design_doc(&design_raw)?;
        let tokens = self.try_load_tokens(project_id, tokens_asset_id, raw_tokens)?;
        Ok(audit_design(&doc, tokens.as_ref(), wcag_target))
    }

    pub fn export_design_doc(
        &self,
        project_id: &str,
        target: DesignCodegenTarget,
        design_asset_id: Option<&str>,
        raw_design: Option<&str>,
        tokens_asset_id: Option<&str>,
        raw_tokens: Option<&str>,
    ) -> Result<String, StudioError> {
        let _ = self.get_project(project_id)?;
        let design_raw =
            self.load_design_source(project_id, design_asset_id, raw_design, "design doc")?;
        let doc = parse_design_doc(&design_raw)?;
        let tokens = self.try_load_tokens(project_id, tokens_asset_id, raw_tokens)?;
        Ok(export_design_code(&doc, tokens.as_ref(), target))
    }

    pub fn layout_and_export_screen(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw_screen: Option<&str>,
        viewport_w: f64,
        viewport_h: f64,
        mock_vars: &BTreeMap<String, String>,
    ) -> Result<ScreenLayoutOutput, StudioError> {
        let _ = self.get_project(project_id)?;
        let raw = self.load_design_source(project_id, asset_id, raw_screen, "screen doc")?;
        let doc = parse_screen_doc(&raw)?;
        let layout = layout_screen(&doc, viewport_w, viewport_h, mock_vars);
        let threejs_canvas_ui_code = export_threejs_canvas_ui(&doc);
        Ok(ScreenLayoutOutput {
            layout,
            threejs_canvas_ui_code,
        })
    }

    fn load_design_source(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        raw: Option<&str>,
        label: &str,
    ) -> Result<String, StudioError> {
        if let Some(id) = asset_id {
            return Ok(self.read_asset_document(project_id, id)?.content);
        }
        if let Some(text) = raw {
            return Ok(text.to_string());
        }
        Err(StudioError::InvalidInput(format!(
            "missing asset_id or raw content for {label}"
        )))
    }

    fn try_load_tokens(
        &self,
        project_id: &str,
        tokens_asset_id: Option<&str>,
        raw_tokens: Option<&str>,
    ) -> Result<Option<meerai_studio_core::design::DesignTokenFile>, StudioError> {
        if let Some(id) = tokens_asset_id {
            let content = self.read_asset_document(project_id, id)?.content;
            return Ok(Some(parse_design_tokens(&content)?));
        }
        if let Some(raw) = raw_tokens {
            return Ok(Some(parse_design_tokens(raw)?));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};
    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;
    use std::sync::Arc;

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    #[test]
    fn exports_tokens_audits_design_and_lays_out_screen() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let project = engine
            .create_project(CreateStudioProjectInput {
                name: "Design Test".to_string(),
                root_path: tmp.path().join("design"),
                template_id: "design".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let tokens = r##"{"color":{"$type":"color","bg":{"$value":"#101418"},"fg":{"$value":"oklch(0.95 0.01 240)"}}}"##;
        let dart = engine
            .export_design_tokens(
                &project.id,
                DesignCodegenTarget::Flutter,
                None,
                Some(tokens),
            )
            .unwrap();
        assert!(dart.contains("GENERATED BY MEERAI STUDIO"));

        let design = r#"{"id":"card","artboards":[{"id":"a1","name":"Main","width":400,"height":300,"background":"{color.bg}","root":{"id":"btn","kind":"button","interactive":true,"width":32,"height":32,"foreground":"{color.fg}"}}]}"#;
        let audit = engine
            .audit_design_doc(
                &project.id,
                WcagTarget::Aa,
                None,
                Some(design),
                None,
                Some(tokens),
            )
            .unwrap();
        assert!(!audit.passed);

        let screen = r#"{"id":"hud","safe_area":{"top":16,"right":16,"bottom":16,"left":16},"widgets":[{"id":"hp","kind":"label","text":"HP {hp}","x":10,"y":10,"width":100,"height":30}]}"#;
        let out = engine
            .layout_and_export_screen(
                &project.id,
                None,
                Some(screen),
                1280.0,
                800.0,
                &[("hp".to_string(), "100".to_string())]
                    .into_iter()
                    .collect(),
            )
            .unwrap();
        assert_eq!(out.layout.widgets[0].rendered_text, "HP 100");
        assert!(!out.threejs_canvas_ui_code.contains("<div"));
    }
}
