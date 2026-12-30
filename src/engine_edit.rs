//! Edit Mode (`BMesh`), Selection gestures (Box/Lasso/Knife), CSG Booleans,
//! Curves, Spin/Lathe, 3D Text, and Procedural Generators implemented on `Engine`.

use crate::bmesh::{edge_key, point_in_polygon_2d, BMesh, FalloffType, SelectElement};
use crate::boolean_csg::{boolean_op, BooleanOp};
use crate::camera::UpAxis;
use crate::curves_gen::{
    curve_to_mesh, generate_arch, generate_gear, generate_pipe, generate_stairs,
    generate_suzanne_lite, generate_terrain, spin_lathe, text_to_mesh, CurveData, CurveType,
};
use crate::engine::{DragMode, EditDragState, Engine, GizmoHandle};
use crate::math::{Mat4, Quat, Ray, Vec2, Vec3, Vec4, EPS};
use crate::scene::{InteractionMode, ToolMode};
use std::collections::HashSet;

impl Engine {
    /// Projects a world-space point into viewport screen pixels (top-left origin).
    pub(crate) fn world_to_screen(&self, p: Vec3) -> Option<Vec2> {
        let clip = self
            .camera
            .view_proj()
            .mul_vec4(Vec4::new(p.x, p.y, p.z, 1.0));
        if clip.w <= 1e-4 {
            return None;
        }
        let ndc = clip.perspective_div();
        if ndc.z < -1.0 || ndc.z > 1.0 {
            return None;
        }
        let sx = (ndc.x * 0.5 + 0.5) * self.camera.width;
        let sy = (1.0 - (ndc.y * 0.5 + 0.5)) * self.camera.height;
        Some(Vec2::new(sx, sy))
    }

    pub(crate) fn edit_active_model_matrix(&self) -> Option<Mat4> {
        let id = self.edit_object_id?;
        self.scene.find(id)?;
        Some(self.scene.world_matrix(id))
    }

    /// Collects the unique BMesh vertex indices implied by the current element selection.
    pub fn edit_selected_vert_indices(&self) -> Vec<u32> {
        let Some(ref bm) = self.edit_bmesh else {
            return Vec::new();
        };
        let mut out: HashSet<u32> = HashSet::new();
        match self.edit_element {
            SelectElement::Vertex => {
                for &vi in &self.edit_sel_verts {
                    if (vi as usize) < bm.verts.len() {
                        out.insert(vi);
                    }
                }
            }
            SelectElement::Edge => {
                for &(a, b) in &self.edit_sel_edges {
                    if (a as usize) < bm.verts.len() {
                        out.insert(a);
                    }
                    if (b as usize) < bm.verts.len() {
                        out.insert(b);
                    }
                }
            }
            SelectElement::Face => {
                for &fi in &self.edit_sel_faces {
                    if let Some(f) = bm.faces.get(fi) {
                        for &vi in &f.verts {
                            if (vi as usize) < bm.verts.len() {
                                out.insert(vi);
                            }
                        }
                    }
                }
            }
        }
        let mut vec: Vec<u32> = out.into_iter().collect();
        vec.sort_unstable();
        vec
    }

    fn edit_selected_edge_list(&self) -> Vec<(u32, u32)> {
        let Some(ref bm) = self.edit_bmesh else {
            return Vec::new();
        };
        let valid: HashSet<(u32, u32)> = bm.edge_list().into_iter().collect();
        let mut out: HashSet<(u32, u32)> = HashSet::new();
        match self.edit_element {
            SelectElement::Edge => {
                for &e in &self.edit_sel_edges {
                    let ek = edge_key(e.0, e.1);
                    if valid.contains(&ek) {
                        out.insert(ek);
                    }
                }
            }
            SelectElement::Face => {
                for &fi in &self.edit_sel_faces {
                    if let Some(f) = bm.faces.get(fi) {
                        for i in 0..f.verts.len() {
                            let ek = edge_key(f.verts[i], f.verts[(i + 1) % f.verts.len()]);
                            if valid.contains(&ek) {
                                out.insert(ek);
                            }
                        }
                    }
                }
            }
            SelectElement::Vertex => {
                for &(a, b) in &valid {
                    if self.edit_sel_verts.contains(&a) && self.edit_sel_verts.contains(&b) {
                        out.insert((a, b));
                    }
                }
            }
        }
        let mut vec: Vec<(u32, u32)> = out.into_iter().collect();
        vec.sort_unstable();
        vec
    }

    fn edit_selection_local_center(&self) -> Option<Vec3> {
        let bm = self.edit_bmesh.as_ref()?;
        let verts = self.edit_selected_vert_indices();
        if verts.is_empty() {
            return None;
        }
        let mut sum = Vec3::ZERO;
        let mut cnt = 0usize;
        for vi in verts {
            if let Some(v) = bm.verts.get(vi as usize) {
                sum += v.pos;
                cnt += 1;
            }
        }
        if cnt == 0 {
            None
        } else {
            Some(sum * (1.0 / cnt as f32))
        }
    }

    pub fn edit_selection_world_center(&self) -> Option<Vec3> {
        if self.mode != InteractionMode::Edit {
            return None;
        }
        let local = self.edit_selection_local_center()?;
        let wm = self.edit_active_model_matrix()?;
        Some(wm.transform_point(local))
    }

    pub fn edit_stats_string(&self) -> String {
        if self.mode != InteractionMode::Edit {
            return String::new();
        }
        let Some(ref bm) = self.edit_bmesh else {
            return String::new();
        };
        let edges = bm.edge_list().len();
        match self.edit_element {
            SelectElement::Vertex => format!("V {}/{}", self.edit_sel_verts.len(), bm.verts.len()),
            SelectElement::Edge => format!("E {}/{}", self.edit_sel_edges.len(), edges),
            SelectElement::Face => format!("F {}/{}", self.edit_sel_faces.len(), bm.faces.len()),
        }
    }

    pub fn exit_edit_mode_silent(&mut self) {
        self.mode = InteractionMode::Object;
        self.edit_bmesh = None;
        self.edit_object_id = None;
        self.edit_sel_verts.clear();
        self.edit_sel_edges.clear();
        self.edit_sel_faces.clear();
        self.edit_active_edge = None;
        self.edit_active_face = None;
        self.edit_gesture_pts.clear();
        self.edit_drag = None;
        self.edit_undo_stack.clear();
        self.exit_sculpt_mode_silent();
        if matches!(
            self.tool,
            ToolMode::BoxSelect | ToolMode::LassoSelect | ToolMode::Knife
        ) {
            self.tool = ToolMode::Move;
        }
    }

    /// Ensures `edit_bmesh` and selections stay valid after a scene `undo`/`redo`.
    pub fn after_scene_undo_redo(&mut self) {
        if self.mode != InteractionMode::Edit {
            return;
        }
        let Some(id) = self.edit_object_id else {
            self.exit_edit_mode_silent();
            return;
        };
        let Some(obj) = self.scene.find(id) else {
            self.exit_edit_mode_silent();
            return;
        };
        let bm = BMesh::from_mesh(&obj.mesh);
        let v_len = bm.verts.len();
        let f_len = bm.faces.len();
        let valid_edges: HashSet<(u32, u32)> = bm.edge_list().into_iter().collect();
        self.edit_sel_verts.retain(|&vi| (vi as usize) < v_len);
        self.edit_sel_faces.retain(|&fi| fi < f_len);
        self.edit_sel_edges.retain(|e| valid_edges.contains(e));
        if let Some(ae) = self.edit_active_edge {
            if !valid_edges.contains(&ae) {
                self.edit_active_edge = self.edit_sel_edges.iter().next().copied();
            }
        }
        if let Some(af) = self.edit_active_face {
            if af >= f_len {
                self.edit_active_face = self.edit_sel_faces.iter().next().copied();
            }
        }
        self.edit_bmesh = Some(bm);
        self.edit_drag = None;
    }

    pub fn set_mode(&mut self, mode: InteractionMode) -> Result<String, String> {
        if mode == self.mode {
            return Ok(match mode {
                InteractionMode::Object => "Object Mode".to_string(),
                InteractionMode::Edit => "Edit Mode".to_string(),
                InteractionMode::Sculpt => "Sculpt Mode".to_string(),
                InteractionMode::VertexPaint => "Vertex Paint".to_string(),
                InteractionMode::TexturePaint => "Texture Paint".to_string(),
            });
        }
        match mode {
            InteractionMode::Sculpt => self.enter_sculpt_mode(),
            InteractionMode::VertexPaint | InteractionMode::TexturePaint => {
                self.enter_paint_mode(mode)
            }
            InteractionMode::Edit => {
                if self.mode == InteractionMode::Sculpt {
                    self.exit_sculpt_mode_silent();
                }
                let obj = self
                    .scene
                    .selected()
                    .ok_or_else(|| "Select an object to enter Edit Mode".to_string())?;
                if self.scene.is_object_effectively_locked(obj) {
                    return Err("Object is locked".to_string());
                }
                let bm = BMesh::from_mesh(&obj.mesh);
                let id = obj.id;
                let vc = bm.verts.len();
                let ec = bm.edge_list().len();
                let fc = bm.faces.len();
                self.edit_sel_verts.clear();
                self.edit_sel_edges.clear();
                self.edit_sel_faces.clear();
                self.edit_active_edge = None;
                self.edit_active_face = None;
                self.edit_gesture_pts.clear();
                self.edit_drag = None;
                self.edit_undo_stack.clear();
                // Pre-select the first face/edge/vert so user gets immediate visual feedback
                if fc > 0 {
                    self.edit_sel_faces.insert(0);
                    self.edit_active_face = Some(0);
                }
                self.edit_bmesh = Some(bm);
                self.edit_object_id = Some(id);
                self.mode = InteractionMode::Edit;
                self.scene.select_only(id);
                if matches!(self.tool, ToolMode::Select | ToolMode::Cursor | ToolMode::Measure) {
                    self.tool = ToolMode::Move;
                }
                let msg = format!("Edit Mode (V:{vc} E:{ec} F:{fc})");
                self.status_message = msg.clone();
                self.bump_overlay();
                self.mark_dirty();
                Ok(msg)
            }
            InteractionMode::Object => {
                if self.mode == InteractionMode::Edit {
                    self.sync_edit_bmesh_to_object();
                }
                self.exit_edit_mode_silent();
                let msg = "Object Mode".to_string();
                self.status_message = msg.clone();
                self.bump_overlay();
                self.mark_dirty();
                Ok(msg)
            }
        }
    }

    pub fn set_edit_element(&mut self, elem: SelectElement) {
        if self.edit_element == elem {
            return;
        }
        // Convert existing selection gently when switching element modes
        if let Some(ref bm) = self.edit_bmesh {
            match (self.edit_element, elem) {
                (SelectElement::Face, SelectElement::Edge) => {
                    let mut next = HashSet::new();
                    for &fi in &self.edit_sel_faces {
                        if let Some(f) = bm.faces.get(fi) {
                            for i in 0..f.verts.len() {
                                next.insert(edge_key(f.verts[i], f.verts[(i + 1) % f.verts.len()]));
                            }
                        }
                    }
                    self.edit_sel_edges = next;
                    self.edit_active_edge = self.edit_sel_edges.iter().next().copied();
                }
                (SelectElement::Face, SelectElement::Vertex) => {
                    let mut next = HashSet::new();
                    for &fi in &self.edit_sel_faces {
                        if let Some(f) = bm.faces.get(fi) {
                            for &vi in &f.verts {
                                next.insert(vi);
                            }
                        }
                    }
                    self.edit_sel_verts = next;
                }
                (SelectElement::Edge, SelectElement::Vertex) => {
                    let mut next = HashSet::new();
                    for &(a, b) in &self.edit_sel_edges {
                        next.insert(a);
                        next.insert(b);
                    }
                    self.edit_sel_verts = next;
                }
                (SelectElement::Vertex, SelectElement::Edge) => {
                    let next: HashSet<(u32, u32)> = bm
                        .edge_list()
                        .into_iter()
                        .filter(|&(a, b)| {
                            self.edit_sel_verts.contains(&a) && self.edit_sel_verts.contains(&b)
                        })
                        .collect();
                    self.edit_sel_edges = next;
                    self.edit_active_edge = self.edit_sel_edges.iter().next().copied();
                }
                (SelectElement::Vertex, SelectElement::Face) => {
                    let next: HashSet<usize> = bm
                        .faces
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.verts.iter().all(|v| self.edit_sel_verts.contains(v)))
                        .map(|(i, _)| i)
                        .collect();
                    self.edit_sel_faces = next;
                    self.edit_active_face = self.edit_sel_faces.iter().next().copied();
                }
                (SelectElement::Edge, SelectElement::Face) => {
                    let next: HashSet<usize> = bm
                        .faces
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| {
                            (0..f.verts.len()).all(|i| {
                                self.edit_sel_edges.contains(&edge_key(
                                    f.verts[i],
                                    f.verts[(i + 1) % f.verts.len()],
                                ))
                            })
                        })
                        .map(|(i, _)| i)
                        .collect();
                    self.edit_sel_faces = next;
                    self.edit_active_face = self.edit_sel_faces.iter().next().copied();
                }
                _ => {}
            }
        }
        self.edit_element = elem;
        self.status_message = match elem {
            SelectElement::Vertex => "Select: Vertex".to_string(),
            SelectElement::Edge => "Select: Edge".to_string(),
            SelectElement::Face => "Select: Face".to_string(),
        };
        self.bump_overlay();
        self.mark_dirty();
    }

    pub fn set_proportional_edit(&mut self, enabled: bool, radius: f32, falloff: FalloffType) {
        self.prop_edit_enabled = enabled;
        self.prop_edit_radius = radius.clamp(0.1, 20.0);
        self.prop_edit_falloff = falloff;
        self.status_message = if enabled {
            format!("Proportional ON (r={:.2})", self.prop_edit_radius)
        } else {
            "Proportional OFF".to_string()
        };
        self.bump_overlay();
        self.mark_dirty();
    }

    pub fn sync_edit_bmesh_to_object(&mut self) {
        let (Some(id), Some(ref bm)) = (self.edit_object_id, &self.edit_bmesh) else {
            return;
        };
        let mut new_mesh = bm.to_mesh();
        if let Some(obj) = self.scene.find_mut(id) {
            new_mesh.smooth_shaded = obj.mesh.smooth_shaded;
            new_mesh.revision = obj.mesh.revision.wrapping_add(1).max(1);
            *obj.mesh_mut() = new_mesh;
            // Clear parametric curve metadata once mesh topology is hand-edited
            obj.curve = None;
        }
    }

    pub(crate) fn begin_edit_transform_drag(&mut self, handle: GizmoHandle, sx: f32, sy: f32) {
        let sel_verts = self.edit_selected_vert_indices();
        let (Some(ref bm), Some(wm), Some(pivot_local)) = (
            &self.edit_bmesh,
            self.edit_active_model_matrix(),
            self.edit_selection_local_center(),
        ) else {
            self.drag_mode = DragMode::Orbit;
            return;
        };
        if sel_verts.is_empty() {
            self.drag_mode = DragMode::Orbit;
            return;
        }

        let pivot_world = wm.transform_point(pivot_local);
        let basis = self.gizmo_basis();
        let initial_verts: Vec<Vec3> = bm.verts.iter().map(|v| v.pos).collect();
        let seed_set: HashSet<u32> = sel_verts.iter().copied().collect();
        let radius = if self.prop_edit_enabled {
            self.prop_edit_radius
        } else {
            0.0
        };
        let weights = bm.compute_proportional_weights(&seed_set, radius, self.prop_edit_falloff);

        let plane_start = self.camera.screen_ray(sx, sy).and_then(|ray| match self.tool {
            ToolMode::Move => {
                let (n, _, _) = Self::plane_spec(handle, basis)?;
                ray.intersect_plane(pivot_world, n).map(|t| ray.at(t))
            }
            ToolMode::Rotate => {
                let n = Self::axis_vec(handle, basis)?;
                ray.intersect_plane(pivot_world, n).map(|t| ray.at(t))
            }
            _ => None,
        });

        self.edit_drag = Some(EditDragState {
            initial_verts,
            weights,
            pivot_local,
        });
        self.drag_mode = DragMode::EditTransform { handle };
        self.drag_pivot_world = pivot_world;
        self.drag_basis = basis;
        self.drag_plane_start = plane_start;
        self.drag_total_px = Vec2::ZERO;
        self.drag_live_label.clear();
    }

    pub(crate) fn apply_edit_drag_transform(&mut self, handle: GizmoHandle, cur_x: f32, cur_y: f32) {
        let (Some(ref drag), Some(wm)) = (&self.edit_drag, self.edit_active_model_matrix()) else {
            return;
        };
        let Some(wm_inv) = wm.inverse() else {
            return;
        };

        let world_per_px = (2.0
            * self.camera.distance
            * (self.camera.fovy_deg.to_radians() * 0.5).tan())
            / self.camera.height.max(1.0);
        let pivot_world = self.drag_pivot_world;
        let pivot_local = drag.pivot_local;
        let basis = self.drag_basis;

        // Compute target world-space transform function delta as a matrix around pivot_world
        let (xform_local, label) = match self.tool {
            ToolMode::Move => {
                let delta_w = if let Some(d) = Self::axis_vec(handle, basis) {
                    let raw = self.project_total_delta_along(d) * world_per_px;
                    let snapped = self.maybe_snap(raw, self.snap.move_step);
                    (
                        d * snapped,
                        format!("Edit Move {}: {:+.2}", Self::handle_label(handle), snapped),
                    )
                } else if let Some((normal, u_ax, v_ax)) = Self::plane_spec(handle, basis) {
                    let mut dw = Vec3::ZERO;
                    let mut lbl = format!("Edit Move {}", Self::handle_label(handle));
                    if let (Some(start), Some(ray)) =
                        (self.drag_plane_start, self.camera.screen_ray(cur_x, cur_y))
                    {
                        if let Some(t) = ray.intersect_plane(pivot_world, normal) {
                            let raw_d = ray.at(t) - start;
                            let du = self.maybe_snap(raw_d.dot(u_ax), self.snap.move_step);
                            let dv = self.maybe_snap(raw_d.dot(v_ax), self.snap.move_step);
                            dw = u_ax * du + v_ax * dv;
                            lbl = format!(
                                "Edit Move {}: {:+.2}, {:+.2}",
                                Self::handle_label(handle),
                                du,
                                dv
                            );
                        }
                    }
                    (dw, lbl)
                } else {
                    let raw = self.camera.right() * (self.drag_total_px.x * world_per_px)
                        - self.camera.up() * (self.drag_total_px.y * world_per_px);
                    let dw = self.maybe_snap_vec3(raw);
                    (
                        dw,
                        format!("Edit Move: {:+.2}, {:+.2}, {:+.2}", dw.x, dw.y, dw.z),
                    )
                };
                let delta_l = wm_inv.transform_vector(delta_w.0);
                (Mat4::from_translation(delta_l), delta_w.1)
            }
            ToolMode::Rotate => {
                let (rot_q, lbl) = if let Some(axis_dir) = Self::axis_vec(handle, basis) {
                    let mut raw_rad = (self.drag_total_px.x - self.drag_total_px.y) * 0.012;
                    if let (Some(start_pt), Some(ray)) =
                        (self.drag_plane_start, self.camera.screen_ray(cur_x, cur_y))
                    {
                        if let Some(t) = ray.intersect_plane(pivot_world, axis_dir) {
                            let v0 = start_pt - pivot_world;
                            let v1 = ray.at(t) - pivot_world;
                            if v0.length() > 1e-4 && v1.length() > 1e-4 {
                                let u0 = v0.normalized();
                                let u1 = v1.normalized();
                                let sin_a = u0.cross(u1).dot(axis_dir);
                                let cos_a = u0.dot(u1).clamp(-1.0, 1.0);
                                raw_rad = sin_a.atan2(cos_a);
                            }
                        }
                    }
                    let deg = self.maybe_snap(raw_rad.to_degrees(), self.snap.rot_deg);
                    (
                        Quat::from_axis_angle(axis_dir, deg.to_radians()),
                        format!("Edit Rot {}: {:+.1}°", Self::handle_label(handle), deg),
                    )
                } else {
                    let yaw_deg = self.maybe_snap(self.drag_total_px.x * 0.65, self.snap.rot_deg);
                    let pitch_deg = self.maybe_snap(self.drag_total_px.y * 0.65, self.snap.rot_deg);
                    let qy = Quat::from_axis_angle(self.camera.up(), yaw_deg.to_radians());
                    let qx = Quat::from_axis_angle(self.camera.right(), pitch_deg.to_radians());
                    (
                        (qy * qx).normalized(),
                        format!("Edit Rot: {:+.0}° / {:+.0}°", yaw_deg, pitch_deg),
                    )
                };
                let world_xform = Mat4::from_translation(pivot_world)
                    * rot_q.to_mat4()
                    * Mat4::from_translation(-pivot_world);
                (wm_inv * world_xform * wm, lbl)
            }
            ToolMode::Scale => {
                let raw_delta = if let Some(d) = Self::axis_vec(handle, basis) {
                    self.project_total_delta_along(d)
                } else {
                    self.drag_total_px.x - self.drag_total_px.y
                };
                let raw_factor = (1.0 + raw_delta * 0.008).clamp(0.05, 20.0);
                let factor = self.maybe_snap(raw_factor, self.snap.scale_step).clamp(0.05, 20.0);
                let sv = match handle {
                    GizmoHandle::AxisX => Vec3::new(factor, 1.0, 1.0),
                    GizmoHandle::AxisY => Vec3::new(1.0, factor, 1.0),
                    GizmoHandle::AxisZ => Vec3::new(1.0, 1.0, factor),
                    _ => Vec3::new(factor, factor, factor),
                };
                let local_xform = Mat4::from_translation(pivot_local)
                    * Mat4::from_scale(sv)
                    * Mat4::from_translation(-pivot_local);
                (
                    local_xform,
                    format!("Edit Scale {}: {:.2}x", Self::handle_label(handle), factor),
                )
            }
            _ => return,
        };

        let initial_verts = drag.initial_verts.clone();
        let weights = drag.weights.clone();
        if let Some(ref mut bm) = self.edit_bmesh {
            for (&vi, &w) in &weights {
                if let (Some(orig), Some(dst)) =
                    (initial_verts.get(vi as usize), bm.verts.get_mut(vi as usize))
                {
                    let target = xform_local.transform_point(*orig);
                    dst.pos = orig.lerp(target, w);
                }
            }
        }
        self.drag_live_label = label;
        self.sync_edit_bmesh_to_object();
        self.bump_overlay();
    }

    pub(crate) fn edit_pick_at(&mut self, sx: f32, sy: f32) {
        let Some(wm) = self.edit_active_model_matrix() else {
            return;
        };
        let Some(wm_inv) = wm.inverse() else {
            return;
        };
        let Some(ray) = self.camera.screen_ray(sx, sy) else {
            return;
        };
        let tap = Vec2::new(sx, sy);
        let threshold_px = 42.0f32;
        let multi = self.multi_select_mode;

        let mut status = String::new();
        match self.edit_element {
            SelectElement::Face => {
                let local_ray = Ray::new(
                    wm_inv.transform_point(ray.origin),
                    wm_inv.transform_vector(ray.dir),
                );
                let hit = self
                    .edit_bmesh
                    .as_ref()
                    .and_then(|bm| bm.raycast_face(local_ray));
                if let Some((fi, _)) = hit {
                    if multi {
                        if !self.edit_sel_faces.remove(&fi) {
                            self.edit_sel_faces.insert(fi);
                            self.edit_active_face = Some(fi);
                        } else {
                            self.edit_active_face = self.edit_sel_faces.iter().next().copied();
                        }
                    } else {
                        self.edit_sel_faces.clear();
                        self.edit_sel_faces.insert(fi);
                        self.edit_active_face = Some(fi);
                    }
                    status = format!("Face #{fi} ({} sel)", self.edit_sel_faces.len());
                } else if !multi {
                    self.edit_sel_faces.clear();
                    self.edit_active_face = None;
                    status = "Deselected faces".to_string();
                }
            }
            SelectElement::Edge => {
                let best = self.edit_bmesh.as_ref().and_then(|bm| {
                    let mut best: Option<((u32, u32), f32)> = None;
                    for ek in bm.edge_list() {
                        let pa = wm.transform_point(bm.verts[ek.0 as usize].pos);
                        let pb = wm.transform_point(bm.verts[ek.1 as usize].pos);
                        if let (Some(sa), Some(sb)) = (self.world_to_screen(pa), self.world_to_screen(pb)) {
                            let d = point_to_segment_dist(tap, sa, sb);
                            if d < threshold_px && best.is_none_or(|b| d < b.1) {
                                best = Some((ek, d));
                            }
                        }
                    }
                    best.map(|b| b.0)
                });
                if let Some(ek) = best {
                    if multi {
                        if !self.edit_sel_edges.remove(&ek) {
                            self.edit_sel_edges.insert(ek);
                            self.edit_active_edge = Some(ek);
                        } else {
                            self.edit_active_edge = self.edit_sel_edges.iter().next().copied();
                        }
                    } else {
                        self.edit_sel_edges.clear();
                        self.edit_sel_edges.insert(ek);
                        self.edit_active_edge = Some(ek);
                    }
                    status = format!("Edge ({},{}) ({} sel)", ek.0, ek.1, self.edit_sel_edges.len());
                } else if !multi {
                    self.edit_sel_edges.clear();
                    self.edit_active_edge = None;
                    status = "Deselected edges".to_string();
                }
            }
            SelectElement::Vertex => {
                let best = self.edit_bmesh.as_ref().and_then(|bm| {
                    let mut best: Option<(u32, f32)> = None;
                    for (i, v) in bm.verts.iter().enumerate() {
                        let pw = wm.transform_point(v.pos);
                        if let Some(sp) = self.world_to_screen(pw) {
                            let d = tap.distance(sp);
                            if d < threshold_px && best.is_none_or(|b| d < b.1) {
                                best = Some((i as u32, d));
                            }
                        }
                    }
                    best.map(|b| b.0)
                });
                if let Some(vi) = best {
                    if multi {
                        if !self.edit_sel_verts.remove(&vi) {
                            self.edit_sel_verts.insert(vi);
                        }
                    } else {
                        self.edit_sel_verts.clear();
                        self.edit_sel_verts.insert(vi);
                    }
                    status = format!("Vertex #{vi} ({} sel)", self.edit_sel_verts.len());
                } else if !multi {
                    self.edit_sel_verts.clear();
                    status = "Deselected vertices".to_string();
                }
            }
        }
        if !status.is_empty() {
            self.status_message = status;
        }
        self.bump_overlay();
        self.mark_dirty();
    }

    pub(crate) fn finish_gesture_tool(&mut self, tool: ToolMode, pts: &[Vec2]) {
        if pts.len() < 2 {
            return;
        }
        match tool {
            ToolMode::BoxSelect => {
                let a = pts[0];
                let b = pts[pts.len() - 1];
                let min_x = a.x.min(b.x);
                let max_x = a.x.max(b.x);
                let min_y = a.y.min(b.y);
                let max_y = a.y.max(b.y);
                self.select_inside_2d(|p| p.x >= min_x && p.x <= max_x && p.y >= min_y && p.y <= max_y);
            }
            ToolMode::LassoSelect => {
                if pts.len() >= 3 {
                    self.select_inside_2d(|p| point_in_polygon_2d(p, pts));
                }
            }
            ToolMode::Knife => {
                if self.mode != InteractionMode::Edit {
                    if self.scene.selected().is_some() {
                        if let Err(e) = self.set_mode(InteractionMode::Edit) {
                            self.status_message = e;
                            self.mark_dirty();
                            return;
                        }
                    } else {
                        self.status_message = "Select an object to cut".to_string();
                        self.mark_dirty();
                        return;
                    }
                }
                let p0 = pts[0];
                let p1 = pts[pts.len() - 1];
                if p0.distance(p1) < 12.0 {
                    return;
                }
                let (Some(r0), Some(r1), Some(wm)) = (
                    self.camera.screen_ray(p0.x, p0.y),
                    self.camera.screen_ray(p1.x, p1.y),
                    self.edit_active_model_matrix(),
                ) else {
                    return;
                };
                let Some(wm_inv) = wm.inverse() else {
                    return;
                };
                // Use the active object's projected world center depth instead of raw camera distance
                let obj_center_w = self
                    .edit_bmesh
                    .as_ref()
                    .map(|bm| wm.transform_point(bm.to_mesh().bounds().center()))
                    .unwrap_or(self.camera.target);
                let depth = (obj_center_w - r0.origin).dot(r0.dir).max(0.5);
                let plane_origin_w = r0.origin + r0.dir * depth;
                let cut_dir_w = (r1.origin + r1.dir * depth) - plane_origin_w;
                let normal_w = r0.dir.cross(cut_dir_w).normalized_or(self.camera.right());
                let local_origin = wm_inv.transform_point(plane_origin_w);
                let local_normal = wm_inv.transform_vector(normal_w).normalized_or(Vec3::X);

                self.scene.push_undo();
                let res = if let Some(ref mut bm) = self.edit_bmesh {
                    match bm.knife_cut_plane(local_origin, local_normal) {
                        Ok(c) => Ok(c),
                        Err(_) => {
                            // Fallback: cut straight through the object center along the drag normal
                            let local_center = wm_inv.transform_point(obj_center_w);
                            bm.knife_cut_plane(local_center, local_normal)
                        }
                    }
                } else {
                    Err("No active BMesh".to_string())
                };
                match res {
                    Ok(cuts) => {
                        self.sync_edit_bmesh_to_object();
                        self.edit_sel_edges.clear();
                        self.edit_sel_faces.clear();
                        self.edit_sel_verts.clear();
                        self.status_message = format!("Knife cut: {cuts} face(s) split");
                    }
                    Err(e) => {
                        self.status_message = e;
                    }
                }
                self.bump_overlay();
                self.mark_dirty();
            }
            _ => {}
        }
    }

    fn select_inside_2d(&mut self, inside: impl Fn(Vec2) -> bool) {
        if self.mode == InteractionMode::Edit {
            let Some(wm) = self.edit_active_model_matrix() else {
                return;
            };
            let multi = self.multi_select_mode;
            if !multi {
                match self.edit_element {
                    SelectElement::Vertex => self.edit_sel_verts.clear(),
                    SelectElement::Edge => self.edit_sel_edges.clear(),
                    SelectElement::Face => self.edit_sel_faces.clear(),
                }
            }
            let mut added = 0usize;
            if let Some(ref bm) = self.edit_bmesh {
                match self.edit_element {
                    SelectElement::Vertex => {
                        for (i, v) in bm.verts.iter().enumerate() {
                            if let Some(sp) = self.world_to_screen(wm.transform_point(v.pos)) {
                                if inside(sp) {
                                    self.edit_sel_verts.insert(i as u32);
                                    added += 1;
                                }
                            }
                        }
                    }
                    SelectElement::Edge => {
                        for ek in bm.edge_list() {
                            let mid = (bm.verts[ek.0 as usize].pos + bm.verts[ek.1 as usize].pos) * 0.5;
                            if let Some(sp) = self.world_to_screen(wm.transform_point(mid)) {
                                if inside(sp) {
                                    self.edit_sel_edges.insert(ek);
                                    self.edit_active_edge = Some(ek);
                                    added += 1;
                                }
                            }
                        }
                    }
                    SelectElement::Face => {
                        for fi in 0..bm.faces.len() {
                            let c = bm.face_center(fi);
                            if let Some(sp) = self.world_to_screen(wm.transform_point(c)) {
                                if inside(sp) {
                                    self.edit_sel_faces.insert(fi);
                                    self.edit_active_face = Some(fi);
                                    added += 1;
                                }
                            }
                        }
                    }
                }
            }
            self.status_message = format!("Selected {added} element(s)");
            self.bump_overlay();
            self.mark_dirty();
        } else {
            // Object mode Box/Lasso selection
            if !self.multi_select_mode {
                self.scene.deselect_all();
            }
            let mut hit_ids = Vec::new();
            for obj in &self.scene.objects {
                if !self.scene.is_object_effectively_visible(obj) {
                    continue;
                }
                let wm = self.scene.world_matrix(obj.id);
                let bb = obj.mesh.bounds();
                let center_w = wm.transform_point(bb.center());
                let mut matched = false;
                if let Some(sp) = self.world_to_screen(center_w) {
                    if inside(sp) {
                        matched = true;
                    }
                }
                if !matched && bb.is_valid() {
                    let xs = [bb.min.x, bb.max.x];
                    let ys = [bb.min.y, bb.max.y];
                    let zs = [bb.min.z, bb.max.z];
                    'corners: for &x in &xs {
                        for &y in &ys {
                            for &z in &zs {
                                let cw = wm.transform_point(Vec3::new(x, y, z));
                                if let Some(sp) = self.world_to_screen(cw) {
                                    if inside(sp) {
                                        matched = true;
                                        break 'corners;
                                    }
                                }
                            }
                        }
                    }
                }
                if matched {
                    hit_ids.push(obj.id);
                }
            }
            for id in &hit_ids {
                if !self.scene.selected_ids.contains(id) {
                    self.scene.selected_ids.push(*id);
                }
            }
            if let Some(&last) = hit_ids.last() {
                self.scene.active_id = Some(last);
            }
            self.status_message = format!("Selected {} object(s)", self.scene.selected_ids.len());
            self.bump_overlay();
            self.mark_dirty();
        }
    }

    /// Selection actions in Edit Mode: 0=All, 1=None, 2=Invert, 3=Linked, 4=Loop, 5=Ring.
    pub fn bmesh_select_action(&mut self, action: i32) -> Result<String, String> {
        if self.mode != InteractionMode::Edit {
            return Err("Enter Edit Mode first".to_string());
        }
        let bm = self.edit_bmesh.as_ref().ok_or("No active BMesh")?;
        let msg = match action {
            0 => {
                match self.edit_element {
                    SelectElement::Vertex => {
                        self.edit_sel_verts = (0..bm.verts.len() as u32).collect();
                    }
                    SelectElement::Edge => {
                        self.edit_sel_edges = bm.edge_list().into_iter().collect();
                        self.edit_active_edge = self.edit_sel_edges.iter().next().copied();
                    }
                    SelectElement::Face => {
                        self.edit_sel_faces = (0..bm.faces.len()).collect();
                        self.edit_active_face = self.edit_sel_faces.iter().next().copied();
                    }
                }
                "Selected All".to_string()
            }
            1 => {
                self.edit_sel_verts.clear();
                self.edit_sel_edges.clear();
                self.edit_sel_faces.clear();
                self.edit_active_edge = None;
                self.edit_active_face = None;
                "Cleared selection".to_string()
            }
            2 => {
                match self.edit_element {
                    SelectElement::Vertex => {
                        let all: HashSet<u32> = (0..bm.verts.len() as u32).collect();
                        self.edit_sel_verts = all.difference(&self.edit_sel_verts).copied().collect();
                    }
                    SelectElement::Edge => {
                        let all: HashSet<(u32, u32)> = bm.edge_list().into_iter().collect();
                        self.edit_sel_edges = all.difference(&self.edit_sel_edges).copied().collect();
                        self.edit_active_edge = self.edit_sel_edges.iter().next().copied();
                    }
                    SelectElement::Face => {
                        let all: HashSet<usize> = (0..bm.faces.len()).collect();
                        self.edit_sel_faces = all.difference(&self.edit_sel_faces).copied().collect();
                        self.edit_active_face = self.edit_sel_faces.iter().next().copied();
                    }
                }
                "Inverted selection".to_string()
            }
            3 => {
                // Linked island
                let seeds = self.edit_selected_vert_indices();
                if seeds.is_empty() {
                    return Err("Select an element first".to_string());
                }
                let linked = bm.select_linked_verts(&seeds);
                let linked_count = linked.len();
                match self.edit_element {
                    SelectElement::Vertex => self.edit_sel_verts = linked,
                    SelectElement::Edge => {
                        self.edit_sel_edges = bm
                            .edge_list()
                            .into_iter()
                            .filter(|&(a, b)| linked.contains(&a) && linked.contains(&b))
                            .collect();
                    }
                    SelectElement::Face => {
                        self.edit_sel_faces = bm
                            .faces
                            .iter()
                            .enumerate()
                            .filter(|(_, f)| f.verts.iter().all(|v| linked.contains(v)))
                            .map(|(i, _)| i)
                            .collect();
                    }
                }
                format!("Linked ({linked_count} verts)")
            }
            4 => {
                // Edge Loop
                let seed = self
                    .edit_active_edge
                    .or_else(|| self.edit_selected_edge_list().first().copied())
                    .ok_or_else(|| "Select an edge first".to_string())?;
                let lp = bm.select_edge_loop(seed);
                self.edit_element = SelectElement::Edge;
                self.edit_sel_edges = lp.clone();
                self.edit_active_edge = Some(seed);
                format!("Edge Loop ({} edges)", lp.len())
            }
            5 => {
                // Edge Ring
                let seed = self
                    .edit_active_edge
                    .or_else(|| self.edit_selected_edge_list().first().copied())
                    .ok_or_else(|| "Select an edge first".to_string())?;
                let ring = bm.select_edge_ring(seed);
                self.edit_element = SelectElement::Edge;
                self.edit_sel_edges = ring.clone();
                self.edit_active_edge = Some(seed);
                format!("Edge Ring ({} edges)", ring.len())
            }
            _ => return Err("Unknown BMesh select action".to_string()),
        };
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    /// Edit Mode BMesh operators:
    /// 0=Extrude, 1=ExtrudeAlongNormals, 2=InsetFaces, 3=Bevel, 4=LoopCut,
    /// 5=MergeCenter, 6=MergeByDistance, 7=Delete, 8=DissolveFaces,
    /// 9=FillFace, 10=BridgeEdgeLoops, 11=Triangulate, 12=Quadrangulate, 13=CheckManifold.
    pub fn bmesh_op(&mut self, op: i32, param1: f32, param2: i32) -> Result<String, String> {
        if self.mode != InteractionMode::Edit {
            return Err("Enter Edit Mode first".to_string());
        }
        if op == 13 {
            let report = self
                .edit_bmesh
                .as_ref()
                .ok_or("No active BMesh")?
                .check_manifold();
            let msg = report.summary();
            self.status_message = msg.clone();
            self.mark_dirty();
            return Ok(msg);
        }

        let elem = self.edit_element;
        let sel_faces: Vec<usize> = self.edit_sel_faces.iter().copied().collect();
        let sel_edges = self.edit_selected_edge_list();
        let sel_verts = self.edit_selected_vert_indices();
        let active_edge = self
            .edit_active_edge
            .or_else(|| sel_edges.first().copied());

        // Snapshot undo before mutating geometry
        self.scene.push_undo();
        let mut msg = String::new();
        let mut need_sync = true;
        let up_dir = self.camera.world_up();

        let res: Result<(), String> = (|| {
            let bm = self.edit_bmesh.as_mut().ok_or("No active BMesh")?;
            match op {
                0 | 1 => {
                    let dist = if param1.abs() < 1e-3 { 0.45 } else { param1 };
                    let along = op == 1;
                    match elem {
                        SelectElement::Face => {
                            let new_faces = bm.extrude_faces(&sel_faces, dist, along)?;
                            self.edit_sel_faces = new_faces.into_iter().collect();
                            self.edit_active_face = self.edit_sel_faces.iter().next().copied();
                            msg = format!("Extruded {} face(s)", self.edit_sel_faces.len());
                        }
                        SelectElement::Edge => {
                            let new_edges = bm.extrude_edges(&sel_edges, up_dir * dist)?;
                            self.edit_sel_edges = new_edges.into_iter().collect();
                            self.edit_active_edge = self.edit_sel_edges.iter().next().copied();
                            msg = format!("Extruded {} edge(s)", self.edit_sel_edges.len());
                        }
                        SelectElement::Vertex => {
                            let new_verts = bm.extrude_verts(&sel_verts, up_dir * dist)?;
                            self.edit_sel_verts = new_verts.into_iter().collect();
                            msg = format!("Extruded {} vert(s)", self.edit_sel_verts.len());
                        }
                    }
                }
                2 => {
                    let thickness = if param1 <= 1e-3 { 0.22 } else { param1 };
                    let inner = bm.inset_faces(&sel_faces, thickness)?;
                    self.edit_sel_faces = inner.into_iter().collect();
                    self.edit_active_face = self.edit_sel_faces.iter().next().copied();
                    msg = format!("Inset {} face(s)", self.edit_sel_faces.len());
                }
                3 => {
                    let width = if param1 <= 1e-3 { 0.14 } else { param1 };
                    let segs = param2.clamp(1, 4) as usize;
                    if elem == SelectElement::Vertex {
                        let cnt = bm.bevel_verts(&sel_verts, width)?;
                        self.edit_sel_verts.clear();
                        msg = format!("Beveled {cnt} vert(s)");
                    } else {
                        let edges = if !sel_edges.is_empty() {
                            sel_edges
                        } else {
                            bm.edge_list()
                        };
                        let cnt = bm.bevel_edges(&edges, width, segs)?;
                        self.edit_sel_edges.clear();
                        self.edit_sel_faces.clear();
                        self.edit_active_edge = None;
                        msg = format!("Beveled {cnt} edge(s) ({segs} seg)");
                    }
                }
                4 => {
                    let seed = active_edge.ok_or("Select an edge to Loop Cut")?;
                    let cuts = param2.clamp(1, 8) as usize;
                    let loop_edges = bm.loop_cut_quad_ring(seed, cuts, param1)?;
                    self.edit_element = SelectElement::Edge;
                    self.edit_sel_edges = loop_edges.into_iter().collect();
                    self.edit_active_edge = self.edit_sel_edges.iter().next().copied();
                    msg = format!("Loop Cut ({cuts} cut(s))");
                }
                5 => {
                    let nv = bm.merge_at_center(&sel_verts)?;
                    self.edit_sel_verts.clear();
                    self.edit_sel_verts.insert(nv);
                    self.edit_sel_edges.clear();
                    self.edit_sel_faces.clear();
                    msg = format!("Merged {} verts -> #{nv}", sel_verts.len());
                }
                6 => {
                    let thr = if param1 <= 1e-5 { 0.02 } else { param1 };
                    let removed = bm.merge_by_distance(thr);
                    self.edit_sel_verts.clear();
                    self.edit_sel_edges.clear();
                    self.edit_sel_faces.clear();
                    msg = format!("Merged {removed} duplicate vert(s)");
                }
                7 => {
                    let deleted = match elem {
                        SelectElement::Face => bm.delete_faces(&sel_faces),
                        SelectElement::Edge => bm.delete_edges(&sel_edges),
                        SelectElement::Vertex => bm.delete_verts(&sel_verts),
                    };
                    self.edit_sel_verts.clear();
                    self.edit_sel_edges.clear();
                    self.edit_sel_faces.clear();
                    self.edit_active_edge = None;
                    self.edit_active_face = None;
                    msg = format!("Deleted {deleted} element(s)");
                }
                8 => {
                    let merged = bm.dissolve_faces(&sel_faces)?;
                    self.edit_sel_faces.clear();
                    self.edit_active_face = None;
                    msg = format!("Dissolved {merged} face(s)");
                }
                9 => {
                    let fi = bm.fill_face(&sel_verts)?;
                    self.edit_element = SelectElement::Face;
                    self.edit_sel_faces.clear();
                    self.edit_sel_faces.insert(fi);
                    self.edit_active_face = Some(fi);
                    msg = format!("Filled face #{fi}");
                }
                10 => {
                    let added = bm.bridge_edge_loops(&sel_edges)?;
                    self.edit_sel_edges.clear();
                    msg = format!("Bridged loops (+{added} faces)");
                }
                11 => {
                    let count = bm.triangulate();
                    self.edit_sel_faces.clear();
                    msg = format!("Triangulated ({count} tris)");
                }
                12 => {
                    let ang = if param1 <= 0.1 { 15.0 } else { param1 };
                    let merged = bm.quadrangulate(ang);
                    self.edit_sel_faces.clear();
                    msg = format!("Quadrangulated (-{merged} diagonals)");
                }
                13 => {
                    let added = bm.grid_fill(&sel_verts)?;
                    self.edit_element = SelectElement::Face;
                    self.edit_sel_faces.clear();
                    msg = format!("Grid Fill (+{added} faces)");
                }
                _ => {
                    need_sync = false;
                    return Err("Unknown BMesh operator".to_string());
                }
            }
            Ok(())
        })();

        match res {
            Ok(()) => {
                if need_sync {
                    self.sync_edit_bmesh_to_object();
                }
                self.status_message = msg.clone();
                self.bump_overlay();
                self.mark_dirty();
                Ok(msg)
            }
            Err(e) => {
                // Undo empty snapshot we pushed eagerly
                let _ = self.scene.undo();
                Err(e)
            }
        }
    }

    // --- Phase 4 (v0.5): Booleans, Curves, Spin/Lathe, 3D Text & Procedural Generators ---

    pub fn boolean_with_active(&mut self, op_id: i32) -> Result<String, String> {
        if self.mode == InteractionMode::Edit {
            self.sync_edit_bmesh_to_object();
            self.exit_edit_mode_silent();
        }
        let op = BooleanOp::from_i32(op_id);
        let active_id = self
            .scene
            .active_id
            .ok_or_else(|| "Select at least 2 objects for Boolean".to_string())?;
        let others: Vec<u32> = self
            .scene
            .selected_ids
            .iter()
            .copied()
            .filter(|&id| id != active_id)
            .collect();
        if others.is_empty() {
            return Err("Select 2+ objects (target first, active last)".to_string());
        }
        let active_obj = self.scene.find(active_id).ok_or("Active object missing")?;
        if self.scene.is_object_effectively_locked(active_obj) {
            return Err("Active object is locked".to_string());
        }

        let mut acc_mesh = (*active_obj.mesh).clone();
        let mat_a = self.scene.world_matrix(active_id);
        for &cid in &others {
            let Some(cutter) = self.scene.find(cid) else {
                continue;
            };
            let mat_b = self.scene.world_matrix(cid);
            acc_mesh = boolean_op(&acc_mesh, mat_a, &cutter.mesh, mat_b, op)?;
        }

        self.scene.push_undo();
        if let Some(obj) = self.scene.find_mut(active_id) {
            acc_mesh.revision = obj.mesh.revision.wrapping_add(1).max(1);
            *obj.mesh_mut() = acc_mesh;
            obj.curve = None;
        }
        // Remove cutter objects cleanly
        self.scene.objects.retain(|o| !others.contains(&o.id));
        self.scene.select_only(active_id);

        let label = match op {
            BooleanOp::Union => "Union",
            BooleanOp::Difference => "Difference",
            BooleanOp::Intersect => "Intersect",
        };
        let tris = self
            .scene
            .find(active_id)
            .map(|o| o.mesh.tri_count())
            .unwrap_or(0);
        let msg = format!("Boolean {label} ({tris} tris)");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn add_curve(&mut self, kind: i32, bevel_r: f32, res: i32) -> Result<String, String> {
        if self.mode == InteractionMode::Edit {
            self.sync_edit_bmesh_to_object();
            self.exit_edit_mode_silent();
        }
        let ct = CurveType::from_i32(kind);
        let mut cd = CurveData::default_of(ct);
        if bevel_r > 0.01 {
            cd.bevel_radius = bevel_r.clamp(0.02, 1.5);
        }
        if res >= 6 {
            cd.resolution = (res as usize).clamp(6, 96);
        }
        let mesh = curve_to_mesh(&cd);
        let name = match ct {
            CurveType::Bezier => "BezierCurve",
            CurveType::Path => "PathCurve",
            CurveType::Circle => "CircleCurve",
        };
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo(name, mesh);
        if let Some(obj) = self.scene.find_mut(id) {
            obj.curve = Some(cd);
            obj.transform.position = self.cursor_pos + self.camera.world_up() * 0.6;
        }
        self.scene.select_only(id);
        let msg = format!("Added {name}");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn update_active_curve(
        &mut self,
        bevel_r: f32,
        res: i32,
        closed: bool,
    ) -> Result<String, String> {
        let obj = self
            .scene
            .selected()
            .ok_or_else(|| "No curve selected".to_string())?;
        if obj.curve.is_none() {
            return Err("Selected object is not a Curve".to_string());
        }
        self.scene.push_undo();
        let mut tris = 0usize;
        if let Some(obj_mut) = self.scene.selected_mut() {
            if let Some(mut cd) = obj_mut.curve.clone() {
                cd.bevel_radius = bevel_r.clamp(0.02, 1.5);
                cd.resolution = (res as usize).clamp(6, 96);
                cd.closed = closed;
                let mut m = curve_to_mesh(&cd);
                m.revision = obj_mut.mesh.revision.wrapping_add(1).max(1);
                tris = m.tri_count();
                *obj_mut.mesh_mut() = m;
                obj_mut.curve = Some(cd);
            }
        }
        let msg = format!("Updated Curve ({tris} tris)");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn convert_curve_to_mesh(&mut self) -> Result<String, String> {
        let obj = self
            .scene
            .selected()
            .ok_or_else(|| "No curve selected".to_string())?;
        if obj.curve.is_none() {
            return Err("Selected object is not a Curve".to_string());
        }
        self.scene.push_undo();
        if let Some(obj_mut) = self.scene.selected_mut() {
            obj_mut.curve = None;
        }
        let msg = "Converted Curve to Mesh".to_string();
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn add_procedural(&mut self, kind: i32) -> Result<String, String> {
        if self.mode == InteractionMode::Edit {
            self.sync_edit_bmesh_to_object();
            self.exit_edit_mode_silent();
        }
        let (name, mesh, color) = match kind {
            0 => ("Gear", generate_gear(12, 1.15, 0.85, 0.32, 0.36), [0.76, 0.78, 0.82]),
            1 => ("Pipe", generate_pipe(0.65, 0.45, 2.2, 24), [0.64, 0.74, 0.84]),
            2 => ("Stairs", generate_stairs(8, 1.6, 0.24, 0.32), [0.78, 0.73, 0.66]),
            3 => ("Arch", generate_arch(1.2, 0.78, 0.6, 20, 1.1), [0.82, 0.76, 0.68]),
            4 => ("Terrain", generate_terrain(4.8, 22, 1.1, 42), [0.46, 0.66, 0.42]),
            _ => ("Suzanne", generate_suzanne_lite(1.0), [0.82, 0.68, 0.56]),
        };
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo(name, mesh);
        if let Some(obj) = self.scene.find_mut(id) {
            obj.material.base_color = color;
            let b = obj.mesh.bounds();
            let lift = match self.camera.up_axis {
                UpAxis::YUp => -b.min.y,
                UpAxis::ZUp => -b.min.z,
            };
            obj.transform.position = self.cursor_pos + self.camera.world_up() * lift.max(0.0);
        }
        self.scene.select_only(id);
        let tris = self.scene.find(id).map(|o| o.mesh.tri_count()).unwrap_or(0);
        let msg = format!("Added {name} ({tris} tris)");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn add_3d_text(
        &mut self,
        text: &str,
        size: f32,
        depth: f32,
        bevel: f32,
    ) -> Result<String, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("Enter text to generate 3D mesh".to_string());
        }
        if self.mode == InteractionMode::Edit {
            self.sync_edit_bmesh_to_object();
            self.exit_edit_mode_silent();
        }
        let mesh = text_to_mesh(trimmed, size.clamp(0.2, 4.0), depth.clamp(0.04, 1.5), bevel.clamp(0.0, 0.12));
        let obj_name = format!("Text_{}", trimmed.chars().take(12).collect::<String>());
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo(&obj_name, mesh);
        if let Some(obj) = self.scene.find_mut(id) {
            obj.material.base_color = [0.92, 0.68, 0.28];
            let b = obj.mesh.bounds();
            let lift = (-b.min.y).max(0.0);
            obj.transform.position = self.cursor_pos + self.camera.world_up() * lift;
        }
        self.scene.select_only(id);
        let tris = self.scene.find(id).map(|o| o.mesh.tri_count()).unwrap_or(0);
        let msg = format!("Added 3D Text \"{trimmed}\" ({tris} tris)");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn spin_lathe_action(&mut self, segments: i32, angle_deg: f32) -> Result<String, String> {
        let segs = segments.clamp(6, 64) as usize;
        let angle_rad = angle_deg.clamp(15.0, 360.0).to_radians();

        let profile: Vec<Vec2> = if self.mode == InteractionMode::Edit {
            let verts = self.edit_selected_vert_indices();
            if let Some(ref bm) = self.edit_bmesh {
                let mut pts: Vec<Vec2> = verts
                    .iter()
                    .filter_map(|&vi| bm.verts.get(vi as usize))
                    .map(|v| Vec2::new((v.pos.x * v.pos.x + v.pos.z * v.pos.z).sqrt().max(0.02), v.pos.y))
                    .collect();
                pts.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));
                pts
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };

        let mesh = spin_lathe(&profile, segs, angle_rad);
        if self.mode == InteractionMode::Edit {
            self.sync_edit_bmesh_to_object();
            self.exit_edit_mode_silent();
        }
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo("LatheMesh", mesh);
        if let Some(obj) = self.scene.find_mut(id) {
            obj.material.base_color = [0.80, 0.72, 0.62];
            let b = obj.mesh.bounds();
            obj.transform.position = self.cursor_pos + self.camera.world_up() * (-b.min.y).max(0.0);
        }
        self.scene.select_only(id);
        let tris = self.scene.find(id).map(|o| o.mesh.tri_count()).unwrap_or(0);
        let msg = format!("Spin/Lathe ({segs} seg, {:.0}°, {tris} tris)", angle_deg.clamp(15.0, 360.0));
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }
}

fn point_to_segment_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len_sq = ab.x * ab.x + ab.y * ab.y;
    if len_sq < EPS {
        return p.distance(a);
    }
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len_sq).clamp(0.0, 1.0);
    let proj = Vec2::new(a.x + ab.x * t, a.y + ab.y * t);
    p.distance(proj)
}
