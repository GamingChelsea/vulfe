use std::time::Instant;

use glam::{Mat4, Quat, Vec3};
use vulfe_assets::{ktx::load_ktx, load_model, obj::load_obj};
use vulfe_renderer::{DrawItem, MeshHandle, Renderer, TextureHandle, VulkanContext};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::EventLoop,
    keyboard::{Key, NamedKey},
    window::Window,
};

struct SceneObject {
    parts: Vec<(MeshHandle, TextureHandle)>,
    position: Vec3,
    rotation: Vec3,
}

struct App {
    window: Option<Window>,
    renderer: Option<Renderer>,
    objects: Vec<SceneObject>,
    cam_pos: Vec3,
    selected: usize,
    left_mouse_down: bool,
    last_cursor_pos: Option<(f64, f64)>,
    last_time: Instant,
    frame_count: u64,
    exit_after_frames: Option<u64>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        let attrs = Window::default_attributes()
            .with_title("Vulfe")
            .with_inner_size(LogicalSize::new(1280, 720));
        let window = event_loop
            .create_window(attrs)
            .expect("Failed to crate window");
        let size = window.inner_size();
        let ctx = VulkanContext::new(&window);
        let mut renderer = Renderer::new(ctx, size.width, size.height);

        // Scene loading
        let suzanne = renderer.upload_mesh(&load_obj("assets/suzanne.obj"));

        let textures = [
            renderer.upload_texture(&load_ktx("assets/suzanne0.ktx")),
            renderer.upload_texture(&load_ktx("assets/suzanne1.ktx")),
            renderer.upload_texture(&load_ktx("assets/suzanne2.ktx")),
        ];

        let helmet = renderer.upload_model(&load_model("assets/DamagedHelmet.glb"));

        self.objects = textures
            .into_iter()
            .enumerate()
            .map(|(i, texture)| SceneObject {
                parts: vec![(suzanne, texture)],
                position: Vec3::new((i as f32 - 1.0) * 3.0, 1.0, 0.0),
                rotation: Vec3::ZERO,
            })
            .collect();

        self.objects.push(SceneObject {
            parts: renderer.model_parts(helmet).to_vec(),
            position: Vec3::new(0.0, -1.0, 0.0),
            rotation: Vec3::ZERO,
        });

        self.window = Some(window);
        self.renderer = Some(renderer);
        self.last_time = Instant::now()
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        let now = Instant::now();
        let elapsed = (now - self.last_time).as_secs_f32();
        self.last_time = now;

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(_) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.update_swapchain = true;
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left {
                    self.left_mouse_down = state == ElementState::Pressed;
                    if !self.left_mouse_down {
                        self.last_cursor_pos = None;
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.left_mouse_down {
                    if let Some((lx, ly)) = self.last_cursor_pos {
                        let dx = (position.x - lx) as f32;
                        let dy = (position.y - ly) as f32;
                        if let Some(obj) = self.objects.get_mut(self.selected) {
                            obj.rotation.x -= dy * elapsed;
                            obj.rotation.y += dx * elapsed;
                        }
                    }
                    self.last_cursor_pos = Some((position.x, position.y));
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scroll_y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 * 0.1,
                };
                self.cam_pos.z += scroll_y * elapsed * 10.0;
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let count = self.objects.len().max(1);
                match event.logical_key.as_ref() {
                    Key::Character("+") => {
                        self.selected = (self.selected + 1) % count;
                    }
                    Key::Character("-") => {
                        self.selected = (self.selected + count - 1) % count;
                    }
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(window), Some(renderer)) = (&self.window, &mut self.renderer) {
                    let size = window.inner_size();
                    let view = Mat4::from_translation(self.cam_pos);

                    let draw_list: Vec<DrawItem> = self
                        .objects
                        .iter()
                        .flat_map(|obj| {
                            let rot = Quat::from_euler(
                                glam::EulerRot::XYZ,
                                obj.rotation.x,
                                obj.rotation.y,
                                obj.rotation.z,
                            );
                            let transform =
                                Mat4::from_translation(obj.position) * Mat4::from_quat(rot);

                            obj.parts.iter().map(move |&(mesh, texture)| DrawItem {
                                mesh,
                                texture,
                                transform,
                            })
                        })
                        .collect();

                    renderer.render_frame(size.width, size.height, view, &draw_list);

                    self.frame_count += 1;
                    if let Some(limit) = self.exit_after_frames {
                        if self.frame_count >= limit {
                            println!("Rendered {limit} frames cleanly. Exiting.");
                            event_loop.exit();
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &winit::event_loop::ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

fn main() {
    if !std::path::Path::new("assets").is_dir() {
        eprintln!("Could not locate assets folder from current working directory");
        std::process::exit(1);
    }

    let exit_after_frames = std::env::var("VULFE_EXIT_AFTER_FRAMES")
        .ok()
        .and_then(|v| v.parse::<u64>().ok());

    let event_loop = EventLoop::new().expect("Failed to crate event loop");
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);

    let mut app = App {
        window: None,
        renderer: None,
        objects: Vec::new(),
        cam_pos: Vec3::new(0.0, 0.0, -6.0),
        selected: 1,
        left_mouse_down: false,
        last_cursor_pos: None,
        last_time: Instant::now(),
        frame_count: 0,
        exit_after_frames,
    };

    event_loop.run_app(&mut app).expect("Event loop error");
}
