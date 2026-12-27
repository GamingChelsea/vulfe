use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec4};
use vulfe_assets::{MeshData, TextureData, TextureFormat};

use crate::{
    VulkanContext,
    allocator::{AllocatedBuffer, AllocatedImage, MemoryLocation, VulkanAllocator},
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FrameData {
    pub projection: Mat4,
    pub view: Mat4,
    pub light_pos: Vec4,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct PushConstants {
    pub model: Mat4,
    pub frame: u64,
    pub texture_index: u32,
    pub _pad: u32,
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

pub fn create_texture(
    ctx: &VulkanContext,
    allocator: &VulkanAllocator,
    command_pool: vk::CommandPool,
    data: &TextureData,
) -> Texture {
    let vk_format = to_vk_format(data.format);
    let mip_count = data.mip_levels.len() as u32;

    let image_ci = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk_format)
        .extent(vk::Extent3D {
            width: data.width,
            height: data.height,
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
        .format(vk_format)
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
        data.bytes.len() as vk::DeviceSize,
        vk::BufferUsageFlags::TRANSFER_SRC,
        MemoryLocation::CpuToGpu,
        false,
    );
    unsafe {
        std::ptr::copy_nonoverlapping(data.bytes.as_ptr(), staging.mapped_ptr, data.bytes.len());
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
            layer_count: 1,
        })];
    let dep_dst = vk::DependencyInfo::default().image_memory_barriers(&barrier_to_dst);
    unsafe { ctx.device.cmd_pipeline_barrier2(cb, &dep_dst) };

    let copy_regions: Vec<vk::BufferImageCopy> = data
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

pub fn create_mesh_buffer(
    ctx: &VulkanContext,
    allocator: &VulkanAllocator,
    data: &MeshData,
) -> MeshBuffer {
    let v_bytes = bytemuck::cast_slice(&data.vertices);
    let i_bytes = bytemuck::cast_slice(&data.indices);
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
        index_count: data.indices.len() as u32,
    }
}

fn to_vk_format(format: TextureFormat) -> vk::Format {
    match format {
        TextureFormat::Rgba8Unorm => vk::Format::R8G8B8A8_UNORM,
        TextureFormat::Rgba8Srgb => vk::Format::R8G8B8A8_SRGB,
        TextureFormat::Bc3Unorm => vk::Format::BC3_UNORM_BLOCK,
        TextureFormat::Bc3Srgb => vk::Format::BC3_SRGB_BLOCK,
        TextureFormat::Bc7Unorm => vk::Format::BC7_UNORM_BLOCK,
        TextureFormat::Bc7Srgb => vk::Format::BC7_SRGB_BLOCK,
    }
}
