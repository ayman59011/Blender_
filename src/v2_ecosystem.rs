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
}
