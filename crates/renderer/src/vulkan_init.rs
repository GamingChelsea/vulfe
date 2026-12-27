use std::ffi::CStr;

use ash::{Entry, vk};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::Window;

#[cfg(debug_assertions)]
const VALIDATION_LAYERS: [&CStr; 1] = [c"VK_LAYER_KHRONOS_validation"];
#[cfg(not(debug_assertions))]
const VALIDATION_LAYERS: [&CStr; 0] = [];

pub struct VulkanContext {
    pub entry: ash::Entry,
    pub instance: ash::Instance,
    pub surface_loader: ash::khr::surface::Instance,
    pub surface: vk::SurfaceKHR,
    pub physical_device: vk::PhysicalDevice,
    pub queue_family_index: u32,
    pub device: ash::Device,
    pub queue: vk::Queue,
}

impl VulkanContext {
    pub fn new(window: &Window) -> Self {
        let entry = unsafe { ash::Entry::load() }.expect("Failed to load Vulkan library");

        let app_name = c"Vulfe";
        let app_info = vk::ApplicationInfo::default()
            .application_name(app_name)
            .application_version(vk::make_api_version(0, 1, 0, 0))
            .engine_name(c"Vulfe")
            .engine_version(vk::make_api_version(0, 1, 0, 0))
            .api_version(vk::API_VERSION_1_4);

        let display_handle = window.display_handle().expect("No display handle").as_raw();
        let window_handle = window.window_handle().expect("No window handle").as_raw();

        let extension_names = ash_window::enumerate_required_extensions(display_handle)
            .expect("Failed to enumerate required surface extensions");

        // Layers
        #[cfg(debug_assertions)]
        if !Self::check_validation_layer_support(&entry) {
            panic!("Validation Layer requested but not available for this system")
        }

        let layer_names_raw: Vec<*const std::ffi::c_char> = VALIDATION_LAYERS
            .iter()
            .map(|raw_map| raw_map.as_ptr())
            .collect();

        let instance_ci = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_layer_names(&layer_names_raw)
            .enabled_extension_names(extension_names);

        let instance = unsafe { entry.create_instance(&instance_ci, None) }
            .expect("Failed to create Vulkan instance");

        let surface_loader = ash::khr::surface::Instance::load(&entry, &instance);
        let surface_factory = ash_window::SurfaceFactory::new(&entry, &instance, display_handle)
            .expect("Failed to create surface factory");
        let surface = unsafe { surface_factory.create_surface(window_handle, None) }
            .expect("Failed to create Vulkan surface");

        // Physical Device (GPU) with cli selection
        let physical_device = unsafe { instance.enumerate_physical_devices() }
            .expect("Failed to enumerate physical devices");
        assert!(
            !physical_device.is_empty(),
            "No Vulkan physical device found"
        );

        let device_index = std::env::args()
            .nth(1)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        let physical_device = physical_device[device_index];

        let mut props2 = vk::PhysicalDeviceProperties2::default();
        unsafe { instance.get_physical_device_properties2(physical_device, &mut props2) };
        let device_name =
            unsafe { CStr::from_ptr(props2.properties.device_name.as_ptr()) }.to_string_lossy();

        println!("Selected Device: {device_name}");

        // Queue
        let queue_families =
            unsafe { instance.get_physical_device_queue_family_properties(physical_device) };
        let queue_family_index = queue_families
            .iter()
            .enumerate()
            .find(|(i, qf)| {
                let supports_graphics = qf.queue_flags.contains(vk::QueueFlags::GRAPHICS);
                let supports_present = unsafe {
                    surface_loader.get_physical_device_surface_support(
                        physical_device,
                        *i as u32,
                        surface,
                    )
                }
                .unwrap_or(false);
                supports_graphics && supports_present
            })
            .map(|(i, _)| i as u32)
            .expect("Failed to find a graphics+present queue family");

        // Queue
        let queue_priorities = [1.0f32];
        let queue_ci = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities)];

        let device_extension = [ash::khr::swapchain::NAME.as_ptr()];

        let mut vk12_features = vk::PhysicalDeviceVulkan12Features::default()
            .descriptor_indexing(true)
            .shader_sampled_image_array_non_uniform_indexing(true)
            .descriptor_binding_partially_bound(true) // NEU
            .descriptor_binding_sampled_image_update_after_bind(true) // NEU
            .runtime_descriptor_array(true)
            .buffer_device_address(true);

        let mut vk13_features = vk::PhysicalDeviceVulkan13Features::default()
            .synchronization2(true)
            .dynamic_rendering(true);
        vk13_features.p_next = (&raw mut vk12_features).cast();

        let vk10_features = vk::PhysicalDeviceFeatures::default().sampler_anisotropy(true);

        let mut device_ci = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queue_ci)
            .enabled_extension_names(&device_extension)
            .enabled_features(&vk10_features);
        device_ci.p_next = (&raw mut vk13_features).cast();

        let device = unsafe { instance.create_device(physical_device, &device_ci, None) }
            .expect("Failed to crate logical device");

        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

        Self {
            entry: entry,
            instance,
            surface_loader,
            surface,
            physical_device,
            queue_family_index,
            device,
            queue,
        }
    }

    pub fn destroy(&self) {
        unsafe {
            self.surface_loader.destroy_surface(self.surface, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }

    fn check_validation_layer_support(entry: &Entry) -> bool {
        let available_layers = unsafe {
            entry
                .enumerate_instance_layer_properties()
                .expect("enumerate_instance_layer_properties failed")
        };

        for required in VALIDATION_LAYERS {
            let found = available_layers.iter().any(|layer| {
                let name = unsafe { CStr::from_ptr(layer.layer_name.as_ptr()) };
                name == required
            });
            if !found {
                return false;
            }
        }
        true
    }
}
