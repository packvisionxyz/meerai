pub mod lut;
pub mod motion;
pub mod otio;
pub mod pose_guide;
pub mod reframe;
pub mod subtitles;

pub use lut::{CubeLut, apply_cube_lut_rgb, parse_cube_lut};
pub use motion::{
    DotLottieState, DotLottieStateMachine, DotLottieTransition, EvaluatedMotionLayer,
    MotionChoreographyHealth, MotionComposition, MotionEasing, MotionFrameEvaluation,
    MotionKeyframe, MotionLayer, audit_motion_choreography, evaluate_motion_frame,
    infer_motion_duration_ms, parse_dotlottie_sm, parse_motion_comp, render_motion_frame_rgba8,
    render_motion_frame_svg, scaffold_motion_canvas_ts, scaffold_remotion_tsx, step_dotlottie_sm,
};
pub use otio::{otio_json_to_timeline, timeline_to_otio_json};
pub use pose_guide::{
    MaskTargetRegion, PoseBeatCue, PoseGesturePreset, PoseGuideAuditReport, PoseGuideSpec,
    PoseJointId, PoseProportionSpec, ProtectiveMaskWindow, audit_pose_guide,
    evaluate_pose_guide_frame, parse_pose_guide, pose_frame_count, render_pose_guide_frame_rgba8,
    render_protective_mask_frame_rgba8,
};
pub use reframe::{AspectRatio, ReframeReport, ReframedElement, reframe_motion_comp};
pub use subtitles::{SubtitleCue, parse_srt, render_ass, render_srt, render_vtt};
