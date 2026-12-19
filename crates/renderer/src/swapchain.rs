use ash::vk;

use crate::{
    VulkanContext,
    allocator::{AllocatedImage, MemoryLocation, VulkanAllocator},
};

pub struct SwapchainState {
    pub loader: ash::khr::swapchain::Device,
    pub swapchain: vk::SwapchainKHR,
    pub images: Vec<vk::Image>,
    pub image_views: Vec<vk::ImageView>,
    pub image_format: vk::Format,
    pub extent: vk::Extent2D,
    pub depth_format: vk::Format,
    pub depth_image: AllocatedImage,
    pub depth_image_view: vk::ImageView,
}

impl SwapchainState {
    pub fn new(ctx: &VulkanContext, allocator: &VulkanAllocator, width: u32, height: u32) -> Self {
        let loader = ash::khr::swapchain::Device::load(&ctx.instance, &ctx.device);
        let image_format = vk::Format::B8G8R8A8_SRGB;
        let depth_format = Self::find_depth_format(ctx);

        let (swapchain, extent, images, image_views) = Self::create_swapchain_resources(
            ctx,
            &loader,
            image_format,
            width,
            height,
            vk::SwapchainKHR::null(),
        );
        let (depth_image, depth_image_view) =
            Self::create_depth_resources(ctx, allocator, depth_format, extent);

        Self {
            loader,
            swapchain,
            images,
            image_views,
            image_format,
            extent,
            depth_format,
            depth_image,
            depth_image_view,
        }
    }

    pub fn recreate(
        &mut self,
        ctx: &VulkanContext,
        allocator: &VulkanAllocator,
        width: u32,
        height: u32,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        unsafe { ctx.device.device_wait_idle() }.expect("device_wait_idle failed");

        for &view in &self.image_views {
            unsafe { ctx.device.destroy_image_view(view, None) };
        }
        unsafe { ctx.device.destroy_image_view(self.depth_image_view, None) };
        allocator.destroy_image(&ctx.device, &self.depth_image);

        let old_swapchain = self.swapchain;
        let (swapchain, extent, images, image_view) = Self::create_swapchain_resources(
            ctx,
            &self.loader,
            self.image_format,
            width,
            height,
            old_swapchain,
        );
        unsafe { self.loader.destroy_swapchain(old_swapchain, None) };

        let (depth_image, depth_image_view) =
            Self::create_depth_resources(ctx, allocator, self.depth_format, extent);

        self.swapchain = swapchain;
        self.extent = extent;
        self.images = images;
        self.image_views = image_view;
        self.depth_image = depth_image;
        self.depth_image_view = depth_image_view;
    }

    fn find_depth_format(ctx: &VulkanContext) -> vk::Format {
        let candidates = [
            vk::Format::D32_SFLOAT_S8_UINT,
            vk::Format::D24_UNORM_S8_UINT,
        ];
        for &format in &candidates {
            let mut props = vk::FormatProperties2::default();
            unsafe {
                ctx.instance.get_physical_device_format_properties2(
                    ctx.physical_device,
                    format,
                    &mut props,
                );
            }
            if props
                .format_properties
                .optimal_tiling_features
                .contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
            {
                return format;
            }
        }
        panic!("No supported depth-stencil format found");
    }

    fn create_swapchain_resources(
        ctx: &VulkanContext,
        loader: &ash::khr::swapchain::Device,
        image_format: vk::Format,
        width: u32,
        height: u32,
        old_swapchain: vk::SwapchainKHR,
    ) -> (
        vk::SwapchainKHR,
        vk::Extent2D,
        Vec<vk::Image>,
        Vec<vk::ImageView>,
    ) {
        let caps = unsafe {
            ctx.surface_loader
                .get_physical_device_surface_capabilities(ctx.physical_device, ctx.surface)
        }
        .expect("Failed to get surface capabilities");

        let extent = if caps.current_extent.width == u32::MAX {
            vk::Extent2D {
                width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
                height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
            }
        } else {
            caps.current_extent
        };

        let swapchain_ci = vk::SwapchainCreateInfoKHR::default()
            .surface(ctx.surface)
            .min_image_count(caps.min_image_count)
            .image_format(image_format)
            .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .pre_transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(vk::PresentModeKHR::FIFO)
            .old_swapchain(old_swapchain);

        let swapchain = unsafe { loader.create_swapchain(&swapchain_ci, None) }
            .expect("Failed to create swapchain");
        let images = unsafe { loader.get_swapchain_images(swapchain) }
            .expect("Failed to get swapchain images");

        let image_views = images
            .iter()
            .map(|&image| {
                let view_ci = vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(image_format)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    });
                unsafe { ctx.device.create_image_view(&view_ci, None) }
                    .expect("Failed to create swapchain image view")
            })
            .collect();

        (swapchain, extent, images, image_views)
    }

    fn create_depth_resources(
        ctx: &VulkanContext,
        allocator: &VulkanAllocator,
        depth_format: vk::Format,
        extent: vk::Extent2D,
    ) -> (AllocatedImage, vk::ImageView) {
        let image_ci = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(depth_format)
            .extent(vk::Extent3D {
                width: extent.width,
                height: extent.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        let depth_image = allocator.crate_image(&ctx.device, &image_ci, MemoryLocation::GpuOnly);

        let view_ci = vk::ImageViewCreateInfo::default()
            .image(depth_image.image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(depth_format)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::DEPTH,
                base_mip_level: 0,
                level_count: 0,
                base_array_layer: 0,
                layer_count: 1,
            });
        let depth_image_view = unsafe { ctx.device.create_image_view(&view_ci, None) }
            .expect("Failed to create depth image view");

        (depth_image, depth_image_view)
    }

    pub fn destroy(&self, ctx: &VulkanContext, allocator: &VulkanAllocator) {
        unsafe {
            ctx.device.destroy_image_view(self.depth_image_view, None);
            allocator.destroy_image(&ctx.device, &self.depth_image);
            for &view in &self.image_views {
                ctx.device.destroy_image_view(view, None);
            }
            self.loader.destroy_swapchain(self.swapchain, None);
        }
    }
}
