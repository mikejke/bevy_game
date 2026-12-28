use std::time::Duration;

use super::*;

fn scene_app() -> App {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>();
    app.insert_resource(Time::<()>::default());
    app.add_systems(Startup, setup_scene)
        .add_systems(Update, rotate_cube);
    app.update();
    app
}

fn rotation<C: Component>(app: &mut App) -> Quat {
    let world = app.world_mut();
    world
        .query_filtered::<&Transform, With<C>>()
        .single(world)
        .unwrap()
        .rotation
}

fn step(app: &mut App, delta: Duration) -> Quat {
    app.world_mut().resource_mut::<Time>().advance_by(delta);
    app.update();
    rotation::<Spinner>(app)
}

fn expected(secs: f32) -> Quat {
    let angle = secs * TAU * 0.12;
    Quat::from_rotation_y(angle) * Quat::from_rotation_x(angle * 0.4)
}

#[test]
fn setup_scene_spawns_cube_light_and_camera() {
    let mut app = scene_app();
    let world = app.world_mut();
    assert!(
        world
            .query_filtered::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>, &Spinner), ()>()
            .single(world)
            .is_ok()
    );
    let mut lights = world.query_filtered::<(), With<DirectionalLight>>();
    assert!(lights.single(world).is_ok());
    let mut cameras = world.query_filtered::<(), With<Camera3d>>();
    assert!(cameras.single(world).is_ok());
}

#[test]
fn camera_keeps_the_short_axis_in_view_across_resizes() {
    let mut app = scene_app();
    app.add_systems(Update, fit_camera);
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();

    for (width, height) in [(390, 844), (850, 385)] {
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .resolution = WindowResolution::new(width, height);
        app.update();

        let world = app.world_mut();
        let Projection::Perspective(lens) = world.query::<&Projection>().single(world).unwrap()
        else {
            panic!("expected a perspective camera");
        };
        let half_height = (lens.fov / 2.0).tan();
        let half_width = half_height * width as f32 / height as f32;
        let expected = (PerspectiveProjection::default().fov / 2.0).tan();
        assert!((half_width.min(half_height) - expected).abs() < 1e-6);
    }
}

#[test]
fn zero_step_leaves_cube_unchanged() {
    let mut app = scene_app();
    let before = rotation::<Spinner>(&mut app);
    let after = step(&mut app, Duration::ZERO);
    assert!(after.abs_diff_eq(before, 1e-6));
}

#[test]
fn frame_delta_sets_rotation_speed() {
    let mut app = scene_app();
    let camera_before = rotation::<Camera3d>(&mut app);

    let slow = step(&mut app, Duration::from_millis(250));
    assert!(slow.abs_diff_eq(expected(0.25), 1e-5));

    let mut fast_app = scene_app();
    let fast = step(&mut fast_app, Duration::from_millis(500));
    assert!(fast.abs_diff_eq(expected(0.5), 1e-5));
    let slow_angle = slow.angle_between(Quat::IDENTITY);
    let fast_angle = fast.angle_between(Quat::IDENTITY);
    assert!(fast_angle > slow_angle * 1.8);

    let held = step(&mut app, Duration::ZERO);
    assert!(held.abs_diff_eq(slow, 1e-6));
    let again = step(&mut app, Duration::from_millis(250));
    assert!(again.abs_diff_eq(expected(0.25) * slow, 1e-5));

    let camera_after = rotation::<Camera3d>(&mut app);
    assert!(camera_after.abs_diff_eq(camera_before, 1e-6));
}
