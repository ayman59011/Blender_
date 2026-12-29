use crate::math::{Aabb, Mat4, Ray, Vec3, Vec4, EPS, PI};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UpAxis {
    YUp = 0,
    ZUp = 1,
}

impl UpAxis {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::ZUp,
            _ => Self::YUp,
        }
    }

    pub fn world_up(self) -> Vec3 {
        match self {
            Self::YUp => Vec3::Y,
            Self::ZUp => Vec3::Z,
        }
    }
}

pub struct OrbitCamera {
    pub target: Vec3,
    /// Horizontal orbit angle in radians.
    pub yaw: f32,
    /// Vertical elevation angle in radians.
    pub pitch: f32,
    pub distance: f32,
    pub fovy_deg: f32,
    pub ortho: bool,
    pub up_axis: UpAxis,
    pub near: f32,
    pub far: f32,
    pub width: f32,
    pub height: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 0.9, 0.0),
            yaw: 0.72,
            pitch: 0.48,
            distance: 6.2,
            fovy_deg: 46.0,
            ortho: false,
            up_axis: UpAxis::YUp,
            near: 0.05,
            far: 400.0,
            width: 1080.0,
            height: 1920.0,
        }
    }
}

impl OrbitCamera {
    pub fn clone_for_split(&self) -> Self {
        Self {
            target: self.target,
            yaw: self.yaw,
            pitch: self.pitch,
            distance: self.distance,
            fovy_deg: self.fovy_deg,
            ortho: self.ortho,
            up_axis: self.up_axis,
            near: self.near,
            far: self.far,
            width: self.width,
            height: self.height,
        }
    }

    #[inline]
    pub fn world_up(&self) -> Vec3 {
        self.up_axis.world_up()
    }

    pub fn eye(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        match self.up_axis {
            UpAxis::YUp => {
                self.target
                    + Vec3::new(cp * sy * self.distance, sp * self.distance, cp * cy * self.distance)
            }
            UpAxis::ZUp => {
                // Blender Desktop convention: Front is -Y looking toward +Y, Right is +X, Top is +Z
                self.target
                    + Vec3::new(
                        cp * sy * self.distance,
                        -cp * cy * self.distance,
                        sp * self.distance,
                    )
            }
        }
    }

    pub fn forward(&self) -> Vec3 {
        let fallback = match self.up_axis {
            UpAxis::YUp => Vec3::new(0.0, 0.0, -1.0),
            UpAxis::ZUp => Vec3::new(0.0, 1.0, 0.0),
        };
        (self.target - self.eye()).normalized_or(fallback)
    }

    pub fn right(&self) -> Vec3 {
        let cross = self.forward().cross(self.world_up());
        if cross.length() > EPS {
            cross.normalized()
        } else {
            let (sy, cy) = self.yaw.sin_cos();
            match self.up_axis {
                UpAxis::YUp => Vec3::new(cy, 0.0, -sy),
                UpAxis::ZUp => Vec3::new(cy, sy, 0.0),
            }
        }
    }

    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward()).normalized_or(self.world_up())
    }

    pub fn aspect(&self) -> f32 {
        (self.width / self.height.max(1.0)).max(0.1)
    }

    pub fn view_matrix(&self) -> Mat4 {
        let up = if self.pitch.abs() > PI * 0.495 {
            let (sy, cy) = self.yaw.sin_cos();
            match self.up_axis {
                UpAxis::YUp => {
                    let sign = if self.pitch > 0.0 { -1.0 } else { 1.0 };
                    Vec3::new(sy * sign, 0.0, cy * sign)
                }
                UpAxis::ZUp => {
                    let sign = if self.pitch > 0.0 { 1.0 } else { -1.0 };
                    Vec3::new(-sy * sign, cy * sign, 0.0)
                }
            }
        } else {
            self.world_up()
        };
        Mat4::look_at(self.eye(), self.target, up)
    }

    pub fn proj_matrix(&self) -> Mat4 {
        let aspect = self.aspect();
        if self.ortho {
            let half_h = self.distance * (self.fovy_deg.to_radians() * 0.5).tan();
            let half_w = half_h * aspect;
            Mat4::ortho(-half_w, half_w, -half_h, half_h, -self.far * 0.5, self.far)
        } else {
            Mat4::perspective(self.fovy_deg.to_radians(), aspect, self.near, self.far)
        }
    }

    pub fn view_proj(&self) -> Mat4 {
        self.proj_matrix() * self.view_matrix()
    }

    pub fn orbit(&mut self, dx_px: f32, dy_px: f32) {
        let sens = 0.0075;
        self.yaw -= dx_px * sens;
        self.pitch = (self.pitch + dy_px * sens).clamp(-PI * 0.498, PI * 0.498);
    }

    pub fn pan(&mut self, dx_px: f32, dy_px: f32) {
        let world_per_px =
            (2.0 * self.distance * (self.fovy_deg.to_radians() * 0.5).tan()) / self.height.max(1.0);
        let right = self.right();
        let up = self.up();
        self.target -= right * (dx_px * world_per_px);
        self.target += up * (dy_px * world_per_px);
    }

    pub fn zoom(&mut self, factor: f32) {
        if factor > 0.0 {
            self.distance = (self.distance / factor).clamp(0.4, 150.0);
        }
    }

    pub fn set_preset(&mut self, preset: i32) {
        match preset {
            0 => {
                // Front
                self.yaw = 0.0;
                self.pitch = 0.0;
            }
            1 => {
                // Right
                self.yaw = PI * 0.5;
                self.pitch = 0.0;
            }
            2 => {
                // Top
                self.yaw = 0.0;
                self.pitch = PI * 0.497;
            }
            3 => {
                // Back
                self.yaw = PI;
                self.pitch = 0.0;
            }
            4 => {
                // Left
                self.yaw = -PI * 0.5;
                self.pitch = 0.0;
            }
            _ => {
                // Iso / Perspective 3/4
                self.yaw = 0.72;
                self.pitch = 0.48;
            }
        }
    }

    pub fn frame_bounds(&mut self, bounds: Aabb) {
        if !bounds.is_valid() {
            self.target = match self.up_axis {
                UpAxis::YUp => Vec3::new(0.0, 0.9, 0.0),
                UpAxis::ZUp => Vec3::new(0.0, 0.0, 0.9),
            };
            self.distance = 6.2;
            return;
        }
        self.target = bounds.center();
        let radius = bounds.radius();
        let half_fov = self.fovy_deg.to_radians() * 0.5;
        let dist = (radius / half_fov.sin().max(0.1)) * 1.45;
        self.distance = dist.clamp(0.8, 120.0);
    }

    pub fn screen_ray(&self, sx: f32, sy: f32) -> Option<Ray> {
        let vp = self.view_proj();
        let inv = vp.inverse()?;
        let ndc_x = (2.0 * sx / self.width.max(1.0)) - 1.0;
        let ndc_y = 1.0 - (2.0 * sy / self.height.max(1.0));
        let near = inv.mul_vec4(Vec4::new(ndc_x, ndc_y, -1.0, 1.0)).perspective_div();
        let far = inv.mul_vec4(Vec4::new(ndc_x, ndc_y, 1.0, 1.0)).perspective_div();
        Some(Ray::new(near, far - near))
    }
}
