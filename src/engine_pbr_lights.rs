//! Engine methods for Phase 9 (v1.0 PBR Materials, Slots, Shader Graph & Textures)
//! and Phase 10 (v1.1 Scene Lights, Procedural Sky / HDRI IBL & Post-Processing).

use crate::engine::Engine;
use crate::lights_env::{
    build_hdr_env, decode_radiance_hdr, EnvMode, LightData, LightKind, ToneMapMode,
};
use crate::math::Vec3;
use crate::mesh::Mesh;
use crate::pbr::{preset_material, AlphaMode, ImageTex, MaterialSlot, ProceduralKind, ShaderGraph};
use crate::scene::InteractionMode;

impl Engine {
    /// Updates extended PBR Metallic-Roughness & procedural parameters on the active object
    /// and syncs them into the active material slot.
    #[allow(clippy::too_many_arguments)]
    pub fn set_material_pbr(
        &mut self,
        emission: [f32; 3],
        emission_strength: f32,
        ao_strength: f32,
        normal_strength: f32,
        alpha: f32,
        alpha_mode: i32,
        alpha_cutoff: f32,
        proc_kind: i32,
        proc_scale: f32,
        proc_color2: [f32; 3],
    ) {
        let Some(id) = self.scene.active_id else {
            return;
        };
        if let Some(o) = self.scene.find_mut(id) {
            o.material.emission = [
                emission[0].clamp(0.0, 1.0),
                emission[1].clamp(0.0, 1.0),
                emission[2].clamp(0.0, 1.0),
            ];
            o.material.emission_strength = emission_strength.clamp(0.0, 5.0);
            o.material.ao_strength = ao_strength.clamp(0.0, 1.0);
            o.material.normal_strength = normal_strength.clamp(0.0, 2.0);
            o.material.alpha = alpha.clamp(0.05, 1.0);
            o.material.alpha_mode = AlphaMode::from_i32(alpha_mode);
            o.material.alpha_cutoff = alpha_cutoff.clamp(0.01, 0.99);
            o.material.proc_kind = ProceduralKind::from_i32(proc_kind);
            o.material.proc_scale = proc_scale.clamp(1.0, 48.0);
            o.material.proc_color2 = [
                proc_color2[0].clamp(0.0, 1.0),
                proc_color2[1].clamp(0.0, 1.0),
                proc_color2[2].clamp(0.0, 1.0),
            ];
            if !o.material_slots.is_empty() {
                let idx = o.active_mat_slot.min(o.material_slots.len() - 1);
                o.material_slots[idx].mat = o.material;
            }
            self.mark_dirty();
        }
    }

    /// Applies one of the 8 built-in PBR Material Library presets to the active object.
    pub fn apply_material_preset(&mut self, preset_id: i32) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("No active object")?;
        let (label, mat, shader_preset) = preset_material(preset_id);
        self.scene.push_undo();
        if let Some(o) = self.scene.find_mut(id) {
            o.material = mat;
            o.shader_preset = shader_preset;
            if o.material_slots.is_empty() {
                o.material_slots.push(MaterialSlot::new(label, mat));
                o.material_slots[0].shader_preset = shader_preset;
                o.active_mat_slot = 0;
            } else {
                let idx = o.active_mat_slot.min(o.material_slots.len() - 1);
                o.material_slots[idx].name = label.to_string();
                o.material_slots[idx].mat = mat;
                o.material_slots[idx].shader_preset = shader_preset;
            }
        }
        self.shader_graph = ShaderGraph::from_preset(shader_preset);
        self.status_message = format!("Applied material preset: {label}");
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    /// Multi-material slot CRUD: 0 = Add, 1 = Next, 2 = Delete, 3 = Assign Selected Faces (Edit Mode).
    pub fn material_slot_action(&mut self, action: i32, name: &str) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("No active object")?;
        let edit_faces: Vec<usize> = if self.mode == InteractionMode::Edit {
            self.edit_sel_faces.iter().copied().collect()
        } else {
            Vec::new()
        };
        let msg = {
            let o = self.scene.find_mut(id).ok_or("Object not found")?;
            if o.material_slots.is_empty() {
                o.material_slots.push(MaterialSlot::new("Mat.000", o.material));
                o.active_mat_slot = 0;
            }
            match action {
                0 => {
                    let sname = if name.trim().is_empty() {
                        format!("Mat.{:03}", o.material_slots.len())
                    } else {
                        name.trim().to_string()
                    };
                    let mat = o.material;
                    o.material_slots.push(MaterialSlot::new(sname.clone(), mat));
                    o.active_mat_slot = o.material_slots.len() - 1;
                    format!("Added material slot '{sname}'")
                }
                1 => {
                    o.active_mat_slot = (o.active_mat_slot + 1) % o.material_slots.len();
                    let slot = &o.material_slots[o.active_mat_slot];
                    o.material = slot.mat;
                    o.shader_preset = slot.shader_preset;
                    format!("Active slot: {} ({}/{})", slot.name, o.active_mat_slot + 1, o.material_slots.len())
                }
                2 => {
                    if o.material_slots.len() <= 1 {
                        return Err("Cannot delete the last material slot".to_string());
                    }
                    let removed = o.material_slots.remove(o.active_mat_slot);
                    o.active_mat_slot = o.active_mat_slot.min(o.material_slots.len() - 1);
                    let slot = &o.material_slots[o.active_mat_slot];
                    o.material = slot.mat;
                    o.shader_preset = slot.shader_preset;
                    for fm in &mut o.face_materials {
                        if *fm as usize >= o.material_slots.len() {
                            *fm = 0;
                        }
                    }
                    format!("Deleted material slot '{}'", removed.name)
                }
                3 => {
                    let tri_count = o.mesh.indices.len() / 3;
                    if o.face_materials.len() != tri_count {
                        o.face_materials.resize(tri_count, 0);
                    }
                    let slot_idx = o.active_mat_slot as u16;
                    if edit_faces.is_empty() {
                        for fm in &mut o.face_materials {
                            *fm = slot_idx;
                        }
                        format!("Assigned slot {} to all {tri_count} tris", slot_idx + 1)
                    } else {
                        for &fi in &edit_faces {
                            if fi < o.face_materials.len() {
                                o.face_materials[fi] = slot_idx;
                            }
                        }
                        format!("Assigned slot {} to {} selected face(s)", slot_idx + 1, edit_faces.len())
                    }
                }
                _ => return Err("Unknown material slot action".to_string()),
            }
        };
        if let Some(o) = self.scene.find(id) {
            self.shader_graph = ShaderGraph::from_preset(o.shader_preset);
        }
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn set_shader_graph_preset(&mut self, preset_id: i32) -> Result<String, String> {
        let p = preset_id.clamp(0, 5) as u8;
        self.shader_graph = ShaderGraph::from_preset(p);
        let (hash, _) = self.shader_graph.compile_glsl_hook();
        if let Some(id) = self.scene.active_id {
            if let Some(o) = self.scene.find_mut(id) {
                o.shader_preset = p;
                if !o.material_slots.is_empty() {
                    let idx = o.active_mat_slot.min(o.material_slots.len() - 1);
                    o.material_slots[idx].shader_preset = p;
                }
            }
        }
        self.status_message = format!("Shader: {} (cache #{hash:08x})", self.shader_graph.name);
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    pub fn shader_graph_json(&self) -> String {
        self.shader_graph.to_json()
    }

    pub fn shader_graph_glsl(&self) -> String {
        self.shader_graph.compile_full_glsl_es3()
    }

    /// Loads an RGBA8 image texture (decoded via Android BitmapFactory for PNG/JPG/WebP or raw bytes).
    /// Applies smart mobile downscaling (<= 1024) and tracks mip count.
    /// `slot`: 0 = BaseColor, 1 = NormalMap.
    pub fn load_image_texture_rgba(
        &mut self,
        slot: i32,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("No active object")?;
        self.tex_rev_counter = self.tex_rev_counter.wrapping_add(1).max(1);
        let tex = ImageTex::from_rgba(width, height, rgba, 1024, self.tex_rev_counter)?;
        let (tw, th, mips) = (tex.width, tex.height, tex.mip_count);
        if let Some(o) = self.scene.find_mut(id) {
            if slot == 1 {
                o.normal_tex = Some(tex);
                if o.material.normal_strength < 0.05 {
                    o.material.normal_strength = 0.75;
                }
            } else {
                o.pbr_tex = Some(tex);
            }
        }
        self.status_message = format!(
            "Loaded {} texture {tw}x{th} ({mips} mips)",
            if slot == 1 { "Normal" } else { "BaseColor" }
        );
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    /// Decodes a Radiance `.hdr` file and builds IBL irradiance + equirectangular env map.
    pub fn load_hdr_env_bytes(&mut self, bytes: &[u8]) -> Result<String, String> {
        let hdr = decode_radiance_hdr(bytes)?;
        self.tex_rev_counter = self.tex_rev_counter.wrapping_add(1).max(1);
        let env = build_hdr_env(&hdr, self.tex_rev_counter);
        let (w, h) = (env.width, env.height);
        self.env.hdr_env = Some(env);
        self.env.env_mode = EnvMode::Hdri;
        self.status_message = format!("Loaded HDRI {w}x{h} (IBL irradiance ready)");
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    /// Spawns a real Light object in the Scene/Outliner (0=Sun, 1=Point, 2=Spot, 3=Area).
    pub fn add_light_object(&mut self, kind_i32: i32) -> Result<String, String> {
        let kind = LightKind::from_i32(kind_i32);
        let mut mesh = Mesh::icosphere(0.24, 1);
        mesh.bump_revision();
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo(kind.name(), mesh);
        if let Some(o) = self.scene.find_mut(id) {
            o.light = Some(LightData::new(kind));
            o.material.base_color = LightData::new(kind).color;
            o.material.emission = LightData::new(kind).color;
            o.material.emission_strength = 2.0;
            o.transform.position = match kind {
                LightKind::Directional => Vec3::new(3.8, 5.2, 3.6),
                LightKind::Point => Vec3::new(2.2, 2.8, 2.0),
                LightKind::Spot => Vec3::new(-2.8, 4.0, 2.8),
                LightKind::Area => Vec3::new(0.0, 4.2, 3.2),
            };
            o.transform.rotation = match kind {
                LightKind::Directional => Vec3::new(-0.78, 0.72, 0.0),
                LightKind::Spot => Vec3::new(-0.72, -0.68, 0.0),
                LightKind::Area => Vec3::new(-0.85, 0.0, 0.0),
                LightKind::Point => Vec3::ZERO,
            };
        }
        self.scene.select_only(id);
        self.status_message = format!("Added {}", kind.name());
        self.bump_overlay();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_active_light(
        &mut self,
        color: [f32; 3],
        intensity: f32,
        range: f32,
        spot_angle_deg: f32,
        area_size: f32,
        cast_shadows: bool,
    ) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("No active object")?;
        let o = self.scene.find_mut(id).ok_or("Object not found")?;
        let l = o.light.as_mut().ok_or("Active object is not a Light")?;
        l.color = [
            color[0].clamp(0.0, 1.0),
            color[1].clamp(0.0, 1.0),
            color[2].clamp(0.0, 1.0),
        ];
        l.intensity = intensity.clamp(0.0, 60.0);
        l.range = range.clamp(1.0, 100.0);
        l.spot_angle_deg = spot_angle_deg.clamp(5.0, 88.0);
        l.area_size = area_size.clamp(0.2, 12.0);
        l.cast_shadows = cast_shadows;
        o.material.base_color = l.color;
        o.material.emission = l.color;
        self.bump_overlay();
        self.mark_dirty();
        Ok("Updated light".to_string())
    }

    pub fn set_env_settings(
        &mut self,
        env_mode: i32,
        sun_elev_deg: f32,
        sun_azim_deg: f32,
        turbidity: f32,
        exposure: f32,
    ) {
        self.env.env_mode = EnvMode::from_i32(env_mode);
        self.env.sky.sun_elevation_deg = sun_elev_deg.clamp(-10.0, 89.0);
        self.env.sky.sun_azimuth_deg = sun_azim_deg.rem_euclid(360.0);
        self.env.sky.turbidity = turbidity.clamp(1.0, 10.0);
        self.env.sky.exposure = exposure.clamp(0.2, 4.0);
        self.mark_dirty();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_post_process(
        &mut self,
        shadow_enabled: bool,
        shadow_res: u32,
        shadow_catcher: bool,
        tone_map: i32,
        exposure: f32,
        bloom_enabled: bool,
        bloom_strength: f32,
        ssao_enabled: bool,
        ssao_strength: f32,
        vignette_strength: f32,
        fxaa_enabled: bool,
        color_balance: [f32; 3],
    ) {
        let pp = &mut self.env.pp;
        pp.shadow_enabled = shadow_enabled;
        pp.shadow_res = match shadow_res {
            0..=640 => 512,
            641..=1536 => 1024,
            _ => 2048,
        };
        pp.shadow_catcher = shadow_catcher;
        pp.tone_map = ToneMapMode::from_i32(tone_map);
        pp.exposure = exposure.clamp(0.2, 4.0);
        pp.bloom_enabled = bloom_enabled;
        pp.bloom_strength = bloom_strength.clamp(0.0, 1.5);
        pp.ssao_enabled = ssao_enabled;
        pp.ssao_strength = ssao_strength.clamp(0.0, 1.5);
        pp.vignette_strength = vignette_strength.clamp(0.0, 1.0);
        pp.fxaa_enabled = fxaa_enabled;
        pp.color_balance = [
            color_balance[0].clamp(0.5, 1.5),
            color_balance[1].clamp(0.5, 1.5),
            color_balance[2].clamp(0.5, 1.5),
        ];
        self.mark_dirty();
    }

    /// v4.1.0: Applies a curated 1-tap studio/outdoor lighting rig preset.
    /// `0 = Studio 3-Point`, `1 = Outdoor Sun`, `2 = Dramatic Rim`, `3 = Warm Sunset`.
    pub fn apply_lighting_rig(&mut self, preset: i32) -> Result<String, String> {
        self.scene.push_undo();
        let name = match preset {
            0 => {
                // Studio 3-Point: warm key + cool fill + rim
                self.env.pp.shadow_enabled = true;
                self.env.pp.exposure = 1.12;
                self.env.sky.exposure = 1.0;
                self.env.sky.sun_elevation_deg = 42.0;
                self.env.sky.sun_azimuth_deg = 38.0;
                self.env.pp.bloom_enabled = true;
                self.env.pp.bloom_strength = 0.22;
                self.env.pp.ssao_enabled = true;
                self.env.pp.ssao_strength = 0.45;
                self.env.pp.color_balance = [1.02, 1.00, 0.99];
                "Studio 3-Point"
            }
            1 => {
                // Outdoor Sun: bright daylight sky
                self.env.pp.shadow_enabled = true;
                self.env.pp.exposure = 1.25;
                self.env.sky.exposure = 1.35;
                self.env.sky.sun_elevation_deg = 58.0;
                self.env.sky.sun_azimuth_deg = 120.0;
                self.env.pp.bloom_enabled = true;
                self.env.pp.bloom_strength = 0.18;
                self.env.pp.ssao_enabled = true;
                self.env.pp.ssao_strength = 0.35;
                self.env.pp.color_balance = [1.04, 1.02, 0.96];
                "Outdoor Sun"
            }
            2 => {
                // Dramatic Rim: moody contrast
                self.env.pp.shadow_enabled = true;
                self.env.pp.exposure = 0.92;
                self.env.sky.exposure = 0.65;
                self.env.sky.sun_elevation_deg = 22.0;
                self.env.sky.sun_azimuth_deg = 215.0;
                self.env.pp.bloom_enabled = true;
                self.env.pp.bloom_strength = 0.45;
                self.env.pp.ssao_enabled = true;
                self.env.pp.ssao_strength = 0.72;
                self.env.pp.color_balance = [0.96, 1.00, 1.08];
                "Dramatic Rim"
            }
            _ => {
                // Warm Sunset
                self.env.pp.shadow_enabled = true;
                self.env.pp.exposure = 1.08;
                self.env.sky.exposure = 1.15;
                self.env.sky.sun_elevation_deg = 14.0;
                self.env.sky.sun_azimuth_deg = 265.0;
                self.env.pp.bloom_enabled = true;
                self.env.pp.bloom_strength = 0.38;
                self.env.pp.ssao_enabled = true;
                self.env.pp.ssao_strength = 0.40;
                self.env.pp.color_balance = [1.14, 0.98, 0.88];
                "Warm Sunset"
            }
        };
        let msg = format!("Lighting rig: {name}");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    /// v5.7.0: Applies unified Color Management (`0=Standard`, `1=Filmic`, `2=AgX`, `3=ACES`)
    /// to both live viewport post-process and CPU Path Tracer compositor.
    pub fn set_color_management(&mut self, mode: i32) -> Result<String, String> {
        let name = match mode {
            0 => {
                self.env.pp.tone_map = ToneMapMode::None;
                self.env.pp.exposure = 1.0;
                self.compositor.exposure = 1.0;
                self.compositor.contrast = 1.0;
                self.compositor.saturation = 1.0;
                "Standard"
            }
            1 => {
                self.env.pp.tone_map = ToneMapMode::Aces;
                self.env.pp.exposure = 1.08;
                self.compositor.exposure = 1.06;
                self.compositor.contrast = 1.12;
                self.compositor.saturation = 1.05;
                "Filmic"
            }
            2 => {
                self.env.pp.tone_map = ToneMapMode::AgxLite;
                self.env.pp.exposure = 1.14;
                self.compositor.exposure = 1.12;
                self.compositor.contrast = 1.08;
                self.compositor.saturation = 0.96;
                "AgX"
            }
            _ => {
                self.env.pp.tone_map = ToneMapMode::Aces;
                self.env.pp.exposure = 1.18;
                self.compositor.exposure = 1.16;
                self.compositor.contrast = 1.16;
                self.compositor.saturation = 1.12;
                "ACES"
            }
        };
        let msg = format!("Color Management: {name}");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    /// v5.8.0: Applies curated cinematic post-process presets (`0=Clean`, `1=Cinema`, `2=Dreamy`, `3=Noir`).
    pub fn set_cinematic_preset(&mut self, preset: i32) -> Result<String, String> {
        let pp = &mut self.env.pp;
        let name = match preset {
            0 => {
                pp.bloom_enabled = false;
                pp.bloom_strength = 0.0;
                pp.vignette_strength = 0.0;
                pp.ssao_enabled = false;
                pp.fxaa_enabled = true;
                pp.color_balance = [1.0, 1.0, 1.0];
                pp.exposure = 1.0;
                "Clean"
            }
            1 => {
                pp.bloom_enabled = true;
                pp.bloom_strength = 0.28;
                pp.vignette_strength = 0.35;
                pp.ssao_enabled = true;
                pp.ssao_strength = 0.55;
                pp.fxaa_enabled = true;
                pp.color_balance = [1.06, 1.01, 0.94];
                pp.exposure = 1.08;
                "Cinema"
            }
            2 => {
                pp.bloom_enabled = true;
                pp.bloom_strength = 0.65;
                pp.vignette_strength = 0.25;
                pp.ssao_enabled = false;
                pp.fxaa_enabled = true;
                pp.color_balance = [1.08, 1.03, 1.06];
                pp.exposure = 1.18;
                "Dreamy"
            }
            _ => {
                pp.bloom_enabled = true;
                pp.bloom_strength = 0.20;
                pp.vignette_strength = 0.62;
                pp.ssao_enabled = true;
                pp.ssao_strength = 0.85;
                pp.fxaa_enabled = true;
                pp.color_balance = [0.92, 0.95, 1.02];
                pp.exposure = 0.88;
                "Noir"
            }
        };
        let msg = format!("Cinematic Look: {name}");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    /// v7.1.0: Applies a visual Compositor node chain (Bloom, SSAO, FXAA, Vignette, Exposure, ToneMap).
    pub fn set_compositor_node_chain(
        &mut self,
        bloom: bool,
        ssao: bool,
        fxaa: bool,
        vignette: bool,
        exposure: f32,
        tone_map: i32,
    ) -> Result<String, String> {
        let pp = &mut self.env.pp;
        pp.bloom_enabled = bloom;
        pp.bloom_strength = if bloom { 0.35 } else { 0.0 };
        pp.ssao_enabled = ssao;
        pp.ssao_strength = if ssao { 0.65 } else { 0.0 };
        pp.fxaa_enabled = fxaa;
        pp.vignette_strength = if vignette { 0.42 } else { 0.0 };
        pp.exposure = exposure.clamp(0.4, 2.5);
        pp.tone_map = match tone_map {
            0 => ToneMapMode::None,
            2 => ToneMapMode::AgxLite,
            _ => ToneMapMode::Aces,
        };
        self.compositor.exposure = pp.exposure;
        let msg = format!(
            "Compositor: B={} S={} AA={} V={} Exp={:.2}",
            if bloom { "ON" } else { "OFF" },
            if ssao { "ON" } else { "OFF" },
            if fxaa { "ON" } else { "OFF" },
            if vignette { "ON" } else { "OFF" },
            pp.exposure
        );
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }
}
