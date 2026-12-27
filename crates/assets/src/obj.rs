use crate::{MeshData, Vertex};

pub fn load_obj(path: &str) -> MeshData {
    let (models, _) = tobj::load_obj(
        path,
        &tobj::LoadOptions {
            single_index: true,
            triangulate: true,
            ..Default::default()
        },
    )
    .expect("Failed to load OBJ mesh");

    let mesh = &models[0].mesh;
    let mut vertices = Vec::with_capacity(mesh.indices.len());
    let mut indices = Vec::with_capacity(mesh.indices.len());

    for &idx in &mesh.indices {
        let i = idx as usize;
        vertices.push(Vertex {
            pos: [
                mesh.positions[i * 3],
                mesh.positions[i * 3 + 1],
                mesh.positions[i * 3 + 2],
            ],
            normal: [
                mesh.normals[i * 3],
                mesh.normals[i * 3 + 1],
                mesh.normals[i * 3 + 2],
            ],
            uv: [mesh.texcoords[i * 2], 1.0 - mesh.texcoords[i * 2 + 1]],
        });
        indices.push(indices.len() as u32);
    }

    MeshData { vertices, indices }
}
