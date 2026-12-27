use glam::{Mat3, Mat4, Vec3};

use crate::types::{MeshData, ModelPart, TextureData, TextureFormat, Vertex};

pub fn load_gltf(path: &str) -> Vec<ModelPart> {
    let (document, buffers, images) = gltf::import(path).expect("Failed to load glTF/GLB");
    let mut parts = Vec::new();

    for scene in document.scenes() {
        for node in scene.nodes() {
            visit_node(&node, Mat4::IDENTITY, &buffers, &images, &mut parts);
        }
    }

    parts
}

fn visit_node(
    node: &gltf::Node,
    parent_transform: Mat4,
    buffers: &[gltf::buffer::Data],
    images: &[gltf::image::Data],
    parts: &mut Vec<ModelPart>,
) {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_transform * local;
    let normal_mat = Mat3::from_mat4(world).inverse().transpose();

    if let Some(mesh) = node.mesh() {
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));

            let positions: Vec<[f32; 3]> = reader
                .read_positions()
                .expect("glTF primitive missing positions")
                .collect();

            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|iter| iter.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);

            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);

            let vertices: Vec<Vertex> = (0..positions.len())
                .map(|i| {
                    let pos = world.transform_point3(Vec3::from(positions[i]));
                    let normal = (normal_mat * Vec3::from(normals[i])).normalize_or_zero();
                    Vertex {
                        pos: pos.to_array(),
                        normal: normal.to_array(),
                        uv: uvs[i],
                    }
                })
                .collect();

            let indices: Vec<u32> = reader
                .read_indices()
                .map(|idx| idx.into_u32().collect())
                .unwrap_or_else(|| (0..vertices.len() as u32).collect());

            let base_color = primitive
                .material()
                .pbr_metallic_roughness()
                .base_color_texture()
                .map(|info| {
                    let img = &images[info.texture().source().index()];
                    let rgba = match img.format {
                        gltf::image::Format::R8G8B8A8 => img.pixels.clone(),
                        gltf::image::Format::R8G8B8 => img
                            .pixels
                            .chunks_exact(3)
                            .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
                            .collect(),
                        other => panic!("Unsupported glTF image format: {other:?}"),
                    };

                    TextureData {
                        width: img.width,
                        height: img.height,
                        mip_levels: vec![(0, img.width, img.height)],
                        format: TextureFormat::Rgba8Srgb,
                        bytes: rgba,
                    }
                });

            parts.push(ModelPart {
                mesh: MeshData { vertices, indices },
                base_color,
            });
        }
    }

    for child in node.children() {
        visit_node(&child, world, buffers, images, parts);
    }
}
