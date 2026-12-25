use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioTemplateDto {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub studio_kind: String,
    pub modules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_runtime: Option<String>,
    pub category: String,
    pub asset_roots: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioTemplatesResponse {
    pub templates: Vec<StudioTemplateDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioProjectDto {
    pub id: String,
    pub root_path: String,
    pub name: String,
    pub studio_kind: String,
    pub modules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_runtime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_indexed_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioProjectsResponse {
    pub projects: Vec<StudioProjectDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateStudioProjectRequest {
    pub name: String,
    pub root_path: String,
    pub template_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studio_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modules: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_runtime: Option<String>,
    #[serde(default = "default_true")]
    pub scaffold: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioManifestResponse {
    pub project_id: String,
    pub rel_path: String,
    pub content: String,
    pub sha256: String,
    pub studio_kind: String,
    pub modules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_runtime: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStudioManifestRequest {
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStudioModulesRequest {
    pub modules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyStudioProvidersResponse {
    pub copied: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioConstitutionResponse {
    pub project_id: String,
    pub rel_path: String,
    pub content: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStudioConstitutionRequest {
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioWorkerDto {
    pub project_id: String,
    pub role_id: String,
    pub label: String,
    pub discipline_group: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    pub mcp_servers: Vec<String>,
    pub tool_profile: String,
    pub approval_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<f64>,
    pub spent_usd: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioWorkersResponse {
    pub workers: Vec<StudioWorkerDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStudioWorkerRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default)]
    pub mcp_servers: Vec<String>,
    pub tool_profile: String,
    pub approval_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatchStudioWorkerRequest {
    pub job_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_tool: Option<String>,
    pub prompt_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_rel_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_rel_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_cost_usd: Option<f64>,
    #[serde(default)]
    pub approved_by_operator: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioJobDto {
    pub id: String,
    pub project_id: String,
    pub job_kind: String,
    pub worker_role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_tool: Option<String>,
    pub status: String,
    pub prompt_text: String,
    pub params_json: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    pub created_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioJobsResponse {
    pub jobs: Vec<StudioJobDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioMcpPresetDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub kind: String,
    pub transports: Vec<String>,
    pub auth_modes: Vec<String>,
    pub default_approval_mode: String,
    pub is_open_weights: bool,
    pub estimated_unit_cost_usd: f64,
    pub requires_explicit_approval: bool,
    pub enabled: bool,
    pub configured: bool,
    pub trusted: bool,
    pub status: String,
    pub has_credentials: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioMcpCatalogResponse {
    pub presets: Vec<StudioMcpPresetDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStudioMcpConfigRequest {
    pub project_id: String,
    pub enabled: bool,
    pub transport: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreStudioMcpCredentialsRequest {
    pub project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearer_token: Option<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioMcpProjectRequest {
    pub project_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioMcpOAuthCompleteRequest {
    pub project_id: String,
    pub callback_input: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioMcpAuthStatusDto {
    pub server: String,
    pub has_credential: bool,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioMcpOAuthStartDto {
    pub server: String,
    pub authorize_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioIndexSummaryDto {
    pub project_id: String,
    pub indexed_count: usize,
    pub removed_count: usize,
    pub warning_count: usize,
    pub error_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioAssetDto {
    pub id: String,
    pub project_id: String,
    pub rel_path: String,
    pub kind: String,
    pub content_sha256: String,
    pub size_bytes: i64,
    pub metadata_json: String,
    pub diagnostics_json: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_rel_path: Option<String>,
    pub parse_state: String,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioAssetsResponse {
    pub assets: Vec<StudioAssetDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioAssetEdgeDto {
    pub project_id: String,
    pub from_asset_id: String,
    pub to_rel_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_asset_id: Option<String>,
    pub relation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioGraphResponse {
    pub project_id: String,
    pub assets: Vec<StudioAssetDto>,
    pub edges: Vec<StudioAssetEdgeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioDocumentResponse {
    pub project_id: String,
    pub asset_id: String,
    pub rel_path: String,
    pub content: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStudioDocumentRequest {
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackAtlasSpriteDto {
    pub id: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackAtlasRequest {
    pub atlas_name: String,
    pub sprites: Vec<PackAtlasSpriteDto>,
    #[serde(default = "default_atlas_max_size")]
    pub max_size: u32,
    #[serde(default = "default_true")]
    pub power_of_two: bool,
    #[serde(default = "default_atlas_padding")]
    pub padding: u32,
    #[serde(default = "default_atlas_extrude")]
    pub extrude: u32,
    #[serde(default = "default_max_atlas_pages")]
    pub max_atlas_pages: u32,
}

fn default_atlas_max_size() -> u32 {
    2048
}

fn default_atlas_padding() -> u32 {
    2
}

fn default_atlas_extrude() -> u32 {
    1
}

fn default_max_atlas_pages() -> u32 {
    4
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtlasPlacementDto {
    pub id: String,
    pub page_index: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub extrude: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtlasPageDto {
    pub index: u32,
    pub image_name: String,
    pub width: u32,
    pub height: u32,
    pub utilization_pct: f64,
    pub placements: Vec<AtlasPlacementDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackAtlasResponse {
    pub atlas_name: String,
    pub pages: Vec<AtlasPageDto>,
    pub texture_packer_json: String,
    pub libgdx_atlas: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceSpritesheetRequest {
    pub sheet_width: u32,
    pub sheet_height: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    #[serde(default)]
    pub margin: u32,
    #[serde(default)]
    pub spacing: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpriteSliceRectDto {
    pub id: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceSpritesheetResponse {
    pub rects: Vec<SpriteSliceRectDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArenaModelTargetDto {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub estimated_cost_usd: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mock_output: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPromptArenaRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_prompt_yaml: Option<String>,
    #[serde(default)]
    pub variables: std::collections::BTreeMap<String, String>,
    pub models: Vec<ArenaModelTargetDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_eval_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArenaDiffLineDto {
    pub kind: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArenaModelOutputDto {
    pub provider: String,
    pub model: String,
    pub output_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_valid: Option<bool>,
    pub schema_errors: Vec<String>,
    pub diff_from_baseline: Vec<ArenaDiffLineDto>,
    pub ttft_ms: u64,
    pub latency_ms: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPromptArenaResponse {
    pub prompt_id: String,
    pub rendered_system: String,
    pub rendered_user: String,
    pub total_cost_usd: f64,
    pub budget_stopped: bool,
    pub outputs: Vec<ArenaModelOutputDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunEvalSuiteRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suite_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_suite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
    pub models: Vec<ArenaModelTargetDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_eval_cost_usd: Option<f64>,
    #[serde(default)]
    pub mock_outputs: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioEvalRunDto {
    pub id: String,
    pub project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suite_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
    pub models: Vec<String>,
    pub status: String,
    pub summary_json: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_cost_usd: Option<f64>,
    pub started_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioEvalRunsResponse {
    pub runs: Vec<StudioEvalRunDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtelSpanDto {
    pub trace_id: String,
    pub span_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_span_id: Option<String>,
    pub name: String,
    pub start_time_ms: u64,
    pub end_time_ms: u64,
    #[serde(default)]
    pub attributes: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectOtelTraceResponse {
    pub trace_id: String,
    pub span_count: usize,
    pub total_duration_ms: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_hit_pct: f64,
    pub models_used: Vec<String>,
    pub spans: Vec<OtelSpanDto>,
    pub exported_json: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateA2aCardRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_card: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateA2aCardResponse {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpLabToolInputDto {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub schema_json: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpLabProbeRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_budget: Option<usize>,
    #[serde(default)]
    pub tools: Vec<McpLabToolInputDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_payload: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpLabToolBudgetDto {
    pub name: String,
    pub description_bytes: usize,
    pub estimated_tokens: usize,
    pub description_too_long: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpLabProbeResponse {
    pub server: String,
    pub total_estimated_tokens: usize,
    pub token_budget: usize,
    pub within_budget: bool,
    pub flagged_tools: Vec<String>,
    pub tools: Vec<McpLabToolBudgetDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sanitized_app_payload: Option<String>,
    pub stripped_items: usize,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSdkCodegenRequest {
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_prompt_yaml: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSdkCodegenResponse {
    pub target: String,
    pub prompt_id: String,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDesignTokensRequest {
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_tokens: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDesignTokensResponse {
    pub target: String,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditDesignRequest {
    #[serde(default = "default_wcag_aa")]
    pub wcag_target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_design: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_tokens: Option<String>,
}

fn default_wcag_aa() -> String {
    "aa".to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignAuditIssueDto {
    pub artboard_id: String,
    pub node_id: String,
    pub rule: String,
    pub severity: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditDesignResponse {
    pub design_id: String,
    pub wcag_target: String,
    pub passed: bool,
    pub issues: Vec<DesignAuditIssueDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDesignCodeRequest {
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_design: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_tokens: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDesignCodeResponse {
    pub target: String,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutScreenRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_screen: Option<String>,
    pub viewport_width: f64,
    pub viewport_height: f64,
    #[serde(default)]
    pub mock_vars: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputedRectDto {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub overflows: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutScreenResponse {
    pub screen_id: String,
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub safe_x: f64,
    pub safe_y: f64,
    pub safe_width: f64,
    pub safe_height: f64,
    pub widgets: Vec<ComputedRectDto>,
    pub warnings: Vec<String>,
    pub threejs_canvas_ui_code: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioWaveformResponse {
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_ms: u64,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub waveform_peaks: Vec<f32>,
    pub spectrogram_bins: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioBounceRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_daw: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_rel_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioBounceResponse {
    pub wav_size_bytes: usize,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written_rel_path: Option<String>,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_ms: u64,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub waveform_peaks: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptCutRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_daw: Option<String>,
    pub track_id: String,
    pub clip_id: String,
    pub cut_start_ms: u64,
    pub cut_end_ms: u64,
    #[serde(default = "default_crossfade_ms")]
    pub crossfade_ms: u64,
}

fn default_crossfade_ms() -> u64 {
    15
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptCutResponse {
    pub updated_daw_json: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineOtioRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_timeline: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineOtioResponse {
    pub otio_json: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineRenderPlanRequest {
    pub raw_timeline: String,
    #[serde(default = "default_mp4")]
    pub output_format: String,
}

fn default_mp4() -> String {
    "mp4".to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineRenderPlanResponse {
    pub ffmpeg_available: bool,
    pub output_format: String,
    pub notice: String,
    pub command_args: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertSubtitlesRequest {
    pub raw_srt: String,
    pub format: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertSubtitlesResponse {
    pub format: String,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionReframeRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_motion: Option<String>,
    pub aspect: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReframedElementDto {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub clipped: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionReframeResponse {
    pub comp_id: String,
    pub target_width: f64,
    pub target_height: f64,
    pub elements: Vec<ReframedElementDto>,
    pub clipped_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotLottieStepRequest {
    pub raw_sm: String,
    pub current_state: String,
    pub event: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotLottieStepResponse {
    pub next_state: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioSnapshotDto {
    pub id: String,
    pub project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub source_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    pub image_rel_path: String,
    pub width_px: i64,
    pub height_px: i64,
    pub content_sha256: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadSnapshotRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub width_px: u32,
    pub height_px: u32,
    pub png_bytes_len_hint: Option<usize>,
    pub png_hex: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurntableCaptureRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub scene_id: String,
    #[serde(default)]
    pub colorway: String,
    #[serde(default = "default_snap_size")]
    pub width: u32,
    #[serde(default = "default_snap_size")]
    pub height: u32,
}

fn default_snap_size() -> u32 {
    64
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurntableCaptureResponse {
    pub snapshots: Vec<StudioSnapshotDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicsSimulateRequest {
    pub raw_physics: String,
    #[serde(default = "default_ticks")]
    pub ticks: u32,
    #[serde(default = "default_dt")]
    pub dt: f32,
}

fn default_ticks() -> u32 {
    120
}
fn default_dt() -> f32 {
    1.0 / 60.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicsBodyStateDto {
    pub id: String,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub resting: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicsSimulateResponse {
    pub world_id: String,
    pub ticks: u32,
    pub dt: f32,
    pub bodies: Vec<PhysicsBodyStateDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpineEvalRequest {
    pub raw_spine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<String>,
    #[serde(default)]
    pub time_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpineEvalResponse {
    pub license_notice: String,
    pub bone_count: usize,
    pub path_constraints_evaluated: usize,
    pub physics_constraints_evaluated: usize,
    pub clipping_attachments_preserved: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodegenPreviewRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_runtime: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodegenFileDto {
    pub rel_path: String,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodegenPreviewResponse {
    pub files: Vec<CodegenFileDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartPlaytestRequest {
    pub command_display: String,
    #[serde(default)]
    pub operator_confirmed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StopPlaytestRequest {
    pub run_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioPlaytestRunDto {
    pub id: String,
    pub project_id: String,
    pub command_display: String,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i64>,
    pub started_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<i64>,
    pub non_sandboxed_disclosure: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioProjectLinkDto {
    pub project_id: String,
    pub linked_project_id: String,
    pub alias: String,
    pub allowed_roots: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_sha256: Option<String>,
    pub read_only: bool,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateStudioProjectLinkRequest {
    pub linked_project_id: String,
    pub alias: String,
    pub allowed_roots: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioProjectLinksResponse {
    pub links: Vec<StudioProjectLinkDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioReviewDto {
    pub id: String,
    pub project_id: String,
    pub asset_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
    pub title: String,
    pub status: String,
    pub severity: String,
    pub anchor_kind: String,
    pub anchor_json: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateStudioReviewRequest {
    pub asset_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
    pub title: String,
    pub severity: String,
    pub anchor_kind: String,
    #[serde(default = "default_empty_obj")]
    pub anchor_json: String,
}

fn default_empty_obj() -> String {
    "{}".to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStudioReviewStatusRequest {
    pub status: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioReviewsResponse {
    pub reviews: Vec<StudioReviewDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioReviewCommentDto {
    pub id: String,
    pub review_id: String,
    pub author_kind: String,
    pub body: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddStudioReviewCommentRequest {
    pub author_kind: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioReviewCommentsResponse {
    pub comments: Vec<StudioReviewCommentDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDiffRequest {
    pub width: u32,
    pub height: u32,
    pub baseline_rgba_hex: String,
    pub candidate_rgba_hex: String,
    #[serde(default)]
    pub threshold: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PixelDiffBoxDto {
    pub min_x: u32,
    pub min_y: u32,
    pub max_x: u32,
    pub max_y: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDiffResponse {
    pub width: u32,
    pub height: u32,
    pub total_pixels: u64,
    pub changed_pixels: u64,
    pub changed_pixel_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounding_box: Option<PixelDiffBoxDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum StudioSseEvent {
    ProjectUpdated {
        project_id: String,
    },
    ProjectRemoved {
        project_id: String,
    },
    AssetIndexed {
        project_id: String,
        asset_id: String,
    },
    AssetRemoved {
        project_id: String,
        asset_id: String,
    },
    EvalRunUpdated {
        project_id: String,
        run_id: String,
        status: String,
    },
    ProjectLinkUpdated {
        project_id: String,
        alias: String,
    },
    ReviewCreated {
        project_id: String,
        review_id: String,
    },
    ReviewUpdated {
        project_id: String,
        review_id: String,
        status: String,
    },
    WorkerConfigUpdated {
        project_id: String,
        role_id: String,
    },
    McpConfigUpdated {
        server: String,
    },
    JobUpdated {
        project_id: String,
        job_id: String,
        status: String,
    },
    ProvidersUpdated,
}
