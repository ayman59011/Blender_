use crate::camera::OrbitCamera;
use crate::edit;
use crate::format_gltf;
use crate::format_obj;
use crate::math::{Ray, Vec2, Vec3};
use crate::scene::{AxisConstraint, Scene, ShadingMode, ToolMode, Transform};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LightPreset {
    Studio = 0,
    Warm = 1,
    Cool = 2,
}

impl LightPreset {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Warm,
            2 => Self::Cool,
            _ => Self::Studio,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum DragMode {
    None,
    Orbit,
    Transform { axis: AxisConstraint },
}

pub struct Engine {
    pub scene: Scene,
    pub camera: OrbitCamera,
    pub shading: ShadingMode,
    pub tool: ToolMode,
    pub axis: AxisConstraint,
    pub light_preset: LightPreset,
    pub show_grid: bool,
    pub status_message: String,
    pub state_version: u64,

    drag_mode: DragMode,
    down_pos: Vec2,
    last_pos: Vec2,
    moved_during_touch: bool,
    drag_undo_pushed: bool,
    last_two_dist: f32,
    last_two_mid: Vec2,
    two_finger_active: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            scene: Scene::default(),
            camera: OrbitCamera::default(),
            shading: ShadingMode::Solid,
            tool: ToolMode::Move,
            axis: AxisConstraint::All,
            light_preset: LightPreset::Studio,
            show_grid: true,
            status_message: "Ready".to_string(),
            state_version: 1,
            drag_mode: DragMode::None,
            down_pos: Vec2::ZERO,
            last_pos: Vec2::ZERO,
            moved_during_touch: false,
            drag_undo_pushed: false,
            last_two_dist: 0.0,
            last_two_mid: Vec2::ZERO,
            two_finger_active: false,
        }
    }
}

impl Engine {
    #[inline]
    pub fn mark_dirty(&mut self) {
        self.state_version = self.state_version.wrapping_add(1);
    }

    pub fn resize(&mut self, w: f32, h: f32) {
        self.camera.width = w.max(1.0);
        self.camera.height = h.max(1.0);
    }

    pub fn gizmo_length(&self) -> f32 {
        (self.camera.distance * 0.22).clamp(0.65, 5.0)
    }

    pub fn active_drag_axis(&self) -> Option<AxisConstraint> {
        match self.drag_mode {
            DragMode::Transform { axis } => Some(axis),
            _ => None,
        }
    }

    fn hit_test_gizmo(&self, sx: f32, sy: f32) -> Option<AxisConstraint> {
        if self.tool == ToolMode::Select {
            return None;
        }
        let obj = self.scene.selected()?;
        let ray = self.camera.screen_ray(sx, sy)?;
        let origin = obj.transform.position;
        let len = self.gizmo_length();
        let threshold = (len * 0.24).max(0.18);

        let axes = [
            (AxisConstraint::X, Vec3::X),
            (AxisConstraint::Y, Vec3::Y),
            (AxisConstraint::Z, Vec3::Z),
        ];
        let mut best: Option<(AxisConstraint, f32)> = None;
        for (axis, dir) in axes {
            let end = origin + dir * len;
            let (_, seg_u, dist) = ray.closest_to_segment(origin, end);
            if seg_u > 0.12 && dist < threshold && best.is_none_or(|b| dist < b.1) {
                best = Some((axis, dist));
            }
        }
        best.map(|b| b.0)
    }

    pub fn pick_object(&self, sx: f32, sy: f32) -> Option<u32> {
        let ray = self.camera.screen_ray(sx, sy)?;
        self.pick_object_ray(ray)
    }

    pub fn pick_object_ray(&self, ray: Ray) -> Option<u32> {
        let mut closest: Option<(u32, f32)> = None;
        for obj in &self.scene.objects {
            if !obj.visible {
                continue;
            }
            let model = obj.transform.to_mat4();
            let bounds = obj.mesh.world_bounds(model);
            let Some(box_t) = bounds.intersect_ray(ray) else {
                continue;
            };
            if closest.is_some_and(|c| box_t >= c.1) {
                continue;
            }
            let Some(inv) = model.inverse() else {
                continue;
            };
            let local_origin = inv.transform_point(ray.origin);
            let local_dir = inv.transform_vector(ray.dir);
            let dir_scale = local_dir.length();
            if dir_scale < 1e-6 {
                continue;
            }
            let local_ray = Ray::new(local_origin, local_dir);
            let mut hit_obj: Option<f32> = None;
            for tri in obj.mesh.indices.chunks_exact(3) {
                let v0 = obj.mesh.vertices[tri[0] as usize].position();
                let v1 = obj.mesh.vertices[tri[1] as usize].position();
                let v2 = obj.mesh.vertices[tri[2] as usize].position();
                if let Some(lt) = local_ray.intersect_triangle(v0, v1, v2) {
                    let wt = lt / dir_scale;
                    if hit_obj.is_none_or(|b| wt < b) {
                        hit_obj = Some(wt);
                    }
                }
            }
            if let Some(t) = hit_obj {
                if closest.is_none_or(|c| t < c.1) {
                    closest = Some((obj.id, t));
                }
            }
        }
        closest.map(|c| c.0)
    }

    pub fn touch_down(&mut self, x: f32, y: f32) {
        self.down_pos = Vec2::new(x, y);
        self.last_pos = Vec2::new(x, y);
        self.moved_during_touch = false;
        self.two_finger_active = false;
        self.drag_undo_pushed = false;

        if let Some(axis) = self.hit_test_gizmo(x, y) {
            self.drag_mode = DragMode::Transform { axis };
            return;
        }

        // Intuitive mobile UX: drag gizmo arrow to transform, OR use axis lock chips + drag on selected object!
        if self.tool != ToolMode::Select && self.axis != AxisConstraint::All {
            if let Some(picked) = self.pick_object(x, y) {
                if Some(picked) == self.scene.selected_id {
                    self.drag_mode = DragMode::Transform { axis: self.axis };
                    return;
                }
            }
        }

        self.drag_mode = DragMode::Orbit;
    }

    pub fn touch_move(&mut self, x: f32, y: f32) {
        let cur = Vec2::new(x, y);
        let dx = cur.x - self.last_pos.x;
        let dy = cur.y - self.last_pos.y;
        self.last_pos = cur;

        if self.two_finger_active {
            return;
        }
        if cur.distance(self.down_pos) > 10.0 {
            self.moved_during_touch = true;
        }

        match self.drag_mode {
            DragMode::Orbit => {
                self.camera.orbit(dx, dy);
            }
            DragMode::Transform { axis } => {
                if !self.drag_undo_pushed && self.moved_during_touch {
                    self.scene.push_undo();
                    self.drag_undo_pushed = true;
                }
                self.apply_drag_transform(axis, dx, dy);
                self.mark_dirty();
            }
            DragMode::None => {}
        }
    }

    pub fn touch_up(&mut self, x: f32, y: f32) {
        if !self.moved_during_touch && !self.two_finger_active {
            if let Some(hit_id) = self.pick_object(x, y) {
                self.scene.selected_id = Some(hit_id);
                if let Some(name) = self.scene.find(hit_id).map(|o| o.name.clone()) {
                    self.status_message = format!("Selected: {name}");
                }
                self.mark_dirty();
            } else if self.tool == ToolMode::Select {
                self.scene.selected_id = None;
                self.status_message = "Deselected".to_string();
                self.mark_dirty();
            }
        }
        self.drag_mode = DragMode::None;
        self.two_finger_active = false;
    }

    pub fn touch_two_finger(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, start: bool) {
        let p1 = Vec2::new(x1, y1);
        let p2 = Vec2::new(x2, y2);
        let dist = p1.distance(p2).max(1.0);
        let mid = Vec2::new((x1 + x2) * 0.5, (y1 + y2) * 0.5);

        if start || !self.two_finger_active {
            self.two_finger_active = true;
            self.drag_mode = DragMode::None;
            self.moved_during_touch = true;
            self.last_two_dist = dist;
            self.last_two_mid = mid;
            return;
        }
        let zoom_factor = dist / self.last_two_dist.max(1.0);
        self.camera.zoom(zoom_factor);
        self.camera
            .pan(mid.x - self.last_two_mid.x, mid.y - self.last_two_mid.y);
        self.last_two_dist = dist;
        self.last_two_mid = mid;
    }

    pub fn touch_two_finger_end(&mut self) {
        self.two_finger_active = false;
    }

    fn apply_drag_transform(&mut self, axis: AxisConstraint, dx_px: f32, dy_px: f32) {
        let vp = self.camera.view_proj();
        let right = self.camera.right();
        let up = self.camera.up();
        let world_per_px = (2.0
            * self.camera.distance
            * (self.camera.fovy_deg.to_radians() * 0.5).tan())
            / self.camera.height.max(1.0);

        let tool = self.tool;
        let Some(obj) = self.scene.selected_mut() else {
            return;
        };

        let axis_dir = axis.unit_dir();
        let signed_delta = if let Some(d) = axis_dir {
            // Project 3D axis onto screen space so dragging visually matches arrow direction.
            let p0 = vp.mul_vec4(crate::math::Vec4::new(
                obj.transform.position.x,
                obj.transform.position.y,
                obj.transform.position.z,
                1.0,
            ));
            let p1 = vp.mul_vec4(crate::math::Vec4::new(
                obj.transform.position.x + d.x,
                obj.transform.position.y + d.y,
                obj.transform.position.z + d.z,
                1.0,
            ));
            let s0 = p0.perspective_div();
            let s1 = p1.perspective_div();
            let screen_axis = Vec2::new(s1.x - s0.x, -(s1.y - s0.y));
            let len = screen_axis.length();
            if len > 1e-4 {
                let dir2 = screen_axis * (1.0 / len);
                dir2.x * dx_px + dir2.y * dy_px
            } else {
                dx_px - dy_px
            }
        } else {
            dx_px - dy_px
        };

        match tool {
            ToolMode::Move => {
                if let Some(d) = axis_dir {
                    obj.transform.position += d * (signed_delta * world_per_px);
                } else {
                    obj.transform.position +=
                        right * (dx_px * world_per_px) - up * (dy_px * world_per_px);
                }
            }
            ToolMode::Rotate => {
                let rad = signed_delta * 0.012;
                match axis {
                    AxisConstraint::X => obj.transform.rotation.x += rad,
                    AxisConstraint::Y => obj.transform.rotation.y += rad,
                    AxisConstraint::Z => obj.transform.rotation.z += rad,
                    AxisConstraint::All => {
                        obj.transform.rotation.y += dx_px * 0.012;
                        obj.transform.rotation.x += dy_px * 0.012;
                    }
                }
            }
            ToolMode::Scale => {
                let factor = (1.0 + signed_delta * 0.008).clamp(0.75, 1.35);
                match axis {
                    AxisConstraint::X => obj.transform.scale.x = (obj.transform.scale.x * factor).clamp(0.05, 50.0),
                    AxisConstraint::Y => obj.transform.scale.y = (obj.transform.scale.y * factor).clamp(0.05, 50.0),
                    AxisConstraint::Z => obj.transform.scale.z = (obj.transform.scale.z * factor).clamp(0.05, 50.0),
                    AxisConstraint::All => {
                        obj.transform.scale = Vec3::new(
                            (obj.transform.scale.x * factor).clamp(0.05, 50.0),
                            (obj.transform.scale.y * factor).clamp(0.05, 50.0),
                            (obj.transform.scale.z * factor).clamp(0.05, 50.0),
                        );
                    }
                }
            }
            ToolMode::Select => {}
        }
    }

    pub fn frame_selected_or_all(&mut self) {
        if let Some(obj) = self.scene.selected() {
            self.camera.frame_bounds(obj.world_bounds());
        } else {
            self.camera.frame_bounds(self.scene.scene_bounds());
        }
    }

    pub fn import_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<usize, String> {
        let lower = name.to_ascii_lowercase();
        let imported = if lower.ends_with(".obj") {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| "OBJ file is not valid UTF-8 text".to_string())?;
            format_obj::parse_obj(text)?
        } else if lower.ends_with(".glb")
            || lower.ends_with(".gltf")
            || (bytes.len() >= 4 && &bytes[0..4] == b"glTF")
        {
            format_gltf::parse_gltf_or_glb(bytes)?
        } else {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| "Unsupported binary format (use .obj, .glb, or .gltf)".to_string())?;
            if text.trim_start().starts_with('{') {
                format_gltf::parse_gltf_or_glb(bytes)?
            } else {
                format_obj::parse_obj(text)?
            }
        };

        self.scene.push_undo();
        let count = imported.len();
        let mut last_id = None;
        for item in imported {
            let id = self.scene.add_object_no_undo(&item.name, item.mesh);
            if let Some(obj) = self.scene.find_mut(id) {
                obj.material.base_color = item.color;
            }
            last_id = Some(id);
        }
        if let Some(id) = last_id {
            self.scene.selected_id = Some(id);
        }
        self.camera.frame_bounds(self.scene.scene_bounds());
        self.status_message = format!("Imported {count} object(s) from {name}");
        self.mark_dirty();
        Ok(count)
    }

    pub fn export_obj_string(&self) -> String {
        format_obj::export_obj(&self.scene.objects)
    }

    /// Runs a mesh/object edit action on the currently selected object.
    pub fn edit_action(&mut self, action: i32) -> Result<String, String> {
        if self.scene.selected_id.is_none() && action != 5 {
            return Err("No object selected".to_string());
        }
        let res = match action {
            0 => {
                // Subdivide
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::subdivide(obj.mesh_mut())?;
                Ok(format!("Subdivided ({} tris)", obj.mesh.tri_count()))
            }
            1 => {
                // Smooth
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::smooth_vertices(obj.mesh_mut(), 0.55, 2);
                Ok("Applied Laplacian Smooth".to_string())
            }
            2 => {
                // Mirror X
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::mirror_x(obj.mesh_mut());
                Ok("Mirrored on X".to_string())
            }
            3 => {
                // Recalculate normals
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                obj.mesh_mut().recompute_normals();
                Ok("Normals recalculated".to_string())
            }
            4 => {
                // Duplicate (shares Arc<Mesh> until edited!)
                self.scene.duplicate_selected();
                Ok("Duplicated object".to_string())
            }
            5 => {
                // Frame All
                self.camera.frame_bounds(self.scene.scene_bounds());
                Ok("Framed scene".to_string())
            }
            6 => {
                // Delete
                self.scene.delete_selected();
                Ok("Deleted object".to_string())
            }
            7 => {
                // Toggle Smooth / Flat shading
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                let next = !obj.mesh.smooth_shaded;
                obj.mesh_mut().set_shading(next);
                Ok(if next { "Shade Smooth" } else { "Shade Flat" }.to_string())
            }
            8 => {
                // Reset Transform
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                obj.transform = Transform::default();
                obj.transform.position.y = 0.9;
                Ok("Reset transform".to_string())
            }
            9 => {
                // Twist Y modifier
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::twist_y(obj.mesh_mut(), 0.55);
                Ok("Applied Twist Y".to_string())
            }
            10 => {
                // Flip normals
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::flip_normals(obj.mesh_mut());
                Ok("Flipped normals".to_string())
            }
            11 => {
                // Center origin
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::center_origin(obj.mesh_mut());
                Ok("Centered origin".to_string())
            }
            _ => Err("Unknown edit action".to_string()),
        };
        if res.is_ok() {
            self.mark_dirty();
        }
        res
    }

    pub fn json_escape(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {}
                c => out.push(c),
            }
        }
        out
    }

    pub fn state_json(&self, fps: f32) -> String {
        let sel = self.scene.selected();
        let (sel_id, sel_name, pos, rot, scale, color, met, rough, smooth) = if let Some(o) = sel {
            (
                o.id as i32,
                Self::json_escape(&o.name),
                o.transform.position,
                o.transform.rotation,
                o.transform.scale,
                o.material.base_color,
                o.material.metallic,
                o.material.roughness,
                o.mesh.smooth_shaded,
            )
        } else {
            (
                -1,
                String::new(),
                Vec3::ZERO,
                Vec3::ZERO,
                Vec3::ONE,
                [0.8, 0.8, 0.8],
                0.0,
                0.5,
                false,
            )
        };

        let mut objs = String::from("[");
        for (i, o) in self.scene.objects.iter().enumerate() {
            if i > 0 {
                objs.push(',');
            }
            objs.push_str(&format!(
                "{{\"id\":{},\"name\":\"{}\",\"vis\":{},\"verts\":{},\"tris\":{},\"col\":[{:.3},{:.3},{:.3}]}}",
                o.id,
                Self::json_escape(&o.name),
                o.visible,
                o.mesh.vertices.len(),
                o.mesh.tri_count(),
                o.material.base_color[0],
                o.material.base_color[1],
                o.material.base_color[2]
            ));
        }
        objs.push(']');

        format!(
            concat!(
                "{{\"stateVersion\":{},\"objects\":{},\"selId\":{},\"selName\":\"{}\",",
                "\"pos\":[{:.2},{:.2},{:.2}],\"rot\":[{:.1},{:.1},{:.1}],\"scale\":[{:.2},{:.2},{:.2}],",
                "\"color\":[{:.3},{:.3},{:.3}],\"metallic\":{:.2},\"roughness\":{:.2},\"smooth\":{},",
                "\"verts\":{},\"tris\":{},\"count\":{},\"fps\":{:.0},",
                "\"shading\":{},\"tool\":{},\"axis\":{},\"ortho\":{},\"grid\":{},",
                "\"canUndo\":{},\"canRedo\":{},\"undoCount\":{},\"light\":{},\"status\":\"{}\"}}"
            ),
            self.state_version,
            objs,
            sel_id,
            sel_name,
            pos.x,
            pos.y,
            pos.z,
            rot.x.to_degrees(),
            rot.y.to_degrees(),
            rot.z.to_degrees(),
            scale.x,
            scale.y,
            scale.z,
            color[0],
            color[1],
            color[2],
            met,
            rough,
            smooth,
            self.scene.total_verts(),
            self.scene.total_tris(),
            self.scene.objects.len(),
            fps,
            self.shading as i32,
            self.tool as i32,
            self.axis as i32,
            self.camera.ortho,
            self.show_grid,
            self.scene.can_undo(),
            self.scene.can_redo(),
            self.scene.undo_count(),
            self.light_preset as i32,
            Self::json_escape(&self.status_message)
        )
    }
}
