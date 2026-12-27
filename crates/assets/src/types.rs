use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

pub struct TextureData {
    pub width: u32,
    pub height: u32,
    pub mip_levels: Vec<(u64, u32, u32)>,
    pub format: TextureFormat,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
pub enum TextureFormat {
    Rgba8Unorm,
    Rgba8Srgb,
    Bc3Unorm,
    Bc3Srgb,
    Bc7Unorm,
    Bc7Srgb,
}

pub struct ModelPart {
    pub mesh: MeshData,
    pub base_color: Option<TextureData>,
}
