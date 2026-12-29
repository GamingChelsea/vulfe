use glam::{EulerRot, Mat4, Quat, Vec3};
use vulfe_assets::{ktx::load_ktx, load_model, obj::load_obj};
use vulfe_renderer::{DrawItem, MeshHandle, Renderer, TextureHandle};

struct SceneObject {
    parts: Vec<(MeshHandle, TextureHandle)>,
    position: Vec3,
    rotation: Vec3,
}

pub struct Scene {
    objects: Vec<SceneObject>,
    cam_pos: Vec3,
    selected: usize,
}

impl Scene {
    pub fn load_demo(renderer: &mut Renderer) -> Self {
        let suzanne = renderer.upload_mesh(&load_obj("assets/suzanne.obj"));
        let textures = [
            renderer.upload_texture(&load_ktx("assets/suzanne0.ktx")),
            renderer.upload_texture(&load_ktx("assets/suzanne1.ktx")),
            renderer.upload_texture(&load_ktx("assets/suzanne2.ktx")),
        ];
        let helmet = renderer.upload_model(&load_model("assets/DamagedHelmet.glb"));

        let mut objects: Vec<SceneObject> = textures
            .into_iter()
            .enumerate()
            .map(|(i, tex)| SceneObject {
                parts: vec![(suzanne, tex)],
                position: Vec3::new((i as f32 - 1.0) * 3.0, 1.0, 0.0),
                rotation: Vec3::ZERO,
            })
            .collect();

        objects.push(SceneObject {
            parts: renderer.model_parts(helmet).to_vec(),
            position: Vec3::new(0.0, -1.0, 0.0),
            rotation: Vec3::ZERO,
        });

        Self {
            objects,
            cam_pos: Vec3::new(0.0, 0.0, -6.0),
            selected: 3,
        }
    }

    pub fn rotate_selected(&mut self, dx: f32, dy: f32) {
        if let Some(obj) = self.objects.get_mut(self.selected) {
            obj.rotation.x -= dy;
            obj.rotation.y += dx;
        }
    }

    pub fn zoom(&mut self, delta: f32) {
        self.cam_pos.z += delta;
    }

    pub fn select_next(&mut self) {
        let count = self.objects.len().max(1);
        self.selected = (self.selected + 1) % count;
    }

    pub fn select_prev(&mut self) {
        let count = self.objects.len().max(1);
        self.selected = (self.selected + count - 1) % count;
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::from_translation(self.cam_pos)
    }

    pub fn draw_list(&self) -> Vec<DrawItem> {
        self.objects
            .iter()
            .flat_map(|obj| {
                let rot = Quat::from_euler(
                    EulerRot::XYZ,
                    obj.rotation.x,
                    obj.rotation.y,
                    obj.rotation.z,
                );
                let transform = Mat4::from_translation(obj.position) * Mat4::from_quat(rot);
                obj.parts.iter().map(move |&(mesh, texture)| DrawItem {
                    mesh,
                    texture,
                    transform,
                })
            })
            .collect()
    }
}
