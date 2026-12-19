use ash::vk;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryLocation {
    GpuOnly,
    CpuToGpu,
}

pub struct AllocatedBuffer {
    pub buffer: vk::Buffer,
    pub memory: vk::DeviceMemory,
    pub mapped_ptr: *mut u8,
    #[allow(dead_code)]
    pub size: vk::DeviceSize,
}

pub struct AllocatedImage {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
}

pub struct VulkanAllocator {
    mem_properties: vk::PhysicalDeviceMemoryProperties,
}

impl VulkanAllocator {
    pub fn new(instance: &ash::Instance, physical_device: vk::PhysicalDevice) -> Self {
        let mem_properties =
            unsafe { instance.get_physical_device_memory_properties(physical_device) };
        Self { mem_properties }
    }

    pub fn create_buffer(
        &self,
        device: &ash::Device,
        size: vk::DeviceSize,
        usage: vk::BufferUsageFlags,
        location: MemoryLocation,
        device_address: bool,
    ) -> AllocatedBuffer {
        let buffer_ci = vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let buffer =
            unsafe { device.create_buffer(&buffer_ci, None) }.expect("Failed to create buffer");
        let mem_reqs = unsafe { device.get_buffer_memory_requirements(buffer) };

        let required_flags = match location {
            MemoryLocation::GpuOnly => vk::MemoryPropertyFlags::DEVICE_LOCAL,
            MemoryLocation::CpuToGpu => {
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT
            }
        };

        let memory_type_index = self
            .find_memory_type(mem_reqs.memory_type_bits, required_flags)
            .expect("Failed to find suitable memory type for buffer");

        let flags_info =
            vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);

        let mut alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(mem_reqs.size)
            .memory_type_index(memory_type_index);

        if device_address {
            alloc_info.p_next = (&raw const flags_info).cast();
        }

        let memory = unsafe { device.allocate_memory(&alloc_info, None) }
            .expect("Failed to allocate buffer memory");
        unsafe { device.bind_buffer_memory(buffer, memory, 0) }
            .expect("Failed to bind buffer memory");

        let mapped_ptr = if location == MemoryLocation::CpuToGpu {
            unsafe {
                device
                    .map_memory(memory, 0, size, vk::MemoryMapFlags::empty())
                    .expect("Failed to map buffer memory")
                    .cast::<u8>()
            }
        } else {
            std::ptr::null_mut()
        };

        AllocatedBuffer {
            buffer,
            memory,
            mapped_ptr,
            size,
        }
    }

    pub fn destroy_buffer(&self, device: &ash::Device, buf: &AllocatedBuffer) {
        unsafe {
            if !buf.mapped_ptr.is_null() {
                device.unmap_memory(buf.memory);
            }
            device.destroy_buffer(buf.buffer, None);
            device.free_memory(buf.memory, None);
        }
    }

    pub fn crate_image(
        &self,
        device: &ash::Device,
        image_ci: &vk::ImageCreateInfo<'_>,
        location: MemoryLocation,
    ) -> AllocatedImage {
        let image = unsafe { device.create_image(image_ci, None) }.expect("Failed to create image");
        let mem_reqs = unsafe { device.get_image_memory_requirements(image) };

        let required_flags = match location {
            MemoryLocation::GpuOnly => vk::MemoryPropertyFlags::DEVICE_LOCAL,
            MemoryLocation::CpuToGpu => {
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT
            }
        };

        let memory_type_index = self
            .find_memory_type(mem_reqs.memory_type_bits, required_flags)
            .expect("Failed to find suitable memory type for Image");

        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(mem_reqs.size)
            .memory_type_index(memory_type_index);

        let memory = unsafe { device.allocate_memory(&alloc_info, None) }
            .expect("Failed to allocate image memory");
        unsafe { device.bind_image_memory(image, memory, 0) }.expect("Failed to bind image memory");

        AllocatedImage { image, memory }
    }

    pub fn destroy_image(&self, device: &ash::Device, img: &AllocatedImage) {
        unsafe {
            device.destroy_image(img.image, None);
            device.free_memory(img.memory, None);
        }
    }

    fn find_memory_type(
        &self,
        type_filter: u32,
        properties: vk::MemoryPropertyFlags,
    ) -> Option<u32> {
        for i in 0..self.mem_properties.memory_type_count {
            let suitable_type = (type_filter & (1 << i)) != 0;
            let has_props = self.mem_properties.memory_types[i as usize]
                .property_flags
                .contains(properties);
            if suitable_type && has_props {
                return Some(i);
            }
        }
        None
    }
}
