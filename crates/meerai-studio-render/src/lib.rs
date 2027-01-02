pub mod glb_writer;
pub mod gltf_mesh;
pub mod raster;
pub mod shader;

pub use glb_writer::{
    PbrMaterialSpec, ProceduralMesh, ProceduralMotionPreset, RigAnimationClipSpec, RigBoneKeyframe,
    RigBoneSpec, RigMotionCurve, RigPartSpec, RigPrimitiveShape, RiggedGlbSpec,
    build_rigged_glb_bytes,
};
pub use gltf_mesh::{
    GaussianSplatFormat, GaussianSplatSummary, GlbClipDiagnostic, GltfComponentType, Mesh3dSummary,
    MeshFormat, MeshGeometry, MeshGeometryHealth, MeshRigHealth, MeshTriangle, RenderError,
    analyze_glb_geometry_health, analyze_glb_rig_health, analyze_obj_geometry_health,
    extract_glb_geometry, extract_obj_geometry, inspect_gaussian_splat, inspect_glb, inspect_obj,
};
pub use raster::{
    CameraOrbit, RaycastPickResult, RenderColorway, RenderPassMode, Scene3dFrame, Scene3dNode,
    Scene3dSpec, encode_rgba8_png, pick_scene3d_node, render_6_angle_turntable_pngs,
    render_mesh_6_angle_turntable_pngs, render_mesh_6_angle_turntable_pngs_with_mode,
    render_mesh_contact_sheet_png, render_mesh3d_rgba8, render_mesh3d_rgba8_with_mode,
    render_scene3d_contact_sheet_png, render_scene3d_rgba8,
};
pub use shader::{
    ShaderDiagnostic, ShaderEntryPointInfo, ShaderLanguage, ShaderStageKind,
    ShaderValidationReport, validate_glsl, validate_shader, validate_wgsl,
};
