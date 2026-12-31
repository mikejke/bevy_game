//! Smooth, indexed pets. Sculpt in a single bind space (+Z forward, soles at Y=0),
//! then put each rigid batch under its anatomical pivot.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

#[derive(Component, Clone, Copy)]
pub(super) enum Pet {
    Cat,
    Dog,
}
#[derive(Component, Clone, Copy)]
pub(super) enum Joint {
    Head,
    Arm(i8),
    Leg(i8),
    Tail,
}

/// Paw samples relative to the hip, kept on the CPU for floor contact.
#[derive(Component)]
pub(super) struct Sole(Vec<Vec3>);

impl Sole {
    pub(super) fn lowest(&self, hip: &Transform, visual: &Transform) -> f32 {
        // Project after local crouch scaling and then body rotation.
        let up = (visual.rotation.inverse() * Vec3::Y) * visual.scale;
        let local_up = hip.rotation.inverse() * up;
        up.dot(hip.translation)
            + self
                .0
                .iter()
                .map(|p| local_up.dot(*p))
                .fold(f32::INFINITY, f32::min)
    }
}

type Paint = [f32; 3];
const GINGER: Paint = [1.0, 0.51, 0.115];
const STRIPE: Paint = [0.76, 0.265, 0.058];
const CREAM: Paint = [1.0, 0.84, 0.54];
const WHITE: Paint = [0.95, 0.86, 0.69];
const BROWN: Paint = [0.41, 0.202, 0.091];
const INK: Paint = [0.016, 0.012, 0.015];
const PINK: Paint = [0.92, 0.34, 0.29];
const COCOA: Paint = [0.105, 0.048, 0.031];

#[derive(Default)]
struct Sculpt {
    positions: Vec<[f32; 3]>,
    indices: Vec<u16>,
    colors: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    seam: Vec<(usize, usize)>,
}

impl Sculpt {
    fn vertex(&mut self, p: Vec3, [r, g, b]: Paint) -> u16 {
        let index = u16::try_from(self.positions.len()).expect("pet part exceeds 16-bit indices");
        self.positions.push(p.to_array());
        self.colors.push([r, g, b, 1.0]);
        // White margin of the atlas leaves solid vertex colors unchanged.
        self.uvs.push([0.5, 0.99]);
        index
    }

    // One vertex per ring sample, including just one at each pole. Keep
    // separate surfaces independent so their normals never bleed together.
    fn surface(
        &mut self,
        sections: impl IntoIterator<Item = (Vec3, Vec3, Vec3, Paint)>,
        sides: u16,
    ) {
        let mut previous = None;
        for (center, u, v, color) in sections {
            let count = if u == Vec3::ZERO { 1 } else { sides };
            let start = self.vertex(center + u, color);
            for i in 1..count {
                let (sin, cos) = (std::f32::consts::TAU * i as f32 / sides as f32).sin_cos();
                self.vertex(center + u * cos + v * sin, color);
            }
            if let Some((base, width)) = previous {
                for i in 0..sides {
                    let a = base + i % width;
                    let b = base + (i + 1) % width;
                    let c = start + i % count;
                    let d = start + (i + 1) % count;
                    if a != b {
                        self.indices.extend([a, b, c]);
                    }
                    if c != d {
                        self.indices.extend([b, d, c]);
                    }
                }
            }
            previous = Some((start, count));
        }
    }

    fn rings(&mut self, sections: &[(Vec3, f32, f32)], sides: u16, color: Paint) {
        self.surface(
            sections
                .iter()
                .map(|&(p, x, z)| (p, Vec3::Z * z, Vec3::X * x, color)),
            sides,
        );
    }

    // The torso and head use the same cylindrical coat coordinates.
    // Split just the column down the back so U can run from 0 to 1.
    fn coat(sections: &[(Vec3, f32, f32)]) -> Self {
        const SIDES: usize = 24;
        let mut m = Self::default();
        m.surface(
            sections
                .iter()
                .map(|&(p, x, z)| (p, -Vec3::Z * z, -Vec3::X * x, [1.; 3])),
            SIDES as u16,
        );
        let end = m.positions.len() - 1;
        for i in 0..=end {
            let u = if i == 0 || i == end {
                0.5
            } else {
                ((i - 1) % SIDES) as f32 / SIDES as f32
            };
            m.uvs[i] = [u, 1.0 - m.positions[i][1] / COAT_HEIGHT];
        }
        let start = m.positions.len();
        for i in (1..end).step_by(SIDES) {
            let duplicate = m.vertex(m.positions[i].into(), [1.; 3]) as usize;
            m.uvs[duplicate] = [1., m.uvs[i][1]];
            m.seam.push((i, duplicate));
        }
        for tri in m.indices.as_chunks_mut::<3>().0 {
            if tri.iter().any(|&i| m.uvs[i as usize][0] > 0.9) {
                for index in tri {
                    let i = *index as usize;
                    if m.uvs[i][0] == 0.0 {
                        *index = (start + (i - 1) / SIDES) as u16;
                    }
                }
            }
        }
        m
    }

    fn oval(&mut self, center: Vec3, size: Vec3, color: Paint) {
        // Spend the triangles on the silhouette, less on tiny raised details.
        let (sides, steps) = if size.max_element() < 0.02 {
            (8, 4)
        } else if size.min_element() < 0.05 {
            (10, 6)
        } else {
            (12, 8)
        };
        self.surface(
            (0..=steps).map(|i| {
                let angle = std::f32::consts::PI * (i as f32 / steps as f32 - 0.5);
                let r = if i == 0 || i == steps {
                    0.0
                } else {
                    angle.cos()
                };
                (
                    center + Vec3::Y * size.y * angle.sin(),
                    Vec3::Z * size.z * r,
                    Vec3::X * size.x * r,
                    color,
                )
            }),
            sides,
        );
    }

    fn stroke(&mut self, a: Vec3, b: Vec3, radius: f32, color: Paint) {
        let axis = (b - a).normalize();
        let (u, v) = axis.any_orthonormal_pair();
        self.surface(
            [
                (a - axis * radius, 0.),
                (a, radius),
                (b, radius),
                (b + axis * radius, 0.),
            ]
            .map(|(p, r)| (p, u * r, v * r, color)),
            6,
        );
    }

    fn mesh(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U16(self.indices))
        .with_computed_area_weighted_normals();
        if let Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
        {
            for (a, b) in self.seam {
                let n = (Vec3::from(normals[a]) + Vec3::from(normals[b]))
                    .normalize()
                    .to_array();
                normals[a] = n;
                normals[b] = n;
            }
        }
        mesh
    }
}

const COAT_HEIGHT: f32 = 1.4;

// The coat is baked once at setup. Angles start at the nose and wrap at
// the spine. The same pixels are embedded in the exported GLB.
fn coat_image(cat: bool) -> Image {
    const WIDTH: u32 = 512;
    const HEIGHT: u32 = 256;
    let swatch = |[r, g, b]: Paint| Srgba::from(LinearRgba::rgb(r, g, b)).to_u8_array();
    let fur = swatch(if cat { GINGER } else { WHITE });
    let mark = swatch(if cat { STRIPE } else { BROWN });
    let belly = swatch(CREAM);
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for row in 0..HEIGHT {
        let y = COAT_HEIGHT * (1. - (row as f32 + 0.5) / HEIGHT as f32);
        for col in 0..WIDTH {
            // Both edge columns sample the same meridian for clamped and tiled samplers.
            let a = (col as f32 / (WIDTH - 1) as f32 - 0.5) * std::f32::consts::TAU;
            let x = a.abs();
            let oval = |dx: f32, dy: f32, w: f32, h: f32| (dx / w).powi(2) + (dy / h).powi(2) <= 1.;
            let color = if y < 0.08 {
                [255; 4]
            } else if cat {
                // Thin curved cheek and flank stripes, plus three forehead marks.
                let side = x - 1.6;
                let flank = y - 0.06 * side + 0.07 * side * side;
                let cheek = y - 0.042 * side;
                if oval(x, y - 0.50, 0.55, 0.246) {
                    belly
                } else if oval(side, flank - 0.46, 0.59, 0.027)
                    || oval(side, flank - 0.59, 0.69, 0.029)
                    || oval(side, cheek - 0.895, 0.52, 0.019)
                    || oval(side, cheek - 0.973, 0.58, 0.021)
                    || oval(x, y - 1.252, 0.13, 0.063)
                    || oval(x - 0.42, y - 1.228, 0.12, 0.063)
                {
                    mark
                } else {
                    fur
                }
            } else {
                let back = (a + 0.32).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                if oval(a + 0.47 + 0.6 * (y - 1.02), y - 1.024, 0.36, 0.129)
                    || oval(a + 1.23, y - 0.476, 0.38, 0.133)
                    || oval(back, y - 0.565 + 0.07 * back, 0.57, 0.157)
                {
                    mark
                } else {
                    fur
                }
            };
            pixels.extend_from_slice(&color);
        }
    }
    Image::new(
        Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn torso() -> Sculpt {
    Sculpt::coat(&[
        (Vec3::Y * 0.155, 0.000, 0.000),
        (Vec3::Y * 0.163, 0.112, 0.100),
        (Vec3::Y * 0.190, 0.210, 0.180),
        (Vec3::Y * 0.230, 0.282, 0.242),
        (Vec3::Y * 0.281, 0.337, 0.289),
        (Vec3::Y * 0.349, 0.378, 0.330),
        (Vec3::Y * 0.428, 0.401, 0.351),
        (Vec3::Y * 0.515, 0.409, 0.359),
        (Vec3::Y * 0.610, 0.404, 0.354),
        (Vec3::Y * 0.705, 0.388, 0.340),
        (Vec3::Y * 0.770, 0.377, 0.330),
        (Vec3::Y * 0.805, 0.375, 0.328),
        (Vec3::Y * 0.870, 0.373, 0.326),
        (Vec3::Y * 0.895, 0.368, 0.321),
        (Vec3::Y * 0.955, 0.000, 0.000),
    ])
}

fn head(cat: bool, fur: Paint) -> Sculpt {
    let p = Vec3::new;
    let mut m = Sculpt::coat(&[
        (Vec3::Y * 0.730, 0.000, 0.000),
        (Vec3::Y * 0.773, 0.365, 0.319),
        (Vec3::Y * 0.795, 0.373, 0.326),
        (Vec3::Y * 0.850, 0.375, 0.328),
        (Vec3::Y * 0.891, 0.377, 0.330),
        (Vec3::Y * 0.953, 0.381, 0.337),
        (Vec3::Y * 1.017, 0.376, 0.333),
        (Vec3::Y * 1.077, 0.361, 0.320),
        (Vec3::Y * 1.137, 0.334, 0.296),
        (Vec3::Y * 1.190, 0.297, 0.261),
        (Vec3::Y * 1.240, 0.247, 0.218),
        (Vec3::Y * 1.280, 0.190, 0.167),
        (Vec3::Y * 1.307, 0.125, 0.110),
        (Vec3::Y * 1.323, 0.063, 0.056),
        (Vec3::Y * 1.328, 0.000, 0.000),
    ]);
    m.oval(
        p(0.0, 0.916, 0.313),
        p(0.145, 0.098, 0.075),
        if cat { CREAM } else { [1.0, 0.93, 0.79] },
    );
    for s in [-1.0, 1.0] {
        if cat {
            m.rings(
                &[
                    (p(s * 0.215, 1.09, 0.012), 0., 0.),
                    (p(s * 0.226, 1.151, 0.012), 0.108, 0.088),
                    (p(s * 0.237, 1.207, 0.014), 0.117, 0.093),
                    (p(s * 0.254, 1.263, 0.019), 0.099, 0.082),
                    (p(s * 0.279, 1.323, 0.022), 0.067, 0.063),
                    (p(s * 0.295, 1.364, 0.022), 0.042, 0.041),
                    (p(s * 0.301, 1.383, 0.022), 0.026, 0.026),
                    (p(s * 0.303, 1.392, 0.022), 0., 0.),
                ],
                16,
                fur,
            );
            m.rings(
                &[
                    (p(s * 0.258, 1.194, 0.084), 0., 0.),
                    (p(s * 0.263, 1.220, 0.089), 0.068, 0.023),
                    (p(s * 0.277, 1.265, 0.089), 0.049, 0.019),
                    (p(s * 0.296, 1.319, 0.076), 0.022, 0.014),
                    (p(s * 0.301, 1.336, 0.074), 0., 0.),
                ],
                12,
                PINK,
            );
            for dy in [-0.021, 0.018] {
                m.stroke(
                    p(s * 0.166, 0.926 + dy, 0.311),
                    p(s * 0.273, 0.922 + dy * 1.8, 0.249),
                    0.0055,
                    BROWN,
                );
            }
        } else {
            m.rings(
                &[
                    (p(s * 0.424, 1.007, 0.087), 0.0, 0.0),
                    (p(s * 0.424, 1.019, 0.087), 0.038, 0.043),
                    (p(s * 0.421, 1.052, 0.087), 0.062, 0.075),
                    (p(s * 0.411, 1.092, 0.08), 0.071, 0.092),
                    (p(s * 0.389, 1.144, 0.065), 0.068, 0.094),
                    (p(s * 0.321, 1.236, 0.044), 0.079, 0.091),
                    (p(s * 0.247, 1.294, 0.024), 0.085, 0.074),
                    (p(s * 0.234, 1.309, 0.024), 0.0, 0.0),
                ],
                14,
                BROWN,
            );
        }
        m.oval(p(s * 0.152, 1.018, 0.312), p(0.037, 0.045, 0.032), INK);
        m.oval(
            p(s * 0.152 - 0.009, 1.032, 0.341),
            Vec3::splat(0.008),
            [1.0; 3],
        );
        let a = p(0.0, 0.914, 0.389);
        let b = p(s * 0.031, 0.894, 0.387);
        let c = p(s * 0.059, 0.897, 0.381);
        m.stroke(a, b, 0.006, COCOA);
        m.stroke(b, c, 0.006, COCOA);
        m.stroke(c, p(s * 0.074, 0.914, 0.377), 0.006, COCOA);
    }
    m.stroke(p(0.0, 0.914, 0.39), p(0.0, 0.951, 0.389), 0.006, COCOA);
    m.oval(
        p(0.0, 0.953, 0.39),
        p(0.043, 0.026, 0.023),
        if cat { PINK } else { COCOA },
    );
    m
}

pub(super) fn spawn(
    commands: &mut Commands,
    visual: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    for pet in [Pet::Cat, Pet::Dog] {
        let cat = matches!(pet, Pet::Cat);
        let fur = if cat { GINGER } else { WHITE };
        let material = materials.add(StandardMaterial {
            base_color_texture: Some(images.add(coat_image(cat))),
            perceptual_roughness: 0.86,
            ..default()
        });
        let root = commands
            .spawn((
                pet,
                Transform::IDENTITY,
                if cat {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                ChildOf(visual),
            ))
            .id();
        let mut attach = |joint: Option<Joint>, pivot: Vec3, sculpt: Sculpt| {
            let parent = match joint {
                Some(joint) => commands
                    .spawn((
                        joint,
                        Transform::from_translation(pivot),
                        Visibility::Inherited,
                        ChildOf(root),
                    ))
                    .id(),
                None => root,
            };
            if matches!(joint, Some(Joint::Leg(_))) {
                let samples = sculpt
                    .positions
                    .iter()
                    .map(|&p| Vec3::from(p))
                    .filter(|p| p.y <= 0.12)
                    .map(|p| p - pivot)
                    .collect();
                commands.entity(parent).insert(Sole(samples));
            }
            commands.spawn((
                Mesh3d(meshes.add(sculpt.mesh())),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(-pivot),
                ChildOf(parent),
            ));
        };
        attach(None, Vec3::ZERO, torso());
        attach(Some(Joint::Head), Vec3::Y * 0.85, head(cat, fur));
        for side in [-1, 1] {
            let s = side as f32;
            let shoulder = Vec3::new(s * 0.344, 0.754, 0.0);
            let mut arm = Sculpt::default();
            arm.rings(
                &[
                    (Vec3::new(s * 0.487, 0.423, 0.049), 0.0, 0.0),
                    (Vec3::new(s * 0.487, 0.435, 0.049), 0.039, 0.044),
                    (Vec3::new(s * 0.49, 0.46, 0.049), 0.061, 0.070),
                    (Vec3::new(s * 0.483, 0.502, 0.043), 0.072, 0.083),
                    (Vec3::new(s * 0.465, 0.56, 0.03), 0.078, 0.088),
                    (Vec3::new(s * 0.397, 0.713, 0.0), 0.086, 0.102),
                    (Vec3::new(s * 0.342, 0.786, 0.0), 0.07, 0.082),
                    (Vec3::new(s * 0.323, 0.81, 0.0), 0.0, 0.0),
                ],
                12,
                fur,
            );
            attach(Some(Joint::Arm(side)), shoulder, arm);
            let hip = Vec3::new(s * 0.18, 0.26, 0.0);
            let mut leg = Sculpt::default();
            // One continuous paw. The lower rings sweep forward into the
            // toes, then roll underneath to a small flat contact patch.
            let center = |y, z| Vec3::new(hip.x, y, z);
            leg.rings(
                &[
                    (center(0.0, 0.036), 0., 0.),
                    (center(0.0, 0.036), 0.063, 0.080),
                    (center(0.009, 0.036), 0.086, 0.108),
                    (center(0.027, 0.036), 0.100, 0.126),
                    (center(0.052, 0.034), 0.105, 0.135),
                    (center(0.077, 0.027), 0.104, 0.131),
                    (center(0.102, 0.015), 0.100, 0.119),
                    (center(0.135, 0.004), 0.099, 0.109),
                    (center(0.187, 0.), 0.104, 0.110),
                    (center(0.245, 0.), 0.105, 0.106),
                    (center(0.309, 0.), 0.081, 0.082),
                    (center(0.350, 0.), 0., 0.),
                ],
                12,
                fur,
            );
            attach(Some(Joint::Leg(side)), hip, leg);
        }
        let mut tail = Sculpt::default();
        let p = Vec3::new;
        let path = if cat {
            [
                (p(0.077, 0.367, -0.253), 0., GINGER),
                (p(0.113, 0.357, -0.321), 0.054, GINGER),
                (p(0.18, 0.35, -0.43), 0.055, GINGER),
                (p(0.22, 0.352, -0.464), 0.055, STRIPE),
                (p(0.288, 0.367, -0.498), 0.055, STRIPE),
                (p(0.346, 0.39, -0.518), 0.055, GINGER),
                (p(0.39, 0.424, -0.532), 0.055, GINGER),
                (p(0.428, 0.467, -0.54), 0.055, GINGER),
                (p(0.45, 0.51, -0.54), 0.055, STRIPE),
                (p(0.462, 0.642, -0.54), 0.055, STRIPE),
                (p(0.462, 0.670, -0.54), 0.048, STRIPE),
                (p(0.462, 0.690, -0.54), 0.028, STRIPE),
                (p(0.462, 0.697, -0.54), 0., STRIPE),
            ]
        } else {
            // Beagle-like brush, set high with a tapered white tip.
            [
                (p(0., 0.435, -0.275), 0., BROWN),
                (p(0., 0.447, -0.335), 0.072, BROWN),
                (p(0., 0.465, -0.398), 0.070, BROWN),
                (p(0., 0.494, -0.458), 0.066, BROWN),
                (p(0., 0.535, -0.516), 0.061, BROWN),
                (p(0., 0.585, -0.564), 0.056, BROWN),
                (p(0., 0.643, -0.602), 0.051, BROWN),
                (p(0., 0.702, -0.629), 0.046, BROWN),
                (p(0., 0.718, -0.635), 0.045, WHITE),
                (p(0., 0.774, -0.651), 0.041, WHITE),
                (p(0., 0.827, -0.662), 0.035, WHITE),
                (p(0., 0.854, -0.666), 0.024, WHITE),
                (p(0., 0.866, -0.668), 0., WHITE),
            ]
        };
        let base = path[0].0;
        tail.surface(
            path.iter().enumerate().map(|(i, &(p, r, color))| {
                let axis =
                    (path[(i + 1).min(path.len() - 1)].0 - path[i.saturating_sub(1)].0).normalize();
                let u = axis.cross(Vec3::new(1., -1., 0.)).normalize();
                (p, u * r, axis.cross(u) * r, color)
            }),
            12,
        );
        attach(Some(Joint::Tail), base, tail);
    }
}
