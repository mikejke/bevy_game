use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    light::{GlobalAmbientLight, ShadowFilteringMethod},
    prelude::*,
    window::{PrimaryWindow, WindowResolution},
};

mod art;
mod ball;
mod basketball;
mod hoop;
mod pets;
mod shot;
use pets::{Joint, Pet};
mod sky;

const SLAB_SIZE: Vec3 = Vec3::new(5.0, 0.4, 5.0);
const SLAB_HALF_EXTENTS: Vec2 = Vec2::new(SLAB_SIZE.x * 0.5, SLAB_SIZE.z * 0.5);
const CAPSULE_SPEED: f32 = 2.5;
/// Collision margin that accounts for the chubby body plus walk lean so the
/// paws stay on the beveled top.
const CAPSULE_RADIUS: f32 = 0.56;
/// A high three-quarter view (~50° elevation, 11° yaw) separates tile rows
/// while keeping faces visible. The long lens limits near/far size changes.
const CAMERA_POSITION: Vec3 = Vec3::new(2.0, 12.1, 10.0);
const CAMERA_FOCUS: Vec3 = Vec3::new(0.0, 0.22, 0.0);
/// Half the visible short axis in world units at the focus plane.
const CAMERA_HALF_SPAN: f32 = 3.8;

const PLATFORM_TOP: f32 = 0.2;
const TOP_HALF_THICKNESS: f32 = 0.155;
const BASE_HALF_THICKNESS: f32 = 0.22;
const RIM_HALF_THICKNESS: f32 = 0.008;
const TILE_HALF_THICKNESS: f32 = 0.003;
const SHADOW_LIFT: f32 = TILE_CENTER_Y + TILE_HALF_THICKNESS + 0.002;

const TOP_HALF_EXTENTS: Vec3 =
    Vec3::new(SLAB_HALF_EXTENTS.x, TOP_HALF_THICKNESS, SLAB_HALF_EXTENTS.y);
const TOP_RADIUS: f32 = 0.115;
const TOP_CENTER_Y: f32 = PLATFORM_TOP - TOP_HALF_THICKNESS;
const RIM_HALF_EXTENTS: Vec3 = Vec3::new(
    SLAB_HALF_EXTENTS.x - 0.06,
    RIM_HALF_THICKNESS,
    SLAB_HALF_EXTENTS.y - 0.06,
);
const RIM_CENTER_Y: f32 = TOP_CENTER_Y - TOP_HALF_THICKNESS - RIM_HALF_THICKNESS + 0.008;
const RIM_RADIUS: f32 = 0.1;
const BASE_HALF_EXTENTS: Vec3 = Vec3::new(
    SLAB_HALF_EXTENTS.x + 0.12,
    BASE_HALF_THICKNESS,
    SLAB_HALF_EXTENTS.y + 0.12,
);
const BASE_RADIUS: f32 = 0.26;
const BASE_CENTER_Y: f32 =
    PLATFORM_TOP - TOP_HALF_THICKNESS * 2.0 - RIM_HALF_THICKNESS * 2.0 - BASE_HALF_THICKNESS;

/// 5x5 subtle checker tiles inset into the white board top.
const TILE_GRID: usize = 5;
const TILE_GAP: f32 = 0.008;
const TILE_SIDE: f32 = (SLAB_SIZE.x - 2.0 * TOP_RADIUS + TILE_GAP) / TILE_GRID as f32 - TILE_GAP;
const TILE_STRIDE: f32 = TILE_SIDE + TILE_GAP;
const TILE_CENTER_Y: f32 = PLATFORM_TOP + TILE_HALF_THICKNESS * 0.55;
const TILE_RADIUS: f32 = 0.03;
const TILE_HALF_EXTENTS: Vec3 = Vec3::new(TILE_SIDE * 0.5, TILE_HALF_THICKNESS, TILE_SIDE * 0.5);

/// Green status LED on the camera-facing (+Z) front face of the charcoal base.
const LED_RADIUS: f32 = 0.077;
const LED_DEPTH: f32 = 0.012;
const LED_OFFSET_X: f32 = 2.1;
const LED_OFFSET_Y: f32 = -0.005;
const LED_Z: f32 = BASE_HALF_EXTENTS.z + 0.002;

/// Soft feathered translucent bean shadow on the board: a radial vertex-alpha
/// mesh lying on the board plane. The cast stretches opposite the key light
/// (which shines from +X, +Z toward the origin) and the contact core tightens
/// under the bean; it stays world light-aligned while the bean turns.
const SHADOW_HALF_EXTENTS: Vec2 = Vec2::new(0.85, 0.55);
const SHADOW_CAST_OFFSET: Vec2 = Vec2::new(0.38, -0.15);
const SHADOW_CORE_SCALE: f32 = 0.56;
const SHADOW_CORE_ALPHA: f32 = 0.42;
const SHADOW_CAST_ALPHA: f32 = 0.36;
const SHADOW_RADIAL_RINGS: usize = 9;
const SHADOW_RADIAL_SEGMENTS: usize = 32;

/// Neutral studio key light: soft, slightly warm white from the upper front-left.
const KEY_LIGHT_DIR: Vec3 = Vec3::new(-6.0, 9.0, 2.4);
const KEY_ILLUMINANCE: f32 = 2_900.0;
/// Soft neutral fill from the opposite side to lift the shadowed faces.
const FILL_LIGHT_DIR: Vec3 = Vec3::new(6.0, 2.0, 3.0);
const FILL_ILLUMINANCE: f32 = 1_050.0;

const WALK_BOB_HEIGHT: f32 = 0.025;
const WALK_BOB_RATE: f32 = 14.0;
const WALK_LEAN_RADIANS: f32 = 0.06;
const ACCEL_TAU: f32 = 0.04;
const BRAKE_TAU: f32 = 0.03;
const TURN_TAU: f32 = 0.035;
const MOVE_SNAP_SPEED: f32 = 0.005;
const REST_SPEED: f32 = 0.0;

#[derive(Component)]
struct Slab;

#[derive(Component)]
struct BoardTile;

#[derive(Component)]
struct StatusLed;

#[derive(Component)]
struct KeyLight;

#[derive(Component)]
struct FillLight;

#[derive(Component, Default)]
struct PlayerVelocity(Vec2);

#[derive(Component, Default)]
struct PlayerHeading(f32);

#[derive(Component)]
struct Player;

/// Visual-only child of [`Player`]; animated for walk bob/lean.
#[derive(Component)]
struct BeanVisual;

/// Feathered translucent bean shadow on the board plane; follows the player
/// position and responds to the walk-bob height.
#[derive(Component)]
struct BeanShadow;

type BeanShadowQuery<'w, 's> =
    Query<'w, 's, &'static mut Transform, (With<BeanShadow>, Without<Player>, Without<BeanVisual>)>;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Bevy Cheetah".into(),
                canvas: Some("#bevy-canvas".into()),
                fit_canvas_to_parent: true,
                focused: false,
                resolution: WindowResolution::default().with_scale_factor_override(1.0),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::Srgba(art::SKY)))
        .add_systems(Startup, setup_scene)
        .add_systems(
            Update,
            (
                fit_camera,
                sky::fit_sky,
                move_player,
                select_pet,
                ball::update,
                ball::effects,
                shot::preview,
                sky::drift,
                animate_joints,
                animate_player,
                hoop::animate_net,
                update_bean_shadow,
            )
                .chain(),
        )
        .run();
}

fn material(srgba: Srgba, metallic: f32, roughness: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::Srgba(srgba),
        metallic,
        perceptual_roughness: roughness,
        ..default()
    }
}

/// Vertex-colored translucent material (alpha from the `COLOR` vertex attribute).
fn vertex_alpha_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::LinearRgba(LinearRgba::WHITE),
        metallic: 0.0,
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    }
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut mat = |srgba: Srgba, metallic: f32, roughness: f32| {
        materials.add(material(srgba, metallic, roughness))
    };
    let board_material = mat(art::BOARD_WHITE, 0.0, 0.55);
    let rim_material = mat(art::BOARD_EDGE, 0.0, 0.55);
    let base_material = mat(art::CHARCOAL, 0.05, 0.55);
    let tile_ice = mat(art::TILE_ICE, 0.0, 0.5);

    // Thin rounded white board top.
    commands.spawn((
        Slab,
        Mesh3d(meshes.add(art::rounded_cuboid(TOP_HALF_EXTENTS, TOP_RADIUS))),
        MeshMaterial3d(board_material),
        Transform::from_xyz(0.0, TOP_CENTER_Y, 0.0),
    ));
    // Thin light-gray rim between board and base.
    commands.spawn((
        Slab,
        Mesh3d(meshes.add(art::rounded_cuboid(RIM_HALF_EXTENTS, RIM_RADIUS))),
        MeshMaterial3d(rim_material),
        Transform::from_xyz(0.0, RIM_CENTER_Y, 0.0),
    ));
    // Charcoal rounded base.
    commands.spawn((
        Slab,
        Mesh3d(meshes.add(art::rounded_cuboid(BASE_HALF_EXTENTS, BASE_RADIUS))),
        MeshMaterial3d(base_material),
        Transform::from_xyz(0.0, BASE_CENTER_Y, 0.0),
    ));

    // 5x5 subtle checker of slightly raised ice-gray tiles alternating with the
    // white board. Only the ice-gray tiles need a mesh; white reads from the board.
    let tile_mesh = meshes.add(art::rounded_cuboid(TILE_HALF_EXTENTS, TILE_RADIUS));
    for row in 0..TILE_GRID {
        for col in 0..TILE_GRID {
            if (row + col) % 2 == 0 {
                continue;
            }
            let x = -SLAB_HALF_EXTENTS.x + TOP_RADIUS + TILE_SIDE * 0.5 + col as f32 * TILE_STRIDE;
            let z = -SLAB_HALF_EXTENTS.y + TOP_RADIUS + TILE_SIDE * 0.5 + row as f32 * TILE_STRIDE;
            commands.spawn((
                BoardTile,
                Mesh3d(tile_mesh.clone()),
                MeshMaterial3d(tile_ice.clone()),
                Transform::from_xyz(x, TILE_CENTER_Y, z),
            ));
        }
    }

    // Green status LED on the front face of the base. Emissive+unlit so the
    // LED reads as a clean, clearly visible green dot against the charcoal.
    commands.spawn((
        StatusLed,
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(32, 20))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::Srgba(art::LED_GREEN),
            emissive: LinearRgba::from(art::LED_GREEN) * 2.0,
            unlit: true,
            ..default()
        })),
        Transform::from_xyz(LED_OFFSET_X, BASE_CENTER_Y + LED_OFFSET_Y, LED_Z)
            .with_scale(Vec3::new(LED_RADIUS, LED_RADIUS, LED_DEPTH)),
    ));

    hoop::spawn(&mut commands, &mut meshes, &mut materials);
    shot::spawn(&mut commands, &mut meshes, &mut materials);

    // Player root: exact collision position and orientation, resting on the top.
    let player = commands
        .spawn((
            Player,
            PlayerVelocity::default(),
            PlayerHeading(camera_yaw()),
            Transform::from_xyz(0.0, PLATFORM_TOP, 0.0)
                .with_rotation(Quat::from_rotation_y(camera_yaw())),
            Visibility::default(),
        ))
        .id();

    // Independent of the player hierarchy so turning cannot rotate the light.
    let shadow_root = commands
        .spawn((
            BeanShadow,
            Transform::from_xyz(0.0, SHADOW_LIFT, 0.0),
            Visibility::default(),
        ))
        .id();
    let shadow_mesh = meshes.add(art::bean_shadow_mesh(
        SHADOW_HALF_EXTENTS,
        SHADOW_CAST_OFFSET,
        SHADOW_CORE_SCALE,
        SHADOW_CORE_ALPHA,
        SHADOW_CAST_ALPHA,
        SHADOW_RADIAL_RINGS,
        SHADOW_RADIAL_SEGMENTS,
    ));
    commands.spawn((
        Mesh3d(shadow_mesh),
        MeshMaterial3d(materials.add(vertex_alpha_material())),
        Transform::default(),
        ChildOf(shadow_root),
    ));

    // Both rigs share the same movement, heading and body animation.
    let visual = commands
        .spawn((
            BeanVisual,
            Transform::from_xyz(0.0, 0.0, 0.0),
            Visibility::default(),
            ChildOf(player),
        ))
        .id();
    pets::spawn(
        &mut commands,
        visual,
        &mut meshes,
        &mut materials,
        &mut images,
    );

    ball::spawn(&mut commands, &mut meshes, &mut materials, &mut images);

    // Neutral soft studio key + fill; no shadow maps are enabled.
    commands.spawn((
        KeyLight,
        DirectionalLight {
            color: Color::srgb(1.0, 0.985, 0.965),
            illuminance: KEY_ILLUMINANCE,
            ..default()
        },
        Transform::from_translation(KEY_LIGHT_DIR).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        FillLight,
        DirectionalLight {
            color: Color::srgb(0.94, 0.965, 1.0),
            illuminance: FILL_ILLUMINANCE,
            ..default()
        },
        Transform::from_translation(FILL_LIGHT_DIR).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.92, 0.93, 0.95),
        brightness: 480.0,
        ..default()
    });

    let camera = commands
        .spawn((
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            Tonemapping::None,
            DebandDither::Disabled,
            ShadowFilteringMethod::Gaussian,
            Transform::from_translation(CAMERA_POSITION).looking_at(CAMERA_FOCUS, Vec3::Y),
        ))
        .id();
    sky::spawn_sky(&mut commands, camera, &mut meshes, &mut materials);
}

// Keep the same view along the shorter axis so the whole slab stays in frame.
fn fit_camera(
    windows: Query<&Window, (With<PrimaryWindow>, Changed<Window>)>,
    mut projection: Single<&mut Projection, With<Camera3d>>,
) {
    let Ok(window) = windows.single() else { return };
    let size = window.resolution.size();
    if size.min_element() <= 0.0 {
        return;
    }
    if let Projection::Perspective(lens) = &mut **projection {
        let half_height = CAMERA_HALF_SPAN * size.y / size.min_element();
        lens.fov = 2.0 * (half_height / CAMERA_POSITION.distance(CAMERA_FOCUS)).atan();
    }
}

fn blend(delta: f32, tau: f32) -> f32 {
    1.0 - (-delta / tau).exp()
}

/// Move the pet in the horizontal plane from WASD, sliding along the slab edges.
/// Horizontal velocity and facing ease toward input using the frame delta.
fn move_player(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut players: Query<(&mut Transform, &mut PlayerVelocity, &mut PlayerHeading), With<Player>>,
) {
    let delta = time.delta_secs();
    if delta <= 0.0 {
        return;
    }
    let direction = input_direction(&keys);
    let target_velocity = direction * CAPSULE_SPEED;
    let limit = SLAB_HALF_EXTENTS - Vec2::splat(CAPSULE_RADIUS);
    for (mut transform, mut velocity, mut heading) in &mut players {
        let old_velocity = velocity.0;
        let accelerating = direction != Vec2::ZERO;
        let tau = if accelerating { ACCEL_TAU } else { BRAKE_TAU };
        let move_blend = blend(delta, tau);
        let mut eased = old_velocity.lerp(target_velocity, move_blend);
        // Snap the whole vector so a shallow camera yaw doesn't settle the
        // smaller component early and bend the path at high frame rates.
        if eased.distance(target_velocity) < MOVE_SNAP_SPEED {
            eased = target_velocity;
        }
        let before = Vec2::new(transform.translation.x, transform.translation.z);
        let unclamped =
            before + target_velocity * delta + (old_velocity - target_velocity) * tau * move_blend;
        let clamped = unclamped.clamp(-limit, limit);
        for axis in 0..2 {
            if clamped[axis] != unclamped[axis] {
                eased[axis] = REST_SPEED;
            }
        }
        velocity.0 = eased;
        transform.translation.x = clamped.x;
        transform.translation.z = clamped.y;
        transform.translation.y = PLATFORM_TOP;
        if direction != Vec2::ZERO {
            heading.0 = direction.x.atan2(direction.y);
        }

        let target_rotation = Quat::from_rotation_y(heading.0);
        transform.rotation = transform
            .rotation
            .slerp(target_rotation, blend(delta, TURN_TAU));
        if transform.rotation.angle_between(target_rotation) < 0.001 {
            transform.rotation = target_rotation;
        }
    }
}

/// Fixed world yaw for screen-relative steering (diagonal board axes). WASD is
/// expressed in screen space and rotated by this yaw into world XZ.
fn camera_yaw() -> f32 {
    CAMERA_POSITION.x.atan2(CAMERA_POSITION.z)
}

/// World-space horizontal direction for the pressed WASD keys. `W` moves up
/// the screen: toward the camera's forward direction projected on the board.
fn input_direction(keys: &ButtonInput<KeyCode>) -> Vec2 {
    input_direction_for_yaw(keys, camera_yaw())
}

/// Screen-relative WASD direction for a camera yaw. `screen.y` is up the
/// screen (W), so the world direction is the camera-forward/right basis on XZ.
fn input_direction_for_yaw(keys: &ButtonInput<KeyCode>, yaw: f32) -> Vec2 {
    let mut screen = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        screen.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) {
        screen.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyA) {
        screen.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) {
        screen.x += 1.0;
    }
    if screen == Vec2::ZERO {
        return Vec2::ZERO;
    }
    // Camera-forward projected on the board is world -Z rotated by yaw:
    // forward = (-sin, -cos); right = (cos, -sin).
    let (sin, cos) = yaw.sin_cos();
    Vec2::new(
        screen.x * cos - screen.y * sin,
        -screen.x * sin - screen.y * cos,
    )
    .normalize()
}

fn select_pet(keys: Res<ButtonInput<KeyCode>>, mut pets: Query<(&Pet, &mut Visibility)>) {
    let cat = if keys.just_pressed(KeyCode::Digit1) {
        true
    } else if keys.just_pressed(KeyCode::Digit2) {
        false
    } else {
        return;
    };
    for (pet, mut visibility) in &mut pets {
        *visibility = if matches!(pet, Pet::Cat) == cat {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Pose both rigs so switching pets mid-stride preserves the gait.
fn animate_joints(
    time: Res<Time>,
    velocity: Single<&PlayerVelocity, With<Player>>,
    ball: Single<&ball::Ball>,
    pickup: Single<&ball::Pickup>,
    mut follow_through: Local<f32>,
    mut joints: Query<(&Joint, &mut Transform)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let speed = (velocity.0.length() / CAPSULE_SPEED).min(1.0);
    let phase = time.elapsed_secs() * WALK_BOB_RATE;
    let stride = phase.sin() * speed;
    let wag = (time.elapsed_secs() * 4.0).sin() * 0.23 + stride * 0.32;
    let weight = blend(dt, 0.04);
    let holding = ball.grip().is_some();
    let power = ball.grip().unwrap_or_default();
    // Keep the paws raised briefly after release, then blend back into walking.
    if holding {
        *follow_through = 0.14;
    } else {
        *follow_through = (*follow_through - dt).max(0.0);
    }
    for (joint, mut transform) in &mut joints {
        let pose = match *joint {
            Joint::Head => {
                Quat::from_rotation_z(0.06 * stride)
                    * Quat::from_rotation_x(0.18 * pickup.crouch - 0.15 * power)
            }
            Joint::Arm(side) => {
                let side = side as f32;
                let reach = holding || *follow_through > 0.0;
                let shoulder_z = if reach { 0.125 } else { 0.0 };
                transform.translation.z += (shoulder_z - transform.translation.z) * weight;
                if reach {
                    // Rotate the bind-pose paw around its shoulder toward the ball.
                    let paw = Vec3::new(side * 0.143, -0.331, 0.049);
                    let lift = if holding { -0.095 + 0.16 * power } else { 0.24 };
                    let carry = Vec3::new(-side * 0.123, lift, 0.32);
                    let scoop = Vec3::new(-side * 0.123, -0.295, 0.165);
                    let grip = carry.lerp(scoop, pickup.crouch);
                    Quat::from_rotation_arc(paw.normalize(), grip.normalize())
                } else {
                    Quat::from_rotation_x(0.55 * side * stride)
                }
            }
            Joint::Leg(side) => Quat::from_rotation_x(-0.65 * side as f32 * stride),
            Joint::Tail => Quat::from_rotation_y(wag) * Quat::from_rotation_x(0.35 * pickup.crouch),
        };
        transform.rotation = transform.rotation.slerp(pose, weight);
    }
}

/// Subtle walk bob and lean on the visual child only, driven by actual motion.
/// The root keeps its exact collision transform, so stopping settles the child.
fn animate_player(
    time: Res<Time>,
    players: Query<(&Transform, &PlayerVelocity), With<Player>>,
    pickup: Single<&ball::Pickup>,
    mut walk_lean: Local<Quat>,
    soles: Query<(&pets::Sole, &Transform), Without<BeanVisual>>,
    mut visuals: Query<&mut Transform, (With<BeanVisual>, Without<Player>)>,
) {
    let delta = time.delta_secs();
    if delta <= 0.0 {
        return;
    }
    let Ok((player, velocity)) = players.single() else {
        return;
    };
    let local_velocity = player.rotation.inverse() * Vec3::new(velocity.0.x, 0.0, velocity.0.y);
    let moving = local_velocity.length() > 0.02;
    let t = (delta * 18.0).min(1.0);
    let target_rotation = if moving {
        Quat::from_rotation_z(-local_velocity.x / CAPSULE_SPEED * WALK_LEAN_RADIANS)
            * Quat::from_rotation_x(local_velocity.z / CAPSULE_SPEED * WALK_LEAN_RADIANS)
    } else {
        Quat::IDENTITY
    };
    *walk_lean = walk_lean.slerp(target_rotation, t);
    for mut transform in &mut visuals {
        // Bend the visual only; steering and collision keep their world heading.
        transform.rotation =
            pickup.turn() * *walk_lean * Quat::from_rotation_x(0.39 * pickup.crouch);
        transform.scale.y = 1.0 - 0.18 * pickup.crouch;
        // Keep the lowest paw planted after both stride smoothing and body lean.
        if let Some(y) = soles
            .iter()
            .map(|(sole, hip)| sole.lowest(hip, &transform))
            .reduce(f32::min)
        {
            transform.translation.y = -y;
        }
    }
}

/// Keeps the feathered bean shadow on the board plane under the player, in
/// world orientation (never rotating with the bean heading), and lets the walk
/// bob height shrink and soften the cast so it breathes with the motion.
fn update_bean_shadow(
    players: Query<&Transform, (With<Player>, Without<BeanShadow>)>,
    visuals: Query<&Transform, (With<BeanVisual>, Without<BeanShadow>)>,
    mut shadows: BeanShadowQuery,
) {
    let Ok(player) = players.single() else {
        return;
    };
    let Ok(bob) = visuals.single() else {
        return;
    };
    for mut shadow in &mut shadows {
        let lift = bob.translation.y.clamp(0.0, WALK_BOB_HEIGHT);
        let height = lift / WALK_BOB_HEIGHT;
        let scale = 1.0 + height * 0.16;
        // Compress only the axis approaching an edge, keeping contact under the feet.
        let pos = player.translation;
        let room = SLAB_HALF_EXTENTS - Vec2::splat(TOP_RADIUS) - pos.xz().abs();
        let footprint = (room / (SHADOW_HALF_EXTENTS * 1.18)).min(Vec2::splat(scale));
        shadow.translation = Vec3::new(pos.x, SHADOW_LIFT, pos.z);
        shadow.scale = Vec3::new(footprint.x, 1.0, footprint.y);
        shadow.rotation = Quat::IDENTITY;
    }
}

#[cfg(test)]
mod tests;
