//! Procedural studio meshes and palette for the restyled toy platformer.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// Neutral studio backdrop fallback (the sky mesh paints the gradient).
pub const SKY: Srgba = Srgba::rgb(0.88, 0.89, 0.91);
/// Thin rounded white board top.
pub const BOARD_WHITE: Srgba = Srgba::rgb(0.975, 0.98, 0.99);
/// Subtle ice-gray checker tiles alternating with the white board.
pub const TILE_ICE: Srgba = Srgba::rgb(0.87, 0.90, 0.94);
/// Thin light-gray rim between the white board and the charcoal base.
pub const BOARD_EDGE: Srgba = Srgba::rgb(0.86, 0.88, 0.90);
/// Charcoal rounded base slab.
pub const CHARCOAL: Srgba = Srgba::rgb(0.13, 0.14, 0.16);
/// Green status LED on the base front face.
pub const LED_GREEN: Srgba = Srgba::rgb(0.20, 0.78, 0.36);

/// Rounded cuboid centered at the origin with smooth normals and outward
/// counter-clockwise winding.
///
/// Each axis samples the bevel plus a single flat span
/// (`-half, -half + r/3, -half + 2r/3, -flat, flat, ... +half`), then every
/// grid point is projected onto the rounded box so faces stay flat and bevels
/// blend smoothly. No UVs: the materials are untextured.
pub fn rounded_cuboid(half_extents: Vec3, radius: f32) -> Mesh {
    let radius = radius.min(half_extents.min_element());
    let inner = half_extents - Vec3::splat(radius);

    let samples = |a: usize| -> [f32; 8] {
        let half = half_extents[a];
        let r = radius.min(half);
        let flat = half - r;
        [
            -half,
            -half + r / 3.0,
            -half + 2.0 * r / 3.0,
            -flat,
            flat,
            half - 2.0 * r / 3.0,
            half - r / 3.0,
            half,
        ]
    };
    let axis = [samples(0), samples(1), samples(2)];

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // (normal axis, u axis, v axis, sign); u x v == normal for CCW winding.
    let faces = [
        (0usize, 1usize, 2usize, 1.0f32),
        (0usize, 2usize, 1usize, -1.0f32),
        (1usize, 2usize, 0usize, 1.0f32),
        (1usize, 0usize, 2usize, -1.0f32),
        (2usize, 0usize, 1usize, 1.0f32),
        (2usize, 1usize, 0usize, -1.0f32),
    ];

    for (n_axis, u_axis, v_axis, sign) in faces {
        let base = positions.len() as u32;
        for &v in &axis[v_axis] {
            for &u in &axis[u_axis] {
                let mut p = Vec3::ZERO;
                p[u_axis] = u;
                p[v_axis] = v;
                p[n_axis] = sign * half_extents[n_axis];
                let q = p.clamp(-inner, inner);
                let delta = p - q;
                let n = if delta.length_squared() > 1e-12 {
                    delta.normalize()
                } else {
                    let mut n = Vec3::ZERO;
                    n[n_axis] = sign;
                    n
                };
                positions.push((q + radius * n).to_array());
                normals.push(n.to_array());
            }
        }
        for j in 0..7u32 {
            for i in 0..7u32 {
                let a = base + j * 8 + i;
                let b = a + 1;
                let c = a + 8;
                let d = c + 1;
                indices.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Feathered translucent bean shadow on the board plane. Returns a radial
/// vertex-alpha mesh: a smooth Gaussian-like falloff to zero, subtle elongated
/// cast toward `cast_offset` (opposite the key light) and a tighter contact
/// core under the bean. `half` bounds the outer feather footprint.
pub fn bean_shadow_mesh(
    half: Vec2,
    cast_offset: Vec2,
    core_scale: f32,
    core_alpha: f32,
    cast_alpha: f32,
    rings: usize,
    segments: usize,
) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    // Center vertex.
    positions.push([0.0, 0.0, 0.0]);
    colors.push([0.11, 0.12, 0.16, cast_alpha + core_alpha * 0.92]);
    for ring in 1..=rings {
        let radius = ring as f32 / rings as f32;
        for seg in 0..segments {
            let angle = std::f32::consts::TAU * seg as f32 / segments as f32;
            let dir = Vec2::new(angle.cos(), angle.sin());
            // Outer footprint: slightly elongated along the cast direction.
            let along = dir.dot(cast_offset.normalize_or_zero());
            let stretch = 1.0 + 0.18 * along.abs();
            let p = Vec2::new(dir.x * half.x * stretch, dir.y * half.y * stretch) * radius;
            positions.push([p.x, 0.0, p.y]);
            // Gaussian-like falloff of the broad soft cast.
            let cast_falloff = (1.0 - radius * radius).powi(2);
            // Elongated cast lobe shifted opposite the key light.
            let cast_shape = ((p - cast_offset).x / (half.x * 1.05)).powi(2)
                + ((p - cast_offset).y / (half.y * 1.05)).powi(2);
            let cast = cast_alpha * (0.25 * cast_falloff + 0.75 * (-cast_shape * 3.2).exp());
            // Tight contact core: a small soft ellipse directly under the body.
            let core_shape =
                (p.x / (half.x * core_scale)).powi(2) + (p.y / (half.y * core_scale)).powi(2);
            let core = core_alpha * (-core_shape * 2.4).exp();
            // Edge feather: fade the whole footprint to zero at the rim.
            let rim = ((1.0 - radius) * 3.0).clamp(0.0, 1.0);
            let rim = rim * rim * (3.0 - 2.0 * rim);
            let alpha = ((core + cast) * rim).min(0.92);
            colors.push([0.11, 0.12, 0.16, alpha]);
        }
    }
    let seg_u = segments as u32;
    for seg in 0..seg_u {
        let next = (seg + 1) % seg_u;
        indices.extend_from_slice(&[0, 1 + next, 1 + seg]);
    }
    for ring in 1..rings as u32 {
        let inner = 1 + (ring - 1) * seg_u;
        let outer = 1 + ring * seg_u;
        for seg in 0..seg_u {
            let next = (seg + 1) % seg_u;
            let a = inner + seg;
            let b = inner + next;
            let c = outer + seg;
            let d = outer + next;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}
