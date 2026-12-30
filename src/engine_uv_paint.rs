//! UV Unwrapping, Seams, UV Editor, Multi-UV Channels (Phase 7 v0.8)
//! and Vertex Paint, Texture Paint, and Procedural Baking (Phase 8 v0.9) on `Engine`.

use crate::bmesh::edge_key;
use crate::bvh::Bvh;
use crate::engine::Engine;
use crate::math::Ray;
use crate::paint::{
    apply_texture_paint_dab, apply_vertex_paint_dab, bake_texture, BakeKind, BlendMode, BrushAlpha,
    PaintTexture, PaintTool,
};
use crate::scene::{InteractionMode, ShadingMode};
use crate::uv::{pack_islands, transform_uvs, unwrap_mesh, uv_layout_json, UvChannel, UvMethod};

impl Engine {
    // --- Phase 7 (v0.8): UV Unwrap, Seams, Packing & Multi-Channel UV Maps ---

    pub fn uv_unwrap(&mut self, method_id: i32) -> Result<String, String> {
        if self.mode == InteractionMode::Edit {
            self.sync_edit_bmesh_to_object();
        }
        let method = UvMethod::from_i32(method_id);
        let obj = self
            .scene
            .selected()
            .ok_or_else(|| "Select an object to unwrap UVs".to_string())?;
        if self.scene.is_object_effectively_locked(obj) {
            return Err("Object is locked".to_string());
        }
        self.scene.push_undo();
        let islands = {
            let o = self.scene.selected_mut().unwrap();
            let seams = o.uv_seams.clone();
            let cnt = unwrap_mesh(o.mesh_mut(), method, &seams);
            // Keep vertex color buffer length aligned if vertices were split at seams
            if !o.vertex_colors.is_empty() && o.vertex_colors.len() != o.mesh.vertices.len() {
                o.vertex_colors.resize(o.mesh.vertices.len(), [1.0, 1.0, 1.0]);
            }
            if !o.uv_maps.is_empty() && o.active_uv < o.uv_maps.len() {
                o.uv_maps[o.active_uv].uvs = o.mesh.vertices.iter().map(|v| v.uv).collect();
            }
            cnt
        };
        if self.mode == InteractionMode::Edit {
            self.after_scene_undo_redo();
        }
        let msg = format!("UV {}: {islands} island(s)", method.name());
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn uv_pack(&mut self, margin: f32) -> Result<String, String> {
        let obj = self.scene.selected().ok_or("No object selected")?;
        if self.scene.is_object_effectively_locked(obj) {
            return Err("Object is locked".to_string());
        }
        self.scene.push_undo();
        let islands = {
            let o = self.scene.selected_mut().unwrap();
            let cnt = pack_islands(o.mesh_mut(), margin.clamp(0.005, 0.08));
            if !o.uv_maps.is_empty() && o.active_uv < o.uv_maps.len() {
                o.uv_maps[o.active_uv].uvs = o.mesh.vertices.iter().map(|v| v.uv).collect();
            }
            cnt
        };
        let msg = format!("Packed {islands} UV island(s)");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn uv_transform(&mut self, du: f32, dv: f32, rot_deg: f32, scale: f32) -> Result<String, String> {
        let o = self.scene.selected_mut().ok_or("No object selected")?;
        transform_uvs(o.mesh_mut(), du, dv, rot_deg, scale);
        if !o.uv_maps.is_empty() && o.active_uv < o.uv_maps.len() {
            o.uv_maps[o.active_uv].uvs = o.mesh.vertices.iter().map(|v| v.uv).collect();
        }
        self.mark_dirty();
        Ok("UV transformed".to_string())
    }

    pub fn set_uv_checker(&mut self, enabled: bool) {
        self.show_uv_checker = enabled;
        self.status_message = if enabled {
            "UV Checker ON".to_string()
        } else {
            "UV Checker OFF".to_string()
        };
        self.mark_dirty();
    }

    /// Seam actions in Edit Mode: `0=MarkSeam`, `1=ClearSeam`, `2=ClearAll`.
    pub fn seam_action(&mut self, action: i32) -> Result<String, String> {
        let sel_edges: Vec<(u32, u32)> = self
            .edit_sel_edges
            .iter()
            .copied()
            .map(|e| edge_key(e.0, e.1))
            .collect();
        let o = self.scene.selected_mut().ok_or("No object selected")?;
        let msg = match action {
            0 => {
                if sel_edges.is_empty() {
                    return Err("Select edge(s) in Edit Mode first".to_string());
                }
                for e in &sel_edges {
                    o.uv_seams.insert(*e);
                }
                format!("Marked {} seam(s)", sel_edges.len())
            }
            1 => {
                for e in &sel_edges {
                    o.uv_seams.remove(e);
                }
                format!("Cleared {} seam(s)", sel_edges.len())
            }
            2 => {
                o.uv_seams.clear();
                "Cleared all seams".to_string()
            }
            _ => return Err("Unknown seam action".to_string()),
        };
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    /// Multi-channel UV map actions: `0=AddChannel`, `1=SwitchNext`, `2=DeleteActive`.
    pub fn uv_channel_action(&mut self, action: i32) -> Result<String, String> {
        let o = self.scene.selected_mut().ok_or("No object selected")?;
        if o.uv_maps.is_empty() {
            o.uv_maps.push(UvChannel {
                name: "UVMap".to_string(),
                uvs: o.mesh.vertices.iter().map(|v| v.uv).collect(),
            });
            o.active_uv = 0;
        }
        let msg = match action {
            0 => {
                // Save current channel first
                let cur_uvs: Vec<[f32; 2]> = o.mesh.vertices.iter().map(|v| v.uv).collect();
                if o.active_uv < o.uv_maps.len() {
                    o.uv_maps[o.active_uv].uvs = cur_uvs.clone();
                }
                let idx = o.uv_maps.len();
                let name = format!("UVMap.{idx:03}");
                o.uv_maps.push(UvChannel {
                    name: name.clone(),
                    uvs: cur_uvs,
                });
                o.active_uv = idx;
                format!("Added {name}")
            }
            1 => {
                // Save current, advance to next
                if o.active_uv < o.uv_maps.len() {
                    o.uv_maps[o.active_uv].uvs = o.mesh.vertices.iter().map(|v| v.uv).collect();
                }
                o.active_uv = (o.active_uv + 1) % o.uv_maps.len();
                let (ch_name, ch_uvs) = {
                    let ch = &o.uv_maps[o.active_uv];
                    (ch.name.clone(), ch.uvs.clone())
                };
                if ch_uvs.len() == o.mesh.vertices.len() {
                    let m = o.mesh_mut();
                    for (v, &uv) in m.vertices.iter_mut().zip(ch_uvs.iter()) {
                        v.uv = uv;
                    }
                    m.bump_revision();
                }
                format!("Active UV: {ch_name}")
            }
            2 => {
                if o.uv_maps.len() <= 1 {
                    return Err("Cannot delete the last UV map".to_string());
                }
                o.uv_maps.remove(o.active_uv);
                o.active_uv = o.active_uv.min(o.uv_maps.len() - 1);
                let (ch_name, ch_uvs) = {
                    let ch = &o.uv_maps[o.active_uv];
                    (ch.name.clone(), ch.uvs.clone())
                };
                if ch_uvs.len() == o.mesh.vertices.len() {
                    let m = o.mesh_mut();
                    for (v, &uv) in m.vertices.iter_mut().zip(ch_uvs.iter()) {
                        v.uv = uv;
                    }
                    m.bump_revision();
                }
                format!("Deleted UV map; active: {ch_name}")
            }
            _ => return Err("Unknown UV channel action".to_string()),
        };
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn uv_layout_json(&self) -> String {
        if let Some(o) = self.scene.selected() {
            uv_layout_json(&o.mesh)
        } else {
            "[]".to_string()
        }
    }

    // --- Phase 8 (v0.9): Vertex Paint, Texture Paint & Baking ---

    pub fn enter_paint_mode(&mut self, mode: InteractionMode) -> Result<String, String> {
        if self.mode == InteractionMode::Edit {
            self.sync_edit_bmesh_to_object();
            self.exit_edit_mode_silent();
        } else if self.mode == InteractionMode::Sculpt {
            self.exit_sculpt_mode_silent();
        }
        let obj = self
            .scene
            .selected()
            .ok_or_else(|| "Select an object to paint".to_string())?;
        if self.scene.is_object_effectively_locked(obj) {
            return Err("Object is locked".to_string());
        }
        let id = obj.id;
        let bvh = Bvh::build(&obj.mesh);
        self.paint_bvh = Some(bvh);
        self.paint_smear_color = None;

        if let Some(o) = self.scene.selected_mut() {
            if mode == InteractionMode::VertexPaint && o.vertex_colors.len() != o.mesh.vertices.len() {
                o.vertex_colors = vec![[1.0, 1.0, 1.0]; o.mesh.vertices.len()];
            }
            if mode == InteractionMode::TexturePaint && o.paint_tex.is_none() {
                o.paint_tex = Some(PaintTexture::new_solid(256, 256, [0.85, 0.85, 0.88]));
            }
            o.mesh_mut().bump_revision();
        }
        if mode == InteractionMode::TexturePaint && self.shading == ShadingMode::Wireframe {
            self.shading = ShadingMode::Solid;
        }
        self.mode = mode;
        self.scene.select_only(id);
        let msg = if mode == InteractionMode::VertexPaint {
            "Vertex Paint Mode".to_string()
        } else {
            "Texture Paint Mode (256×256)".to_string()
        };
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_paint_settings(
        &mut self,
        r: f32,
        g: f32,
        b: f32,
        radius: f32,
        strength: f32,
        blend: i32,
        alpha: i32,
        tool: i32,
        sym_x: bool,
        sym_y: bool,
        sym_z: bool,
        use_pressure: bool,
    ) {
        self.paint_cfg.color = [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)];
        self.paint_cfg.radius = radius.clamp(0.05, 3.0);
        self.paint_cfg.strength = strength.clamp(0.02, 1.0);
        self.paint_cfg.blend = BlendMode::from_i32(blend);
        self.paint_cfg.alpha = BrushAlpha::from_i32(alpha);
        self.paint_cfg.tool = PaintTool::from_i32(tool);
        self.paint_cfg.sym_x = sym_x;
        self.paint_cfg.sym_y = sym_y;
        self.paint_cfg.sym_z = sym_z;
        self.paint_cfg.use_pressure = use_pressure;
        self.mark_dirty();
    }

    /// Processes a paint stroke touch/stylus sample. Returns `true` when hitting the active mesh.
    pub fn paint_touch(
        &mut self,
        phase: i32,
        sx: f32,
        sy: f32,
        pressure: f32,
    ) -> bool {
        if !matches!(
            self.mode,
            InteractionMode::VertexPaint | InteractionMode::TexturePaint
        ) {
            return false;
        }
        if phase == 2 {
            self.paint_smear_color = None;
            return true;
        }
        let Some(id) = self.scene.active_id else {
            return false;
        };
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

        // Rebuild BVH if mesh revision changed
        let need_rebuild = if let Some(obj) = self.scene.find(id) {
            self.paint_bvh
                .as_ref()
                .is_none_or(|b| b.mesh_revision != obj.mesh.revision)
        } else {
            false
        };
        if need_rebuild {
            if let Some(obj) = self.scene.find(id) {
                self.paint_bvh = Some(Bvh::build(&obj.mesh));
            }
        }

        let hit = if let (Some(obj), Some(ref bvh)) = (self.scene.find(id), &self.paint_bvh) {
            bvh.raycast(&obj.mesh, local_ray)
        } else {
            None
        };
        let Some((ti, _, hit_local)) = hit else {
            return false;
        };

        if phase == 0 {
            self.scene.push_undo();
            self.paint_smear_color = None;
        }
        self.paint_seed = self.paint_seed.wrapping_add(1);
        let seed = self.paint_seed;
        let cfg = self.paint_cfg.clone();
        let is_vpaint = self.mode == InteractionMode::VertexPaint;
        let mask_ref = if self.sculpt_session.object_id == Some(id) {
            self.sculpt_session.mask.clone()
        } else {
            Vec::new()
        };

        let mut picked: Option<[f32; 3]> = None;
        if let Some(o) = self.scene.find_mut(id) {
            if is_vpaint {
                picked = apply_vertex_paint_dab(
                    &o.mesh,
                    &mut o.vertex_colors,
                    &mask_ref,
                    hit_local,
                    pressure,
                    &cfg,
                    &mut self.paint_smear_color,
                    seed,
                );
                o.mesh_mut().bump_revision();
            } else {
                if o.paint_tex.is_none() {
                    o.paint_tex = Some(PaintTexture::new_solid(256, 256, [0.85, 0.85, 0.88]));
                }
                if let Some(ref mut tex) = o.paint_tex {
                    picked = apply_texture_paint_dab(
                        &o.mesh,
                        tex,
                        ti,
                        hit_local,
                        pressure,
                        &cfg,
                        &mut self.paint_smear_color,
                        seed,
                    );
                }
            }
        }
        if let Some(rgb) = picked {
            self.paint_cfg.color = rgb;
            self.status_message = format!("Picked RGB({:.2},{:.2},{:.2})", rgb[0], rgb[1], rgb[2]);
        }
        self.mark_dirty();
        true
    }

    pub fn paint_fill_all(&mut self) -> Result<String, String> {
        let col = self.paint_cfg.color;
        let is_vp = self.mode == InteractionMode::VertexPaint;
        let o = self.scene.selected().ok_or("No object selected")?;
        if self.scene.is_object_effectively_locked(o) {
            return Err("Object is locked".to_string());
        }
        self.scene.push_undo();
        let o_mut = self.scene.selected_mut().unwrap();
        if is_vp {
            o_mut.vertex_colors = vec![col; o_mut.mesh.vertices.len()];
            o_mut.mesh_mut().bump_revision();
        } else {
            if o_mut.paint_tex.is_none() {
                o_mut.paint_tex = Some(PaintTexture::new_solid(256, 256, col));
            } else if let Some(ref mut t) = o_mut.paint_tex {
                t.fill(col);
            }
        }
        let msg = "Filled color".to_string();
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    /// v4.3.0: Applies a texture filter to the active object's `paint_tex`:
    /// `0 = Mirror X`, `1 = Box Blur`, `2 = Invert RGB`.
    pub fn paint_texture_filter(&mut self, action: i32) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select an object first")?;
        self.scene.push_undo();
        let o = self.scene.find_mut(id).ok_or("Object not found")?;
        let col = o.material.base_color;
        if o.paint_tex.is_none() {
            o.paint_tex = Some(PaintTexture::new_solid(256, 256, col));
        }
        let tex = o.paint_tex.as_mut().unwrap();
        let label = match action {
            0 => { tex.mirror_horizontal(); "Texture Mirror X" }
            1 => { tex.box_blur(); "Texture Blur" }
            _ => { tex.invert_rgb(); "Texture Invert" }
        };
        o.mesh_mut().bump_revision();
        self.status_message = label.to_string();
        self.mark_dirty();
        Ok(label.to_string())
    }

    /// v6.8.0: Applies a composited layer pass onto the active object's `paint_tex`:
    /// `0 = Multiply Wash`, `1 = Add Glow`, `2 = Overlay Tint`, `3 = Grain/Wear`.
    pub fn paint_layer_op(&mut self, op: i32) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select an object first")?;
        self.scene.push_undo();
        let brush_col = self.paint_cfg.color;
        let o = self.scene.find_mut(id).ok_or("Object not found")?;
        let base_col = o.material.base_color;
        if o.paint_tex.is_none() {
            o.paint_tex = Some(PaintTexture::new_solid(256, 256, base_col));
        }
        let tex = o.paint_tex.as_mut().unwrap();
        let label = match op {
            0 => {
                tex.apply_tint_layer(brush_col, 0.35, crate::paint::BlendMode::Multiply);
                "Layer: Multiply Wash"
            }
            1 => {
                tex.apply_tint_layer(brush_col, 0.25, crate::paint::BlendMode::Add);
                "Layer: Add Glow"
            }
            2 => {
                tex.apply_tint_layer(brush_col, 0.40, crate::paint::BlendMode::Mix);
                "Layer: Overlay Tint"
            }
            _ => {
                tex.apply_grain_layer(0.10, id.wrapping_mul(31) ^ 0xA5A5);
                "Layer: Grain/Wear"
            }
        };
        o.mesh_mut().bump_revision();
        self.status_message = label.to_string();
        self.mark_dirty();
        Ok(label.to_string())
    }

    /// Bakes `0=AO`, `1=Normal`, or `2=Cavity` onto the active object's `paint_tex`.
    /// If 2+ objects are selected, treats the non-active selected object as the High-Poly source!
    pub fn bake_active_texture(&mut self, kind_id: i32, size: i32) -> Result<String, String> {
        let active_id = self.scene.active_id.ok_or("Select an object to bake")?;
        let high_id = self
            .scene
            .selected_ids
            .iter()
            .copied()
            .find(|&id| id != active_id);
        let kind = BakeKind::from_i32(kind_id);
        let res = (size as u32).clamp(64, 256);

        let low_mesh = (*self.scene.find(active_id).ok_or("Active missing")?.mesh).clone();
        let high_pair = high_id.and_then(|hid| {
            let ho = self.scene.find(hid)?;
            let hm = (*ho.mesh).clone();
            let hb = Bvh::build(&hm);
            Some((hm, hb))
        });
        let tex = match high_pair {
            Some((ref hm, ref hb)) => bake_texture(&low_mesh, Some((hm, hb)), res, kind),
            None => bake_texture(&low_mesh, None, res, kind),
        };
        self.scene.push_undo();
        if let Some(o) = self.scene.find_mut(active_id) {
            o.paint_tex = Some(tex);
        }
        let name = match kind {
            BakeKind::AmbientOcclusion => "AO",
            BakeKind::Normal => "Normal",
            BakeKind::Cavity => "Cavity",
        };
        let src_tag = if high_id.is_some() { " (Hi→Lo)" } else { "" };
        let msg = format!("Baked {name} {res}×{res}{src_tag}");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }
}
