pub mod anim_sm;
pub mod codegen;
pub mod maps;
pub mod narrative;
pub mod spatial;
pub mod spine;
pub mod vfx;

pub use anim_sm::{
    AnimEventMarker, AnimSmDocument, AnimSmEvalResult, evaluate_anim_sm, parse_anim_sm,
};
pub use codegen::{
    GeneratedModuleFile, StudioAssetManifestEntry, generate_threejs_modules,
    generate_threejs_modules_from_assets, generate_tier2_adapter_manifest,
};
pub use maps::{Map2dDocument, Map3dDocument, Map3dPlacement, parse_map2d, parse_map3d};
pub use narrative::{
    DialogueChoice, DialogueNode, NarrativeAuditReport, NarrativeGraph, audit_narrative_locales,
    parse_narrative_graph, simulate_dialogue_choice,
};
pub use spatial::{ColorwayVariant, Spatial3dConfig, evaluate_camera_path};
pub use spine::{
    SPINE_LICENSE_NOTICE, SpineBone, SpineBonePose, SpineClippingAttachment, SpineCurveProfile,
    SpineEditOp, SpineIkConstraint, SpineMotionHealth, SpinePathConstraint, SpinePhysicsConstraint,
    SpinePoseResult, SpineSkeleton, SpineTransformConstraint, animation_names,
    audit_spine_animation, evaluate_spine_pose, infer_spine_animation_duration,
    parse_spine_skeleton, render_spine_pose_rgba8, solve_two_bone_ik,
};
pub use vfx::{
    VfxDocument, VfxFlipbookSpec, VfxGpuTier, VfxPartSpec, VfxPhase, VfxValidationReport,
    validate_vfx_and_shader,
};
