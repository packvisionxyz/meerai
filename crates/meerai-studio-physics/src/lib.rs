use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PhysicsError {
    #[error("invalid physics spec: {0}")]
    InvalidSpec(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ColliderShape {
    Box { half_extents: [f32; 3] },
    Sphere { radius: f32 },
    Capsule { half_height: f32, radius: f32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsBodySpec {
    pub id: String,
    pub position: [f32; 3],
    #[serde(default)]
    pub velocity: [f32; 3],
    #[serde(default = "default_mass")]
    pub mass: f32,
    #[serde(default)]
    pub is_static: bool,
    #[serde(default)]
    pub layer: u32,
    pub collider: ColliderShape,
}

fn default_mass() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsWorldSpec {
    pub id: String,
    #[serde(default = "default_gravity")]
    pub gravity: [f32; 3],
    #[serde(default)]
    pub ground_y: f32,
    #[serde(default)]
    pub layer_masks: Vec<u32>,
    #[serde(default)]
    pub bodies: Vec<PhysicsBodySpec>,
}

fn default_gravity() -> [f32; 3] {
    [0.0, -9.81, 0.0]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsBodyState {
    pub id: String,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub resting: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsStepResult {
    pub world_id: String,
    pub ticks: u32,
    pub dt: f32,
    pub bodies: Vec<PhysicsBodyState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsRaycastHit {
    pub body_id: String,
    pub distance: f32,
}

pub fn parse_physics_world(raw: &str) -> Result<PhysicsWorldSpec, PhysicsError> {
    let spec: PhysicsWorldSpec =
        serde_json::from_str(raw).map_err(|err| PhysicsError::InvalidSpec(err.to_string()))?;
    if spec.id.trim().is_empty() {
        return Err(PhysicsError::InvalidSpec(
            "physics world id must not be empty".to_string(),
        ));
    }
    Ok(spec)
}

pub fn auto_fit_collider(min: [f32; 3], max: [f32; 3], shape_hint: &str) -> ColliderShape {
    let hx = ((max[0] - min[0]).abs() * 0.5).max(0.01);
    let hy = ((max[1] - min[1]).abs() * 0.5).max(0.01);
    let hz = ((max[2] - min[2]).abs() * 0.5).max(0.01);
    match shape_hint.trim().to_ascii_lowercase().as_str() {
        "sphere" => ColliderShape::Sphere {
            radius: hx.max(hy).max(hz),
        },
        "capsule" => {
            let r = hx.max(hz);
            ColliderShape::Capsule {
                half_height: (hy - r).max(0.01),
                radius: r,
            }
        }
        _ => ColliderShape::Box {
            half_extents: [hx, hy, hz],
        },
    }
}

pub fn simulate_physics_ticks(spec: &PhysicsWorldSpec, ticks: u32, dt: f32) -> PhysicsStepResult {
    let step = dt.clamp(1.0 / 240.0, 0.1);
    let mut states: Vec<PhysicsBodyState> = spec
        .bodies
        .iter()
        .map(|b| PhysicsBodyState {
            id: b.id.clone(),
            position: b.position,
            velocity: b.velocity,
            resting: b.is_static,
        })
        .collect();

    for _ in 0..ticks {
        for (i, body) in spec.bodies.iter().enumerate() {
            if body.is_static {
                continue;
            }
            let st = &mut states[i];
            st.velocity[0] += spec.gravity[0] * step;
            st.velocity[1] += spec.gravity[1] * step;
            st.velocity[2] += spec.gravity[2] * step;
            st.position[0] += st.velocity[0] * step;
            st.position[1] += st.velocity[1] * step;
            st.position[2] += st.velocity[2] * step;

            let half_y = body_half_y(&body.collider);
            let min_y = spec.ground_y + half_y;
            if st.position[1] <= min_y {
                st.position[1] = min_y;
                if st.velocity[1] < 0.0 {
                    st.velocity[1] = 0.0;
                }
                st.velocity[0] *= 0.85;
                st.velocity[2] *= 0.85;
                st.resting = st.velocity[0].abs() < 1e-3 && st.velocity[2].abs() < 1e-3;
            } else {
                st.resting = false;
            }
        }
    }

    for st in &mut states {
        for p in &mut st.position {
            *p = (*p * 10000.0).round() / 10000.0;
        }
        for v in &mut st.velocity {
            *v = (*v * 10000.0).round() / 10000.0;
        }
    }

    PhysicsStepResult {
        world_id: spec.id.clone(),
        ticks,
        dt: step,
        bodies: states,
    }
}

pub fn raycast_physics_world(
    spec: &PhysicsWorldSpec,
    origin: [f32; 3],
    dir: [f32; 3],
) -> Option<PhysicsRaycastHit> {
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len <= 1e-6 {
        return None;
    }
    let d = [dir[0] / len, dir[1] / len, dir[2] / len];
    let mut best: Option<PhysicsRaycastHit> = None;
    for body in &spec.bodies {
        let r = body_bounding_radius(&body.collider);
        let oc = [
            origin[0] - body.position[0],
            origin[1] - body.position[1],
            origin[2] - body.position[2],
        ];
        let b = oc[0] * d[0] + oc[1] * d[1] + oc[2] * d[2];
        let c = oc[0] * oc[0] + oc[1] * oc[1] + oc[2] * oc[2] - r * r;
        let disc = b * b - c;
        if disc >= 0.0 {
            let t = -b - disc.sqrt();
            if t >= 0.0 && best.as_ref().is_none_or(|h| t < h.distance) {
                best = Some(PhysicsRaycastHit {
                    body_id: body.id.clone(),
                    distance: (t * 10000.0).round() / 10000.0,
                });
            }
        }
    }
    best
}

fn body_half_y(shape: &ColliderShape) -> f32 {
    match *shape {
        ColliderShape::Box { half_extents } => half_extents[1],
        ColliderShape::Sphere { radius } => radius,
        ColliderShape::Capsule {
            half_height,
            radius,
        } => half_height + radius,
    }
}

fn body_bounding_radius(shape: &ColliderShape) -> f32 {
    match *shape {
        ColliderShape::Box { half_extents } => {
            (half_extents[0].powi(2) + half_extents[1].powi(2) + half_extents[2].powi(2)).sqrt()
        }
        ColliderShape::Sphere { radius } => radius,
        ColliderShape::Capsule {
            half_height,
            radius,
        } => half_height + radius,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulates_120_ticks_deterministically_and_raycasts() {
        let spec = parse_physics_world(
            r#"{
                "id": "arena",
                "gravity": [0.0, -9.81, 0.0],
                "ground_y": 0.0,
                "bodies": [
                    {
                        "id": "crate",
                        "position": [0.0, 5.0, 0.0],
                        "collider": { "type": "box", "half_extents": [0.5, 0.5, 0.5] }
                    }
                ]
            }"#,
        )
        .unwrap();
        let a = simulate_physics_ticks(&spec, 120, 1.0 / 60.0);
        let b = simulate_physics_ticks(&spec, 120, 1.0 / 60.0);
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
        assert!(a.bodies[0].resting);
        assert!((a.bodies[0].position[1] - 0.5).abs() < 1e-4);

        let hit = raycast_physics_world(&spec, [0.0, 5.0, 5.0], [0.0, 0.0, -1.0]).unwrap();
        assert_eq!(hit.body_id, "crate");

        let fit = auto_fit_collider([-1.0, 0.0, -1.0], [1.0, 2.0, 1.0], "capsule");
        assert!(matches!(fit, ColliderShape::Capsule { .. }));
    }
}
