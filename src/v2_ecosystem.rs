//! Phase 16 (v2.0): Ecosystem foundations — Graphics Backend abstraction (`gfx_backend`),
//! safe pure-Rust Scripting DSL, Local Asset Browser catalog, and Performance Profiler HUD.

use crate::engine::Engine;
use crate::math::Vec3;
use crate::mesh::Mesh;

// =====================================================================
// 1. Graphics Backend Abstraction (`GLES3` active + `Vulkan` ready slot)
// =====================================================================

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GfxBackend {
    OpenGlEs3 = 0,
    VulkanPlanned = 1,
}

impl GfxBackend {
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenGlEs3 => "OpenGL ES 3.0",
            Self::VulkanPlanned => "Vulkan (Future)",
        }
    }
}

// =====================================================================
// 2. Performance & Diagnostics Profiler HUD
// =====================================================================

#[derive(Clone, Debug)]
pub struct ProfilerSnapshot {
    pub objects: usize,
    pub verts: usize,
    pub tris: usize,
    pub est_ram_kb: usize,
    pub undo_count: usize,
    pub bones: usize,
    pub anim_tracks: usize,
    pub warning: &'static str,
}

impl Engine {
    pub fn profiler_snapshot(&self) -> ProfilerSnapshot {
        let objects = self.scene.objects.len();
        let verts = self.scene.total_verts();
        let tris = self.scene.total_tris();
        let bones: usize = self.rig.armatures.values().map(|a| a.bones.len()).sum();
        let anim_tracks = self.rig.anim.tracks.len();
        let undo_count = self.scene.undo_count();
        // Conservative estimate: mesh vertices/indices + textures + undo stack
        let tex_bytes: usize = self
            .scene
            .objects
            .iter()
            .map(|o| {
                let pt = o.paint_tex.as_ref().map(|t| t.pixels.len()).unwrap_or(0);
                let pb = o.pbr_tex.as_ref().map(|t| t.pixels.len()).unwrap_or(0);
                let nm = o.normal_tex.as_ref().map(|t| t.pixels.len()).unwrap_or(0);
                pt + pb + nm
            })
            .sum();
        let est_ram_kb = (verts * 48 + tris * 12 + tex_bytes + undo_count * 64 * 1024) / 1024;
        let warning = if tris > 250_000 {
            "HIGH_POLY"
        } else if est_ram_kb > 256 * 1024 {
            "HIGH_MEM"
        } else if objects > 120 {
            "MANY_OBJECTS"
        } else {
            "OK"
        };
        ProfilerSnapshot {
            objects,
            verts,
            tris,
            est_ram_kb,
            undo_count,
            bones,
            anim_tracks,
            warning,
        }
    }

    // =================================================================
    // 3. Safe Sandboxed Scripting DSL (no Lua/WASM binary bloat)
    // =================================================================

    /// Runs a safe procedural command script (one command per line or `;`-separated).
    /// Supported:
    /// - `add cube|sphere|cylinder|cone|plane|terrain|cloth|armature|camera`
    /// - `move X Y Z` / `rot X Y Z` (degrees) / `scale X Y Z`
    /// - `color R G B` / `mat METALLIC ROUGHNESS`
    /// - `scatter COUNT RADIUS`
    /// - `repeat N { cmd1; cmd2; ... }`
    pub fn run_script(&mut self, src: &str) -> Result<String, String> {
        let mut ops = 0usize;
        let lines: Vec<&str> = src
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("//"))
            .collect();
        if lines.is_empty() {
            return Err("Script is empty".to_string());
        }
        self.scene.push_undo();
        for line in lines {
            if line.starts_with("repeat ") {
                ops += self.exec_repeat_line(line)?;
            } else {
                for stmt in line.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                    self.exec_script_stmt(stmt)?;
                    ops += 1;
                    if ops > 256 {
                        return Err("Script step limit (256) reached".to_string());
                    }
                }
            }
        }
        let msg = format!("Script executed ({ops} ops)");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    fn exec_repeat_line(&mut self, line: &str) -> Result<usize, String> {
        let rest = line.trim_start_matches("repeat ").trim();
        let brace_open = rest.find('{').ok_or("Expected '{' in repeat")?;
        let brace_close = rest.rfind('}').ok_or("Expected '}' in repeat")?;
        let count: usize = rest[..brace_open]
            .trim()
            .parse()
            .map_err(|_| "Invalid repeat count")?;
        let count = count.clamp(1, 32);
        let body = &rest[brace_open + 1..brace_close];
        let mut ops = 0usize;
        for _ in 0..count {
            for stmt in body.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                self.exec_script_stmt(stmt)?;
                ops += 1;
            }
        }
        Ok(ops)
    }

    fn exec_script_stmt(&mut self, stmt: &str) -> Result<(), String> {
        let parts: Vec<&str> = stmt.split_whitespace().collect();
        if parts.is_empty() {
            return Ok(());
        }
        let parse_f = |i: usize, def: f32| -> f32 {
            parts.get(i).and_then(|s| s.parse::<f32>().ok()).unwrap_or(def)
        };
        match parts[0].to_ascii_lowercase().as_str() {
            "add" => {
                let kind = parts.get(1).copied().unwrap_or("cube").to_ascii_lowercase();
                match kind.as_str() {
                    "cube" => { let id = self.scene.add_primitive(0); self.scene.select_only(id); }
                    "sphere" => { let id = self.scene.add_primitive(1); self.scene.select_only(id); }
                    "cylinder" => { let id = self.scene.add_primitive(2); self.scene.select_only(id); }
                    "cone" => { let id = self.scene.add_primitive(3); self.scene.select_only(id); }
                    "plane" => { let id = self.scene.add_primitive(4); self.scene.select_only(id); }
                    "torus" => { let id = self.scene.add_primitive(5); self.scene.select_only(id); }
                    "terrain" => { let _ = self.add_terrain_object(24, 1.8, 7)?; }
                    "cloth" => { let _ = self.add_cloth_object()?; }
                    "armature" => { let _ = self.add_armature_object()?; }
                    "camera" => { let _ = self.add_camera_object()?; }
                    other => return Err(format!("Unknown primitive '{other}'")),
                }
            }
            "move" => {
                let (x, y, z) = (parse_f(1, 0.0), parse_f(2, 0.0), parse_f(3, 0.0));
                if let Some(o) = self.scene.selected_mut() {
                    o.transform.position += Vec3::new(x, y, z);
                }
            }
            "rot" => {
                let (x, y, z) = (parse_f(1, 0.0), parse_f(2, 0.0), parse_f(3, 0.0));
                if let Some(o) = self.scene.selected_mut() {
                    o.transform.rotation += Vec3::new(x.to_radians(), y.to_radians(), z.to_radians());
                }
            }
            "scale" => {
                let x = parse_f(1, 1.0);
                let y = parse_f(2, x);
                let z = parse_f(3, x);
                if let Some(o) = self.scene.selected_mut() {
                    o.transform.scale = Vec3::new(x.max(0.05), y.max(0.05), z.max(0.05));
                }
            }
            "color" => {
                let (r, g, b) = (parse_f(1, 0.8), parse_f(2, 0.8), parse_f(3, 0.8));
                if let Some(o) = self.scene.selected_mut() {
                    o.material.base_color = [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)];
                }
            }
            "mat" => {
                let met = parse_f(1, 0.0).clamp(0.0, 1.0);
                let rough = parse_f(2, 0.5).clamp(0.04, 1.0);
                if let Some(o) = self.scene.selected_mut() {
                    o.material.metallic = met;
                    o.material.roughness = rough;
                }
            }
            "scatter" => {
                let c = parse_f(1, 20.0) as i32;
                let r = parse_f(2, 4.5);
                let _ = self.scatter_active_object(c, r, 17)?;
            }
            other => return Err(format!("Unknown script command '{other}'")),
        }
        Ok(())
    }

    pub fn script_preset(index: i32) -> &'static str {
        match index {
            0 => "add cube; scale 1.2 2.4 1.2; color 0.88 0.55 0.25; mat 0.1 0.6\nadd sphere; move 0 2.6 0; scale 0.8; color 0.25 0.72 0.95; mat 0.9 0.18",
            1 => "add terrain\nadd cone; move 0 0.5 0; color 0.18 0.52 0.24; scatter 40 5.0",
            _ => "add cube; move -2 0.8 0; color 0.95 0.25 0.35; mat 0.85 0.25\nadd cylinder; move 0 1.2 0; color 0.95 0.78 0.20; mat 1.0 0.15\nadd sphere; move 2 1.0 0; color 0.25 0.65 1.0; mat 0.2 0.2",
        }
    }

    // =================================================================
    // 4. Local Asset Browser (Built-in + Reusable Scene Presets)
    // =================================================================

    pub fn spawn_asset_preset(&mut self, idx: i32) -> Result<String, String> {
        self.scene.push_undo();
        let (name, mesh, color, met, rough, pos) = match idx {
            0 => ("GoldOrb", Mesh::uv_sphere(0.85, 24, 16), [0.98, 0.78, 0.28], 1.0, 0.16, Vec3::new(0.0, 0.9, 0.0)),
            1 => ("ObsidianMonolith", Mesh::cube(1.4), [0.10, 0.11, 0.14], 0.25, 0.12, Vec3::new(0.0, 1.4, 0.0)),
            2 => ("OakPillar", Mesh::cylinder(0.45, 2.6, 16), [0.56, 0.36, 0.20], 0.0, 0.78, Vec3::new(0.0, 1.3, 0.0)),
            3 => ("NeonBeacon", Mesh::cone(0.65, 1.6, 16), [0.15, 0.92, 0.85], 0.0, 0.25, Vec3::new(0.0, 0.8, 0.0)),
            4 => ("ClayBustBase", Mesh::icosphere(0.95, 2), [0.78, 0.45, 0.34], 0.0, 0.68, Vec3::new(0.0, 1.0, 0.0)),
            _ => ("StudioPedestal", Mesh::cylinder(1.5, 0.35, 24), [0.82, 0.84, 0.88], 0.0, 0.45, Vec3::new(0.0, 0.18, 0.0)),
        };
        let id = self.scene.add_object_no_undo(name, mesh);
        if let Some(o) = self.scene.find_mut(id) {
            o.transform.position = pos;
            o.material.base_color = color;
            o.material.metallic = met;
            o.material.roughness = rough;
            if idx == 3 {
                o.material.emission = [0.15, 0.95, 0.88];
                o.material.emission_strength = 2.5;
            }
            if idx == 1 {
                o.transform.scale = Vec3::new(0.85, 2.0, 0.45);
            }
        }
        self.scene.select_only(id);
        let msg = format!("Spawned asset: {name}");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn v2_state_json(&self) -> String {
        let p = self.profiler_snapshot();
        format!(
            concat!(
                "{{\"backend\":\"{}\",\"objects\":{},\"verts\":{},\"tris\":{},",
                "\"ramKb\":{},\"undo\":{},\"bones\":{},\"tracks\":{},\"warn\":\"{}\"}}"
            ),
            GfxBackend::OpenGlEs3.name(),
            p.objects,
            p.verts,
            p.tris,
            p.est_ram_kb,
            p.undo_count,
            p.bones,
            p.anim_tracks,
            p.warning
        )
    }

    // =================================================================
    // 5. v2.3.0 Persistent User Asset Library (`BAST` v1 binary format)
    // =================================================================

    pub fn export_active_asset_bytes(&self) -> Result<Vec<u8>, String> {
        let obj = self.scene.selected().ok_or("Select an object to save as asset")?;
        let mut out = Vec::new();
        out.extend_from_slice(b"BAST");
        out.extend_from_slice(&1u16.to_le_bytes()); // version 1
        let nb = obj.name.as_bytes();
        out.extend_from_slice(&(nb.len() as u32).to_le_bytes());
        out.extend_from_slice(nb);
        out.push(u8::from(obj.mesh.smooth_shaded));
        for &c in &obj.material.base_color { out.extend_from_slice(&c.to_le_bytes()); }
        out.extend_from_slice(&obj.material.metallic.to_le_bytes());
        out.extend_from_slice(&obj.material.roughness.to_le_bytes());
        for &e in &obj.material.emission { out.extend_from_slice(&e.to_le_bytes()); }
        out.extend_from_slice(&obj.material.emission_strength.to_le_bytes());
        for v in [obj.transform.scale.x, obj.transform.scale.y, obj.transform.scale.z] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&(obj.mesh.vertices.len() as u32).to_le_bytes());
        for v in &obj.mesh.vertices {
            for &x in &v.pos { out.extend_from_slice(&x.to_le_bytes()); }
            for &x in &v.normal { out.extend_from_slice(&x.to_le_bytes()); }
            for &x in &v.uv { out.extend_from_slice(&x.to_le_bytes()); }
        }
        out.extend_from_slice(&(obj.mesh.indices.len() as u32).to_le_bytes());
        for &idx in &obj.mesh.indices {
            out.extend_from_slice(&idx.to_le_bytes());
        }
        Ok(out)
    }

    pub fn import_asset_bytes(&mut self, bytes: &[u8]) -> Result<String, String> {
        if bytes.len() < 14 || &bytes[0..4] != b"BAST" {
            return Err("Invalid user asset file".to_string());
        }
        let mut pos = 6usize;
        let read_u32 = |pos: &mut usize| -> Result<u32, String> {
            let end = pos.checked_add(4).ok_or("Asset overflow")?;
            if end > bytes.len() { return Err("Unexpected EOF in asset".to_string()); }
            let v = u32::from_le_bytes([bytes[*pos], bytes[*pos + 1], bytes[*pos + 2], bytes[*pos + 3]]);
            *pos = end;
            Ok(v)
        };
        let read_f32 = |pos: &mut usize| -> Result<f32, String> {
            Ok(f32::from_bits(read_u32(pos)?))
        };
        let nlen = read_u32(&mut pos)? as usize;
        if nlen > 4096 || pos + nlen + 1 > bytes.len() {
            return Err("Corrupt asset name".to_string());
        }
        let name = String::from_utf8(bytes[pos..pos + nlen].to_vec()).unwrap_or_else(|_| "UserAsset".to_string());
        pos += nlen;
        let smooth = bytes[pos] != 0;
        pos += 1;
        let base_color = [read_f32(&mut pos)?, read_f32(&mut pos)?, read_f32(&mut pos)?];
        let metallic = read_f32(&mut pos)?.clamp(0.0, 1.0);
        let roughness = read_f32(&mut pos)?.clamp(0.04, 1.0);
        let emission = [read_f32(&mut pos)?, read_f32(&mut pos)?, read_f32(&mut pos)?];
        let emission_strength = read_f32(&mut pos)?.clamp(0.0, 10.0);
        let scale = Vec3::new(
            read_f32(&mut pos)?.max(0.05),
            read_f32(&mut pos)?.max(0.05),
            read_f32(&mut pos)?.max(0.05),
        );
        let vc = read_u32(&mut pos)? as usize;
        if vc > 500_000 { return Err("Asset vertex count too large".to_string()); }
        let mut verts = Vec::with_capacity(vc);
        for _ in 0..vc {
            let p = [read_f32(&mut pos)?, read_f32(&mut pos)?, read_f32(&mut pos)?];
            let n = [read_f32(&mut pos)?, read_f32(&mut pos)?, read_f32(&mut pos)?];
            let uv = [read_f32(&mut pos)?, read_f32(&mut pos)?];
            verts.push(crate::mesh::Vertex { pos: p, normal: n, uv, outline_normal: n });
        }
        let ic = read_u32(&mut pos)? as usize;
        if ic > 1_500_000 { return Err("Asset index count too large".to_string()); }
        let mut indices = Vec::with_capacity(ic);
        for _ in 0..ic {
            let idx = read_u32(&mut pos)?;
            if idx as usize >= vc { return Err("Asset index out of bounds".to_string()); }
            indices.push(idx);
        }
        let mut mesh = Mesh::new(verts, indices, smooth);
        mesh.bump_revision();
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo(&name, mesh);
        if let Some(o) = self.scene.find_mut(id) {
            o.transform.position = self.cursor_pos;
            o.transform.scale = scale;
            o.material.base_color = base_color;
            o.material.metallic = metallic;
            o.material.roughness = roughness;
            o.material.emission = emission;
            o.material.emission_strength = emission_strength;
        }
        self.scene.select_only(id);
        let msg = format!("Loaded user asset: {name}");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn set_undo_cap(&mut self, max_keep: usize) {
        self.scene.trim_undo_keep(max_keep.clamp(5, 80));
        self.status_message = format!("Undo limit trimmed to {}", max_keep.clamp(5, 80));
        self.mark_dirty();
    }

    /// Renders a lightweight secondary camera preview (`0=Front`, `1=Right`, `2=Top`, `3=Back`)
    /// for the Tablet/DeX `Split View` PIP window.
    pub fn render_split_view_png(&self, preset: i32, w: u32, h: u32) -> Vec<u8> {
        let mut tmp = self.camera.clone_for_split();
        match preset {
            0 => { tmp.yaw = 0.0; tmp.pitch = 0.12; }       // Front
            1 => { tmp.yaw = std::f32::consts::FRAC_PI_2; tmp.pitch = 0.12; } // Right
            2 => { tmp.yaw = 0.0; tmp.pitch = 1.38; }       // Top
            _ => { tmp.yaw = std::f32::consts::PI; tmp.pitch = 0.25; }        // Back
        }
        tmp.width = w.max(64) as f32;
        tmp.height = h.max(64) as f32;
        let mut objs = Vec::new();
        for o in &self.scene.objects {
            if !self.scene.is_object_effectively_visible(o)
                || self.rig.armatures.contains_key(&o.id)
                || self.rig.cameras.contains_key(&o.id)
                || o.light.is_some()
            {
                continue;
            }
            let model = self.scene.world_matrix(o.id);
            let Some(inv_model) = model.inverse() else { continue };
            let mesh = (*o.mesh).clone();
            if mesh.indices.len() < 3 { continue; }
            let bvh = crate::bvh::Bvh::build(&mesh);
            objs.push(crate::render_bridge::PtObject {
                mesh,
                bvh,
                model,
                inv_model,
                color: o.material.base_color,
                metallic: o.material.metallic,
                roughness: o.material.roughness,
                emission: [
                    o.material.emission[0] * o.material.emission_strength,
                    o.material.emission[1] * o.material.emission_strength,
                    o.material.emission[2] * o.material.emission_strength,
                ],
            });
        }
        let cam = crate::render_bridge::PtCamera {
            eye: tmp.eye(),
            fwd: tmp.forward(),
            right: tmp.right(),
            up: tmp.up(),
            tan_half_fov: (tmp.fovy_deg.to_radians() * 0.5).tan(),
            aspect: (w.max(1) as f32 / h.max(1) as f32).max(0.1),
            transparent_bg: false,
        };
        let sun = Vec3::new(0.55, 0.82, 0.50).normalized();
        let (hdr, alpha) = crate::render_bridge::render_path_trace(&objs, &cam, w, h, 4, sun);
        let mut clean_cfg = self.compositor.clone();
        clean_cfg.denoise = clean_cfg.denoise.max(0.65);
        crate::render_bridge::composite_to_png(&hdr, &alpha, w, h, &clean_cfg)
    }

    // =================================================================
    // 6. v3.0.0 Vulkan Runtime Probe & Compute Kernel Dispatcher
    // =================================================================

    pub fn probe_vulkan_backend(&mut self) -> String {
        self.vulkan_caps = crate::vulkan_backend::probe_vulkan();
        let msg = format!(
            "{} | {}",
            self.vulkan_caps.summary_line(),
            crate::vulkan_compute::spirv_summary()
        );
        self.status_message = msg.clone();
        self.mark_dirty();
        msg
    }

    pub fn set_gfx_backend(&mut self, id: i32) -> Result<String, String> {
        if id == 1 {
            self.vulkan_caps = crate::vulkan_backend::probe_vulkan();
            if self.vulkan_caps.available && self.vulkan_caps.compute_queue_family.is_some() {
                self.gfx_backend = GfxBackend::VulkanPlanned;
                let msg = format!(
                    "Vulkan Compute Ready ({}) | Raster: GLES 3.0",
                    self.vulkan_caps.device_name
                );
                self.status_message = msg.clone();
                self.mark_dirty();
                Ok(msg)
            } else {
                self.gfx_backend = GfxBackend::OpenGlEs3;
                Err(self.vulkan_caps.summary_line())
            }
        } else {
            self.gfx_backend = GfxBackend::OpenGlEs3;
            let msg = "Active backend: OpenGL ES 3.0".to_string();
            self.status_message = msg.clone();
            self.mark_dirty();
            Ok(msg)
        }
    }

    /// Dispatches Compute Kernels: `0 = Sculpt Smooth`, `1 = Physics Burst`, `2 = Render Vertex AO`.
    /// All three kernels attempt real Vulkan SPIR-V GPU dispatch on Android when a compute queue
    /// is available, falling back transparently to parallel CPU Rust threads.
    pub fn run_compute_kernel(&mut self, kind: i32) -> Result<String, String> {
        let use_vk =
            self.vulkan_caps.available && self.vulkan_caps.compute_queue_family.is_some();
        if use_vk {
            match kind {
                0 => {
                    self.scene.push_undo();
                    let o = self.scene.selected_mut().ok_or("Select a mesh to smooth")?;
                    if let Ok((verts, us)) =
                        crate::vulkan_compute::dispatch_sculpt_smooth_spirv(o.mesh_mut(), 0.45, 2)
                    {
                        self.mark_dirty();
                        let msg = format!(
                            "Vulkan-SPIRV[SculptSmooth]: {verts} verts | 2 passes | {:.2}ms",
                            us as f32 / 1000.0
                        );
                        self.status_message = msg.clone();
                        return Ok(msg);
                    }
                }
                1 => {
                    if let Ok((avg_y, us)) =
                        crate::vulkan_compute::dispatch_physics_spirv(2048, 12, self.sim.gravity)
                    {
                        let msg = format!(
                            "Vulkan-SPIRV[PhysicsBurst]: 2048x12 | avg_y={avg_y:.2} | {:.2}ms",
                            us as f32 / 1000.0
                        );
                        self.status_message = msg.clone();
                        return Ok(msg);
                    }
                }
                _ => {
                    self.scene.push_undo();
                    let o = self.scene.selected().ok_or("Select a mesh to bake AO")?;
                    if let Ok((colors, us)) =
                        crate::vulkan_compute::dispatch_vertex_ao_spirv(&o.mesh, 2.2)
                    {
                        let n = colors.len();
                        if let Some(om) = self.scene.selected_mut() {
                            om.vertex_colors = colors;
                            om.mesh_mut().bump_revision();
                        }
                        self.mark_dirty();
                        let msg = format!(
                            "Vulkan-SPIRV[RenderVertexAO]: {n} verts | {:.2}ms",
                            us as f32 / 1000.0
                        );
                        self.status_message = msg.clone();
                        return Ok(msg);
                    }
                }
            }
        }
        let rep = match kind {
            0 => {
                if !use_vk {
                    self.scene.push_undo();
                }
                let o = self.scene.selected_mut().ok_or("Select a mesh to smooth")?;
                let r = crate::compute_kernels::compute_sculpt_smooth(o.mesh_mut(), 0.45, 2);
                self.mark_dirty();
                r
            }
            1 => {
                let (r, _) = crate::compute_kernels::compute_physics_burst(2048, 12, self.sim.gravity);
                r
            }
            _ => {
                if !use_vk {
                    self.scene.push_undo();
                }
                let o = self.scene.selected().ok_or("Select a mesh to bake AO")?;
                let (r, colors) = crate::compute_kernels::compute_render_vertex_ao(&o.mesh);
                if let Some(om) = self.scene.selected_mut() {
                    om.vertex_colors = colors;
                    om.mesh_mut().bump_revision();
                }
                self.mark_dirty();
                r
            }
        };
        let msg = rep.to_status();
        self.status_message = msg.clone();
        Ok(msg)
    }

    /// v3.5.0: Runs a side-by-side PhysicsBurst benchmark comparing multi-core Rust CPU
    /// against embedded SPIR-V Vulkan Compute (when available on device).
    pub fn run_compute_benchmark(&mut self) -> String {
        let count = 4096usize;
        let steps = 16usize;
        let (cpu_rep, cpu_avg) =
            crate::compute_kernels::compute_physics_burst(count, steps, self.sim.gravity);
        let cpu_ms = cpu_rep.dispatch_us as f32 / 1000.0;
        if self.vulkan_caps.available && self.vulkan_caps.compute_queue_family.is_some() {
            match crate::vulkan_compute::dispatch_physics_spirv(count, steps, self.sim.gravity) {
                Ok((gpu_avg, gpu_us)) => {
                    let gpu_ms = (gpu_us as f32 / 1000.0).max(0.01);
                    let ratio = cpu_ms / gpu_ms;
                    let msg = format!(
                        "Benchmark {count}x{steps}\nDevice: {}\nCPU ({}T): {cpu_ms:.2} ms (avgY={cpu_avg:.2})\nVulkan SPIR-V: {gpu_ms:.2} ms (avgY={gpu_avg:.2})\nRatio (CPU/GPU): {ratio:.2}x",
                        self.vulkan_caps.device_name, cpu_rep.threads
                    );
                    self.status_message = format!("Bench: CPU {cpu_ms:.2}ms | VK {gpu_ms:.2}ms ({ratio:.2}x)");
                    return msg;
                }
                Err(e) => {
                    let msg = format!(
                        "Benchmark {count}x{steps}\nCPU ({}T): {cpu_ms:.2} ms (avgY={cpu_avg:.2})\nVulkan SPIR-V fallback: {e}",
                        cpu_rep.threads
                    );
                    self.status_message = format!("Bench: CPU {cpu_ms:.2}ms (VK fallback)");
                    return msg;
                }
            }
        }
        let msg = format!(
            "Benchmark {count}x{steps}\nCPU ({}T): {cpu_ms:.2} ms (avgY={cpu_avg:.2})\nVulkan Compute: not active on this host/device",
            cpu_rep.threads
        );
        self.status_message = format!("Bench: CPU {cpu_ms:.2}ms");
        msg
    }

    /// v6.0.0: Generates a comprehensive Studio Diagnostics & Scene Health report.
    pub fn studio_diagnostics_report(&self) -> String {
        let obj_count = self.scene.objects.len();
        let vis_count = self.scene.objects.iter().filter(|o| o.visible).count();
        let total_verts: usize = self.scene.objects.iter().map(|o| o.mesh.vertices.len()).sum();
        let total_tris: usize = self.scene.objects.iter().map(|o| o.mesh.tri_count()).sum();
        let total_bones: usize = self.rig.armatures.values().map(|a| a.bones.len()).sum();
        let total_constraints: usize = self.rig.armatures.values().map(|a| a.constraints.len()).sum();
        let total_shape_keys: usize = self.rig.shape_keys.values().map(|v| v.len()).sum();
        format!(
            concat!(
                "=== Blender RS v6.0.0 Diagnostics ===\n",
                "Backend: GLES 3.0 + {}\n",
                "GPU: {}\n",
                "SPIR-V: {}\n\n",
                "Scene: {} objs ({} vis)\n",
                "Geometry: {} verts | {} tris\n",
                "Cameras: {} | Lights: {}\n",
                "Rigging: {} armatures | {} bones | {} constraints\n",
                "Animation: {} tracks | {} shape keys | {} NLA clips\n",
                "Simulation: {} rigid | {} cloth | {} fluid surfaces\n",
                "Shader: {} | Exposure: {:.2} | Vignette: {:.2}"
            ),
            if self.vulkan_caps.available { "Vulkan Compute" } else { "CPU Compute" },
            if self.vulkan_caps.device_name.is_empty() { "Not probed" } else { &self.vulkan_caps.device_name },
            crate::vulkan_compute::spirv_summary(),
            obj_count,
            vis_count,
            total_verts,
            total_tris,
            self.rig.cameras.len(),
            self.scene.objects.iter().filter(|o| o.light.is_some()).count(),
            self.rig.armatures.len(),
            total_bones,
            total_constraints,
            self.rig.anim.tracks.len(),
            total_shape_keys,
            self.rig.nla_clips.len(),
            self.sim.rigid_bodies.len(),
            self.sim.cloths.len(),
            self.sim.fluid_ids.len(),
            self.shader_graph.name,
            self.env.pp.exposure,
            self.env.pp.vignette_strength
        )
    }

    /// v6.0.0: Generates a structured Desktop Bridge v2 live-sync JSON manifest.
    pub fn export_desktop_bridge_v2_json(&self) -> String {
        fn esc(s: &str) -> String {
            s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ")
        }
        let mut objs = String::new();
        for (i, o) in self.scene.objects.iter().enumerate() {
            if i > 0 {
                objs.push_str(",\n");
            }
            let p = o.transform.position;
            let r = o.transform.rotation;
            let s = o.transform.scale;
            let bc = o.material.base_color;
            objs.push_str(&format!(
                "    {{\"id\":{},\"name\":\"{}\",\"visible\":{},\"verts\":{},\"tris\":{},\"pos\":[{:.4},{:.4},{:.4}],\"rot\":[{:.4},{:.4},{:.4}],\"scale\":[{:.4},{:.4},{:.4}],\"baseColor\":[{:.4},{:.4},{:.4}],\"metallic\":{:.4},\"roughness\":{:.4}}}",
                o.id,
                esc(&o.name),
                o.visible,
                o.mesh.vertices.len(),
                o.mesh.tri_count(),
                p.x, p.y, p.z,
                r.x, r.y, r.z,
                s.x, s.y, s.z,
                bc[0], bc[1], bc[2],
                o.material.metallic,
                o.material.roughness
            ));
        }
        let cam_pos = self.camera.eye();
        let cam_tgt = self.camera.target;
        let lights = self.scene.objects.iter().filter(|o| o.light.is_some()).count();
        format!(
            concat!(
                "{{\n",
                "  \"bridgeVersion\": \"2.0\",\n",
                "  \"app\": \"blender-mobile-rs\",\n",
                "  \"appVersion\": \"6.0.0\",\n",
                "  \"backend\": \"{}\",\n",
                "  \"shaderGraph\": \"{}\",\n",
                "  \"exposure\": {:.4},\n",
                "  \"vignette\": {:.4},\n",
                "  \"camera\": {{\"pos\":[{:.4},{:.4},{:.4}],\"target\":[{:.4},{:.4},{:.4}]}},\n",
                "  \"stats\": {{\"objects\":{},\"lights\":{},\"cameras\":{},\"armatures\":{},\"nlaClips\":{},\"rigidBodies\":{},\"cloths\":{},\"fluids\":{}}},\n",
                "  \"objects\": [\n{}\n  ]\n",
                "}}\n"
            ),
            if self.vulkan_caps.available { "GLES3+Vulkan" } else { "GLES3+CPU" },
            esc(&self.shader_graph.name),
            self.env.pp.exposure,
            self.env.pp.vignette_strength,
            cam_pos.x, cam_pos.y, cam_pos.z,
            cam_tgt.x, cam_tgt.y, cam_tgt.z,
            self.scene.objects.len(),
            lights,
            self.rig.cameras.len(),
            self.rig.armatures.len(),
            self.rig.nla_clips.len(),
            self.sim.rigid_bodies.len(),
            self.sim.cloths.len(),
            self.sim.fluid_ids.len(),
            objs
        )
    }

    /// v6.0.0: Generates a self-contained Blender Python (`bpy`) sync script for desktop Blender 4.x.
    pub fn export_blender_sync_py(&self) -> String {
        fn py_str(s: &str) -> String {
            s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ")
        }
        let mut out = String::new();
        out.push_str("# Generated by Blender Mobile RS v6.0.0 (Desktop Bridge v2)\n");
        out.push_str("import bpy\n\n");
        out.push_str("scene = bpy.context.scene\n");
        out.push_str(&format!(
            "scene.view_settings.exposure = {:.4}\n",
            self.env.pp.exposure
        ));
        let cam_pos = self.camera.eye();
        out.push_str(&format!(
            "if scene.camera:\n    scene.camera.location = ({:.4}, {:.4}, {:.4})\n\n",
            cam_pos.x, cam_pos.y, cam_pos.z
        ));
        out.push_str("col = bpy.data.collections.new('BlenderRS_v6_Sync')\n");
        out.push_str("scene.collection.children.link(col)\n\n");
        for o in &self.scene.objects {
            let safe_name = py_str(&o.name);
            let p = o.transform.position;
            let r = o.transform.rotation;
            let s = o.transform.scale;
            let bc = o.material.base_color;
            out.push_str(&format!(
                "bpy.ops.mesh.primitive_cube_add(location=({:.4}, {:.4}, {:.4}))\n",
                p.x, p.y, p.z
            ));
            out.push_str("obj = bpy.context.active_object\n");
            out.push_str(&format!("obj.name = \"{}\"\n", safe_name));
            out.push_str(&format!("obj.rotation_euler = ({:.4}, {:.4}, {:.4})\n", r.x, r.y, r.z));
            out.push_str(&format!("obj.scale = ({:.4}, {:.4}, {:.4})\n", s.x, s.y, s.z));
            out.push_str(&format!("obj.hide_viewport = {}\n", if o.visible { "False" } else { "True" }));
            out.push_str(&format!("mat = bpy.data.materials.new(name=\"{}_Mat\")\n", safe_name));
            out.push_str("mat.use_nodes = True\n");
            out.push_str("bsdf = mat.node_tree.nodes.get('Principled BSDF')\n");
            out.push_str("if bsdf:\n");
            out.push_str(&format!(
                "    bsdf.inputs['Base Color'].default_value = ({:.4}, {:.4}, {:.4}, 1.0)\n",
                bc[0], bc[1], bc[2]
            ));
            out.push_str(&format!(
                "    bsdf.inputs['Metallic'].default_value = {:.4}\n",
                o.material.metallic
            ));
            out.push_str(&format!(
                "    bsdf.inputs['Roughness'].default_value = {:.4}\n",
                o.material.roughness
            ));
            out.push_str("obj.data.materials.append(mat)\n");
            out.push_str("for c in list(obj.users_collection):\n    c.objects.unlink(obj)\n");
            out.push_str("col.objects.link(obj)\n\n");
        }
        out.push_str(&format!(
            "print('Blender RS v6.0.0 sync complete: {} objects imported.')\n",
            self.scene.objects.len()
        ));
        out
    }
}
