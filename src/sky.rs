//! Lightweight camera-aligned studio backdrop: a single unlit vertex-colored
//! `Mesh3d` quad child of the existing 3D camera. The gradient runs from a
//! subtle cool light gray on the left to a warm pale gray on the right and is
//! scaled to fill the viewport at the camera's depth.

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*, window::PrimaryWindow};

/// Cool light gray at the left edge.
pub const SKY_LEFT: Srgba = Srgba::rgb(0.855, 0.875, 0.895);
/// Neutral light gray in the middle.
pub const SKY_CENTER: Srgba = Srgba::rgb(0.895, 0.90, 0.905);
/// Warm pale gray at the right edge.
pub const SKY_RIGHT: Srgba = Srgba::rgb(0.94, 0.93, 0.91);

pub const BACKDROP_DEPTH: f32 = 40.0;

/// Marker for the gradient backdrop quad.
#[derive(Component)]
pub struct SkyBackdrop;

/// Unlit material: vertex colors only, no PBR shading.
pub fn unlit_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::LinearRgba(LinearRgba::WHITE),
        unlit: true,
        cull_mode: None,
        ..default()
    }
}

fn linear(c: Srgba) -> [f32; 4] {
    LinearRgba::from(c).to_f32_array()
}

/// Six-vertex backdrop quad spanning ±1 on both axes: left, middle, and right
/// columns colored with linear vertex colors.
pub fn gradient_mesh() -> Mesh {
    let l = linear(SKY_LEFT);
    let c = linear(SKY_CENTER);
    let r = linear(SKY_RIGHT);
    let positions = vec![
        [-1.0, -1.0, 0.0],
        [-1.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
    ];
    let colors = vec![l, l, c, c, r, r];
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(bevy::mesh::Indices::U32(vec![
        0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4,
    ]));
    mesh
}

/// Half extents (x, y) of the view frustum at `depth` for a vertical `fov`.
pub fn view_half_extent(depth: f32, fov: f32, aspect: f32) -> Vec2 {
    let half = depth * (fov * 0.5).tan();
    Vec2::new(half * aspect, half)
}

/// Spawns the gradient backdrop as a child of `camera`.
pub fn spawn_sky(
    commands: &mut Commands,
    camera: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    // A few distant tumbling tiles give the open space below the court depth.
    let tile = meshes.add(crate::art::rounded_cuboid(Vec3::splat(0.5), 0.16));
    let haze = materials.add(StandardMaterial {
        base_color: Color::srgba(0.66, 0.78, 0.86, 0.38),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    for (i, (x, y, z, size)) in [
        (-4.3, -1.7, -1.8, 0.42),
        (-4.7, -2.5, -1.3, 0.19),
        (3.4, -2.3, -3.6, 0.28),
        (4.1, -3.8, -4.8, 0.56),
        (-1.75, -3.8, 1.4, 0.22),
        (4.65, -2.7, 1.1, 0.30),
        (-5.4, -4.0, 0.45, 0.68),
    ]
    .into_iter()
    .enumerate()
    {
        commands.spawn((
            Drift {
                height: y,
                phase: i as f32 * 2.4,
            },
            Mesh3d(tile.clone()),
            MeshMaterial3d(haze.clone()),
            Transform::from_xyz(x, y, z)
                .with_scale(Vec3::splat(size))
                .with_rotation(Quat::from_euler(EulerRot::XYZ, 0.6, i as f32, 0.4)),
        ));
    }
    let mat = materials.add(unlit_material());
    commands.spawn((
        SkyBackdrop,
        Mesh3d(meshes.add(gradient_mesh())),
        MeshMaterial3d(mat),
        Transform::from_xyz(0.0, 0.0, -BACKDROP_DEPTH),
        ChildOf(camera),
    ));
}

#[derive(Component)]
pub(super) struct Drift {
    height: f32,
    phase: f32,
}

pub(super) fn drift(time: Res<Time>, mut tiles: Query<(&Drift, &mut Transform)>) {
    if time.delta_secs() <= 0.0 {
        return;
    }
    for (drift, mut tile) in &mut tiles {
        tile.translation.y = drift.height + 0.19 * (drift.phase + time.elapsed_secs() * 0.55).sin();
        tile.rotate_y(0.14 * time.delta_secs());
    }
}

/// Resizes the camera-aligned backdrop to fill the viewport frustum.
pub fn fit_sky(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<&Projection, With<Camera>>,
    mut backdrop: Query<&mut Transform, With<SkyBackdrop>>,
) {
    let (Ok(window), Ok(projection)) = (windows.single(), cameras.single()) else {
        return;
    };
    let size = window.resolution.size();
    if size.min_element() <= 0.0 {
        return;
    }
    let Projection::Perspective(lens) = projection else {
        return;
    };
    let aspect = size.x / size.y;
    for mut t in &mut backdrop {
        let e = view_half_extent(BACKDROP_DEPTH, lens.fov, aspect);
        t.scale = Vec3::new(e.x, e.y, 1.0);
    }
}
