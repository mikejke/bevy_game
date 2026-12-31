//! Feed the same bind-pose meshes used by the game to the offline GLB writer.
use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
#[ignore = "writes assets/models/hoop.glb; run with cargo test --locked export_hoop -- --ignored"]
fn export_hoop() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_systems(
            Startup,
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>| {
                hoop::spawn(&mut commands, &mut meshes, &mut materials);
            },
        );
    app.update();
    let world = app.world_mut();
    let mut query = world.query::<(
        &Name,
        &Transform,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
    )>();
    let mut parts: Vec<_> = query.iter(world).collect();
    parts.sort_by_key(|(name, ..)| name.as_str());
    assert_eq!(parts.len(), 2);
    let mut writer = Command::new("node")
        .arg("tools/export-hoop.mjs")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stream = std::io::BufWriter::new(writer.stdin.take().unwrap());
    for (name, tf, mesh, material) in parts {
        let mesh = world.resource::<Assets<Mesh>>().get(&mesh.0).unwrap();
        let mat = world
            .resource::<Assets<StandardMaterial>>()
            .get(&material.0)
            .unwrap();
        let [r, g, b, a] = mat.base_color.to_linear().to_f32_array();
        // Preserve the net pivot while placing the entire assembly at the pole foot.
        let [tx, ty, tz] = (tf.translation - hoop::POLE_BASE).to_array();
        writeln!(
            stream,
            "part {name} {tx} {ty} {tz} {r} {g} {b} {a} {} {}",
            mat.metallic, mat.perceptual_roughness
        )
        .unwrap();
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
        assert_eq!(positions.len(), normals.len());
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("missing hoop colors")
        };
        assert_eq!(positions.len(), colors.len());
        for ((p, n), [red, green, blue, _]) in positions.iter().zip(normals).zip(colors) {
            let [x, y, z] = (tf.rotation * (tf.scale * Vec3::from(*p))).to_array();
            let [nx, ny, nz] = (tf.rotation * (Vec3::from(*n) / tf.scale))
                .normalize()
                .to_array();
            writeln!(stream, "{x} {y} {z} {nx} {ny} {nz} {red} {green} {blue}").unwrap();
        }
        for i in mesh.indices().unwrap().iter() {
            writeln!(stream, "{i}").unwrap();
        }
    }
    drop(stream);
    assert!(writer.wait().unwrap().success());
}

#[test]
#[ignore = "writes assets/models/cat.glb and dog.glb; run with cargo test --locked export_pets -- --ignored"]
fn export_pets() {
    let mut app = scene_app();
    let world = app.world_mut();
    let mut roots = world.query::<(Entity, &Pet)>();
    for (root, pet) in roots.iter(world) {
        let name = match pet {
            Pet::Cat => "cat",
            Pet::Dog => "dog",
        };
        let mut writer = Command::new("node")
            .args(["tools/export-pet.mjs", name])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stream = std::io::BufWriter::new(writer.stdin.take().unwrap());
        for part in world.get::<Children>(root).unwrap().iter() {
            let (bone, pivot, mesh_entity) = match world.get::<Joint>(part) {
                None => ("Body", Vec3::ZERO, part),
                Some(joint) => {
                    let bone = match joint {
                        Joint::Head => "Head",
                        Joint::Arm(-1) => "Arm.R",
                        Joint::Arm(_) => "Arm.L",
                        Joint::Leg(-1) => "Leg.R",
                        Joint::Leg(_) => "Leg.L",
                        Joint::Tail => "Tail",
                    };
                    (
                        bone,
                        world.get::<Transform>(part).unwrap().translation,
                        world.get::<Children>(part).unwrap()[0],
                    )
                }
            };
            let offset = pivot + world.get::<Transform>(mesh_entity).unwrap().translation;
            let handle = world.get::<Mesh3d>(mesh_entity).unwrap();
            let mesh = world.resource::<Assets<Mesh>>().get(&handle.0).unwrap();
            if bone == "Body" {
                let handle = world
                    .get::<MeshMaterial3d<StandardMaterial>>(mesh_entity)
                    .unwrap();
                let material = world
                    .resource::<Assets<StandardMaterial>>()
                    .get(&handle.0)
                    .unwrap();
                let image = world
                    .resource::<Assets<Image>>()
                    .get(material.base_color_texture.as_ref().unwrap())
                    .unwrap();
                stream.write_all(&image.width().to_le_bytes()).unwrap();
                stream.write_all(&image.height().to_le_bytes()).unwrap();
                stream.write_all(image.data.as_ref().unwrap()).unwrap();
            }
            let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
                mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("missing coat UVs")
            };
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
            let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("missing vertex colors")
            };
            writeln!(stream, "{bone} {} {} {}", pivot.x, pivot.y, pivot.z).unwrap();
            for i in 0..positions.len() {
                let [x, y, z] = (Vec3::from(positions[i]) + offset).to_array();
                let [nx, ny, nz] = normals[i];
                let [r, g, b, _] = colors[i];
                let [u, v] = uvs[i];
                writeln!(stream, "{x} {y} {z} {nx} {ny} {nz} {r} {g} {b} {u} {v}").unwrap();
            }
            for i in mesh.indices().unwrap().iter() {
                writeln!(stream, "{i}").unwrap();
            }
        }
        drop(stream);
        assert!(writer.wait().unwrap().success());
    }
}

#[test]
#[ignore = "writes assets/models/ball.glb; run with cargo test --locked export_ball -- --ignored"]
fn export_ball() {
    let mut app = scene_app();
    let world = app.world_mut();
    let (mesh, mat) = world
        .query_filtered::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>), With<ball::Leather>>()
        .single(world)
        .unwrap();
    let mesh = world.resource::<Assets<Mesh>>().get(&mesh.0).unwrap();
    let mat = world
        .resource::<Assets<StandardMaterial>>()
        .get(&mat.0)
        .unwrap();
    let image = world
        .resource::<Assets<Image>>()
        .get(mat.base_color_texture.as_ref().unwrap())
        .unwrap();
    let mut writer = Command::new("node")
        .arg("tools/export-ball.mjs")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stream = std::io::BufWriter::new(writer.stdin.take().unwrap());
    let indices = mesh.indices().unwrap();
    for size in [
        image.width(),
        image.height(),
        mesh.count_vertices() as u32,
        indices.len() as u32,
    ] {
        stream.write_all(&size.to_le_bytes()).unwrap();
    }
    stream
        .write_all(&mat.perceptual_roughness.to_le_bytes())
        .unwrap();
    // Only the base level goes into the PNG. Viewers generate their own mipmaps.
    stream
        .write_all(&image.data.as_ref().unwrap()[..(image.width() * image.height() * 4) as usize])
        .unwrap();
    for attr in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL] {
        for &v in mesh
            .attribute(attr)
            .unwrap()
            .as_float3()
            .unwrap()
            .iter()
            .flatten()
        {
            stream.write_all(&v.to_le_bytes()).unwrap();
        }
    }
    let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
        mesh.attribute(Mesh::ATTRIBUTE_UV_0)
    else {
        panic!("missing ball UVs")
    };
    for &v in uvs.iter().flatten() {
        assert!((0.0..=1.0).contains(&v));
        stream
            .write_all(&((v * 65535.).round() as u16).to_le_bytes())
            .unwrap();
    }
    for i in indices.iter() {
        stream
            .write_all(&u16::try_from(i).unwrap().to_le_bytes())
            .unwrap();
    }
    drop(stream);
    assert!(writer.wait().unwrap().success());
}
