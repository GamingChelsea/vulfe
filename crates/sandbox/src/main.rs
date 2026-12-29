use std::time::Instant;

use vulfe_renderer::{Renderer, VulkanContext};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::EventLoop,
    keyboard::{Key, NamedKey},
    window::Window,
};

use crate::{camera::Camera, scene::Scene};

mod camera;
mod scene;

struct App {
    window: Option<Window>,
    renderer: Option<Renderer>,
    scene: Option<Scene>,
    left_mouse_down: bool,
    last_cursor_pos: Option<(f64, f64)>,
    last_time: Instant,
    frame_count: u64,
    exit_after_frames: Option<u64>,
    camera: Camera,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        let attrs = Window::default_attributes()
            .with_title("Vulfe")
            .with_inner_size(LogicalSize::new(1280, 720))
            .with_visible(false);
        let window = event_loop
            .create_window(attrs)
            .expect("Failed to crate window");
        let size = window.inner_size();
        let ctx = VulkanContext::new(&window);

        let mut renderer = Renderer::new(ctx, size.width, size.height);
        let scene = Scene::load_demo(&mut renderer);
        window.set_visible(true);

        self.window = Some(window);
        self.renderer = Some(renderer);
        self.scene = Some(scene);
        self.last_time = Instant::now()
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let now = Instant::now();
        let dt = (now - self.last_time).as_secs_f32();
        self.last_time = now;

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.update_swapchain = true;
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.left_mouse_down = state == ElementState::Pressed;
                if !self.left_mouse_down {
                    self.last_cursor_pos = None;
                }
            }
            WindowEvent::CursorMoved { position, .. } if self.left_mouse_down => {
                if let (Some((lx, ly)), Some(scene)) = (self.last_cursor_pos, &mut self.scene) {
                    scene.rotate_selected(
                        (position.x - lx) as f32 * dt,
                        (position.y - ly) as f32 * dt,
                    );
                }
                self.last_cursor_pos = Some((position.x, position.y));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scroll_y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 * 0.1,
                };
                self.camera.position.z += scroll_y * dt * 10.0;
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key.as_ref() {
                    Key::Character("+") => {
                        if let Some(scene) = &mut self.scene {
                            scene.select_next();
                        }
                    }
                    Key::Character("-") => {
                        if let Some(scene) = &mut self.scene {
                            scene.select_prev();
                        }
                    }
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(window), Some(renderer), Some(scene)) =
                    (&self.window, &mut self.renderer, &self.scene)
                {
                    let size = window.inner_size();
                    if size.width == 0 || size.height == 0 {
                        return;
                    }

                    if size.width == 0 || size.height == 0 {
                        return;
                    }

                    if size.width == 0 || size.height == 0 {
                        return;
                    }

                    if size.width == 0 || size.height == 0 {
                        return;
                    }

                    let aspect = size.width as f32 / size.height as f32;
                    let projection = self.camera.projection_matrix(aspect);

                    renderer.render_frame(
                        size.width,
                        size.height,
                        self.camera.view_matrix(),
                        projection,
                        &scene.draw_list(),
                    );
                    self.frame_count += 1;
                    if self
                        .exit_after_frames
                        .is_some_and(|limit| self.frame_count >= limit)
                    {
                        event_loop.exit();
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

    let camera = Camera::default();

    let mut app = App {
        window: None,
        renderer: None,
        scene: None,
        left_mouse_down: false,
        last_cursor_pos: None,
        last_time: Instant::now(),
        frame_count: 0,
        exit_after_frames,
        camera,
    };

    event_loop.run_app(&mut app).expect("Event loop error");
}
