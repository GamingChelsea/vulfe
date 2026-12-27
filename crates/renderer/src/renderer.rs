use ash::vk;
use glam::{Mat4, Vec4};
use vulfe_assets::{MeshData, TextureData, types::ModelPart};

use crate::{
    VulkanContext,
    allocator::{AllocatedBuffer, VulkanAllocator},
    pipeline::PipelineState,
    resources::{
        FrameData, MeshBuffer, PushConstants, Texture, create_mesh_buffer, create_texture,
    },
    swapchain::SwapchainState,
};

pub const MAX_FRAMES_IN_FLIGHT: usize = 2;

#[derive(Clone, Copy, Debug)]
pub struct MeshHandle(pub usize);

#[derive(Clone, Copy, Debug)]
pub struct TextureHandle(pub u32);

#[derive(Clone, Copy, Debug)]
pub struct ModelHandle(pub usize);

pub struct Model {
    pub parts: Vec<(MeshHandle, TextureHandle)>,
}

pub struct DrawItem {
    pub mesh: MeshHandle,
    pub texture: TextureHandle,
    pub transform: glam::Mat4,
}

pub struct ShaderDataBuffer {
    pub buffer: AllocatedBuffer,
    pub device_address: vk::DeviceAddress,
}

pub struct Renderer {
    pub ctx: VulkanContext,
    pub allocator: VulkanAllocator,
    pub swapchain: SwapchainState,
    pub command_pool: vk::CommandPool,
    pub command_buffers: [vk::CommandBuffer; MAX_FRAMES_IN_FLIGHT],
    pub fences: [vk::Fence; MAX_FRAMES_IN_FLIGHT],
    pub image_acquired_semaphores: [vk::Semaphore; MAX_FRAMES_IN_FLIGHT],
    pub render_complete_semaphores: Vec<vk::Semaphore>,
    pub meshes: Vec<MeshBuffer>,
    pub textures: Vec<Texture>,
    pub models: Vec<Model>,
    pub frame_data_buffers: [ShaderDataBuffer; MAX_FRAMES_IN_FLIGHT],
    pub pipeline: PipelineState,
    pub frame_index: usize,
    pub update_swapchain: bool,
}

impl Renderer {
    pub fn new(ctx: VulkanContext, width: u32, height: u32) -> Self {
        let allocator = VulkanAllocator::new(&ctx.instance, ctx.physical_device);
        let swapchain = SwapchainState::new(&ctx, &allocator, width, height);

        let pool_ci = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
            .queue_family_index(ctx.queue_family_index);
        let command_pool = unsafe { ctx.device.create_command_pool(&pool_ci, None) }
            .expect("Failed to create command pool");

        let cb_ai = vk::CommandBufferAllocateInfo::default()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(MAX_FRAMES_IN_FLIGHT as u32);
        let cbs = unsafe { ctx.device.allocate_command_buffers(&cb_ai) }
            .expect("Failed to allocate command buffer");
        let command_buffers = [cbs[0], cbs[1]];

        let fence_ci = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        let sem_ci = vk::SemaphoreCreateInfo::default();
        let fences = [
            unsafe { ctx.device.create_fence(&fence_ci, None).unwrap() },
            unsafe { ctx.device.create_fence(&fence_ci, None).unwrap() },
        ];
        let image_acquired_semaphores = [
            unsafe { ctx.device.create_semaphore(&sem_ci, None) }.unwrap(),
            unsafe { ctx.device.create_semaphore(&sem_ci, None) }.unwrap(),
        ];
        let render_complete_semaphores = (0..swapchain.images.len())
            .map(|_| unsafe { ctx.device.create_semaphore(&sem_ci, None) }.unwrap())
            .collect();

        let frame_data_buffers = std::array::from_fn(|_| {
            let buffer = allocator.create_buffer(
                &ctx.device,
                std::mem::size_of::<FrameData>() as vk::DeviceSize,
                vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
                crate::allocator::MemoryLocation::CpuToGpu,
                true,
            );
            let bda_info = vk::BufferDeviceAddressInfo::default().buffer(buffer.buffer);
            let device_address = unsafe { ctx.device.get_buffer_device_address(&bda_info) };
            ShaderDataBuffer {
                buffer,
                device_address,
            }
        });

        let pipeline = PipelineState::new(&ctx, swapchain.image_format, swapchain.depth_format);
        let meshes = Vec::new();
        let textures = Vec::new();
        let models = Vec::new();

        Self {
            ctx,
            allocator,
            swapchain,
            command_pool,
            command_buffers,
            fences,
            image_acquired_semaphores,
            render_complete_semaphores,
            meshes,
            textures,
            models,
            frame_data_buffers,
            pipeline,
            frame_index: 0,
            update_swapchain: false,
        }
    }

    pub fn upload_mesh(&mut self, data: &MeshData) -> MeshHandle {
        let mesh = create_mesh_buffer(&self.ctx, &self.allocator, data);
        self.meshes.push(mesh);
        MeshHandle(self.meshes.len() - 1)
    }

    pub fn upload_texture(&mut self, data: &TextureData) -> TextureHandle {
        let tex = create_texture(&self.ctx, &self.allocator, self.command_pool, data);
        let slot = self.textures.len() as u32;
        self.pipeline.write_texture(&self.ctx, slot, &tex);
        self.textures.push(tex);
        TextureHandle(slot)
    }

    pub fn upload_model(&mut self, parts: &[ModelPart]) -> ModelHandle {
        let gpu_parts = parts
            .iter()
            .map(|part| {
                let mesh = self.upload_mesh(&part.mesh);
                let tex = match &part.base_color {
                    Some(t) => self.upload_texture(t),
                    None => TextureHandle(0),
                };
                (mesh, tex)
            })
            .collect();

        self.models.push(Model { parts: gpu_parts });
        ModelHandle(self.models.len() - 1)
    }

    pub fn model_parts(&self, handle: ModelHandle) -> &[(MeshHandle, TextureHandle)] {
        &self.models[handle.0].parts
    }

    pub fn render_frame(&mut self, width: u32, height: u32, view: Mat4, draw_list: &[DrawItem]) {
        if width == 0 || height == 0 {
            return;
        }
        if self.update_swapchain {
            self.recreate_swapchain(width, height);
        }

        let fi = self.frame_index;
        unsafe {
            self.ctx
                .device
                .wait_for_fences(&[self.fences[fi]], true, u64::MAX)
                .unwrap()
        }

        let acquire = unsafe {
            self.swapchain.loader.acquire_next_image(
                self.swapchain.swapchain,
                u64::MAX,
                self.image_acquired_semaphores[fi],
                vk::Fence::null(),
            )
        };
        let image_index = match acquire {
            Ok((idx, suboptimal)) => {
                if suboptimal {
                    self.update_swapchain = true;
                }
                idx
            }
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.update_swapchain = true;
                return;
            }
            Err(e) => panic!("acquire_next_image failed: {e:?}"),
        };

        unsafe {
            self.ctx.device.reset_fences(&[self.fences[fi]]).unwrap();
        }

        let aspect = self.swapchain.extent.width as f32 / self.swapchain.extent.height as f32;
        let mut projection = Mat4::perspective_rh(45_f32.to_radians(), aspect, 0.1, 32.0);
        projection.y_axis.y *= -1.0;

        let frame_data = FrameData {
            projection,
            view,
            light_pos: Vec4::new(0.0, -10.0, 10.0, 0.0),
        };

        let bytes = bytemuck::bytes_of(&frame_data);
        unsafe {
            std::ptr::copy_nonoverlapping(
                bytes.as_ptr(),
                self.frame_data_buffers[fi].buffer.mapped_ptr,
                bytes.len(),
            );
        }

        let cb = self.command_buffers[fi];
        let ext = self.swapchain.extent;
        unsafe {
            self.ctx
                .device
                .reset_command_buffer(cb, vk::CommandBufferResetFlags::empty())
                .unwrap();
            let cb_bi = vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.ctx.device.begin_command_buffer(cb, &cb_bi).unwrap();

            let barries_begin = [
                vk::ImageMemoryBarrier2::default()
                    .src_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
                    .src_access_mask(vk::AccessFlags2::NONE)
                    .dst_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
                    .dst_access_mask(
                        vk::AccessFlags2::COLOR_ATTACHMENT_READ
                            | vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
                    )
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(vk::ImageLayout::ATTACHMENT_OPTIMAL)
                    .image(self.swapchain.images[image_index as usize])
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    }),
                vk::ImageMemoryBarrier2::default()
                    .src_stage_mask(vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS)
                    .src_access_mask(vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS)
                    .dst_access_mask(vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE)
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(vk::ImageLayout::ATTACHMENT_OPTIMAL)
                    .image(self.swapchain.depth_image.image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    }),
            ];
            let dep_begin = vk::DependencyInfo::default().image_memory_barriers(&barries_begin);
            self.ctx.device.cmd_pipeline_barrier2(cb, &dep_begin);

            let color_att = [vk::RenderingAttachmentInfo::default()
                .image_view(self.swapchain.image_views[image_index as usize])
                .image_layout(vk::ImageLayout::ATTACHMENT_OPTIMAL)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .clear_value(vk::ClearValue {
                    color: vk::ClearColorValue {
                        float32: [0.0, 0.0, 0.0, 1.0],
                    },
                })];
            let depth_att = vk::RenderingAttachmentInfo::default()
                .image_view(self.swapchain.depth_image_view)
                .image_layout(vk::ImageLayout::ATTACHMENT_OPTIMAL)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::DONT_CARE)
                .clear_value(vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.0,
                        stencil: 0,
                    },
                });
            let rendering_info = vk::RenderingInfo::default()
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D::default(),
                    extent: ext,
                })
                .layer_count(1)
                .color_attachments(&color_att)
                .depth_attachment(&depth_att);

            self.ctx.device.cmd_begin_rendering(cb, &rendering_info);
            self.ctx.device.cmd_set_viewport(
                cb,
                0,
                &[vk::Viewport {
                    x: 0.0,
                    y: 0.0,
                    width: ext.width as f32,
                    height: ext.height as f32,
                    min_depth: 0.0,
                    max_depth: 1.0,
                }],
            );
            self.ctx.device.cmd_set_scissor(
                cb,
                0,
                &[vk::Rect2D {
                    offset: vk::Offset2D::default(),
                    extent: ext,
                }],
            );
            self.ctx.device.cmd_bind_pipeline(
                cb,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline.pipeline,
            );
            self.ctx.device.cmd_bind_descriptor_sets(
                cb,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline.pipeline_layout,
                0,
                &[self.pipeline.descriptor_set],
                &[],
            );

            for item in draw_list {
                let mesh = &self.meshes[item.mesh.0];

                self.ctx
                    .device
                    .cmd_bind_vertex_buffers(cb, 0, &[mesh.buffer.buffer], &[0]);
                self.ctx.device.cmd_bind_index_buffer(
                    cb,
                    mesh.buffer.buffer,
                    mesh.index_offset,
                    vk::IndexType::UINT32,
                );

                let pc = PushConstants {
                    model: item.transform,
                    frame: self.frame_data_buffers[fi].device_address,
                    texture_index: item.texture.0,
                    _pad: 0,
                };
                self.ctx.device.cmd_push_constants(
                    cb,
                    self.pipeline.pipeline_layout,
                    vk::ShaderStageFlags::VERTEX,
                    0,
                    bytemuck::bytes_of(&pc),
                );

                self.ctx
                    .device
                    .cmd_draw_indexed(cb, mesh.index_count, 1, 0, 0, 0);
            }

            self.ctx.device.cmd_end_rendering(cb);

            let barrier_present = [vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
                .src_access_mask(vk::AccessFlags2::COLOR_ATTACHMENT_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
                .dst_access_mask(vk::AccessFlags2::NONE)
                .old_layout(vk::ImageLayout::ATTACHMENT_OPTIMAL)
                .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                .image(self.swapchain.images[image_index as usize])
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })];
            let dep_present = vk::DependencyInfo::default().image_memory_barriers(&barrier_present);
            self.ctx.device.cmd_pipeline_barrier2(cb, &dep_present);
            self.ctx.device.end_command_buffer(cb).unwrap();

            let wait_sem = [vk::SemaphoreSubmitInfo::default()
                .semaphore(self.image_acquired_semaphores[fi])
                .stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)];
            let cb_sub = [vk::CommandBufferSubmitInfo::default().command_buffer(cb)];
            let sig_sem = [vk::SemaphoreSubmitInfo::default()
                .semaphore(self.render_complete_semaphores[image_index as usize])
                .stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)];
            let submit = [vk::SubmitInfo2::default()
                .wait_semaphore_infos(&wait_sem)
                .command_buffer_infos(&cb_sub)
                .signal_semaphore_infos(&sig_sem)];
            self.ctx
                .device
                .queue_submit2(self.ctx.queue, &submit, self.fences[fi])
                .unwrap();

            self.frame_index = (self.frame_index + 1) % MAX_FRAMES_IN_FLIGHT;

            let swapchains = [self.swapchain.swapchain];
            let img_indices = [image_index];
            let wait_sems = [self.render_complete_semaphores[image_index as usize]];
            let present_info = vk::PresentInfoKHR::default()
                .wait_semaphores(&wait_sems)
                .swapchains(&swapchains)
                .image_indices(&img_indices);
            match self
                .swapchain
                .loader
                .queue_present(self.ctx.queue, &present_info)
            {
                Ok(suboptimal) => {
                    if suboptimal {
                        self.update_swapchain = true;
                    }
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    self.update_swapchain = true;
                }
                Err(e) => panic!("queue_present failed: {e:?}"),
            }
        }
    }

    fn recreate_swapchain(&mut self, width: u32, height: u32) {
        self.update_swapchain = false;
        self.swapchain
            .recreate(&self.ctx, &self.allocator, width, height);
        for &sem in &self.render_complete_semaphores {
            unsafe { self.ctx.device.destroy_semaphore(sem, None) };
        }
        let sem_ci = vk::SemaphoreCreateInfo::default();
        self.render_complete_semaphores = (0..self.swapchain.images.len())
            .map(|_| unsafe { self.ctx.device.create_semaphore(&sem_ci, None) }.unwrap())
            .collect();
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            self.ctx.device.device_wait_idle().unwrap();
            for i in 0..MAX_FRAMES_IN_FLIGHT {
                self.ctx.device.destroy_fence(self.fences[i], None);
                self.ctx
                    .device
                    .destroy_semaphore(self.image_acquired_semaphores[i], None);
                self.allocator
                    .destroy_buffer(&self.ctx.device, &self.frame_data_buffers[i].buffer);
            }
            for &sem in &self.render_complete_semaphores {
                self.ctx.device.destroy_semaphore(sem, None);
            }
            for m in &self.meshes {
                self.allocator.destroy_buffer(&self.ctx.device, &m.buffer);
            }
            for tex in &self.textures {
                self.ctx.device.destroy_image_view(tex.view, None);
                self.ctx.device.destroy_sampler(tex.sampler, None);
                self.allocator.destroy_image(&self.ctx.device, &tex.image);
            }
            self.pipeline.destroy(&self.ctx);
            self.swapchain.destroy(&self.ctx, &self.allocator);
            self.ctx
                .device
                .destroy_command_pool(self.command_pool, None);
            self.ctx.destroy();
        }
    }
}
