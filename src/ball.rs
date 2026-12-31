//! A single reusable basketball. All distances are in board units.
use crate::shot;
use crate::{
    Player, SHADOW_LIFT, SLAB_HALF_EXTENTS, TOP_RADIUS, art, basketball, vertex_alpha_material,
};
use bevy::prelude::*;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) enum Ball {
    Resting,
    Held,
    Charging(f32),
    Flying(Vec3),
    Respawning(f32),
}

impl Ball {
    pub(super) fn grip(self) -> Option<f32> {
        match self {
            Self::Held => Some(0.0),
            Self::Charging(power) => Some(power),
            _ => None,
        }
    }
}

/// Visual pickup timeline shared by the ball and both character rigs.
#[derive(Component, Default)]
pub(super) struct Pickup {
    start: Vec3,
    yaw: f32,
    elapsed: f32,
    queued_throw: bool,
    pub(super) crouch: f32,
}

impl Pickup {
    pub(super) fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.yaw * self.crouch)
    }

    fn sample(&mut self, player: &Transform, dt: f32, power: f32) -> Vec3 {
        let smooth = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        self.elapsed = (self.elapsed + dt).min(PICKUP_TIME);
        let reach = smooth(self.elapsed / REACH_TIME);
        let lift = smooth((self.elapsed - REACH_TIME) / (PICKUP_TIME - REACH_TIME));
        self.crouch = reach * (1.0 - lift);
        // Meet the ball near the floor first, then bring it up in a shallow arc.
        let low = FLOOR - player.translation.y;
        let height = low + (0.68 + 0.16 * power - low) * lift;
        let forward = 0.54 + 0.18 * lift * (1.0 - lift);
        let mount = player.transform_point(self.turn() * Vec3::new(0.0, height, forward));
        if self.elapsed < REACH_TIME {
            self.start.lerp(mount, smooth((reach - 0.35) / 0.65))
        } else {
            mount
        }
    }
}

const REACH_TIME: f32 = 0.18;
const PICKUP_TIME: f32 = 0.46;

#[derive(Component)]
pub(super) struct BallShadow;
#[derive(Component)]
pub(super) struct Leather;

pub(super) const RADIUS: f32 = 0.235;
pub(super) const FLOOR: f32 = SHADOW_LIFT + RADIUS;
const PICKUP_DISTANCE: f32 = 0.9;
pub(super) const GRAVITY: f32 = 9.8;
pub(super) const MAX_STEP: f32 = 1.0 / 120.0;
const CHARGE_TIME: f32 = 1.1;
const SHADOW_HALF: Vec2 = Vec2::splat(RADIUS * 1.9);
const DROP_HEIGHT: f32 = 3.6;

fn start_rotation() -> Quat {
    // Present the printed panel to the court camera at spawn and respawn.
    Quat::from_rotation_y(crate::camera_yaw()) * Quat::from_rotation_x(-0.86)
}

pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    // Squash the parent vertically on impact without changing the spin axis.
    let position = Vec3::new(1.15, FLOOR, 0.6);
    let root = commands
        .spawn((
            Ball::Resting,
            Pickup::default(),
            Transform::from_translation(position),
            Visibility::Inherited,
        ))
        .id();
    commands.spawn((
        Leather,
        Mesh3d(meshes.add(basketball::mesh())),
        MeshMaterial3d(materials.add(basketball::material(images))),
        Transform::from_rotation(start_rotation()),
        ChildOf(root),
    ));
    let shadow_mesh = meshes.add(art::bean_shadow_mesh(
        SHADOW_HALF,
        Vec2::new(RADIUS * 0.55, -RADIUS * 0.25),
        0.62,
        0.36,
        0.30,
        8,
        28,
    ));
    commands.spawn((
        BallShadow,
        Mesh3d(shadow_mesh),
        MeshMaterial3d(materials.add(vertex_alpha_material())),
        Transform::from_xyz(position.x, SHADOW_LIFT, position.z),
    ));
}

/// Deflect an airborne basketball off the pet's upright capsule.
fn bump(p: &mut Vec3, v: &mut Vec3, player: Vec3, speed: Vec3) {
    let axis = player + Vec3::Y * (p.y - player.y).clamp(0.34, 1.02);
    let separation = *p - axis;
    let contact = RADIUS + 0.37;
    if separation.length_squared() >= contact * contact {
        return;
    }
    let mut normal = separation.normalize_or(speed.normalize_or(Vec3::Z));
    // The floor blocks downward deflection. Avoid a dead-center respawn
    // balancing forever on the pet's head, too.
    if normal.y < 0.0 {
        normal = normal.with_y(0.0).normalize_or(Vec3::Z);
    }
    if normal.y > 0.999 {
        normal = Vec3::new(0.19, 1.0, 0.0).normalize();
    }
    *p += normal * (contact - separation.dot(normal));
    let closing = (*v - speed).dot(normal);
    if closing < 0.0 {
        *v -= 1.46 * closing * normal;
    }
}

pub(super) fn on_board(p: Vec3) -> bool {
    let outer = SLAB_HALF_EXTENTS - Vec2::splat(TOP_RADIUS);
    let corner = (p.xz().abs() - outer).max(Vec2::ZERO);
    corner.length_squared() <= TOP_RADIUS * TOP_RADIUS
}

fn advance(
    transform: &mut Transform,
    spin: &mut Quat,
    mut v: Vec3,
    player: Vec3,
    speed: Vec3,
    dt: f32,
    score: &mut shot::Score,
) -> Ball {
    let p = &mut transform.translation;
    let mut remaining = dt;
    while remaining > f32::EPSILON {
        let step = remaining.min(MAX_STEP);
        remaining -= step;
        let supported = p.y >= FLOOR - 0.0001;
        if shot::step(p, &mut v, step) && score.armed {
            score.baskets += 1;
            score.pulse = 1.0;
            score.armed = false;
        }
        if supported {
            // Leave floor-level balls alone so approaching for pickup never kicks them.
            // Ignore the shooter's body during the upward release from the paws.
            if p.y > FLOOR + 0.05 && (!score.armed || v.y <= 0.0) {
                bump(p, &mut v, player - speed * remaining, speed);
            }
            if on_board(*p) && p.y <= FLOOR && v.y < 0.0 {
                p.y = FLOOR;
                if v.y < -0.65 {
                    let squash = (-v.y * 0.04).min(0.22);
                    transform.scale =
                        Vec3::new(1.0 + squash * 0.5, 1.0 - squash, 1.0 + squash * 0.5);
                    v.y *= -0.57;
                    v.x *= 0.72;
                    v.z *= 0.72;
                } else {
                    v.y = 0.0;
                    v *= (-3.7 * step).exp();
                }
            }
        }
        let axis = Vec3::Y.cross(v);
        *spin = Quat::from_scaled_axis(axis * (step / RADIUS)) * *spin;
        if p.y < -3.2 {
            return Ball::Respawning(0.5);
        }
    }
    if p.y == FLOOR && v.length_squared() < 0.0009 && on_board(*p) {
        Ball::Resting
    } else {
        Ball::Flying(v)
    }
}

type Body<'w, 's> = Single<
    'w,
    's,
    (
        &'static mut Transform,
        &'static mut Ball,
        &'static mut Pickup,
        &'static mut Visibility,
    ),
    Without<Player>,
>;

type LeatherFilter = (With<Leather>, Without<Player>, Without<Ball>);

pub(super) fn update(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    player: Single<&Transform, With<Player>>,
    mut previous: Local<Option<Vec3>>,
    mut body: Body,
    mut score: ResMut<shot::Score>,
    mut leather: Single<&mut Transform, LeatherFilter>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let old = previous
        .replace(player.translation)
        .unwrap_or(player.translation);
    let speed = ((player.translation - old) / dt).clamp_length_max(crate::CAPSULE_SPEED);
    let (tf, state, pickup, visibility) = &mut *body;
    tf.scale = tf.scale.lerp(Vec3::ONE, crate::blend(dt, 0.06));
    if let Ball::Respawning(wait) = **state {
        if wait > dt {
            **state = Ball::Respawning(wait - dt);
            return;
        }
        **tf = Transform::from_xyz(0.0, DROP_HEIGHT, 0.0);
        leather.rotation = start_rotation();
        **visibility = Visibility::Inherited;
        **state = Ball::Flying(Vec3::ZERO);
        return;
    }
    // A slowly rolling ball can be scooped up without waiting for it to stop.
    if keys.just_pressed(KeyCode::KeyE)
        && state.grip().is_none()
        && tf.translation.y <= FLOOR + 0.32
        && tf.translation.y >= FLOOR
        && tf.translation.xz().distance(player.translation.xz()) <= PICKUP_DISTANCE
    {
        let local = player.rotation.inverse() * (tf.translation - player.translation);
        **pickup = Pickup {
            start: tf.translation,
            yaw: if local.xz().length() > 0.1 {
                local.x.atan2(local.z)
            } else {
                0.0
            },
            ..default()
        };
        **state = Ball::Held;
    }
    if let Some(mut power) = state.grip() {
        if keys.pressed(KeyCode::Space) && !pickup.queued_throw {
            power = (power + dt / CHARGE_TIME).min(1.0);
            **state = Ball::Charging(power);
        }
        tf.translation = pickup.sample(&player, dt, power);
        pickup.queued_throw |= keys.just_released(KeyCode::Space)
            && (matches!(**state, Ball::Charging(_)) || keys.just_pressed(KeyCode::Space));
        if pickup.queued_throw && pickup.elapsed >= PICKUP_TIME {
            let (origin, velocity) = shot::launch(&player, power);
            tf.translation = origin;
            score.armed = true;
            **state = Ball::Flying(velocity);
        } else {
            return;
        }
    }
    let Ball::Flying(v) = **state else { return };
    **state = advance(
        tf,
        &mut leather.rotation,
        v,
        player.translation,
        speed,
        dt,
        &mut score,
    );
    if matches!(**state, Ball::Respawning(_)) {
        score.armed = false;
        **visibility = Visibility::Hidden;
    }
}

type ShadowFilter = (With<BallShadow>, Without<Ball>);

pub(super) fn effects(
    ball: Single<(&Ball, &Transform)>,
    mut shadow: Single<(&mut Transform, &mut Visibility), ShadowFilter>,
) {
    let (state, tf) = *ball;
    let pos = tf.translation;
    let (cast, visible) = &mut *shadow;
    let room = SLAB_HALF_EXTENTS - Vec2::splat(TOP_RADIUS) - pos.xz().abs();
    if room.min_element() <= 0.0 || pos.y < FLOOR || matches!(state, Ball::Respawning(_)) {
        **visible = Visibility::Hidden;
    } else {
        **visible = Visibility::Inherited;
        let footprint =
            (room / (SHADOW_HALF * 1.18)).min(Vec2::splat(1.0 + (pos.y - FLOOR) * 0.35));
        cast.translation = Vec3::new(pos.x, SHADOW_LIFT, pos.z);
        cast.scale = Vec3::new(footprint.x, 1.0, footprint.y);
    }
}
