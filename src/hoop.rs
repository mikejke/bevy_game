//! Toy court hoop. The solid frame and the moving net share a matte
//! vertex-color material. Geometry is authored in court units.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::{BeanVisual, Player, ball::Ball, shot::Score};
use std::f32::consts::{FRAC_PI_2, TAU};
mod cloth;

/// Rim centre (plane of the ring).
pub(super) const RIM: Vec3 = Vec3::new(-0.32, 1.85, -1.60);
pub(super) const RADIUS: f32 = 0.49;
pub(super) const TUBE: f32 = 0.036;
/// Front surface of the backboard.
pub(super) const BOARD_Z: f32 = -2.26;
pub(super) const BOARD_HALF: Vec2 = Vec2::new(0.85, 0.49);
pub(super) const BOARD_Y: f32 = 2.09;

/// Only the cord vertices move. The frame, material and net pivot stay fixed.
#[derive(Component, Default)]
pub(super) struct Net(Box<cloth::Cloth>);

const BOARD_THICKNESS: f32 = 0.07;
pub(super) const POLE_BASE: Vec3 = Vec3::new(RIM.x, 0.0, BOARD_Z - BOARD_THICKNESS - 0.18);
const NET_STRANDS: usize = 14;
const NET_DROP: f32 = 0.50;
const NET_BOTTOM: f32 = 0.31;
const CORD: f32 = 0.011;
const RADII: [f32; 7] = [RADIUS, 0.457, 0.413, 0.369, 0.332, 0.312, NET_BOTTOM];

const BOARD: Srgba = Srgba::rgb(0.39, 0.63, 0.82);
const EDGE: Srgba = Srgba::rgb(0.255, 0.44, 0.65);
const POST: Srgba = Srgba::rgb(0.235, 0.335, 0.48);
const CREAM: Srgba = Srgba::rgb(1.0, 0.955, 0.855);
const CORAL: Srgba = Srgba::rgb(0.93, 0.235, 0.165);

#[derive(Default)]
struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u16>,
}

impl MeshBuilder {
    fn next(&self) -> u16 {
        u16::try_from(self.positions.len()).expect("hoop mesh exceeds u16 indices")
    }

    fn vertex(&mut self, p: Vec3, n: Vec3, color: Srgba) -> u16 {
        let i = self.next();
        self.positions.push(p.to_array());
        self.normals.push(n.to_array());
        self.colors.push(LinearRgba::from(color).to_f32_array());
        i
    }

    // Join two equal, counterclockwise contours, closing the last edge.
    fn strip(&mut self, a: u16, b: u16, count: u16) {
        for i in 0..count {
            let j = (i + 1) % count;
            self.indices
                .extend([a + i, a + j, b + i, a + j, b + j, b + i]);
        }
    }

    fn cap(&mut self, center: u16, start: u16, count: u16, reverse: bool) {
        for i in 0..count {
            let a = start + i;
            let b = start + (i + 1) % count;
            self.indices.extend(if reverse {
                [center, b, a]
            } else {
                [center, a, b]
            });
        }
    }

    // Open ends terminate inside the rim, lower binding or mounting plate.
    fn tube(&mut self, path: &[Vec3], radius: f32, sides: u16, closed: bool, color: Srgba) {
        let first = self.next();
        Self::tube_surface(path, radius, sides, closed, |p, n| {
            self.vertex(p, n, color);
        });
        for i in 1..path.len() as u16 {
            let start = first + i * sides;
            self.strip(start - sides, start, sides);
        }
        if closed {
            self.strip(self.next() - sides, first, sides);
        }
    }

    fn tube_surface(
        path: &[Vec3],
        radius: f32,
        sides: u16,
        closed: bool,
        mut emit: impl FnMut(Vec3, Vec3),
    ) {
        let mut up = Vec3::Y;
        let n = path.len();
        for (i, &point) in path.iter().enumerate() {
            let prev = if closed {
                (i + n - 1) % n
            } else {
                i.saturating_sub(1)
            };
            let next = if closed {
                (i + 1) % n
            } else {
                (i + 1).min(n - 1)
            };
            let axis = (path[next] - path[prev]).normalize_or(Vec3::Y);
            let right = up.cross(axis).normalize_or(Vec3::X);
            up = axis.cross(right);
            for j in 0..sides {
                let (sin, cos) = (TAU * j as f32 / sides as f32).sin_cos();
                let normal = cos * right + sin * up;
                emit(point + radius * normal, normal);
            }
        }
    }

    fn ring(
        &mut self,
        center: Vec3,
        radius: f32,
        tube: f32,
        steps: usize,
        sides: u16,
        color: Srgba,
    ) {
        let points: Vec<_> = (0..steps)
            .map(|i| {
                let (sin, cos) = (TAU * i as f32 / steps as f32).sin_cos();
                center + radius * Vec3::new(cos, 0., sin)
            })
            .collect();
        self.tube(&points, tube, sides, true, color);
    }

    // Rounded outlines share the same sampling for face, edge bevel and ink.
    fn outline(&mut self, center: Vec3, half: Vec2, radius: f32, tilt: f32, color: Srgba) -> u16 {
        let first = self.next();
        let corner = half - Vec2::splat(radius);
        for (q, sign) in [
            Vec2::ONE,
            Vec2::new(-1., 1.),
            Vec2::NEG_ONE,
            Vec2::new(1., -1.),
        ]
        .into_iter()
        .enumerate()
        {
            for j in 0..=4 {
                let (sin, cos) = ((q as f32 + j as f32 / 4.) * FRAC_PI_2).sin_cos();
                let out = Vec2::new(cos, sin);
                let normal = out.extend(0.) * tilt.sin() + Vec3::Z * tilt.cos();
                self.vertex(
                    center + (sign * corner + out * radius).extend(0.),
                    normal,
                    color,
                );
            }
        }
        first
    }

    fn slab(
        &mut self,
        face: Vec3,
        half: Vec2,
        depth: f32,
        radius: f32,
        bevel: f32,
        colors: [Srgba; 2],
    ) {
        let [front, edge] = colors;
        let rear = face - Vec3::Z * depth;
        let a = self.outline(
            rear,
            half - Vec2::splat(bevel),
            radius - bevel,
            2. * FRAC_PI_2,
            edge,
        );
        let b = self.outline(rear + Vec3::Z * bevel, half, radius, FRAC_PI_2, edge);
        let c = self.outline(face - Vec3::Z * bevel, half, radius, FRAC_PI_2, edge);
        let d = self.outline(face, half - Vec2::splat(bevel), radius - bevel, 0., front);
        self.strip(a, b, 20);
        self.strip(b, c, 20);
        self.strip(c, d, 20);
        let back = self.vertex(rear, -Vec3::Z, edge);
        let top = self.vertex(face, Vec3::Z, front);
        self.cap(back, a, 20, true);
        self.cap(top, d, 20, false);
    }

    fn trim(&mut self, center: Vec3, half: Vec2, radius: f32, width: f32) {
        let outer = self.outline(center, half, radius, 0., CREAM);
        let inner = self.outline(center, half - Vec2::splat(width), radius - width, 0., CREAM);
        self.strip(outer, inner, 20);
    }

    fn paw(&mut self, center: Vec3, angle: f32) {
        let turn = Mat2::from_angle(angle);
        let mut pad = |x, y, rx, ry, tilt| {
            let offset = Vec2::new(x, y);
            let start = self.next();
            for i in 0..10 {
                let (sin, cos) = (TAU * i as f32 / 10.).sin_cos();
                let p = offset + Mat2::from_angle(tilt) * Vec2::new(rx * cos, ry * sin);
                self.vertex(center + (turn * p).extend(0.), Vec3::Z, CREAM);
            }
            for i in 1..9 {
                self.indices.extend([start, start + i, start + i + 1]);
            }
        };
        pad(0., -0.045, 0.085, 0.063, 0.);
        for side in [-1., 1.] {
            pad(side * 0.095, 0.025, 0.028, 0.040, -side * 0.48);
            pad(side * 0.035, 0.074, 0.030, 0.044, -side * 0.15);
        }
    }

    fn finish(mut self, origin: Vec3) -> Mesh {
        for p in &mut self.positions {
            *p = (Vec3::from(*p) - origin).to_array();
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U16(self.indices))
    }
}

fn support(frame: &mut MeshBuilder) {
    // Turned foot, short contrasting collar, slim upright and rounded cap.
    let profile = [
        (0., 0.138, POST),
        (0.023, 0.158, POST),
        (0.20, 0.158, POST),
        (0.238, 0.151, EDGE),
        (0.257, 0.124, EDGE),
        (0.263, 0.094, POST),
        (0.31, 0.090, POST),
        (0.314, 0.090, CREAM),
        (0.342, 0.090, CREAM),
        (0.346, 0.090, POST),
        (0.41, 0.078, POST),
        (BOARD_Y + 0.07, 0.078, POST),
        (BOARD_Y + 0.112, 0.064, POST),
        (BOARD_Y + 0.137, 0.037, POST),
    ];
    let first = frame.next();
    for (i, &(height, r, color)) in profile.iter().enumerate() {
        let (y0, r0, _) = profile[i.saturating_sub(1)];
        let (y1, r1, _) = profile[(i + 1).min(profile.len() - 1)];
        let start = frame.next();
        for j in 0..12 {
            let (sin, cos) = (TAU * j as f32 / 12.).sin_cos();
            let out = Vec3::new(sin, 0., cos);
            frame.vertex(
                POLE_BASE.with_y(height) + r * out,
                ((y1 - y0) * out + (r0 - r1) * Vec3::Y).normalize(),
                color,
            );
        }
        if i != 0 {
            frame.strip(start - 12, start, 12);
        }
    }
    let last = frame.next() - 12;
    let foot = frame.vertex(POLE_BASE, -Vec3::Y, POST);
    let cap = frame.vertex(POLE_BASE.with_y(BOARD_Y + 0.146), Vec3::Y, POST);
    frame.cap(foot, first, 12, true);
    frame.cap(cap, last, 12, false);
    let pivot = POLE_BASE.with_y(BOARD_Y - 0.025);
    frame.tube(
        &[pivot, pivot.with_z(BOARD_Z - BOARD_THICKNESS + 0.01)],
        0.07,
        12,
        false,
        POST,
    );
}

fn frame_mesh() -> Mesh {
    let mut frame = MeshBuilder::default();
    let face = Vec3::new(RIM.x, BOARD_Y, BOARD_Z);
    frame.slab(
        face,
        BOARD_HALF,
        BOARD_THICKNESS,
        0.155,
        0.024,
        [BOARD, EDGE],
    );
    let ink = face + Vec3::Z * 0.002;
    frame.trim(ink, BOARD_HALF - Vec2::splat(0.052), 0.108, 0.035);
    frame.trim(
        ink.with_y(RIM.y + 0.211),
        Vec2::new(0.316, 0.232),
        0.074,
        0.038,
    );
    for side in [-1., 1.] {
        frame.paw(ink + Vec3::X * (side * 0.544), -side * 0.28);
    }
    // A compact mount tucked behind the ring leaves the shooting lane clear.
    frame.slab(
        Vec3::new(RIM.x, RIM.y - 0.035, BOARD_Z + 0.048),
        Vec2::new(0.154, 0.094),
        0.051,
        0.047,
        0.014,
        [CORAL; 2],
    );
    frame.slab(
        Vec3::new(RIM.x, RIM.y - 0.012, RIM.z - RADIUS),
        Vec2::new(0.094, 0.044),
        0.138,
        0.037,
        0.011,
        [CORAL; 2],
    );
    frame.ring(RIM, RADIUS, TUBE, 40, 8, CORAL);
    support(&mut frame);
    frame.finish(POLE_BASE)
}

impl Net {
    // Both diagonals share the same simulated knot at every crossing. Odd
    // rows are staggered half a column; the binding has two samples per knot.
    fn paths(&self, mut tube: impl FnMut(&[Vec3], f32, u16, bool)) {
        for strand in 0..NET_STRANDS {
            for dir in [-1, 1] {
                let path = std::array::from_fn::<_, { RADII.len() }, _>(|row| {
                    let half_col = 2 * strand as i32 + dir * row as i32;
                    let col = half_col.rem_euclid(2 * NET_STRANDS as i32) as usize / 2;
                    let angle = TAU * (half_col as f32 * 0.5) / NET_STRANDS as f32;
                    let (sin, cos) = angle.sin_cos();
                    let t = row as f32 / (RADII.len() - 1) as f32;
                    Vec3::new(RADII[row] * cos, -t * NET_DROP, RADII[row] * sin)
                        + self.0.offset(row, col)
                });
                tube(&path, CORD, 4, false);
            }
        }
        let binding = std::array::from_fn::<_, { NET_STRANDS * 2 }, _>(|i| {
            let (sin, cos) = (TAU * i as f32 / (NET_STRANDS * 2) as f32).sin_cos();
            let offset = |col| self.0.offset(RADII.len() - 1, col % NET_STRANDS);
            let movement = (offset(i / 2) + offset(i.div_ceil(2))) * 0.5;
            Vec3::new(NET_BOTTOM * cos, -NET_DROP, NET_BOTTOM * sin) + movement
        });
        tube(&binding, 0.016, 5, true);
    }

    fn mesh(&self) -> Mesh {
        let mut builder = MeshBuilder::default();
        self.paths(|path, radius, sides, closed| builder.tube(path, radius, sides, closed, CREAM));
        builder.finish(Vec3::ZERO)
    }

    fn deform(&self, mesh: &mut Mesh) {
        use bevy::mesh::VertexAttributeValues::Float32x3;
        let (mut positions, mut normals) = (None, None);
        for (attr, values) in mesh.attributes_mut() {
            if let Float32x3(data) = values {
                if attr.id == Mesh::ATTRIBUTE_POSITION.id {
                    positions = Some(data);
                } else if attr.id == Mesh::ATTRIBUTE_NORMAL.id {
                    normals = Some(data);
                }
            }
        }
        let (positions, normals) = (positions.unwrap(), normals.unwrap());
        let mut index = 0;
        self.paths(|path, radius, sides, closed| {
            let top_end = if closed {
                index
            } else {
                index + sides as usize
            };
            MeshBuilder::tube_surface(path, radius, sides, closed, |p, n| {
                if index >= top_end {
                    positions[index] = p.to_array();
                    normals[index] = n.to_array();
                }
                index += 1;
            });
        });
        debug_assert_eq!(index, positions.len());
    }
}

pub(super) fn animate_net(
    time: Res<Time>,
    mut score: ResMut<Score>,
    player: Single<&Transform, With<Player>>,
    visual: Single<&Transform, With<BeanVisual>>,
    ball: Single<(&Ball, &Transform)>,
    mut net: Single<(&Mesh3d, &mut Net)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let head = player.transform_point(visual.transform_point(Vec3::Y * 1.03)) - RIM;
    let ball_center = if matches!(ball.0, Ball::Respawning(_)) {
        Vec3::splat(100.0)
    } else {
        ball.1.translation - RIM
    };
    if score.pulse > 0.0 {
        score.pulse = (score.pulse - dt / 0.55).max(0.0);
    }
    let stretch = ((1.0 - score.pulse) * 9.0).sin() * score.pulse;
    let (handle, net) = &mut *net;
    if net.0.step(dt, head, ball_center, stretch) {
        net.deform(&mut meshes.get_mut(&handle.0).unwrap());
    }
}

pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let material = materials.add(StandardMaterial {
        perceptual_roughness: 0.68,
        ..default()
    });
    commands.spawn((
        Name::new("HoopFrame"),
        Mesh3d(meshes.add(frame_mesh())),
        MeshMaterial3d(material.clone()),
        Transform::from_translation(POLE_BASE),
    ));
    let net = Net::default();
    commands.spawn((
        Name::new("HoopNet"),
        Mesh3d(meshes.add(net.mesh())),
        net,
        MeshMaterial3d(material),
        Transform::from_translation(RIM),
    ));
}
