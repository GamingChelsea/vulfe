use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec4};

use crate::{
    VulkanContext,
    allocator::{AllocatedBuffer, AllocatedImage, MemoryLocation, VulkanAllocator},
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ShaderData {
    pub projection: Mat4,
    pub view: Mat4,
    pub model: [Mat4; 3],
    pub light_pos: Vec4,
    pub selected: u32,
    pub _pad: [u32; 3],
}

impl Default for ShaderData {
    fn default() -> Self {
        Self {
            projection: Mat4::IDENTITY,
            view: Mat4::IDENTITY,
            model: [Mat4::IDENTITY; 3],
            light_pos: Vec4::new(0.0, -10.0, 10.0, 0.0),
            selected: 1,
            _pad: [0; 3],
        }
    }
}

pub struct MeshBuffer {
    pub buffer: AllocatedBuffer,
    pub index_offset: vk::DeviceSize,
    pub index_count: u32,
}

pub struct Texture {
    pub image: AllocatedImage,
    pub view: vk::ImageView,
    pub sampler: vk::Sampler,
}

pub fn load_mesh(ctx: &VulkanContext, allocator: &VulkanAllocator, path: &str) -> MeshBuffer {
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
                -mesh.positions[i * 3 + 1],
                mesh.positions[i * 3 + 2],
            ],
            normal: [
                mesh.normals[i * 3],
                -mesh.normals[i * 3 + 1],
                mesh.normals[i * 3 + 2],
            ],
            uv: [mesh.texcoords[i * 2], 1.0 - mesh.texcoords[i * 2 + 1]],
        });
        indices.push(indices.len() as u16);
    }

    let v_bytes = bytemuck::cast_slice(&vertices);
    let i_bytes = bytemuck::cast_slice(&indices);
    let total_size = (v_bytes.len() + i_bytes.len()) as vk::DeviceSize;

    let buffer = allocator.create_buffer(
        &ctx.device,
        total_size,
        vk::BufferUsageFlags::VERTEX_BUFFER | vk::BufferUsageFlags::INDEX_BUFFER,
        MemoryLocation::CpuToGpu,
        false,
    );

    unsafe {
        std::ptr::copy_nonoverlapping(v_bytes.as_ptr(), buffer.mapped_ptr, v_bytes.len());
        std::ptr::copy_nonoverlapping(
            i_bytes.as_ptr(),
            buffer.mapped_ptr.add(v_bytes.len()),
            i_bytes.len(),
        );
    }

    MeshBuffer {
        buffer,
        index_offset: v_bytes.len() as vk::DeviceSize,
        index_count: indices.len() as u32,
    }
}

struct Ktx1Data {
    format: vk::Format,
    width: u32,
    height: u32,
    mip_levels: Vec<(u64, u32, u32)>, // (offset_ind_data, width_ height)
    data: Vec<u8>,
}

fn parse_ktx1(bytes: &[u8]) -> Ktx1Data {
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
        0x8058 => vk::Format::R8G8B8A8_UNORM,  // GL_RGBA8
        0x8C43 => vk::Format::R8G8B8A8_SRGB,   // GL_SRGB8_ALPHA8
        0x83F3 => vk::Format::BC3_UNORM_BLOCK, // GL_COMPRESSED_RGBA_S3TC_DXT5_EXT
        0x8C4F => vk::Format::BC3_SRGB_BLOCK,  // GL_COMPRESSED_SRGB_ALPHA_S3TC_DXT5_EXT
        0x8E8C => vk::Format::BC7_UNORM_BLOCK, // GL_COMPRESSED_RGBA_BPTC_UNORM
        0x8E8D => vk::Format::BC7_SRGB_BLOCK,  // GL_COMPRESSED_SRGB_ALPHA_BPTC_UNORM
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

    Ktx1Data {
        format,
        width,
        height,
        mip_levels,
        data,
    }
}

pub fn load_ktx_texture(
    ctx: &VulkanContext,
    allocator: &VulkanAllocator,
    command_pool: vk::CommandPool,
    path: &str,
) -> Texture {
    let bytes = std::fs::read(path).expect("Failed to read KTX texture file");
    let ktx = parse_ktx1(&bytes);
    let mip_count = ktx.mip_levels.len() as u32;

    let image_ci = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(ktx.format)
        .extent(vk::Extent3D {
            width: ktx.width,
            height: ktx.height,
            depth: 1,
        })
        .mip_levels(mip_count)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
        .initial_layout(vk::ImageLayout::UNDEFINED);

    let image = allocator.crate_image(&ctx.device, &image_ci, MemoryLocation::GpuOnly);

    let view_ci = vk::ImageViewCreateInfo::default()
        .image(image.image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(ktx.format)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: mip_count,
            base_array_layer: 0,
            layer_count: 1,
        });
    let view = unsafe { ctx.device.create_image_view(&view_ci, None) }
        .expect("Failed to create texture image view");

    let staging = allocator.create_buffer(
        &ctx.device,
        ktx.data.len() as vk::DeviceSize,
        vk::BufferUsageFlags::TRANSFER_SRC,
        MemoryLocation::CpuToGpu,
        false,
    );
    unsafe {
        std::ptr::copy_nonoverlapping(ktx.data.as_ptr(), staging.mapped_ptr, ktx.data.len());
    }

    let fence = unsafe {
        ctx.device
            .create_fence(&vk::FenceCreateInfo::default(), None)
    }
    .expect("Failed to create upload fence");
    let cb_ai = vk::CommandBufferAllocateInfo::default()
        .command_pool(command_pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(1);
    let cb = unsafe { ctx.device.allocate_command_buffers(&cb_ai) }
        .expect(" Failed to allocate upload command buffer")[0];

    let cb_bi =
        vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
    unsafe { ctx.device.begin_command_buffer(cb, &cb_bi) }.expect("begin_command_buffer failed");

    let barrier_to_dst = [vk::ImageMemoryBarrier2::default()
        .src_stage_mask(vk::PipelineStageFlags2::NONE)
        .src_access_mask(vk::AccessFlags2::NONE)
        .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER)
        .dst_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
        .old_layout(vk::ImageLayout::UNDEFINED)
        .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .image(image.image)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: mip_count,
            base_array_layer: 0,
            layer_count: 0,
        })];
    let dep_dst = vk::DependencyInfo::default().image_memory_barriers(&barrier_to_dst);
    unsafe { ctx.device.cmd_pipeline_barrier2(cb, &dep_dst) };

    let copy_regions: Vec<vk::BufferImageCopy> = ktx
        .mip_levels
        .iter()
        .enumerate()
        .map(|(level, &(offset, w, h))| vk::BufferImageCopy {
            buffer_offset: offset,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: level as u32,
                base_array_layer: 0,
                layer_count: 1,
            },
            image_offset: vk::Offset3D::default(),
            image_extent: vk::Extent3D {
                width: w,
                height: h,
                depth: 1,
            },
        })
        .collect();

    unsafe {
        ctx.device.cmd_copy_buffer_to_image(
            cb,
            staging.buffer,
            image.image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &copy_regions,
        );
    }

    let barrier_to_read = [vk::ImageMemoryBarrier2::default()
        .src_stage_mask(vk::PipelineStageFlags2::TRANSFER)
        .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
        .dst_stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER)
        .dst_access_mask(vk::AccessFlags2::SHADER_READ)
        .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .new_layout(vk::ImageLayout::READ_ONLY_OPTIMAL)
        .image(image.image)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: mip_count,
            base_array_layer: 0,
            layer_count: 1,
        })];
    let dep_read = vk::DependencyInfo::default().image_memory_barriers(&barrier_to_read);
    unsafe {
        ctx.device.cmd_pipeline_barrier2(cb, &dep_read);
        ctx.device
            .end_command_buffer(cb)
            .expect("end_command_buffer failed");
    }

    let cb_submit = [vk::CommandBufferSubmitInfo::default().command_buffer(cb)];
    let submit_info = [vk::SubmitInfo2::default().command_buffer_infos(&cb_submit)];
    unsafe {
        ctx.device
            .queue_submit2(ctx.queue, &submit_info, fence)
            .expect("queue_submit2 failed");
        ctx.device
            .wait_for_fences(&[fence], true, u64::MAX)
            .expect("wait_for_fences failed");
        ctx.device.destroy_fence(fence, None);
    }
    allocator.destroy_buffer(&ctx.device, &staging);

    let sampler_ci = vk::SamplerCreateInfo::default()
        .mag_filter(vk::Filter::LINEAR)
        .min_filter(vk::Filter::LINEAR)
        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
        .anisotropy_enable(true)
        .max_anisotropy(8.0)
        .max_lod(mip_count as f32);
    let sampler =
        unsafe { ctx.device.create_sampler(&sampler_ci, None) }.expect("Failed to create sampler");

    Texture {
        image,
        view,
        sampler,
    }
}
