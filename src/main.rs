use std::f32::consts::TAU;

use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    window::{PrimaryWindow, WindowResolution},
};

#[derive(Component)]
struct Spinner;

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
        .insert_resource(ClearColor(Color::srgb_u8(0x17, 0x20, 0x33)))
        .add_systems(Startup, setup_scene)
        .add_systems(Update, (fit_camera, rotate_cube))
        .run();
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Spinner,
        Mesh3d(meshes.add(Cuboid::new(1.5, 1.5, 1.5))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Srgba::hex("F59E0B").unwrap().into(),
            metallic: 0.15,
            perceptual_roughness: 0.42,
            ..default()
        })),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 11_000.0,
            ..default()
        },
        Transform::from_xyz(4.0, 6.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        Camera3d::default(),
        Tonemapping::None,
        DebandDither::Disabled,
        Transform::from_xyz(3.6, 2.7, 4.5).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

// Keep the same view along the shorter axis, so portrait windows don't crop the cube.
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
        let half_fov = PerspectiveProjection::default().fov * 0.5;
        lens.fov = 2.0 * (half_fov.tan() * size.y / size.min_element()).atan();
    }
}

fn rotate_cube(time: Res<Time>, mut cubes: Query<&mut Transform, With<Spinner>>) {
    let angle = time.delta_secs() * TAU * 0.12;
    for mut transform in &mut cubes {
        let rotation = Quat::from_rotation_y(angle) * Quat::from_rotation_x(angle * 0.4);
        transform.rotation = rotation * transform.rotation;
    }
}

#[cfg(test)]
mod tests;
