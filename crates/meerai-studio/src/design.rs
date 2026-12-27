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
