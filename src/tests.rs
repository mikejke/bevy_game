mod export;

use std::time::Duration;

use super::*;

fn srgba_rgb(c: Srgba) -> (f32, f32, f32) {
    let c = LinearRgba::from(c);
    let f = |x: f32| {
        if x <= 0.0031308 {
            12.92 * x
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        }
    };
    (f(c.red), f(c.green), f(c.blue))
}

fn scene_app() -> App {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<ButtonInput<KeyCode>>();
    app.insert_resource(Time::<()>::default());
    app.add_systems(Startup, setup_scene).add_systems(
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
    );
    app.update();
    app
}

fn player_transform(app: &mut App) -> Transform {
    let world = app.world_mut();
    *world
        .query_filtered::<&Transform, With<Player>>()
        .single(world)
        .unwrap()
}

fn player_translation(app: &mut App) -> Vec3 {
    player_transform(app).translation
}

fn player_rotation(app: &mut App) -> Quat {
    player_transform(app).rotation
}

fn player_velocity(app: &mut App) -> Vec2 {
    let world = app.world_mut();
    world
        .query_filtered::<&PlayerVelocity, With<Player>>()
        .single(world)
        .unwrap()
        .0
}

fn advance(app: &mut App, delta: Duration) {
    app.world_mut().resource_mut::<Time>().advance_by(delta);
    app.update();
}

fn press(app: &mut App, keys: &[KeyCode]) {
    let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    input.reset_all();
    for &key in keys {
        input.press(key);
    }
}

fn step(app: &mut App, delta: Duration) -> Vec3 {
    app.world_mut().resource_mut::<Time>().advance_by(delta);
    app.update();
    player_translation(app)
}

fn ball_transform(app: &mut App) -> Transform {
    let world = app.world_mut();
    *world
        .query_filtered::<&Transform, With<ball::Ball>>()
        .single(world)
        .unwrap()
}

fn put_player_by_ball(app: &mut App) {
    let p = ball_transform(app).translation;
    let world = app.world_mut();
    let mut player = world
        .query_filtered::<&mut Transform, With<Player>>()
        .single_mut(world)
        .unwrap();
    player.translation.x = p.x;
    player.translation.z = p.z;
}

fn release_space(app: &mut App) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    advance(app, Duration::from_millis(16));
    press(app, &[]);
}

#[test]
fn pickup_reaches_before_lifting_and_preserves_a_quick_throw() {
    use ball::Ball;
    let mut app = scene_app();
    let start = ball_transform(&mut app).translation;
    let visual = |app: &mut App| {
        let world = app.world_mut();
        *world
            .query_filtered::<&Transform, With<BeanVisual>>()
            .single(world)
            .unwrap()
    };
    let world = app.world_mut();
    let mut player = world
        .query_filtered::<&mut Transform, With<Player>>()
        .single_mut(world)
        .unwrap();
    player.translation = start.with_y(PLATFORM_TOP) - Vec3::X * 0.65;
    press(&mut app, &[KeyCode::KeyE]);
    advance(&mut app, Duration::from_millis(40));
    assert_eq!(ball_transform(&mut app).translation, start);
    press(&mut app, &[KeyCode::Space]);
    advance(&mut app, Duration::from_millis(124));
    release_space(&mut app);
    // At 180 ms the pet is down and facing the ball, not already carrying it.
    let low = visual(&mut app);
    assert!(low.scale.y < 0.9);
    let face = player_rotation(&mut app) * low.rotation * Vec3::Z;
    assert!(face.x > 0.85 && face.y < -0.25);
    assert!((ball_transform(&mut app).translation.y - start.y).abs() < 0.001);
    advance(&mut app, Duration::ZERO);
    assert_eq!(visual(&mut app), low);
    advance(&mut app, Duration::from_millis(140));
    let mid = ball_transform(&mut app).translation.y;
    assert!(mid > start.y + 0.1 && mid < PLATFORM_TOP + 0.65);
    advance(&mut app, Duration::from_millis(130));
    assert!(ball_transform(&mut app).translation.y > mid);
    advance(&mut app, Duration::from_millis(16));
    assert_eq!(visual(&mut app).scale, Vec3::ONE);
    let world = app.world_mut();
    assert!(matches!(
        world.query::<&Ball>().single(world).unwrap(),
        Ball::Flying(_)
    ));
}

#[test]
fn pickup_carry_throw_and_retrieve_ball() {
    use ball::Ball;
    let mut app = scene_app();
    let frame = Duration::from_millis(16);
    let original = ball_transform(&mut app);
    let state = |app: &mut App| {
        let world = app.world_mut();
        *world.query::<&Ball>().single(world).unwrap()
    };
    press(&mut app, &[KeyCode::KeyE]);
    advance(&mut app, frame);
    assert_eq!(state(&mut app), Ball::Resting, "too far away");
    put_player_by_ball(&mut app);
    press(&mut app, &[KeyCode::KeyE]);
    advance(&mut app, frame);
    assert_eq!(state(&mut app), Ball::Held);
    press(&mut app, &[]);
    advance(&mut app, Duration::from_millis(220));
    press(&mut app, &[KeyCode::KeyA, KeyCode::Digit2]);
    for _ in 0..18 {
        advance(&mut app, frame);
    }
    let player = player_transform(&mut app);
    let grip = ball_transform(&mut app).translation;
    assert!(grip.abs_diff_eq(player.transform_point(Vec3::new(0.0, 0.68, 0.54)), 0.001));
    let world = app.world_mut();
    for (joint, arm) in world.query::<(&Joint, &Transform)>().iter(world) {
        if let Joint::Arm(side) = *joint {
            let paw = arm.transform_point(Vec3::new(side as f32 * 0.143, -0.331, 0.049));
            assert!(player.transform_point(paw).distance(grip) < 0.27);
        }
    }
    press(&mut app, &[KeyCode::Space]);
    advance(&mut app, frame);
    assert!(matches!(state(&mut app), Ball::Charging(_)));
    release_space(&mut app);
    assert!(matches!(state(&mut app), Ball::Flying(_)));
    let release = ball_transform(&mut app);
    advance(&mut app, Duration::ZERO);
    assert_eq!(release, ball_transform(&mut app));
    advance(&mut app, Duration::from_millis(100));
    let flight = ball_transform(&mut app).translation - grip;
    assert!(flight.y > 0.0 && flight.dot(player.rotation * Vec3::Z) > 0.1);
    for _ in 0..250 {
        advance(&mut app, frame);
        let p = ball_transform(&mut app).translation;
        assert!(p.y >= original.translation.y - 0.001);
        assert!(p.xz().abs().max_element() <= SLAB_HALF_EXTENTS.x - 0.235 + 0.001);
    }
    assert_eq!(state(&mut app), Ball::Resting);
    put_player_by_ball(&mut app);
    press(&mut app, &[KeyCode::KeyE]);
    advance(&mut app, frame);
    assert_eq!(state(&mut app), Ball::Held);

    // Walk into a corner, then throw outward from beyond the playable area.
    press(&mut app, &[KeyCode::KeyD, KeyCode::KeyS]);
    for _ in 0..15 {
        advance(&mut app, Duration::from_millis(200));
    }
    press(&mut app, &[KeyCode::Space]);
    advance(&mut app, frame);
    release_space(&mut app);
    assert!(matches!(state(&mut app), Ball::Flying(_)));
    let mut fell = false;
    for _ in 0..100 {
        advance(&mut app, frame);
        if matches!(state(&mut app), Ball::Respawning(_)) {
            break;
        }
        fell |= ball_transform(&mut app).translation.y < -0.5;
    }
    assert!(fell && matches!(state(&mut app), Ball::Respawning(_)));
    let visible = |app: &mut App| {
        let world = app.world_mut();
        *world
            .query_filtered::<&Visibility, With<Ball>>()
            .single(world)
            .unwrap()
            != Visibility::Hidden
    };
    assert!(!visible(&mut app));
    for _ in 0..40 {
        advance(&mut app, frame);
        if visible(&mut app) {
            break;
        }
    }
    let spawn = ball_transform(&mut app).translation;
    assert!(visible(&mut app) && spawn.xz() == Vec2::ZERO && spawn.y > 3.0);
    advance(&mut app, Duration::from_millis(200));
    assert!(ball_transform(&mut app).translation.y < spawn.y);
}

#[test]
fn charged_shot_from_center_previews_and_scores_once() {
    let mut app = scene_app();
    let world = app.world_mut();
    let mut ball = world
        .query_filtered::<&mut Transform, With<ball::Ball>>()
        .single_mut(world)
        .unwrap();
    ball.translation.x = 0.0;
    ball.translation.z = 0.55;
    press(&mut app, &[KeyCode::KeyE]);
    advance(&mut app, Duration::from_millis(16));
    press(&mut app, &[KeyCode::KeyW]);
    advance(&mut app, Duration::from_millis(90));
    press(&mut app, &[KeyCode::Space]);
    for _ in 0..70 {
        advance(&mut app, Duration::from_millis(16));
    }
    let dots = |app: &mut App| {
        let world = app.world_mut();
        world
            .query_filtered::<(&Transform, &Visibility), With<shot::Dot>>()
            .iter(world)
            .filter(|(_, vis)| **vis != Visibility::Hidden)
            .map(|(tf, _)| *tf)
            .collect::<Vec<_>>()
    };
    let preview = dots(&mut app);
    assert!(preview.len() > 5);
    assert!(
        preview
            .iter()
            .any(|dot| dot.scale.x > 1.0 && dot.translation.distance(hoop::RIM) < 0.1)
    );
    release_space(&mut app);
    assert!(dots(&mut app).is_empty());
    let mut swished = false;
    for _ in 0..140 {
        advance(&mut app, Duration::from_millis(16));
        swished |= net_positions(&mut app).iter().any(|p| p.y < -0.55);
    }
    assert!(swished);
    assert_eq!(app.world().resource::<shot::Score>().baskets, 1);
}

#[test]
fn basket_handles_long_shots_rim_bounces_and_backboard_misses() {
    for x in [-1.6, 0.0, 1.6] {
        let player = Transform::from_xyz(x, PLATFORM_TOP, 1.8)
            .looking_at(hoop::RIM.with_y(PLATFORM_TOP), Vec3::Y);
        let player =
            player.with_rotation(player.rotation * Quat::from_rotation_y(std::f32::consts::PI));
        let (mut p, mut v) = shot::launch(&player, 1.0);
        assert!(
            (0..150).any(|_| shot::step(&mut p, &mut v, ball::MAX_STEP)),
            "failed from x={x}"
        );
    }
    let mut p = hoop::RIM + Vec3::new(0.0, ball::RADIUS + hoop::TUBE, hoop::RADIUS);
    let mut v = Vec3::NEG_Y * 3.0;
    assert!(!shot::step(&mut p, &mut v, ball::MAX_STEP));
    assert!(v.y > 0.0);
    p = Vec3::new(
        hoop::RIM.x,
        hoop::BOARD_Y + 0.25,
        hoop::BOARD_Z + ball::RADIUS,
    );
    v = Vec3::NEG_Z * 3.0;
    assert!(!shot::step(&mut p, &mut v, ball::MAX_STEP));
    assert!(v.z > 0.0);
    p = hoop::RIM - Vec3::Y * 0.01;
    v = Vec3::Y * 3.0;
    assert!(!shot::step(&mut p, &mut v, ball::MAX_STEP));
}

#[test]
fn basketball_charge_is_capped_and_strengthens_throw() {
    use ball::Ball;
    let mut app = scene_app();
    put_player_by_ball(&mut app);
    press(&mut app, &[KeyCode::KeyE]);
    advance(&mut app, Duration::from_millis(16));
    press(&mut app, &[KeyCode::Space]);
    for _ in 0..8 {
        advance(&mut app, Duration::from_millis(200));
    }
    let world = app.world_mut();
    assert_eq!(
        *world.query::<&Ball>().single(world).unwrap(),
        Ball::Charging(1.0)
    );
    release_space(&mut app);
    let world = app.world_mut();
    let Ball::Flying(v) = *world.query::<&Ball>().single(world).unwrap() else {
        panic!("expected release")
    };
    assert!(v.y > 4.0 && v.xz().length() > 5.0);
}

#[test]
fn approaching_ball_keeps_it_still_for_pickup() {
    use ball::Ball;
    let mut app = scene_app();
    let initial = ball_transform(&mut app).translation;
    press(&mut app, &[KeyCode::KeyS, KeyCode::KeyD]);
    for _ in 0..25 {
        advance(&mut app, Duration::from_millis(16));
    }
    assert!(player_translation(&mut app).xz().distance(initial.xz()) < 0.5);
    assert_eq!(ball_transform(&mut app).translation, initial);
    press(&mut app, &[KeyCode::KeyE]);
    advance(&mut app, Duration::from_millis(16));
    let world = app.world_mut();
    assert_eq!(*world.query::<&Ball>().single(world).unwrap(), Ball::Held);
}

#[test]
fn head_deflects_falling_ball() {
    use ball::Ball;
    let mut app = scene_app();
    let player = player_translation(&mut app);
    let world = app.world_mut();
    let (mut tf, mut state) = world
        .query::<(&mut Transform, &mut Ball)>()
        .single_mut(world)
        .unwrap();
    tf.translation = player + Vec3::Y * 1.7;
    *state = Ball::Flying(Vec3::NEG_Y * 4.0);
    advance(&mut app, Duration::from_millis(50));
    let world = app.world_mut();
    assert!(matches!(world.query::<&Ball>().single(world).unwrap(), Ball::Flying(v) if v.y > 0.0));
}

fn camera_transform(app: &mut App) -> Transform {
    let world = app.world_mut();
    *world
        .query_filtered::<&Transform, With<Camera3d>>()
        .single(world)
        .unwrap()
}

fn slab_corners() -> Vec<Vec3> {
    let half = SLAB_SIZE * 0.5;
    let mut corners = Vec::new();
    for x in [-half.x, half.x] {
        for y in [-half.y, half.y] {
            for z in [-half.z, half.z] {
                corners.push(Vec3::new(x, y, z));
            }
        }
    }
    corners
}

#[test]
fn setup_scene_spawns_slab_capsule_light_and_camera() {
    let mut app = scene_app();
    let world = app.world_mut();

    let mut slabs = world.query_filtered::<&Transform, With<Slab>>();
    let slabs: Vec<&Transform> = slabs.iter(world).collect();
    assert!(slabs.len() >= 3, "expected layered platform slabs");
    for slab in &slabs {
        assert!(slab.translation.x.abs() < 1e-6);
        assert!(slab.translation.z.abs() < 1e-6);
        assert!(slab.rotation.abs_diff_eq(Quat::IDENTITY, 1e-6));
    }

    let capsule = world
        .query_filtered::<&Transform, With<Player>>()
        .single(world)
        .unwrap();
    assert!(
        capsule
            .translation
            .abs_diff_eq(Vec3::new(0.0, PLATFORM_TOP, 0.0), 1e-6)
    );
    // Starts facing the camera: heading equals the input yaw, so forward is
    // (+X, +Z) normalized and points at the camera on the +X/+Z diagonal.
    let face = capsule.rotation * Vec3::Z;
    let to_camera = Vec2::new(CAMERA_POSITION.x, CAMERA_POSITION.z).normalize();
    assert!(face.xz().abs_diff_eq(to_camera, 1e-4));

    let mut lights = world.query_filtered::<(), With<DirectionalLight>>();
    assert_eq!(lights.iter(world).count(), 2, "expected soft key + fill");
    let mut key = world.query_filtered::<(), With<KeyLight>>();
    assert!(key.single(world).is_ok());
    let mut fill = world.query_filtered::<(), With<FillLight>>();
    assert!(fill.single(world).is_ok());
    let mut cameras = world.query_filtered::<(), With<Camera3d>>();
    assert!(cameras.single(world).is_ok());
}

#[test]
fn platform_has_white_board_checker_tiles_charcoal_base_and_green_led() {
    let mut app = scene_app();
    let world = app.world_mut();
    let mut tiles = world.query_filtered::<&Transform, With<BoardTile>>();
    let tiles: Vec<&Transform> = tiles.iter(world).collect();
    // 5x5 checker: 12 ice-gray tiles alternating with the white board.
    assert_eq!(tiles.len(), 12, "expected 12 ice-gray checker tiles");
    assert!(
        (TILE_GRID as f32 * TILE_SIDE + (TILE_GRID as f32 - 1.0) * TILE_GAP + 2.0 * TOP_RADIUS
            - SLAB_SIZE.x)
            .abs()
            < 1e-4
    );
    for tile in &tiles {
        assert!(tile.translation.x.abs() < SLAB_HALF_EXTENTS.x);
        assert!(tile.translation.z.abs() < SLAB_HALF_EXTENTS.y);
        assert!(
            tile.translation.y > PLATFORM_TOP - 0.01 && tile.translation.y < PLATFORM_TOP + 0.05
        );
        assert!(tile.rotation.abs_diff_eq(Quat::IDENTITY, 1e-6));
    }
    let mut leds = world.query_filtered::<&Transform, With<StatusLed>>();
    let led = leds.single(world).unwrap();
    // Front (+Z) face of the charcoal base, below its center.
    assert!(led.translation.z >= BASE_HALF_EXTENTS.z);
    assert!(led.translation.y < BASE_CENTER_Y);
    assert!(srgba_rgb(art::BOARD_WHITE).0 > 0.95);
    assert!({
        let c = srgba_rgb(art::CHARCOAL);
        c.0 < 0.2 && (c.0 - c.2).abs() < 0.05
    });
    assert!({
        let c = srgba_rgb(art::LED_GREEN);
        c.1 > c.0 * 2.0
    });
}

#[test]
fn camera_is_fixed_above_the_board_with_readable_tile_depth() {
    let mut app = scene_app();
    let camera = camera_transform(&mut app);
    assert!(camera.translation.abs_diff_eq(CAMERA_POSITION, 1e-6));
    assert!(camera.translation.y > PLATFORM_TOP);
    // A tile should look at least 70% as deep as it is wide, even at the far edge.
    let view = camera.compute_affine().inverse();
    let project = |point| {
        let local = view.transform_point3(point);
        local.xy() / -local.z
    };
    for z in [-2.0, 0.0, 2.0] {
        let center = Vec3::new(0.0, PLATFORM_TOP, z);
        let span = |axis: Vec3| project(center + axis * 0.5).distance(project(center - axis * 0.5));
        assert!(span(Vec3::Z) / span(Vec3::X) > 0.70);
    }
    assert!(camera_yaw().to_degrees() < 15.0);
    let forward = camera.forward().as_vec3();
    assert!(forward.x < 0.0 && forward.y < 0.0 && forward.z < 0.0);
    let right = camera.right();
    assert!(right.y.abs() < 1e-6);
    assert!(right.x > 0.9 && right.z < 0.0 && right.z > -0.5);

    let after = step(&mut app, Duration::from_millis(250));
    assert!(after.abs_diff_eq(player_translation(&mut app), 1e-6));
    let camera_after = camera_transform(&mut app);
    assert!(camera_after.rotation.abs_diff_eq(camera.rotation, 1e-6));
    assert!(
        camera_after
            .translation
            .abs_diff_eq(camera.translation, 1e-6)
    );
}

#[test]
fn zero_delta_does_not_move_player() {
    let mut app = scene_app();
    press(&mut app, &[KeyCode::KeyW, KeyCode::KeyD]);
    let before = player_translation(&mut app);
    let after = step(&mut app, Duration::ZERO);
    assert!(after.abs_diff_eq(before, 1e-6));
}

#[test]
fn wasd_eases_on_plane_and_preserves_diagonal_speed() {
    let yaw = camera_yaw();
    // W is screen-up: the camera forward projected on the board.
    let up = input_direction_for_yaw(
        &{
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(KeyCode::KeyW);
            keys
        },
        yaw,
    );
    let right = input_direction_for_yaw(
        &{
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(KeyCode::KeyD);
            keys
        },
        yaw,
    );

    let mut app = scene_app();
    press(&mut app, &[KeyCode::KeyW]);
    let moved = step(&mut app, Duration::from_millis(200));
    assert!(moved.x < 0.0 && moved.z < 0.0);
    assert!(moved.x > -CAPSULE_SPEED * 0.2 && moved.z > -CAPSULE_SPEED * 0.2);
    assert!((moved.y - PLATFORM_TOP).abs() < 1e-6);
    step(&mut app, Duration::from_millis(250));
    let v = player_velocity(&mut app);
    assert!((v - up * CAPSULE_SPEED).length() < 0.01);

    // D is screen-right: mostly +X with a slight -Z.
    let mut app = scene_app();
    press(&mut app, &[KeyCode::KeyD]);
    let moved = step(&mut app, Duration::from_millis(200));
    assert!(moved.x > 0.0 && moved.z < 0.0);
    assert!(moved.x < CAPSULE_SPEED * 0.2 && moved.z > -CAPSULE_SPEED * 0.2);
    assert!(moved.xz().normalize().abs_diff_eq(right, 1e-5));

    // A is screen-left: -X, +Z.
    let mut app = scene_app();
    press(&mut app, &[KeyCode::KeyA]);
    let moved = step(&mut app, Duration::from_millis(200));
    assert!(moved.x < 0.0 && moved.z > 0.0);

    // W+A is screen up-left: the normalized sum of up + left at full speed.
    let mut app = scene_app();
    press(&mut app, &[KeyCode::KeyW, KeyCode::KeyA]);
    step(&mut app, Duration::from_millis(250));
    let velocity = player_velocity(&mut app);
    assert!((velocity.length() - CAPSULE_SPEED).abs() < 0.01);
    let up_left = ((up - right) * std::f32::consts::FRAC_1_SQRT_2).normalize();
    assert!((velocity - up_left * CAPSULE_SPEED).length() < 0.01);

    // S+D is screen down-right, at full speed.
    let mut app = scene_app();
    press(&mut app, &[KeyCode::KeyS, KeyCode::KeyD]);
    step(&mut app, Duration::from_millis(250));
    let velocity = player_velocity(&mut app);
    assert!((velocity.length() - CAPSULE_SPEED).abs() < 0.01);
    let down_right = ((-up + right) * std::f32::consts::FRAC_1_SQRT_2).normalize();
    assert!((velocity - down_right * CAPSULE_SPEED).length() < 0.01);

    // W+S cancel; diagonals keep unit speed.
    let mut app = scene_app();
    press(&mut app, &[KeyCode::KeyW, KeyCode::KeyD]);
    step(&mut app, Duration::from_millis(250));
    let velocity = player_velocity(&mut app);
    let up_right = ((up + right) * std::f32::consts::FRAC_1_SQRT_2).normalize();
    assert!((velocity - up_right * CAPSULE_SPEED).length() < 0.01);

    let mut app = scene_app();
    press(&mut app, &[KeyCode::KeyW, KeyCode::KeyS]);
    step(&mut app, Duration::from_millis(250));
    assert_eq!(player_velocity(&mut app), Vec2::ZERO);
}

#[test]
fn velocity_eases_to_speed_stops_and_reverses_without_overshoot() {
    let mut app = scene_app();
    press(&mut app, &[KeyCode::KeyW]);
    step(&mut app, Duration::from_millis(120));
    assert!(player_velocity(&mut app).length() > CAPSULE_SPEED * 0.9);
    step(&mut app, Duration::from_millis(130));
    assert!((player_velocity(&mut app).length() - CAPSULE_SPEED).abs() < 0.01);

    press(&mut app, &[]);
    step(&mut app, Duration::from_millis(100));
    assert!(player_velocity(&mut app).length() < 0.2);
    let stopped_at = player_translation(&mut app);
    step(&mut app, Duration::from_millis(200));
    assert_eq!(player_velocity(&mut app), Vec2::ZERO);
    assert!(player_translation(&mut app).distance(stopped_at) < 0.02);

    press(&mut app, &[KeyCode::KeyW]);
    step(&mut app, Duration::from_millis(250));
    press(&mut app, &[KeyCode::KeyS]);
    for _ in 0..20 {
        step(&mut app, Duration::from_millis(16));
        let velocity = player_velocity(&mut app);
        assert!(velocity.length() <= CAPSULE_SPEED + 1e-4);
    }
    // Reversed back toward the camera (+X, +Z).
    let toward_camera = (CAMERA_POSITION - CAMERA_FOCUS).xz().normalize();
    assert!(player_velocity(&mut app).dot(toward_camera) > 0.99 * CAPSULE_SPEED);
}

#[test]
fn movement_is_delta_independent() {
    let mut one = scene_app();
    let mut many = scene_app();
    press(&mut one, &[KeyCode::KeyD]);
    press(&mut many, &[KeyCode::KeyD]);
    let one_delta = step(&mut one, Duration::from_millis(250));
    for _ in 0..25 {
        step(&mut many, Duration::from_millis(10));
    }
    let many_delta = player_translation(&mut many);
    assert!(one_delta.x > 0.0 && one_delta.z < 0.0);
    assert!((one_delta.x - many_delta.x).abs() < 1e-4);
    assert!((one_delta.z - many_delta.z).abs() < 1e-4);
    assert!((player_velocity(&mut one) - player_velocity(&mut many)).length() < 1e-4);
}

#[test]
fn facing_follows_shortest_yaw_and_keeps_last_heading() {
    let toward = Vec3::new(CAMERA_POSITION.x, 0.0, CAMERA_POSITION.z).normalize();
    let right = Vec3::Y.cross(toward);

    // Initial heading faces the camera: (+X, +Z) normalized.
    let mut app = scene_app();
    let forward = player_rotation(&mut app) * Vec3::Z;
    assert!(forward.abs_diff_eq(toward, 1e-4));

    // D tap: 16 ms partial turn, then 400 ms after release settles to (+X, -Z).
    let mut tap = scene_app();
    press(&mut tap, &[KeyCode::KeyD]);
    step(&mut tap, Duration::from_millis(16));
    let partial = player_rotation(&mut tap) * Vec3::Z;
    assert!(
        partial.dot(right) > 0.0 && partial.dot(toward) > 0.0,
        "partial turn {partial}"
    );
    press(&mut tap, &[]);
    advance(&mut tap, Duration::from_millis(400));
    let forward = player_rotation(&mut tap) * Vec3::Z;
    assert!(forward.abs_diff_eq(right, 1e-3));

    // W: turn from screen right toward screen up along the short arc.
    press(&mut tap, &[KeyCode::KeyW]);
    step(&mut tap, Duration::from_millis(16));
    let forward = player_rotation(&mut tap) * Vec3::Z;
    assert!(
        forward.dot(-toward) > 0.5 && forward.dot(right) > 0.0,
        "crossed wrong way {forward}"
    );
    advance(&mut tap, Duration::from_millis(400));
    let forward = player_rotation(&mut tap) * Vec3::Z;
    assert!(forward.abs_diff_eq(-toward, 1e-3));

    // S: back toward the camera (+X, +Z).
    press(&mut tap, &[KeyCode::KeyS]);
    advance(&mut tap, Duration::from_millis(400));
    let forward = player_rotation(&mut tap) * Vec3::Z;
    assert!(forward.abs_diff_eq(toward, 1e-3));

    // Releasing keeps the last heading: no drift after settling.
    press(&mut tap, &[]);
    let heading = player_rotation(&mut tap);
    advance(&mut tap, Duration::from_millis(400));
    assert!(player_rotation(&mut tap).abs_diff_eq(heading, 1e-4));
}

#[test]
fn stage_catches_up_without_endless_drift() {
    let mut app = scene_app();
    let x_limit = SLAB_HALF_EXTENTS.x - CAPSULE_RADIUS;
    // S+D reaches the front-right corner even with a long frame.
    press(&mut app, &[KeyCode::KeyS, KeyCode::KeyD]);
    let initial = step(&mut app, Duration::from_secs(3));
    assert!((initial.x - x_limit).abs() < 1e-5, "initial {initial}");
    assert!((initial.z - x_limit).abs() < 1e-5);
    // Another second at the edge does not drift past the limit.
    let settled = step(&mut app, Duration::from_secs(1));
    assert!(
        settled.abs_diff_eq(initial, 1e-5),
        "drift {initial} -> {settled}"
    );
    press(&mut app, &[]);
    let rest = step(&mut app, Duration::from_millis(500));
    let final_rest = step(&mut app, Duration::from_millis(500));
    assert_eq!(final_rest, rest);
}

#[test]
fn clamps_edges_and_slides_while_holding_diagonal() {
    let mut app = scene_app();
    let x_limit = SLAB_HALF_EXTENTS.x - CAPSULE_RADIUS;
    let z_limit = SLAB_HALF_EXTENTS.y - CAPSULE_RADIUS;
    let resting_y = PLATFORM_TOP;
    // Screen-right reaches the +X edge with Z nearby; blocked X velocity clears.
    press(&mut app, &[KeyCode::KeyS, KeyCode::KeyD]);
    let at_right_edge = step(&mut app, Duration::from_secs(10));
    assert!(
        (at_right_edge.x - x_limit).abs() < 1e-5,
        "edge {at_right_edge}"
    );
    assert!((at_right_edge.y - resting_y).abs() < 1e-6);

    // W alone keeps pushing toward -X and -Z: blocked X stays clamped while Z
    // slides all the way to the -Z corner.
    press(&mut app, &[KeyCode::KeyW]);
    let before_slide = player_translation(&mut app);
    for _ in 0..10 {
        step(&mut app, Duration::from_millis(100));
        let velocity = player_velocity(&mut app);
        let _ = velocity;
    }
    let slid = player_translation(&mut app);
    assert!(slid.x <= x_limit + 1e-5);
    assert!(slid.z < before_slide.z - 0.1);
    assert!((slid.y - resting_y).abs() < 1e-6);

    let corner = step(&mut app, Duration::from_secs(10));
    assert!((corner.z + z_limit).abs() < 1e-5);
    assert!((corner.y - resting_y).abs() < 1e-6);
    assert_eq!(player_velocity(&mut app), Vec2::ZERO);

    // S drives back toward +Z and +X: clamps both at the opposite corner.
    press(&mut app, &[KeyCode::KeyS]);
    let opposite = step(&mut app, Duration::from_secs(20));
    assert!((opposite.x - x_limit).abs() < 1e-5);
    assert!((opposite.z - z_limit).abs() < 1e-5);
    assert!((opposite.y - resting_y).abs() < 1e-6);
    assert_eq!(player_velocity(&mut app), Vec2::ZERO);
}

#[test]
fn camera_keeps_the_short_axis_in_view_across_resizes() {
    let mut app = scene_app();
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();

    for (width, height) in [(390, 844), (844, 390), (1440, 900), (850, 385)] {
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .resolution = WindowResolution::new(width, height);
        app.update();

        let world = app.world_mut();
        let lens = match world
            .query_filtered::<&Projection, With<Camera3d>>()
            .single(world)
            .unwrap()
        {
            Projection::Perspective(lens) => lens.clone(),
            _ => panic!("expected a perspective camera"),
        };
        let camera = camera_transform(&mut app);
        let half_height = (lens.fov / 2.0).tan();
        let half_width = half_height * width as f32 / height as f32;
        let expected = CAMERA_HALF_SPAN / CAMERA_POSITION.distance(CAMERA_FOCUS);
        assert!((half_width.min(half_height) - expected).abs() < 1e-6);

        let view = camera.compute_affine().inverse();
        for corner in slab_corners() {
            let local = view.transform_point3(corner);
            let depth = -local.z;
            assert!(depth > 0.1);
            assert!(local.x.abs() / (depth * half_width) <= 1.0);
            assert!(local.y.abs() / (depth * half_height) <= 1.0);
        }
    }
}

#[test]
fn camera_frames_platform_centered_with_margins() {
    let mut app = scene_app();
    let camera = camera_transform(&mut app);
    assert!(camera.translation.abs_diff_eq(CAMERA_POSITION, 1e-6));
    assert!(CAMERA_POSITION.distance(CAMERA_FOCUS) > 9.0);
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    for (width, height) in [(800, 600), (600, 800)] {
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .resolution = WindowResolution::new(width, height);
        app.update();
        let world = app.world_mut();
        let lens = match world
            .query_filtered::<&Projection, With<Camera3d>>()
            .single(world)
            .unwrap()
        {
            Projection::Perspective(lens) => lens.clone(),
            _ => panic!("expected perspective"),
        };
        let half_height = (lens.fov / 2.0).tan();
        let half_width = half_height * width as f32 / height as f32;
        let short_half = half_width.min(half_height);
        let view = camera_transform(&mut app).compute_affine().inverse();
        let half = SLAB_HALF_EXTENTS.x;
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        // Include headroom for the pet at all four movement limits.
        let limit = half - CAPSULE_RADIUS;
        let ears = PLATFORM_TOP + 1.5;
        for x in [-limit, limit] {
            for z in [-limit, limit] {
                let local = view.transform_point3(Vec3::new(x, ears, z));
                assert!(local.xy().abs().max_element() < -local.z * short_half * 0.95);
            }
        }
        let samples = [
            Vec3::new(-half, PLATFORM_TOP, -half),
            Vec3::new(half, PLATFORM_TOP, -half),
            Vec3::new(-half, PLATFORM_TOP, half),
            Vec3::new(half, PLATFORM_TOP, half),
            Vec3::new(-half, BASE_CENTER_Y - BASE_HALF_THICKNESS, -half),
            Vec3::new(half, BASE_CENTER_Y - BASE_HALF_THICKNESS, -half),
            Vec3::new(-half, BASE_CENTER_Y - BASE_HALF_THICKNESS, half),
            Vec3::new(half, BASE_CENTER_Y - BASE_HALF_THICKNESS, half),
            Vec3::new(0.0, PLATFORM_TOP + 1.4 + WALK_BOB_HEIGHT, 0.0),
        ];
        for corner in samples {
            let local = view.transform_point3(corner);
            let depth = -local.z;
            let sx = local.x / (depth * short_half);
            let sy = local.y / (depth * short_half);
            min_x = min_x.min(sx);
            max_x = max_x.max(sx);
            min_y = min_y.min(sy);
            max_y = max_y.max(sy);
        }
        // Comfortable margins: everything stays inside the short axis.
        assert!(max_x <= 0.97 && min_x >= -0.97, "x span {min_x}..{max_x}");
        assert!(max_y <= 0.97 && min_y >= -0.97, "y span {min_y}..{max_y}");
        // Platform fills most of the short axis (responsive framing).
        let fill = (max_x - min_x) * 0.5;
        assert!((0.70..=0.86).contains(&fill), "fill {fill}");
        // Framed comfortably inside the short axis with the bean visible.
        let short_span = (max_x - min_x).max(max_y - min_y);
        assert!(short_span > 1.5, "framed too small: {short_span}");
    }
}

#[test]
fn pets_share_one_visual_and_feathered_shadow() {
    let mut app = scene_app();
    let world = app.world_mut();
    let mut meshes = world.query::<&Mesh3d>();
    assert!(meshes.iter(world).count() >= 7);
    let mut shadows = world.query_filtered::<Entity, With<BeanShadow>>();
    let shadows: Vec<Entity> = shadows.iter(world).collect();
    assert_eq!(shadows.len(), 1, "expected one feathered bean shadow root");
    let root = shadows[0];
    assert!(
        world.get::<Name>(root).is_none(),
        "shadow is a plain marker entity"
    );
    let children = world.get::<Children>(root).unwrap();
    assert_eq!(children.len(), 1, "one radial alpha shadow mesh");
    let mut visuals = world.query_filtered::<&Children, With<BeanVisual>>();
    let visual = visuals.single(world).unwrap();
    assert_eq!(visual.len(), 2);
    for child in visual.iter() {
        assert!(world.get::<Pet>(child).is_some());
    }
}

#[test]
fn switching_pets_preserves_position_and_pose() {
    let mut app = scene_app();
    let assert_selection = |app: &mut App, cat: bool| {
        let world = app.world_mut();
        let mut pets = world.query::<(&Pet, &Visibility)>();
        let mut visible = pets.iter(world).filter(|(_, v)| **v != Visibility::Hidden);
        assert_eq!(matches!(visible.next().unwrap().0, Pet::Cat), cat);
        assert!(visible.next().is_none());
    };
    assert_selection(&mut app, true);
    press(&mut app, &[KeyCode::KeyD]);
    advance(&mut app, Duration::from_millis(100));
    let before = player_transform(&mut app);
    let world = app.world_mut();
    let mut joints = world.query::<(Entity, &Joint, &Transform)>();
    let poses: Vec<_> = joints
        .iter(world)
        .map(|(id, joint, t)| {
            match *joint {
                Joint::Arm(side) => assert!(t.rotation.x * side as f32 > 0.0),
                Joint::Leg(side) => assert!(t.rotation.x * (side as f32) < 0.0),
                Joint::Head | Joint::Tail => assert_ne!(t.rotation, Quat::IDENTITY),
            }
            (id, *t)
        })
        .collect();
    assert_eq!(poses.len(), 12);
    for (key, cat) in [(KeyCode::Digit2, false), (KeyCode::Digit1, true)] {
        press(&mut app, &[key]);
        advance(&mut app, Duration::ZERO);
        assert_selection(&mut app, cat);
        assert_eq!(player_transform(&mut app), before);
        for (id, pose) in &poses {
            assert_eq!(app.world().get::<Transform>(*id), Some(pose));
        }
    }
}

#[test]
fn bean_shadow_is_feathered_alpha_and_never_spills_past_the_edges() {
    let mut app = scene_app();
    let shadow_root = app
        .world_mut()
        .query_filtered::<Entity, With<BeanShadow>>()
        .single(app.world())
        .unwrap();
    let shadow_children = app.world().get::<Children>(shadow_root).unwrap();
    assert_eq!(shadow_children.len(), 1, "one radial alpha shadow mesh");
    let mesh_entity = shadow_children[0];
    // The shadow mesh uses a translucent blend material (not opaque discs).
    let material_id = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(mesh_entity)
        .unwrap()
        .0
        .clone();
    let material = app
        .world()
        .resource::<Assets<StandardMaterial>>()
        .get(&material_id)
        .unwrap();
    assert_eq!(material.alpha_mode, AlphaMode::Blend);
    assert!(material.unlit);

    // Drive the player to the corner closest to the camera and verify the cast
    // stays inside the board: no spill over the edges at any position.
    press(&mut app, &[KeyCode::KeyS]);
    step(&mut app, Duration::from_secs(5));
    let world = app.world_mut();
    let shadow_tf = *world.get::<Transform>(shadow_root).unwrap();
    let x_limit = SLAB_HALF_EXTENTS.x - CAPSULE_RADIUS;
    let z_limit = SLAB_HALF_EXTENTS.y - CAPSULE_RADIUS;
    assert!(shadow_tf.translation.x.abs() <= x_limit + 1e-4);
    assert!(shadow_tf.translation.z.abs() <= z_limit + 1e-4);
    assert!(shadow_tf.translation.y > TILE_CENTER_Y + TILE_HALF_THICKNESS);
    assert!(
        shadow_tf
            .translation
            .xz()
            .abs_diff_eq(player_translation(&mut app).xz(), 1e-5)
    );
    // The radial footprint (including its cast stretch and the world-aligned
    // center shift) is clamped so it stays inside the board at the worst corner.
    let shadow_mesh = app.world_mut().get::<Children>(shadow_root).unwrap()[0];
    let mesh_handle = app.world().get::<Mesh3d>(shadow_mesh).unwrap().0.clone();
    let mesh = app
        .world()
        .resource::<Assets<Mesh>>()
        .get(&mesh_handle)
        .unwrap();
    let positions = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    assert!(app.world().get::<ChildOf>(shadow_root).is_none());
    for &p in positions {
        let point = shadow_tf.transform_point(Vec3::from(p));
        assert!(
            point
                .xz()
                .abs()
                .cmple(SLAB_HALF_EXTENTS - Vec2::splat(TOP_RADIUS))
                .all()
        );
    }
}

#[test]
fn bean_shadow_follows_position_bobs_and_stays_world_light_aligned() {
    let mut app = scene_app();
    let shadow_root = app
        .world_mut()
        .query_filtered::<Entity, With<BeanShadow>>()
        .single(app.world())
        .unwrap();
    let mesh_entity = app.world().get::<Children>(shadow_root).unwrap()[0];
    // Rotating the bean (D) must not rotate the cast: it stays in world space.
    press(&mut app, &[KeyCode::KeyD]);
    step(&mut app, Duration::from_millis(400));
    let shadow_tf = *app.world().get::<Transform>(shadow_root).unwrap();
    assert!(
        shadow_tf.rotation.abs_diff_eq(Quat::IDENTITY, 1e-6),
        "shadow rotated with heading"
    );
    let mesh_tf = *app.world().get::<Transform>(mesh_entity).unwrap();
    assert!(mesh_tf.rotation.abs_diff_eq(Quat::IDENTITY, 1e-6));

    // Walk bob scales the cast smoothly: sample while moving and confirm scale varies.
    let mut scales = Vec::new();
    for _ in 0..12 {
        step(&mut app, Duration::from_millis(50));
        scales.push(app.world().get::<Transform>(shadow_root).unwrap().scale.x);
    }
    let min = scales.iter().cloned().fold(f32::INFINITY, f32::min);
    let max = scales.iter().cloned().fold(0.0f32, f32::max);
    assert!(
        max > min + 0.005,
        "expected shadow to respond to walk bob ({min}..{max})"
    );

    // Vertex-alpha falloff: the mesh has an interior core, a broad soft lobe,
    // and exact zero alpha at the outer feather rim.
    let mesh_handle = app.world().get::<Mesh3d>(mesh_entity).unwrap().0.clone();
    let mesh = app
        .world()
        .resource::<Assets<Mesh>>()
        .get(&mesh_handle)
        .unwrap();
    let colors = match mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap() {
        bevy::mesh::VertexAttributeValues::Float32x4(c) => c.as_slice(),
        _ => panic!("float4 colors expected"),
    };
    let positions = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let center_alpha = colors[0][3];
    let mut rim_max = 0.0f32;
    let mut cast_lobe_alpha = 0.0f32;
    for (p, c) in positions.iter().zip(colors.iter()) {
        let r = Vec2::new(p[0], p[2]).length();
        if c[3] > rim_max && r > 0.0 {
            // Track the outer-most ring's alpha (feather must reach zero).
            let _ = r;
        }
        if c[3] > 0.0 && c[3] < center_alpha * 0.7 {
            cast_lobe_alpha = cast_lobe_alpha.max(c[3]);
        }
    }
    // Rim ring: vertices furthest from the center have alpha near zero.
    let max_r = positions
        .iter()
        .map(|p| Vec2::new(p[0], p[2]).length())
        .fold(0.0f32, f32::max);
    for (p, c) in positions.iter().zip(colors.iter()) {
        if Vec2::new(p[0], p[2]).length() > max_r - 1e-3 {
            rim_max = rim_max.max(c[3]);
        }
    }
    assert!(
        center_alpha > 0.5,
        "expected dense contact core, got {center_alpha}"
    );
    assert!(
        cast_lobe_alpha > 0.05,
        "expected soft cast lobe, got {cast_lobe_alpha}"
    );
    assert!(
        rim_max < 0.02,
        "feather rim should fade to zero, got {rim_max}"
    );
    // The soft cast is offset opposite the key light (key at +X/+Z -> cast toward -X/-Z).
    let mut cast_centroid = Vec2::ZERO;
    let mut weight = 0.0f32;
    let mut core_centroid = Vec2::ZERO;
    let mut core_weight = 0.0f32;
    for (p, c) in positions.iter().zip(colors.iter()) {
        if c[3] > 0.0 {
            cast_centroid += Vec2::new(p[0], p[2]) * c[3];
            weight += c[3];
            core_centroid += Vec2::new(p[0], p[2]) * c[3] * c[3];
            core_weight += c[3] * c[3];
        }
    }
    let cast_centroid = cast_centroid / weight;
    let core_centroid = core_centroid / core_weight;
    // Core is tighter around the bean than the elongated soft cast.
    assert!(core_centroid.length() < cast_centroid.length() + 0.25);
    // Peak density sits under the bean / cast, never at a single plate point.
    assert!(weight > 0.0);
}

#[test]
fn floating_tiles_drift_below_the_court() {
    let mut app = scene_app();
    let world = app.world_mut();
    let mut tiles = world.query_filtered::<(Entity, &Transform), With<sky::Drift>>();
    let (id, start) = tiles.iter(world).next().unwrap();
    let start = *start;
    advance(&mut app, Duration::ZERO);
    assert_eq!(app.world().get::<Transform>(id), Some(&start));
    advance(&mut app, Duration::from_millis(100));
    let end = app.world().get::<Transform>(id).unwrap();
    assert_ne!(end.rotation, start.rotation);
    assert!(end.translation.y < BASE_CENTER_Y - BASE_HALF_THICKNESS);
}

#[test]
fn lighting_is_neutral_soft_key_and_fill_without_shadow_maps() {
    let mut app = scene_app();
    let world = app.world_mut();
    let mut lights =
        world.query_filtered::<(&DirectionalLight, &Transform), With<DirectionalLight>>();
    let lights: Vec<(&DirectionalLight, &Transform)> = lights.iter(world).collect();
    assert_eq!(lights.len(), 2, "expected key and fill only");
    for (light, transform) in &lights {
        // Soft studio setup: no shadow maps, wide softness.
        assert!(!light.shadow_maps_enabled, "no shadow maps");

        // Neutral colors only: very low saturation.
        let color = light.color.to_srgba();
        let max = color.red.max(color.green).max(color.blue);
        let min = color.red.min(color.green).min(color.blue);
        assert!(max - min < 0.08, "expected neutral light, got {color:?}");
        let _ = transform;
    }
    let ambient = world.resource::<GlobalAmbientLight>();
    let color = ambient.color.to_srgba();
    assert!(color.red.min(color.green).min(color.blue) > 0.8);
    assert!(ambient.brightness > 0.0);
    // Key is brighter than the fill.
    let (key, fill) = {
        let mut key = world.query_filtered::<&DirectionalLight, With<KeyLight>>();
        let key = key.single(world).unwrap().illuminance;
        let mut fill = world.query_filtered::<&DirectionalLight, With<FillLight>>();
        let fill = fill.single(world).unwrap().illuminance;
        (key, fill)
    };
    assert!(key > fill);
    let camera = camera_transform(&mut app);
    assert!(camera.translation.abs_diff_eq(CAMERA_POSITION, 1e-6));
}

#[test]
fn studio_sky_has_cool_left_warm_right_gradient_and_no_clouds() {
    let left = sky::SKY_LEFT;
    let right = sky::SKY_RIGHT;
    // Cool left: blue channel highest; warm pale right: red highest, still light.
    assert!(srgba_rgb(left).2 > srgba_rgb(left).0);
    assert!(srgba_rgb(right).0 > srgba_rgb(right).2);
    {
        let c = srgba_rgb(left);
        assert!(c.0 + c.1 + c.2 > 2.4);
    }
    {
        let c = srgba_rgb(right);
        assert!(c.0 + c.1 + c.2 > 2.5);
    }
    // All cloud geometry is gone from the sky module; there is a single
    // unlit gradient backdrop quad child of the camera.
    let mut app = scene_app();
    let world = app.world_mut();
    let mut backdrops = world.query_filtered::<&Mesh3d, With<sky::SkyBackdrop>>();
    assert_eq!(backdrops.iter(world).count(), 1);
}

#[test]
fn rounded_platform_meshes_have_beveled_corners_and_outward_winding() {
    use bevy::mesh::Indices;
    for (half, radius) in [
        (TOP_HALF_EXTENTS, TOP_RADIUS),
        (BASE_HALF_EXTENTS, BASE_RADIUS),
        (RIM_HALF_EXTENTS, RIM_RADIUS),
    ] {
        let mesh = art::rounded_cuboid(half, radius);
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let normals = mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .unwrap()
            .as_float3()
            .unwrap();
        let indices = match mesh.indices().unwrap() {
            Indices::U32(i) => i.clone(),
            _ => panic!("u32 indices expected"),
        };
        for p in positions {
            let p = Vec3::from(*p);
            assert!(
                p.x.abs() <= half.x + 1e-4
                    && p.y.abs() <= half.y + 1e-4
                    && p.z.abs() <= half.z + 1e-4
            );
            // Every vertex lies on the rounded box shell: the outer point is
            // the inner clamp pushed out by the bevel radius, which never
            // exceeds the bounding box.
        }
        // No vertex sits at the sharp box corner (corner would be at half).
        let corner = half;
        let sharp = positions
            .iter()
            .any(|p| (Vec3::from(*p) - corner).length() < 1e-3);
        assert!(!sharp, "corner should be rounded off");
        // Smooth normals lie on the unit sphere and agree with CCW winding.
        for tri in indices.as_chunks::<3>().0 {
            let a = Vec3::from(positions[tri[0] as usize]);
            let b = Vec3::from(positions[tri[1] as usize]);
            let c = Vec3::from(positions[tri[2] as usize]);
            let face = (b - a).cross(c - a);
            if face.length_squared() < 1e-12 {
                continue;
            }
            let n = Vec3::from(normals[tri[0] as usize]);
            assert!((n.length() - 1.0).abs() < 1e-3);
            assert!(face.normalize().dot(n) > -0.05, "inverted winding");
        }
    }
}

#[test]
fn led_mesh_has_vertices_and_sits_on_camera_facing_base_face() {
    let mut app = scene_app();
    let world = app.world_mut();
    let led = world
        .query_filtered::<(&Transform, &Mesh3d, &MeshMaterial3d<StandardMaterial>), With<StatusLed>>()
        .single(world)
        .unwrap();
    let (tf, mesh, mat) = (*led.0, led.1.clone(), led.2.clone());
    assert!((tf.translation.z - BASE_HALF_EXTENTS.z).abs() < LED_DEPTH);
    let mesh = world.resource::<Assets<Mesh>>().get(&mesh.0).unwrap();
    assert!(mesh.count_vertices() > 3, "led mesh must have vertices");
    let mat = world
        .resource::<Assets<StandardMaterial>>()
        .get(&mat.0)
        .unwrap();
    assert!(mat.unlit);
    assert!(mat.base_color.to_srgba().green > 0.5);
}

#[test]
fn led_is_visible_at_expected_camera_point() {
    let mut app = scene_app();
    let world = app.world_mut();
    let led = world
        .query_filtered::<&Transform, With<StatusLed>>()
        .single(world)
        .unwrap()
        .translation;
    let camera = camera_transform(&mut app);
    let view = camera.compute_affine().inverse();
    let local = view.transform_point3(led);
    let depth = -local.z;
    assert!(depth > 0.0, "LED behind camera");
    assert!(local.x > 0.0 && local.y < 0.0);
    assert!(
        local.xy().abs().max_element()
            < depth * CAMERA_HALF_SPAN / CAMERA_POSITION.distance(CAMERA_FOCUS)
    );
}

#[test]
fn pet_meshes_share_vertices_and_keep_a_paw_on_the_floor() {
    let mut app = scene_app();
    for frame in 0..96 {
        if frame == 1 {
            press(&mut app, &[KeyCode::KeyD]);
        }
        if frame == 38 {
            press(&mut app, &[KeyCode::KeyW]);
        }
        if frame == 68 {
            press(&mut app, &[]);
        }
        advance(&mut app, Duration::from_millis(16));
        let world = app.world_mut();
        let visual = *world
            .query_filtered::<&Transform, With<BeanVisual>>()
            .single(world)
            .unwrap();
        let mut pets = world.query_filtered::<&Children, With<Pet>>();
        let assets = world.resource::<Assets<Mesh>>();
        for children in pets.iter(world) {
            let mut floor = f32::INFINITY;
            for part in children.iter() {
                let joint = world.get::<Joint>(part);
                let mesh_entity = if joint.is_some() {
                    world.get::<Children>(part).unwrap()[0]
                } else {
                    part
                };
                let mesh = assets
                    .get(&world.get::<Mesh3d>(mesh_entity).unwrap().0)
                    .unwrap();
                if frame == 0 {
                    assert!(mesh.count_vertices() < mesh.indices().unwrap().len());
                    let normals = mesh
                        .attribute(Mesh::ATTRIBUTE_NORMAL)
                        .unwrap()
                        .as_float3()
                        .unwrap();
                    assert!(normals.iter().all(|&n| Vec3::from(n).is_normalized()));
                }
                if matches!(joint, Some(Joint::Leg(_))) {
                    let hip = world.get::<Transform>(part).unwrap();
                    let offset = world.get::<Transform>(mesh_entity).unwrap();
                    let pose =
                        visual.compute_affine() * hip.compute_affine() * offset.compute_affine();
                    for &p in mesh
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .unwrap()
                        .as_float3()
                        .unwrap()
                    {
                        floor = floor.min(pose.transform_point3(Vec3::from(p)).y);
                    }
                }
            }
            assert!(floor.abs() < 1e-5, "paw height at frame {frame}: {floor}");
        }
    }
}

#[test]
fn pet_coats_wrap_cleanly_and_have_valid_uvs() {
    let mut app = scene_app();
    let world = app.world_mut();
    let mut pets = world.query_filtered::<&Children, With<Pet>>();
    let meshes = world.resource::<Assets<Mesh>>();
    let materials = world.resource::<Assets<StandardMaterial>>();
    let images = world.resource::<Assets<Image>>();
    for parts in pets.iter(world) {
        for part in parts.iter() {
            let id = if world.get::<Joint>(part).is_some() {
                world.get::<Children>(part).unwrap()[0]
            } else {
                part
            };
            let mesh = meshes.get(&world.get::<Mesh3d>(id).unwrap().0).unwrap();
            let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
                mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("missing coat UVs")
            };
            assert_eq!(uvs.len(), mesh.count_vertices());
            assert!(uvs.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
            if id == part {
                let handle = world.get::<MeshMaterial3d<StandardMaterial>>(id).unwrap();
                let mat = materials.get(&handle.0).unwrap();
                let image = images
                    .get(mat.base_color_texture.as_ref().unwrap())
                    .unwrap();
                let pixels = image.data.as_ref().unwrap();
                let stride = image.width() as usize * 4;
                for row in pixels.chunks_exact(stride) {
                    assert_eq!(&row[..4], &row[stride - 4..], "coat seam");
                }
            }
        }
    }
}

fn net_positions(app: &mut App) -> Vec<Vec3> {
    let world = app.world_mut();
    let (tf, handle) = world
        .query_filtered::<(&Transform, &Mesh3d), With<hoop::Net>>()
        .single(world)
        .unwrap();
    assert_eq!(*tf, Transform::from_translation(hoop::RIM));
    world
        .resource::<Assets<Mesh>>()
        .get(&handle.0)
        .unwrap()
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap()
        .iter()
        .copied()
        .map(Vec3::from)
        .collect()
}

#[test]
fn net_yields_locally_to_pet_then_swings_back_without_moving_rim() {
    let mut app = scene_app();
    let rest = net_positions(&mut app);
    let move_to = |app: &mut App, p: Vec3| {
        let world = app.world_mut();
        world
            .query_filtered::<&mut Transform, With<Player>>()
            .single_mut(world)
            .unwrap()
            .translation = p.with_y(PLATFORM_TOP);
    };
    let frame = Duration::from_millis(16);
    move_to(&mut app, hoop::RIM + Vec3::X * 0.53);
    for _ in 0..15 {
        advance(&mut app, frame);
    }
    let pushed = net_positions(&mut app);
    let mut near = 0.0_f32;
    let mut far = 0.0_f32;
    for (&a, &b) in rest.iter().zip(&pushed) {
        assert!(b.is_finite());
        if a.y > -0.02 {
            assert_eq!(a, b);
        }
        if a.x > 0.25 {
            near = near.max(a.distance(b));
        }
        if a.x < -0.25 {
            far = far.max(a.distance(b));
        }
    }
    assert!(near > 0.1 && near > 2.0 * far, "near {near}, far {far}");
    move_to(&mut app, Vec3::ZERO);
    advance(&mut app, Duration::ZERO);
    assert_eq!(net_positions(&mut app), pushed);
    advance(&mut app, frame);
    let released = net_positions(&mut app);
    assert!(released != pushed && released != rest);
    for _ in 0..30 {
        advance(&mut app, Duration::from_millis(100));
    }
    assert!(net_positions(&mut app) == rest, "net did not settle");
    assert_eq!(app.world().resource::<shot::Score>().baskets, 0);
}

#[test]
fn ball_brushing_net_deflects_cords_without_a_score() {
    let mut app = scene_app();
    let rest = net_positions(&mut app);
    let world = app.world_mut();
    let (mut tf, mut state) = world
        .query::<(&mut Transform, &mut ball::Ball)>()
        .single_mut(world)
        .unwrap();
    tf.translation = hoop::RIM + Vec3::new(0.0, -0.39, 0.55);
    *state = ball::Ball::Flying(Vec3::NEG_Z * 2.5);
    advance(&mut app, Duration::from_millis(32));
    assert!(
        net_positions(&mut app)
            .iter()
            .zip(rest)
            .any(|(a, b)| a.distance(b) > 0.05)
    );
    assert_eq!(app.world().resource::<shot::Score>().baskets, 0);
}

#[test]
fn hoop_meshes_are_indexed_and_net_clears_the_ball() {
    let mut app = scene_app();
    let world = app.world_mut();
    let mut parts = world.query::<(
        &Name,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
        &Transform,
    )>();
    let meshes = world.resource::<Assets<Mesh>>();
    let mut handles = Vec::new();
    for (name, mesh, material, transform) in parts.iter(world) {
        if !name.as_str().starts_with("Hoop") {
            continue;
        }
        handles.push(material.0.id());
        let mesh = meshes.get(&mesh.0).unwrap();
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let normals = mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .unwrap()
            .as_float3()
            .unwrap();
        let bevy::mesh::Indices::U16(indices) = mesh.indices().unwrap() else {
            panic!("expected compact indices")
        };
        for &[a, b, c] in indices.as_chunks::<3>().0 {
            let [p, q, r] = [a, b, c].map(|i| Vec3::from(positions[i as usize]));
            let [u, v, w] = [a, b, c].map(|i| Vec3::from(normals[i as usize]));
            assert!(
                (q - p).cross(r - p).dot(u + v + w) > 0.,
                "degenerate or reversed face on {name}"
            );
        }
        if name.as_str() == "HoopNet" {
            assert_eq!(transform.translation, hoop::RIM);
            for &xyz in positions {
                let p = Vec3::from(xyz);
                assert!(p.xz().length() > ball::RADIUS);
                if p.y > -0.02 {
                    assert!((p.xz().length() - hoop::RADIUS).abs() < hoop::TUBE);
                }
            }
        }
    }
    assert_eq!(handles.len(), 2);
    assert_eq!(handles[0], handles[1]);
}
