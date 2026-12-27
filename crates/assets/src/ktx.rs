use crate::{TextureData, TextureFormat};

pub fn load_ktx(path: &str) -> TextureData {
    let bytes = std::fs::read(path).expect("Failed to read KTX texture file");

    const KTX1_MAGIC: [u8; 12] = [
        0xAB, 0x4B, 0x54, 0x58, 0x20, 0x31, 0x31, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
    ];
    assert!(
        bytes.len() >= 64 && bytes[0..12] == KTX1_MAGIC,
        "Invalid KTX1 file"
    );

    let read_u32 = |off: usize| u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
    let gl_internal_format = read_u32(28);
    let width = read_u32(36);
    let height = read_u32(40).max(1);
    let num_mip_levels = read_u32(56).max(1);
    let bytes_of_key_value = read_u32(60) as usize;

    let format = match gl_internal_format {
        0x8058 => TextureFormat::Rgba8Unorm,
        0x8C43 => TextureFormat::Rgba8Srgb,
        0x83F3 => TextureFormat::Bc3Unorm,
        0x8C4F => TextureFormat::Bc3Srgb,
        0x8E8C => TextureFormat::Bc7Unorm,
        0x8E8D => TextureFormat::Bc7Srgb,
        other => panic!("Unsupported KTX1 glInternalFormat: 0x{other:X}"),
    };

    let mut cursor = 64 + bytes_of_key_value;
    let mut data = Vec::new();
    let mut mip_levels = Vec::with_capacity(num_mip_levels as usize);

    for level in 0..num_mip_levels {
        let image_size = read_u32(cursor) as usize;
        cursor += 4;
        let offset = data.len() as u64;
        data.extend_from_slice(&bytes[cursor..cursor + image_size]);
        cursor += image_size;
        let pad = (4 - (image_size % 4)) % 4;
        cursor += pad;
        mip_levels.push((offset, (width >> level).max(1), (height >> level).max(1)));
    }

    TextureData {
        format,
        width,
        height,
        mip_levels,
        bytes: data,
    }
}
