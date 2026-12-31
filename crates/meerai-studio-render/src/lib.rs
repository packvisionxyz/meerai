pub mod glb_writer;
pub mod gltf_mesh;
pub mod raster;
pub mod shader;

pub use glb_writer::{PbrMaterialSpec, ProceduralMesh};
pub use gltf_mesh::{
    GaussianSplatSummary, Mesh3dSummary, MeshGeometry, MeshTriangle, RenderError,
    extract_glb_geometry, extract_obj_geometry, inspect_gaussian_splat, inspect_glb, inspect_obj,
};
pub use raster::{
    CameraOrbit, RaycastPickResult, Scene3dFrame, Scene3dNode, Scene3dSpec, encode_rgba8_png,
    pick_scene3d_node, render_6_angle_turntable_pngs, render_mesh_6_angle_turntable_pngs,
    render_mesh3d_rgba8, render_scene3d_rgba8,
};
pub use shader::{
    ShaderDiagnostic, ShaderEntryPointInfo, ShaderLanguage, ShaderStageKind,
    ShaderValidationReport, validate_glsl, validate_shader, validate_wgsl,
};
