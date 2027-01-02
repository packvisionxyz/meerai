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
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PhysicsJointKind {
    Fixed,
    Distance {
        rest_length: f32,
    },
    Revolute {
        axis: [f32; 3],
    },
    Spring {
        rest_length: f32,
        stiffness: f32,
        damping: f32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsJointSpec {
    pub id: String,
    pub body_a: String,
    pub body_b: String,
    #[serde(default)]
    pub anchor_a: [f32; 3],
    #[serde(default)]
    pub anchor_b: [f32; 3],
    pub kind: PhysicsJointKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsBodySpec {
    pub id: String,
    pub position: [f32; 3],
    #[serde(default = "default_quat")]
    pub rotation: [f32; 4],
    #[serde(default)]
    pub velocity: [f32; 3],
    #[serde(default)]
    pub angular_velocity: [f32; 3],
    #[serde(default = "default_mass")]
    pub mass: f32,
    #[serde(default)]
    pub is_static: bool,
    #[serde(default)]
    pub layer: u32,
    #[serde(default = "default_collision_mask")]
    pub collision_mask: u32,
    #[serde(default = "default_restitution")]
    pub restitution: f32,
    #[serde(default = "default_friction")]
    pub friction: f32,
    #[serde(default = "default_linear_damping")]
    pub linear_damping: f32,
    #[serde(default = "default_angular_damping")]
    pub angular_damping: f32,
    pub collider: ColliderShape,
}

fn default_mass() -> f32 {
    1.0
}

fn default_quat() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

fn default_collision_mask() -> u32 {
    u32::MAX
}

fn default_restitution() -> f32 {
    0.2
}

fn default_friction() -> f32 {
    0.5
}

fn default_linear_damping() -> f32 {
    0.02
}

fn default_angular_damping() -> f32 {
    0.05
}

fn default_substeps() -> u32 {
    4
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsWorldSpec {
    pub id: String,
    #[serde(default = "default_gravity")]
    pub gravity: [f32; 3],
    #[serde(default)]
    pub ground_y: f32,
    #[serde(default = "default_substeps")]
    pub substeps: u32,
    #[serde(default)]
    pub layer_masks: Vec<u32>,
    #[serde(default)]
    pub bodies: Vec<PhysicsBodySpec>,
    #[serde(default)]
    pub joints: Vec<PhysicsJointSpec>,
}

fn default_gravity() -> [f32; 3] {
    [0.0, -9.81, 0.0]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsBodyState {
    pub id: String,
    pub position: [f32; 3],
    #[serde(default = "default_quat")]
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    #[serde(default)]
    pub angular_velocity: [f32; 3],
    pub resting: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsStepResult {
    pub world_id: String,
    pub ticks: u32,
    pub dt: f32,
    pub bodies: Vec<PhysicsBodyState>,
    #[serde(default)]
    pub contacts_resolved: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsRaycastHit {
    pub body_id: String,
    pub distance: f32,
    #[serde(default)]
    pub point: [f32; 3],
    #[serde(default)]
    pub normal: [f32; 3],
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColliderShapeHint {
    #[default]
    Box,
    Sphere,
    Capsule,
}

impl ColliderShapeHint {
    pub fn parse_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sphere" => Self::Sphere,
            "capsule" => Self::Capsule,
            _ => Self::Box,
        }
    }
}

pub fn auto_fit_collider(min: [f32; 3], max: [f32; 3], shape_hint: &str) -> ColliderShape {
    let hx = ((max[0] - min[0]).abs() * 0.5).max(0.01);
    let hy = ((max[1] - min[1]).abs() * 0.5).max(0.01);
    let hz = ((max[2] - min[2]).abs() * 0.5).max(0.01);
    match ColliderShapeHint::parse_lossy(shape_hint) {
        ColliderShapeHint::Sphere => ColliderShape::Sphere {
            radius: hx.max(hy).max(hz),
        },
        ColliderShapeHint::Capsule => {
            let r = hx.max(hz);
            ColliderShape::Capsule {
                half_height: (hy - r).max(0.01),
                radius: r,
            }
        }
        ColliderShapeHint::Box => ColliderShape::Box {
            half_extents: [hx, hy, hz],
        },
    }
}

pub fn simulate_physics_ticks(spec: &PhysicsWorldSpec, ticks: u32, dt: f32) -> PhysicsStepResult {
    let step = dt.clamp(1.0 / 240.0, 0.1);
    let substeps = spec.substeps.clamp(1, 16);
    let sub_dt = step / substeps as f32;
    let mut states: Vec<PhysicsBodyState> = spec
        .bodies
        .iter()
        .map(|b| PhysicsBodyState {
            id: b.id.clone(),
            position: b.position,
            rotation: normalize_quat(b.rotation),
            velocity: b.velocity,
            angular_velocity: b.angular_velocity,
            resting: b.is_static,
        })
        .collect();
    let inv_masses: Vec<f32> = spec
        .bodies
        .iter()
        .map(|b| {
            if b.is_static || b.mass <= 1e-6 {
                0.0
            } else {
                1.0 / b.mass
            }
        })
        .collect();
    let resolved_joints: Vec<(usize, usize, &PhysicsJointSpec)> = spec
        .joints
        .iter()
        .filter_map(|joint| {
            let ia = spec.bodies.iter().position(|b| b.id == joint.body_a)?;
            let ib = spec.bodies.iter().position(|b| b.id == joint.body_b)?;
            if ia == ib || (inv_masses[ia] == 0.0 && inv_masses[ib] == 0.0) {
                return None;
            }
            Some((ia, ib, joint))
        })
        .collect();
    let mut contacts_resolved = 0usize;

    for _ in 0..ticks {
        for _ in 0..substeps {
            for (i, body) in spec.bodies.iter().enumerate() {
                if inv_masses[i] == 0.0 {
                    continue;
                }
                let st = &mut states[i];
                st.velocity = add3(st.velocity, scale3(spec.gravity, sub_dt));
                let lin_damp = (1.0 - body.linear_damping.clamp(0.0, 0.99) * sub_dt).max(0.0);
                let ang_damp = (1.0 - body.angular_damping.clamp(0.0, 0.99) * sub_dt).max(0.0);
                st.velocity = scale3(st.velocity, lin_damp);
                st.angular_velocity = scale3(st.angular_velocity, ang_damp);
                st.position = add3(st.position, scale3(st.velocity, sub_dt));
                st.rotation = integrate_quat(st.rotation, st.angular_velocity, sub_dt);
            }

            let count = spec.bodies.len();
            for i in 0..count {
                for j in (i + 1)..count {
                    if inv_masses[i] == 0.0 && inv_masses[j] == 0.0 {
                        continue;
                    }
                    if !layers_collide(spec, &spec.bodies[i], &spec.bodies[j]) {
                        continue;
                    }
                    if let Some(contact) = detect_pair_contact(
                        &spec.bodies[i].collider,
                        states[i].position,
                        &spec.bodies[j].collider,
                        states[j].position,
                    ) {
                        resolve_pair_contact(
                            &mut states,
                            &inv_masses,
                            &spec.bodies[i],
                            &spec.bodies[j],
                            i,
                            j,
                            contact,
                        );
                        contacts_resolved += 1;
                    }
                }
            }

            for &(ia, ib, joint) in &resolved_joints {
                solve_joint(&mut states, &inv_masses, ia, ib, joint, sub_dt);
            }

            for (i, body) in spec.bodies.iter().enumerate() {
                if inv_masses[i] == 0.0 {
                    continue;
                }
                let half_y = body_half_y(&body.collider);
                let min_y = spec.ground_y + half_y;
                let st = &mut states[i];
                if st.position[1] <= min_y {
                    st.position[1] = min_y;
                    if st.velocity[1] < 0.0 {
                        let e = body.restitution.clamp(0.0, 1.0);
                        let bounce = if st.velocity[1].abs() > 0.35 {
                            -st.velocity[1] * e
                        } else {
                            0.0
                        };
                        st.velocity[1] = bounce;
                    }
                    let fric = (1.0 - body.friction.clamp(0.0, 1.0) * sub_dt * 6.0).max(0.0);
                    st.velocity[0] *= fric;
                    st.velocity[2] *= fric;
                    st.angular_velocity = scale3(st.angular_velocity, fric);
                    let speed = len3(st.velocity);
                    let ang_speed = len3(st.angular_velocity);
                    st.resting = speed < 0.015 && ang_speed < 0.02;
                    if st.resting {
                        st.velocity = [0.0, 0.0, 0.0];
                        st.angular_velocity = [0.0, 0.0, 0.0];
                    }
                } else {
                    st.resting = false;
                }
            }
        }
    }

    for st in &mut states {
        round_vec3(&mut st.position);
        round_vec3(&mut st.velocity);
        round_vec3(&mut st.angular_velocity);
        round_quat(&mut st.rotation);
    }

    PhysicsStepResult {
        world_id: spec.id.clone(),
        ticks,
        dt: step,
        bodies: states,
        contacts_resolved,
    }
}

pub fn raycast_physics_world(
    spec: &PhysicsWorldSpec,
    origin: [f32; 3],
    dir: [f32; 3],
) -> Option<PhysicsRaycastHit> {
    let d_len = len3(dir);
    if d_len <= 1e-6 {
        return None;
    }
    let d = scale3(dir, 1.0 / d_len);
    let mut best: Option<PhysicsRaycastHit> = None;
    for body in &spec.bodies {
        let hit = match body.collider {
            ColliderShape::Sphere { radius } => ray_sphere(origin, d, body.position, radius),
            ColliderShape::Box { half_extents } => ray_aabb(origin, d, body.position, half_extents),
            ColliderShape::Capsule {
                half_height,
                radius,
            } => ray_capsule(origin, d, body.position, half_height, radius),
        };
        if let Some((t, normal)) = hit
            && t >= 0.0
            && best.as_ref().is_none_or(|h| t < h.distance)
        {
            let mut pt = add3(origin, scale3(d, t));
            let mut n = normalize3(normal);
            round_vec3(&mut pt);
            round_vec3(&mut n);
            best = Some(PhysicsRaycastHit {
                body_id: body.id.clone(),
                distance: round4(t),
                point: pt,
                normal: n,
            });
        }
    }
    best
}

struct Contact {
    normal: [f32; 3],
    penetration: f32,
}

fn layers_collide(spec: &PhysicsWorldSpec, a: &PhysicsBodySpec, b: &PhysicsBodySpec) -> bool {
    let bit_a = 1u32.checked_shl(a.layer).unwrap_or(0);
    let bit_b = 1u32.checked_shl(b.layer).unwrap_or(0);
    if (a.collision_mask & bit_b) == 0 || (b.collision_mask & bit_a) == 0 {
        return false;
    }
    if let Some(mask_a) = spec.layer_masks.get(a.layer as usize)
        && (*mask_a & bit_b) == 0
    {
        return false;
    }
    if let Some(mask_b) = spec.layer_masks.get(b.layer as usize)
        && (*mask_b & bit_a) == 0
    {
        return false;
    }
    true
}

fn detect_pair_contact(
    sa: &ColliderShape,
    pa: [f32; 3],
    sb: &ColliderShape,
    pb: [f32; 3],
) -> Option<Contact> {
    match (sa, sb) {
        (ColliderShape::Sphere { radius: ra }, ColliderShape::Sphere { radius: rb }) => {
            contact_sphere_sphere(pa, *ra, pb, *rb)
        }
        (ColliderShape::Sphere { radius: r }, ColliderShape::Box { half_extents: he }) => {
            contact_sphere_box(pa, *r, pb, *he)
        }
        (ColliderShape::Box { half_extents: he }, ColliderShape::Sphere { radius: r }) => {
            contact_sphere_box(pb, *r, pa, *he).map(|c| Contact {
                normal: scale3(c.normal, -1.0),
                penetration: c.penetration,
            })
        }
        (ColliderShape::Box { half_extents: ha }, ColliderShape::Box { half_extents: hb }) => {
            contact_box_box(pa, *ha, pb, *hb)
        }
        (
            ColliderShape::Capsule {
                half_height: ha,
                radius: ra,
            },
            ColliderShape::Sphere { radius: rb },
        ) => {
            let ca = closest_point_on_vertical_segment(pb, pa, *ha);
            contact_sphere_sphere(ca, *ra, pb, *rb)
        }
        (
            ColliderShape::Sphere { radius: ra },
            ColliderShape::Capsule {
                half_height: hb,
                radius: rb,
            },
        ) => {
            let cb = closest_point_on_vertical_segment(pa, pb, *hb);
            contact_sphere_sphere(pa, *ra, cb, *rb)
        }
        (
            ColliderShape::Capsule {
                half_height: ha,
                radius: ra,
            },
            ColliderShape::Box { half_extents: hb },
        ) => {
            let ca = closest_point_on_vertical_segment(pb, pa, *ha);
            contact_sphere_box(ca, *ra, pb, *hb)
        }
        (
            ColliderShape::Box { half_extents: ha },
            ColliderShape::Capsule {
                half_height: hb,
                radius: rb,
            },
        ) => {
            let cb = closest_point_on_vertical_segment(pa, pb, *hb);
            contact_sphere_box(cb, *rb, pa, *ha).map(|c| Contact {
                normal: scale3(c.normal, -1.0),
                penetration: c.penetration,
            })
        }
        (
            ColliderShape::Capsule {
                half_height: ha,
                radius: ra,
            },
            ColliderShape::Capsule {
                half_height: hb,
                radius: rb,
            },
        ) => {
            let (ca, cb) = closest_points_vertical_segments(pa, *ha, pb, *hb);
            contact_sphere_sphere(ca, *ra, cb, *rb)
        }
    }
}

fn contact_sphere_sphere(pa: [f32; 3], ra: f32, pb: [f32; 3], rb: f32) -> Option<Contact> {
    let diff = sub3(pb, pa);
    let dist_sq = dot3(diff, diff);
    let sum_r = ra + rb;
    if dist_sq >= sum_r * sum_r {
        return None;
    }
    let dist = dist_sq.sqrt();
    let normal = if dist > 1e-5 {
        scale3(diff, 1.0 / dist)
    } else {
        [0.0, 1.0, 0.0]
    };
    Some(Contact {
        normal,
        penetration: sum_r - dist,
    })
}

fn contact_sphere_box(sp: [f32; 3], r: f32, bp: [f32; 3], he: [f32; 3]) -> Option<Contact> {
    let closest = [
        sp[0].clamp(bp[0] - he[0], bp[0] + he[0]),
        sp[1].clamp(bp[1] - he[1], bp[1] + he[1]),
        sp[2].clamp(bp[2] - he[2], bp[2] + he[2]),
    ];
    let diff = sub3(closest, sp);
    let dist_sq = dot3(diff, diff);
    if dist_sq >= r * r {
        return None;
    }
    let dist = dist_sq.sqrt();
    if dist > 1e-5 {
        Some(Contact {
            normal: scale3(diff, 1.0 / dist),
            penetration: r - dist,
        })
    } else {
        let local = sub3(sp, bp);
        let dx = he[0] - local[0].abs();
        let dy = he[1] - local[1].abs();
        let dz = he[2] - local[2].abs();
        if dx <= dy && dx <= dz {
            let s = if local[0] >= 0.0 { -1.0 } else { 1.0 };
            Some(Contact {
                normal: [s, 0.0, 0.0],
                penetration: dx + r,
            })
        } else if dy <= dz {
            let s = if local[1] >= 0.0 { -1.0 } else { 1.0 };
            Some(Contact {
                normal: [0.0, s, 0.0],
                penetration: dy + r,
            })
        } else {
            let s = if local[2] >= 0.0 { -1.0 } else { 1.0 };
            Some(Contact {
                normal: [0.0, 0.0, s],
                penetration: dz + r,
            })
        }
    }
}

fn contact_box_box(pa: [f32; 3], ha: [f32; 3], pb: [f32; 3], hb: [f32; 3]) -> Option<Contact> {
    let diff = sub3(pb, pa);
    let ox = (ha[0] + hb[0]) - diff[0].abs();
    if ox <= 0.0 {
        return None;
    }
    let oy = (ha[1] + hb[1]) - diff[1].abs();
    if oy <= 0.0 {
        return None;
    }
    let oz = (ha[2] + hb[2]) - diff[2].abs();
    if oz <= 0.0 {
        return None;
    }
    if ox <= oy && ox <= oz {
        Some(Contact {
            normal: [if diff[0] >= 0.0 { 1.0 } else { -1.0 }, 0.0, 0.0],
            penetration: ox,
        })
    } else if oy <= oz {
        Some(Contact {
            normal: [0.0, if diff[1] >= 0.0 { 1.0 } else { -1.0 }, 0.0],
            penetration: oy,
        })
    } else {
        Some(Contact {
            normal: [0.0, 0.0, if diff[2] >= 0.0 { 1.0 } else { -1.0 }],
            penetration: oz,
        })
    }
}

fn closest_point_on_vertical_segment(target: [f32; 3], center: [f32; 3], hh: f32) -> [f32; 3] {
    [
        center[0],
        target[1].clamp(center[1] - hh, center[1] + hh),
        center[2],
    ]
}

fn closest_points_vertical_segments(
    pa: [f32; 3],
    ha: f32,
    pb: [f32; 3],
    hb: f32,
) -> ([f32; 3], [f32; 3]) {
    let a_min = pa[1] - ha;
    let a_max = pa[1] + ha;
    let b_min = pb[1] - hb;
    let b_max = pb[1] + hb;
    let y = if a_max < b_min {
        (a_max, b_min)
    } else if b_max < a_min {
        (a_min, b_max)
    } else {
        let mid = (a_min.max(b_min) + a_max.min(b_max)) * 0.5;
        (mid, mid)
    };
    ([pa[0], y.0, pa[2]], [pb[0], y.1, pb[2]])
}

fn resolve_pair_contact(
    states: &mut [PhysicsBodyState],
    inv_masses: &[f32],
    body_a: &PhysicsBodySpec,
    body_b: &PhysicsBodySpec,
    ia: usize,
    ib: usize,
    contact: Contact,
) {
    let inv_a = inv_masses[ia];
    let inv_b = inv_masses[ib];
    let inv_sum = inv_a + inv_b;
    if inv_sum <= 1e-8 {
        return;
    }

    let corr_mag = (contact.penetration - 0.001).max(0.0) / inv_sum * 0.8;
    let correction = scale3(contact.normal, corr_mag);
    states[ia].position = sub3(states[ia].position, scale3(correction, inv_a));
    states[ib].position = add3(states[ib].position, scale3(correction, inv_b));

    let rv = sub3(states[ib].velocity, states[ia].velocity);
    let vel_along_normal = dot3(rv, contact.normal);
    if vel_along_normal > 0.0 {
        return;
    }
    let e = body_a.restitution.min(body_b.restitution).clamp(0.0, 1.0);
    let j = -(1.0 + e) * vel_along_normal / inv_sum;
    let impulse = scale3(contact.normal, j);
    states[ia].velocity = sub3(states[ia].velocity, scale3(impulse, inv_a));
    states[ib].velocity = add3(states[ib].velocity, scale3(impulse, inv_b));

    let rv_after = sub3(states[ib].velocity, states[ia].velocity);
    let tangent_raw = sub3(
        rv_after,
        scale3(contact.normal, dot3(rv_after, contact.normal)),
    );
    let t_len = len3(tangent_raw);
    if t_len > 1e-5 {
        let tangent = scale3(tangent_raw, 1.0 / t_len);
        let jt = (-dot3(rv_after, tangent) / inv_sum).clamp(
            -j * (body_a.friction * body_b.friction).sqrt(),
            j * (body_a.friction * body_b.friction).sqrt(),
        );
        let fric_imp = scale3(tangent, jt);
        states[ia].velocity = sub3(states[ia].velocity, scale3(fric_imp, inv_a));
        states[ib].velocity = add3(states[ib].velocity, scale3(fric_imp, inv_b));
        let torque = cross3(contact.normal, fric_imp);
        states[ia].angular_velocity =
            sub3(states[ia].angular_velocity, scale3(torque, inv_a * 0.5));
        states[ib].angular_velocity =
            add3(states[ib].angular_velocity, scale3(torque, inv_b * 0.5));
    }
}

fn solve_joint(
    states: &mut [PhysicsBodyState],
    inv_masses: &[f32],
    ia: usize,
    ib: usize,
    joint: &PhysicsJointSpec,
    dt: f32,
) {
    let inv_a = inv_masses[ia];
    let inv_b = inv_masses[ib];
    let inv_sum = inv_a + inv_b;
    if inv_sum <= 1e-8 {
        return;
    }
    let pa = add3(states[ia].position, joint.anchor_a);
    let pb = add3(states[ib].position, joint.anchor_b);
    let delta = sub3(pb, pa);
    let dist = len3(delta);
    let dir = if dist > 1e-5 {
        scale3(delta, 1.0 / dist)
    } else {
        [0.0, 1.0, 0.0]
    };

    match joint.kind {
        PhysicsJointKind::Fixed => {
            let corr = scale3(delta, 1.0 / inv_sum);
            states[ia].position = add3(states[ia].position, scale3(corr, inv_a));
            states[ib].position = sub3(states[ib].position, scale3(corr, inv_b));
            let rv = sub3(states[ib].velocity, states[ia].velocity);
            let imp = scale3(rv, 1.0 / inv_sum);
            states[ia].velocity = add3(states[ia].velocity, scale3(imp, inv_a));
            states[ib].velocity = sub3(states[ib].velocity, scale3(imp, inv_b));
        }
        PhysicsJointKind::Distance { rest_length } => {
            let err = dist - rest_length.max(0.0);
            if err.abs() > 1e-5 {
                let corr = scale3(dir, err / inv_sum);
                states[ia].position = add3(states[ia].position, scale3(corr, inv_a));
                states[ib].position = sub3(states[ib].position, scale3(corr, inv_b));
                let rv = dot3(sub3(states[ib].velocity, states[ia].velocity), dir);
                let imp = scale3(dir, rv / inv_sum);
                states[ia].velocity = add3(states[ia].velocity, scale3(imp, inv_a));
                states[ib].velocity = sub3(states[ib].velocity, scale3(imp, inv_b));
            }
        }
        PhysicsJointKind::Revolute { axis } => {
            let corr = scale3(delta, 0.9 / inv_sum);
            states[ia].position = add3(states[ia].position, scale3(corr, inv_a));
            states[ib].position = sub3(states[ib].position, scale3(corr, inv_b));
            let n_axis = normalize3(axis);
            let proj_a = dot3(states[ia].angular_velocity, n_axis);
            let proj_b = dot3(states[ib].angular_velocity, n_axis);
            states[ia].angular_velocity = scale3(n_axis, proj_a);
            states[ib].angular_velocity = scale3(n_axis, proj_b);
        }
        PhysicsJointKind::Spring {
            rest_length,
            stiffness,
            damping,
        } => {
            let err = dist - rest_length.max(0.0);
            let rel_v = dot3(sub3(states[ib].velocity, states[ia].velocity), dir);
            let force_mag = stiffness.max(0.0) * err + damping.max(0.0) * rel_v;
            let impulse = scale3(dir, force_mag * dt);
            states[ia].velocity = add3(states[ia].velocity, scale3(impulse, inv_a));
            states[ib].velocity = sub3(states[ib].velocity, scale3(impulse, inv_b));
        }
    }
}

fn ray_sphere(
    origin: [f32; 3],
    dir: [f32; 3],
    center: [f32; 3],
    radius: f32,
) -> Option<(f32, [f32; 3])> {
    let oc = sub3(origin, center);
    let b = dot3(oc, dir);
    let c = dot3(oc, oc) - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    if t < 0.0 {
        return None;
    }
    let hit = add3(origin, scale3(dir, t));
    Some((t, normalize3(sub3(hit, center))))
}

fn ray_aabb(
    origin: [f32; 3],
    dir: [f32; 3],
    center: [f32; 3],
    he: [f32; 3],
) -> Option<(f32, [f32; 3])> {
    let mut tmin = f32::NEG_INFINITY;
    let mut tmax = f32::INFINITY;
    let mut normal = [0.0f32; 3];
    for axis in 0..3 {
        let min_b = center[axis] - he[axis];
        let max_b = center[axis] + he[axis];
        if dir[axis].abs() < 1e-7 {
            if origin[axis] < min_b || origin[axis] > max_b {
                return None;
            }
        } else {
            let inv = 1.0 / dir[axis];
            let mut t1 = (min_b - origin[axis]) * inv;
            let mut t2 = (max_b - origin[axis]) * inv;
            let mut n = [0.0f32; 3];
            n[axis] = if inv >= 0.0 { -1.0 } else { 1.0 };
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            if t1 > tmin {
                tmin = t1;
                normal = n;
            }
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmin >= 0.0 {
        Some((tmin, normal))
    } else {
        None
    }
}

fn ray_capsule(
    origin: [f32; 3],
    dir: [f32; 3],
    center: [f32; 3],
    hh: f32,
    radius: f32,
) -> Option<(f32, [f32; 3])> {
    let mut best: Option<(f32, [f32; 3])> = None;
    let top = [center[0], center[1] + hh, center[2]];
    let bot = [center[0], center[1] - hh, center[2]];
    for end in [top, bot] {
        if let Some(hit) = ray_sphere(origin, dir, end, radius)
            && best.is_none_or(|b| hit.0 < b.0)
        {
            best = Some(hit);
        }
    }
    let ox = origin[0] - center[0];
    let oz = origin[2] - center[2];
    let a = dir[0] * dir[0] + dir[2] * dir[2];
    if a > 1e-6 {
        let b = ox * dir[0] + oz * dir[2];
        let c = ox * ox + oz * oz - radius * radius;
        let disc = b * b - a * c;
        if disc >= 0.0 {
            let t = (-b - disc.sqrt()) / a;
            if t >= 0.0 {
                let y = origin[1] + dir[1] * t;
                if y >= bot[1] && y <= top[1] {
                    let hit = add3(origin, scale3(dir, t));
                    let n = normalize3([hit[0] - center[0], 0.0, hit[2] - center[2]]);
                    if best.is_none_or(|prev| t < prev.0) {
                        best = Some((t, n));
                    }
                }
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

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn len3(a: [f32; 3]) -> f32 {
    dot3(a, a).sqrt()
}

fn normalize3(a: [f32; 3]) -> [f32; 3] {
    let l = len3(a);
    if l > 1e-6 {
        scale3(a, 1.0 / l)
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn normalize_quat(q: [f32; 4]) -> [f32; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l > 1e-6 {
        [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn integrate_quat(q: [f32; 4], w: [f32; 3], dt: f32) -> [f32; 4] {
    let half = 0.5 * dt;
    let dq = [
        half * (w[0] * q[3] + w[1] * q[2] - w[2] * q[1]),
        half * (w[1] * q[3] + w[2] * q[0] - w[0] * q[2]),
        half * (w[2] * q[3] + w[0] * q[1] - w[1] * q[0]),
        half * (-w[0] * q[0] - w[1] * q[1] - w[2] * q[2]),
    ];
    normalize_quat([q[0] + dq[0], q[1] + dq[1], q[2] + dq[2], q[3] + dq[3]])
}

fn round4(v: f32) -> f32 {
    (v * 10000.0).round() / 10000.0
}

fn round_vec3(v: &mut [f32; 3]) {
    v[0] = round4(v[0]);
    v[1] = round4(v[1]);
    v[2] = round4(v[2]);
}

fn round_quat(q: &mut [f32; 4]) {
    q[0] = round4(q[0]);
    q[1] = round4(q[1]);
    q[2] = round4(q[2]);
    q[3] = round4(q[3]);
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
        assert!((hit.distance - 4.5).abs() < 1e-3);
        assert_eq!(hit.normal, [0.0, 0.0, 1.0]);

        let fit = auto_fit_collider([-1.0, 0.0, -1.0], [1.0, 2.0, 1.0], "capsule");
        assert!(matches!(fit, ColliderShape::Capsule { .. }));
    }

    #[test]
    fn resolves_body_collisions_joints_and_layer_masks() {
        let spec = parse_physics_world(
            r#"{
                "id": "clash",
                "gravity": [0.0, 0.0, 0.0],
                "ground_y": -10.0,
                "bodies": [
                    {
                        "id": "a",
                        "position": [-1.0, 0.0, 0.0],
                        "velocity": [3.0, 0.0, 0.0],
                        "restitution": 0.9,
                        "collider": { "type": "sphere", "radius": 0.5 }
                    },
                    {
                        "id": "b",
                        "position": [1.0, 0.0, 0.0],
                        "velocity": [-3.0, 0.0, 0.0],
                        "restitution": 0.9,
                        "collider": { "type": "sphere", "radius": 0.5 }
                    }
                ]
            }"#,
        )
        .unwrap();
        let res = simulate_physics_ticks(&spec, 30, 1.0 / 60.0);
        assert!(res.contacts_resolved > 0);
        assert!(res.bodies[0].velocity[0] < 0.0);
        assert!(res.bodies[1].velocity[0] > 0.0);

        let jointed = parse_physics_world(
            r#"{
                "id": "tether",
                "gravity": [0.0, -9.81, 0.0],
                "ground_y": -20.0,
                "bodies": [
                    {
                        "id": "anchor",
                        "position": [0.0, 5.0, 0.0],
                        "is_static": true,
                        "collider": { "type": "sphere", "radius": 0.2 }
                    },
                    {
                        "id": "bob",
                        "position": [0.0, 3.0, 0.0],
                        "collider": { "type": "sphere", "radius": 0.3 }
                    }
                ],
                "joints": [
                    {
                        "id": "j1",
                        "body_a": "anchor",
                        "body_b": "bob",
                        "kind": { "type": "distance", "rest_length": 2.0 }
                    }
                ]
            }"#,
        )
        .unwrap();
        let j_res = simulate_physics_ticks(&jointed, 60, 1.0 / 60.0);
        let dist = len3(sub3(j_res.bodies[1].position, j_res.bodies[0].position));
        assert!(
            (dist - 2.0).abs() < 0.1,
            "expected distance ~2.0, got {dist}"
        );

        let masked = parse_physics_world(
            r#"{
                "id": "ghost",
                "gravity": [0.0, 0.0, 0.0],
                "ground_y": -10.0,
                "layer_masks": [1, 2],
                "bodies": [
                    { "id": "a", "position": [0.0, 0.0, 0.0], "layer": 0, "collider": { "type": "sphere", "radius": 1.0 } },
                    { "id": "b", "position": [0.2, 0.0, 0.0], "layer": 1, "collider": { "type": "sphere", "radius": 1.0 } }
                ]
            }"#,
        )
        .unwrap();
        let m_res = simulate_physics_ticks(&masked, 10, 1.0 / 60.0);
        assert_eq!(m_res.contacts_resolved, 0);
    }

    #[test]
    fn raycasts_capsule_accurately() {
        let spec = parse_physics_world(
            r#"{
                "id": "cap",
                "bodies": [
                    {
                        "id": "hero",
                        "position": [0.0, 1.0, 0.0],
                        "collider": { "type": "capsule", "half_height": 0.5, "radius": 0.3 }
                    }
                ]
            }"#,
        )
        .unwrap();
        let hit = raycast_physics_world(&spec, [0.0, 1.2, 4.0], [0.0, 0.0, -1.0]).unwrap();
        assert_eq!(hit.body_id, "hero");
        assert!((hit.distance - 3.7).abs() < 1e-3);
    }
}
