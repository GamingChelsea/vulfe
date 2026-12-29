use glam::{Mat4, Quat, Vec3};

pub struct Camera {
    pub position: Vec3,
    pub orientation: Quat,
    pub fov_y_rad: f32,
    pub near: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            position: Vec3::new(0.0, 0.0, 6.0),
            orientation: Quat::IDENTITY,
            fov_y_rad: 45_f32.to_radians(),
            near: 0.1,
        }
    }
}

impl Camera {
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::from_rotation_translation(self.orientation, self.position).inverse()
    }

    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        let mut proj = Mat4::perspective_infinite_reverse_rh(self.fov_y_rad, aspect, self.near);
        proj.y_axis.y *= -1.0;
        proj
    }
}
