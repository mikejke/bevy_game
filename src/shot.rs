//! Throw targeting, hoop contacts and a non-interactive preview of the same shot.
use crate::{
    Player,
    ball::{Ball, FLOOR, GRAVITY, MAX_STEP, RADIUS, on_board},
    hoop,
};
use bevy::prelude::*;

#[derive(Resource, Default)]
pub(super) struct Score {
    pub baskets: u32,
    pub pulse: f32,
    pub armed: bool,
}

/// Start just outside the character collider. A charged throw aimed toward
/// the basket gets a ballistic arc, not a homing correction after release.
pub(super) fn launch(player: &Transform, power: f32) -> (Vec3, Vec3) {
    let forward = player.rotation * Vec3::Z;
    let start = player.transform_point(Vec3::new(0.0, 0.68 + 0.16 * power, 0.54));
    let delta = hoop::RIM - start;
    let distance = delta.xz().length();
    let aim = delta.with_y(0.0).normalize_or_zero();
    if distance > 0.65 && power >= 0.45 && aim.dot(forward) >= 0.85 {
        // Release close shots over the paws to clear the front lip on ascent.
        let tuck = (1.02 - distance).clamp(0.0, 0.32);
        let start = start - aim * tuck;
        let distance = distance + tuck;
        let vy = 4.65 + power;
        let flight = (vy + (vy * vy - 2.0 * GRAVITY * delta.y).sqrt()) / GRAVITY;
        // Partial charge leaves a short miss from longer range. Full charge
        // covers the court. Retain a little lateral error for off-axis shots.
        let speed = (distance / flight).min(1.35 + 3.1 * power);
        let direction = aim.lerp(forward, 0.08).normalize();
        return (start, direction * speed + Vec3::Y * vy);
    }
    (
        start + forward * 0.08,
        forward * (1.55 + 3.9 * power) + Vec3::Y * (1.65 + 3.15 * power),
    )
}

fn rebound(p: &mut Vec3, v: &mut Vec3, nearest: Vec3, radius: f32) {
    let separation = *p - nearest;
    if separation.length_squared() >= radius * radius {
        return;
    }
    let normal = separation.normalize_or(Vec3::Y);
    *p = nearest + radius * normal;
    let approach = v.dot(normal);
    if approach < 0.0 {
        *v -= 1.62 * approach * normal;
    }
}

/// One free-flight substep, including backboard and rim. Return true only
/// for a downward crossing with clearance for the entire ball.
pub(super) fn step(p: &mut Vec3, v: &mut Vec3, dt: f32) -> bool {
    let before = *p;
    *p += *v * dt - Vec3::Y * (0.5 * GRAVITY * dt * dt);
    v.y -= GRAVITY * dt;
    let board = Vec3::new(hoop::RIM.x, hoop::BOARD_Y, hoop::BOARD_Z);
    let offset = (*p - board).xy().clamp(-hoop::BOARD_HALF, hoop::BOARD_HALF);
    rebound(p, v, board + offset.extend(0.0), RADIUS);
    let radial = (*p - hoop::RIM).with_y(0.0).normalize_or(Vec3::X);
    rebound(p, v, hoop::RIM + radial * hoop::RADIUS, RADIUS + hoop::TUBE);
    if before.y > hoop::RIM.y && p.y <= hoop::RIM.y {
        let fraction = (before.y - hoop::RIM.y) / (before.y - p.y);
        let crossing = before.lerp(*p, fraction);
        if crossing.xz().distance(hoop::RIM.xz()) <= hoop::RADIUS - hoop::TUBE - RADIUS {
            // Cord drag catches the horizontal motion so the ball drops through.
            v.x *= 0.15;
            v.z *= 0.15;
            return true;
        }
    }
    false
}

const DOTS: usize = 17;
#[derive(Component)]
pub(super) struct Dot(usize);

pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    commands.init_resource::<Score>();
    let mesh = meshes.add(Sphere::new(0.068).mesh().uv(16, 12));
    let mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.77, 0.015, 0.72),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.23,
        ..default()
    });
    for i in 0..DOTS {
        commands.spawn((
            Dot(i),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Visibility::Hidden,
        ));
    }
}

pub(super) fn preview(
    player: Single<&Transform, With<Player>>,
    ball: Single<Ref<Ball>>,
    mut dots: Query<(&Dot, &mut Transform, &mut Visibility), Without<Player>>,
) {
    let Ball::Charging(power) = **ball else {
        if ball.is_changed() {
            for (_, _, mut visible) in &mut dots {
                *visible = Visibility::Hidden;
            }
        }
        return;
    };
    let (mut p, mut v) = launch(&player, power);
    let mut points = [Vec3::ZERO; DOTS];
    let mut count = 0;
    for n in 1..=DOTS * 9 {
        let basket = step(&mut p, &mut v, MAX_STEP);
        let end = basket || (p.y <= FLOOR && on_board(p)) || p.y < 0.0;
        if end || n % 9 == 0 {
            points[count] = p;
            count += 1;
        }
        if end {
            break;
        }
    }
    for (dot, mut tf, mut visible) in &mut dots {
        if dot.0 < count {
            tf.translation = points[dot.0];
            tf.scale = Vec3::splat(if dot.0 + 1 == count { 1.8 } else { 1.0 });
            *visible = Visibility::Inherited;
        } else {
            *visible = Visibility::Hidden;
        }
    }
}
