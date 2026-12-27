pub mod gltf;
pub mod ktx;
pub mod obj;
pub mod types;

pub use types::{MeshData, TextureData, TextureFormat, Vertex};

use crate::types::ModelPart;
use std::path::Path;

pub fn load_mesh(path: &str) -> MeshData {
    match Path::new(path).extension().and_then(|e| e.to_str()) {
        Some("obj") => obj::load_obj(path),
        other => panic!("Unsupported mesh format: {other:?}"),
    }
}

pub fn load_texture(path: &str) -> TextureData {
    match Path::new(path).extension().and_then(|e| e.to_str()) {
        Some("ktx") => ktx::load_ktx(path),
        other => panic!("Unsupported texture format: {other:?}"),
    }
}

pub fn load_model(path: &str) -> Vec<ModelPart> {
    match Path::new(path).extension().and_then(|e| e.to_str()) {
        Some("glb" | "gltf") => gltf::load_gltf(path),
        other => panic!("Unsupported model format: {other:?}"),
    }
}
