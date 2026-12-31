//! Basketball artwork in sphere space, shared by Bevy and the GLB export.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::Indices,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::f32::consts::{PI, TAU};

const WIDTH: u32 = 256;
const HEIGHT: u32 = WIDTH / 2;
const LEVELS: u32 = 4;

pub(super) fn mesh() -> Mesh {
    let mut mesh = Sphere::new(crate::ball::RADIUS).mesh().uv(36, 18);
    let indices = mesh.remove_indices().unwrap();
    mesh.insert_indices(Indices::U16(
        indices.iter().map(|i| u16::try_from(i).unwrap()).collect(),
    ));
    mesh
}

// A flat four-toe stamp on the broad panel, in the same cream as the hoop trim.
fn paw(p: Vec2) -> f32 {
    let oval = |x, y, w, h, angle| {
        let q = Mat2::from_angle(angle) * (p - Vec2::new(x, y));
        ((q / Vec2::new(w, h)).length() - 1.) * h
    };
    let pad = oval(0., -0.115, 0.194, 0.141, 0.);
    let inner = oval(0.085, 0.170, 0.066, 0.101, 0.14);
    let outer = oval(0.232, 0.045, 0.064, 0.091, 0.50);
    (0.5 - pad.min(inner).min(outer) / 0.030).clamp(0., 1.)
}

fn paint(local: Vec3) -> Vec3 {
    // The local Z axis points out of the badge. Tilt the channel pattern
    // around it so the two curved side panels can be seen at rest.
    let (sin, cos) = 0.47_f32.sin_cos();
    let x = cos * local.z - sin * local.y;
    let z = sin * local.z + cos * local.y;
    let arc = x.abs() - 0.30 - 0.40 * z * z;
    let distance = arc.abs().min(x.abs()).min(z.abs());
    let channel = Vec3::new(67., 36., 30.);
    let orange = if arc > 0. {
        Vec3::new(247., 102., 37.)
    } else {
        Vec3::new(231., 76., 30.)
    };
    // Two bands suggest a rolled edge without adding raised strips of mesh.
    let edge = (1. - (distance - 0.064).abs() / 0.027).max(0.);
    let shade = (1. - distance / 0.06).max(0.);
    let panel = orange * (1. + 0.064 * edge - 0.28 * shade);
    let leather = channel.lerp(panel, ((distance - 0.020) / 0.033).clamp(0., 1.));
    if local.z > 0.92 {
        leather.lerp(
            Vec3::new(255., 244., 218.),
            paw(Vec2::new(local.x.abs(), local.y)),
        )
    } else {
        leather
    }
}

fn texture() -> Image {
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4 * 4 / 3) as usize);
    let center = Vec3::new(-0.278, 0.17, 0.945).normalize();
    let to_panel = Quat::from_rotation_z(0.42) * Quat::from_rotation_arc(center, Vec3::Z);
    let longitude: [_; WIDTH as usize] =
        std::array::from_fn(|x| ((x as f32 + 0.5) / WIDTH as f32 * TAU).sin_cos());
    for y in 0..HEIGHT {
        let lat = (0.5 - (y as f32 + 0.5) / HEIGHT as f32) * PI;
        let (z, radius) = lat.sin_cos();
        for &(sin, cos) in &longitude {
            let rgb = paint(to_panel * Vec3::new(radius * cos, radius * sin, z));
            pixels.extend_from_slice(&[rgb.x as u8, rgb.y as u8, rgb.z as u8, 255]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    // Filter the narrow seams as the ball spins on small screens. RMS
    // approximates linear-light averaging for these opaque sRGB texels.
    let pixels = image.data.as_mut().unwrap();
    for level in 1..LEVELS {
        let width = (WIDTH >> level) as usize;
        let height = (HEIGHT >> level) as usize;
        let stride = width * 8;
        let start = pixels.len() - stride * height * 2;
        for y in 0..height {
            for x in 0..width {
                let top = start + y * 2 * stride + x * 8;
                for i in top..top + 3 {
                    let sq = |k: usize| (pixels[k] as f32).powi(2);
                    let sum = sq(i) + sq(i + 4) + sq(i + stride) + sq(i + stride + 4);
                    pixels.push((sum * 0.25).sqrt().round() as u8);
                }
                pixels.push(255);
            }
        }
    }
    image.texture_descriptor.mip_level_count = LEVELS;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

pub(super) fn material(images: &mut Assets<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(images.add(texture())),
        perceptual_roughness: 0.72,
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ball_surface_matches_collider_and_has_complete_mips() {
        let mesh = mesh();
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        assert!(
            positions
                .iter()
                .all(|&p| (Vec3::from(p).length() - crate::ball::RADIUS).abs() < 1e-6)
        );
        let Some(Indices::U16(indices)) = mesh.indices() else {
            panic!("expected 16-bit indices")
        };
        assert!(indices.len() <= 3750);
        let image = texture();
        let len: u32 = (0..image.texture_descriptor.mip_level_count)
            .map(|level| (WIDTH >> level) * (HEIGHT >> level) * 4)
            .sum();
        assert_eq!(image.data.unwrap().len(), len as usize);
    }
}
