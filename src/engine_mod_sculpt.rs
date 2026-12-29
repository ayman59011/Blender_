//! Modifier Stack (Phase 5 v0.6) and BVH-accelerated Sculpt Mode (Phase 6 v0.7)
//! implemented cleanly on `Engine`.

use crate::bvh::Bvh;
use crate::math::Ray;
use crate::modifiers::{apply_modifier, voxel_remesh, Modifier, ModifierKind};
use crate::scene::{InteractionMode, ShadingMode};
use crate::sculpt::{apply_brush_dab, ActiveStroke, SculptBrush};
use std::collections::HashMap;
use std::sync::Arc;

impl Engine {
    // --- Phase 5 (v0.6): Non-Destructive Modifier Stack ---

    pub fn add_modifier(&mut self, kind_id: i32) -> Result<String, String> {
        let obj = self
            .scene
            .selected()
            .ok_or_else(|| "Select an object first".to_string())?;
        if self.scene.is_object_effectively_locked(obj) {
            return Err("Object is locked".to_string());
        }
        if self.mode == InteractionMode::Edit {
            self.sync_edit_bmesh_to_object();
            self.exit_edit_mode_silent();
        } else if self.mode == InteractionMode::Sculpt {
            self.exit_sculpt_mode_silent();
        }
        let kind = ModifierKind::from_i32(kind_id);
        let mid = self.next_mod_id;
        self.next_mod_id = self.next_mod_id.saturating_add(1);
        let m = Modifier::default_of(mid, kind);

        self.scene.push_undo();
        if let Some(o) = self.scene.selected_mut() {
            if o.base_mesh.is_none() {
                o.base_mesh = Some(Arc::clone(&o.mesh));
            }
            o.modifiers.push(m);
            o.reevaluate_modifiers();
        }
        let msg = format!("+ Modifier: {}", kind.name());
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    /// Action on modifier `mod_id`:
    /// `0=Toggle`, `1=MoveUp`, `2=MoveDown`, `3=Duplicate`, `4=Remove`, `5=Apply`, `6=ApplyAll`.
    pub fn modifier_action(&mut self, mod_id: u32, action: i32) -> Result<String, String> {
        let obj = self
            .scene
            .selected()
            .ok_or_else(|| "No object selected".to_string())?;
        if self.scene.is_object_effectively_locked(obj) {
            return Err("Object is locked".to_string());
        }
        if action == 6 {
            if obj.modifiers.is_empty() {
                return Err("No modifiers to apply".to_string());
            }
            self.scene.push_undo();
            if let Some(o) = self.scene.selected_mut() {
                o.reevaluate_modifiers();
                o.modifiers.clear();
                o.base_mesh = None;
                o.mesh_mut().bump_revision();
            }
            let msg = "Applied all modifiers".to_string();
            self.status_message = msg.clone();
            self.bump_overlay();
            self.mark_dirty();
            return Ok(msg);
        }

        let pos = obj
            .modifiers
            .iter()
            .position(|m| m.id == mod_id)
            .ok_or_else(|| "Modifier not found".to_string())?;

        self.scene.push_undo();
        let next_id = self.next_mod_id;
        let msg = match action {
            0 => {
                let o = self.scene.selected_mut().unwrap();
                o.modifiers[pos].enabled = !o.modifiers[pos].enabled;
                let en = o.modifiers[pos].enabled;
                let nm = o.modifiers[pos].kind.name();
                o.reevaluate_modifiers();
                format!("{nm} {}", if en { "ON" } else { "OFF" })
            }
            1 => {
                let o = self.scene.selected_mut().unwrap();
                if pos > 0 {
                    o.modifiers.swap(pos, pos - 1);
                    o.reevaluate_modifiers();
                    "Moved modifier up".to_string()
                } else {
                    "Already at top".to_string()
                }
            }
            2 => {
                let o = self.scene.selected_mut().unwrap();
                if pos + 1 < o.modifiers.len() {
                    o.modifiers.swap(pos, pos + 1);
                    o.reevaluate_modifiers();
                    "Moved modifier down".to_string()
                } else {
                    "Already at bottom".to_string()
                }
            }
            3 => {
                let o = self.scene.selected_mut().unwrap();
                let mut copy = o.modifiers[pos].clone();
                copy.id = next_id;
                self.next_mod_id = self.next_mod_id.saturating_add(1);
                let nm = copy.kind.name();
                o.modifiers.insert(pos + 1, copy);
                o.reevaluate_modifiers();
                format!("Duplicated {nm}")
            }
            4 => {
                let o = self.scene.selected_mut().unwrap();
                let removed = o.modifiers.remove(pos);
                o.reevaluate_modifiers();
                format!("Removed {}", removed.kind.name())
            }
            5 => {
                // Apply single modifier (bakes stack up through `pos` into base_mesh)
                let o = self.scene.selected_mut().unwrap();
                let mut baked = (**o.source_mesh()).clone();
                for m in o.modifiers.drain(0..=pos) {
                    if m.enabled {
                        baked = apply_modifier(&baked, &m);
                    }
                }
                if o.modifiers.is_empty() {
                    o.base_mesh = None;
                    baked.revision = o.mesh.revision.wrapping_add(1).max(1);
                    o.mesh = Arc::new(baked);
                } else {
                    o.base_mesh = Some(Arc::new(baked));
                    o.reevaluate_modifiers();
                }
                "Applied modifier".to_string()
            }
            _ => {
                let _ = self.scene.undo();
                return Err("Unknown modifier action".to_string());
            }
        };
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn update_modifier(
        &mut self,
        mod_id: u32,
        param1: f32,
        param2: f32,
        count: i32,
        sub_mode: i32,
        flags: u8,
    ) -> Result<String, String> {
        let obj = self
            .scene
            .selected_mut()
            .ok_or_else(|| "No object selected".to_string())?;
        let Some(m) = obj.modifiers.iter_mut().find(|m| m.id == mod_id) else {
            return Err("Modifier not found".to_string());
        };
        m.param1 = param1;
        m.param2 = param2;
        m.count = count;
        m.sub_mode = sub_mode;
        m.flags = flags;
        let summary = format!("{}: {}", m.kind.name(), m.summary());
        obj.reevaluate_modifiers();
        self.status_message = summary.clone();
        self.mark_dirty();
        Ok(summary)
    }

    // --- Phase 6 (v0.7): BVH & Sculpt Mode ---

    pub fn enter_sculpt_mode(&mut self) -> Result<String, String> {
        if self.mode == InteractionMode::Edit {
            self.sync_edit_bmesh_to_object();
            self.exit_edit_mode_silent();
        }
        let obj = self
            .scene
            .selected()
            .ok_or_else(|| "Select an object to sculpt".to_string())?;
        if self.scene.is_object_effectively_locked(obj) {
            return Err("Object is locked".to_string());
        }
        let id = obj.id;
        // Ensure smooth shading & unshared-free topology for clean sculpting
        let bvh = Bvh::build(&obj.mesh);
        let vc = obj.mesh.vertices.len();
        let tc = obj.mesh.tri_count();
        self.sculpt_session.object_id = Some(id);
        self.sculpt_session.mask.clear();
        self.sculpt_session.face_sets.clear();
        self.sculpt_session.ensure_buffers(vc, tc);
        self.sculpt_session.hover_hit_world = None;
        self.sculpt_session.hover_normal_world = None;
        self.sculpt_session.active_stroke = None;
        self.sculpt_session.undo_deltas.clear();
        self.sculpt_session.redo_deltas.clear();
        self.sculpt_bvh = Some(bvh);
        self.mode = InteractionMode::Sculpt;
        self.scene.select_only(id);

        // Auto-switch Solid -> MatCap Clay for crisp sculpting readability
        if self.shading == ShadingMode::Solid {
            self.shading = ShadingMode::MatCapClay;
        }
        let msg = format!("Sculpt Mode ({tc} tris, BVH ready)");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn exit_sculpt_mode_silent(&mut self) {
        if self.mode == InteractionMode::Sculpt {
            self.mode = InteractionMode::Object;
        }
        self.sculpt_session.active_stroke = None;
        self.sculpt_session.hover_hit_world = None;
        self.sculpt_session.hover_normal_world = None;
        self.sculpt_session.object_id = None;
        self.sculpt_bvh = None;
    }

    pub fn set_sculpt_brush(&mut self, brush_id: i32) {
        self.sculpt_cfg.brush = SculptBrush::from_i32(brush_id);
        self.status_message = format!("Brush: {}", self.sculpt_cfg.brush.name());
        self.mark_dirty();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_sculpt_settings(
        &mut self,
        radius: f32,
        strength: f32,
        invert: bool,
        sym_x: bool,
        sym_y: bool,
        sym_z: bool,
        radial: i32,
        dyntopo: bool,
        use_pressure: bool,
        palm_reject: bool,
    ) {
        self.sculpt_cfg.radius = radius.clamp(0.08, 4.0);
        self.sculpt_cfg.strength = strength.clamp(0.02, 1.0);
        self.sculpt_cfg.invert = invert;
        self.sculpt_cfg.sym_x = sym_x;
        self.sculpt_cfg.sym_y = sym_y;
        self.sculpt_cfg.sym_z = sym_z;
        self.sculpt_cfg.radial_sym = radial.clamp(1, 12) as u8;
        self.sculpt_cfg.dyntopo = dyntopo;
        self.sculpt_cfg.use_pressure = use_pressure;
        self.sculpt_cfg.palm_reject = palm_reject;
        self.mark_dirty();
    }

    /// Processes a Sculpt touch/stylus sample.
    /// `phase`: `0=Down`, `1=Move`, `2=Up`. Returns `true` if the ray hit the sculpted mesh.
    pub fn sculpt_touch(
        &mut self,
        phase: i32,
        sx: f32,
        sy: f32,
        pressure: f32,
        tilt: f32,
        stylus_invert: bool,
    ) -> bool {
        if self.mode != InteractionMode::Sculpt {
            return false;
        }
        let Some(id) = self.sculpt_session.object_id else {
            return false;
        };
        if phase == 2 {
            if let Some(obj) = self.scene.find(id) {
                self.sculpt_session.push_finished_stroke(&obj.mesh);
            }
            self.sculpt_session.hover_hit_world = None;
            self.sculpt_session.hover_normal_world = None;
            self.mark_dirty();
            return true;
        }

        let Some(ray) = self.camera.screen_ray(sx, sy) else {
            return false;
        };
        let wm = self.scene.world_matrix(id);
        let Some(wm_inv) = wm.inverse() else {
            return false;
        };
        let local_ray = Ray::new(
            wm_inv.transform_point(ray.origin),
            wm_inv.transform_vector(ray.dir),
        );

        let is_grab = matches!(
            self.sculpt_cfg.brush,
            SculptBrush::Grab | SculptBrush::SnakeHook
        );

        if phase == 1 && is_grab {
            if let Some(ref mut stroke) = self.sculpt_session.active_stroke {
                let start_w = wm.transform_point(stroke.start_hit_local);
                let prev_w = wm.transform_point(stroke.last_hit_local);
                let plane_n = self.camera.forward();
                if let Some(t) = ray.intersect_plane(start_w, plane_n) {
                    let cur_w = ray.at(t);
                    let ref_w = if self.sculpt_cfg.brush == SculptBrush::SnakeHook {
                        prev_w
                    } else {
                        start_w
                    };
                    let delta_l = wm_inv.transform_vector(cur_w - ref_w);
                    let cur_l = wm_inv.transform_point(cur_w);
                    let mut cfg = self.sculpt_cfg.clone();
                    if stylus_invert {
                        cfg.invert = !cfg.invert;
                    }
                    stroke.last_hit_local = cur_l;
                    let start_l = stroke.start_hit_local;
                    if let (Some(obj), Some(ref mut bvh)) =
                        (self.scene.find_mut(id), &mut self.sculpt_bvh)
                    {
                        apply_brush_dab(
                            obj.mesh_mut(),
                            bvh,
                            &mut self.sculpt_session,
                            start_l,
                            wm_inv.transform_vector(-plane_n),
                            delta_l,
                            pressure,
                            tilt,
                            &cfg,
                            false,
                        );
                        // Keep base_mesh in sync if modifiers existed
                        if obj.base_mesh.is_some() {
                            obj.base_mesh = Some(Arc::clone(&obj.mesh));
                        }
                    }
                    self.sculpt_session.hover_hit_world = Some(cur_w);
                    self.sculpt_session.hover_normal_world = Some(-plane_n);
                    self.mark_dirty();
                    return true;
                }
            }
        }

        // Raycast BVH for surface hit point & normal
        let hit = if let (Some(obj), Some(ref bvh)) = (self.scene.find(id), &self.sculpt_bvh) {
            bvh.raycast(&obj.mesh, local_ray).map(|(ti, _, lp)| {
                let b = ti * 3;
                let p0 = obj.mesh.vertices[obj.mesh.indices[b] as usize].position();
                let p1 = obj.mesh.vertices[obj.mesh.indices[b + 1] as usize].position();
                let p2 = obj.mesh.vertices[obj.mesh.indices[b + 2] as usize].position();
                let ln = (p1 - p0).cross(p2 - p0).normalized_or(crate::math::Vec3::Y);
                (lp, ln)
            })
        } else {
            None
        };

        let Some((hit_local, hit_norm)) = hit else {
            return false;
        };

        let is_first = phase == 0 || self.sculpt_session.active_stroke.is_none();
        if is_first {
            self.sculpt_session.active_stroke = Some(ActiveStroke {
                object_id: id,
                start_hit_local: hit_local,
                last_hit_local: hit_local,
                grab_initial: Vec::new(),
                orig_pos: HashMap::new(),
                orig_mask: HashMap::new(),
                orig_face_sets: HashMap::new(),
            });
        } else if let Some(ref mut stroke) = self.sculpt_session.active_stroke {
            stroke.last_hit_local = hit_local;
        }

        let mut cfg = self.sculpt_cfg.clone();
        if stylus_invert {
            cfg.invert = !cfg.invert;
        }

        if let (Some(obj), Some(ref mut bvh)) = (self.scene.find_mut(id), &mut self.sculpt_bvh) {
            apply_brush_dab(
                obj.mesh_mut(),
                bvh,
                &mut self.sculpt_session,
                hit_local,
                hit_norm,
                crate::math::Vec3::ZERO,
                pressure,
                tilt,
                &cfg,
                is_first,
            );
            if obj.base_mesh.is_some() {
                obj.base_mesh = Some(Arc::clone(&obj.mesh));
            }
        }
        self.sculpt_session.hover_hit_world = Some(wm.transform_point(hit_local));
        self.sculpt_session.hover_normal_world = Some(wm.transform_vector(hit_norm).normalized());
        self.mark_dirty();
        true
    }

    pub fn sculpt_mask_action(&mut self, action: i32) -> Result<String, String> {
        if self.mode != InteractionMode::Sculpt {
            return Err("Enter Sculpt Mode first".to_string());
        }
        let id = self.sculpt_session.object_id.ok_or("No sculpt target")?;
        let obj = self.scene.find(id).ok_or("Sculpt target missing")?;
        self.sculpt_session
            .ensure_buffers(obj.mesh.vertices.len(), obj.mesh.tri_count());
        let msg = match action {
            0 => {
                self.sculpt_session.clear_mask();
                "Mask cleared".to_string()
            }
            1 => {
                self.sculpt_session.invert_mask();
                "Mask inverted".to_string()
            }
            2 => {
                self.sculpt_session.smooth_mask(&obj.mesh);
                "Mask smoothed".to_string()
            }
            3 => {
                self.sculpt_cfg.active_face_set = (self.sculpt_cfg.active_face_set % 8) + 1;
                format!("Face Set #{}", self.sculpt_cfg.active_face_set)
            }
            _ => return Err("Unknown mask action".to_string()),
        };
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn sculpt_voxel_remesh(&mut self, resolution: i32) -> Result<String, String> {
        let id = if self.mode == InteractionMode::Sculpt {
            self.sculpt_session.object_id
        } else {
            self.scene.active_id
        }
        .ok_or("No object selected")?;
        let res = resolution.clamp(10, 36);
        self.sculpt_cfg.remesh_res = res;

        self.scene.push_undo();
        let (vc, tc) = {
            let obj = self.scene.find_mut(id).ok_or("Object missing")?;
            let mut remeshed = voxel_remesh(&obj.mesh, res as usize);
            remeshed.revision = obj.mesh.revision.wrapping_add(1).max(1);
            let vc = remeshed.vertices.len();
            let tc = remeshed.tri_count();
            obj.mesh = Arc::new(remeshed);
            obj.base_mesh = None;
            obj.modifiers.clear();
            obj.curve = None;
            (vc, tc)
        };
        if self.mode == InteractionMode::Sculpt {
            if let Some(obj) = self.scene.find(id) {
                self.sculpt_bvh = Some(Bvh::build(&obj.mesh));
            }
            self.sculpt_session.mask.clear();
            self.sculpt_session.face_sets.clear();
            self.sculpt_session.ensure_buffers(vc, tc);
            self.sculpt_session.undo_deltas.clear();
            self.sculpt_session.redo_deltas.clear();
        }
        let msg = format!("Voxel Remesh r={res} ({tc} tris)");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn sculpt_undo_delta(&mut self) -> bool {
        if self.mode != InteractionMode::Sculpt {
            return false;
        }
        let Some(id) = self.sculpt_session.object_id else {
            return false;
        };
        let ok = if let (Some(obj), Some(ref mut bvh)) =
            (self.scene.find_mut(id), &mut self.sculpt_bvh)
        {
            let changed = self.sculpt_session.undo_delta(obj.mesh_mut());
            if changed {
                obj.mesh_mut().bump_revision();
                bvh.refit(&obj.mesh);
            }
            changed
        } else {
            false
        };
        if ok {
            self.status_message = "Sculpt Undo (Δ)".to_string();
            self.mark_dirty();
        }
        ok
    }

    pub fn sculpt_redo_delta(&mut self) -> bool {
        if self.mode != InteractionMode::Sculpt {
            return false;
        }
        let Some(id) = self.sculpt_session.object_id else {
            return false;
        };
        let ok = if let (Some(obj), Some(ref mut bvh)) =
            (self.scene.find_mut(id), &mut self.sculpt_bvh)
        {
            let changed = self.sculpt_session.redo_delta(obj.mesh_mut());
            if changed {
                obj.mesh_mut().bump_revision();
                bvh.refit(&obj.mesh);
            }
            changed
        } else {
            false
        };
        if ok {
            self.status_message = "Sculpt Redo (Δ)".to_string();
            self.mark_dirty();
        }
        ok
    }

    /// v4.6.0: Steps up mesh detail by one Catmull-Clark/simple subdivision level (Multires +1).
    pub fn sculpt_multires_subdivide(&mut self) -> Result<String, String> {
        let id = if self.mode == InteractionMode::Sculpt {
            self.sculpt_session.object_id
        } else {
            self.scene.active_id
        }
        .ok_or("No object selected")?;
        let cur_tris = self.scene.find(id).ok_or("Object missing")?.mesh.tri_count();
        if cur_tris > 40_000 {
            return Err("Mesh already high-res (>40k tris)".to_string());
        }
        self.scene.push_undo();
        let sub = crate::modifiers::Modifier::default_of(0, crate::modifiers::ModifierKind::Subsurf);
        let new_mesh = {
            let obj = self.scene.find(id).ok_or("Object missing")?;
            crate::modifiers::apply_modifier(&obj.mesh, &sub)
        };
        let (nv, nt) = (new_mesh.vertices.len(), new_mesh.tri_count());
        if let Some(obj) = self.scene.find_mut(id) {
            obj.mesh = std::sync::Arc::new(new_mesh);
            obj.mesh_mut().bump_revision();
            if self.mode == InteractionMode::Sculpt {
                self.sculpt_session.ensure_buffers(nv, nt);
                self.sculpt_bvh = Some(crate::bvh::Bvh::build(&obj.mesh));
            }
        }
        let msg = format!("Multires +1: {nv} verts, {nt} tris");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    /// v4.6.0: Projects active mesh vertices onto the nearest surface vertex of a second selected object.
    pub fn sculpt_retopo_snap(&mut self) -> Result<String, String> {
        let active_id = self.scene.active_id.ok_or("Select target and high-poly mesh")?;
        let high_id = self
            .scene
            .selected_ids
            .iter()
            .copied()
            .find(|&oid| oid != active_id)
            .ok_or("Select 2 objects (High-poly + Low-poly active)")?;
        let high_world = self.scene.world_matrix(high_id);
        let low_inv = self.scene.world_matrix(active_id).inverse().unwrap_or(crate::math::Mat4::IDENTITY);
        let high_pts: Vec<crate::math::Vec3> = self
            .scene
            .find(high_id)
            .ok_or("High-poly missing")?
            .mesh
            .vertices
            .iter()
            .map(|v| high_world.transform_point(crate::math::Vec3::new(v.pos[0], v.pos[1], v.pos[2])))
            .collect();
        if high_pts.is_empty() {
            return Err("High-poly mesh is empty".to_string());
        }
        self.scene.push_undo();
        let low_world = self.scene.world_matrix(active_id);
        let mut snapped = 0usize;
        if let Some(obj) = self.scene.find_mut(active_id) {
            let m = obj.mesh_mut();
            for v in &mut m.vertices {
                let wp = low_world.transform_point(crate::math::Vec3::new(v.pos[0], v.pos[1], v.pos[2]));
                let mut best = wp;
                let mut best_d2 = f32::MAX;
                for &hp in &high_pts {
                    let d2 = (hp - wp).length_sq();
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best = hp;
                    }
                }
                v.pos = low_inv.transform_point(best).to_array();
                snapped += 1;
            }
            m.recompute_normals();
            m.bump_revision();
        }
        let msg = format!("Retopo Snap: {snapped} verts");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }
}

use crate::engine::Engine;
