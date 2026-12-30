//! Engine integration for Phase 14 (v1.5 Simulation & Procedural)
//! and Phase 15 (v1.6 Path Tracer, Compositor & Blender Desktop Bridge).

use crate::animation::{CH_POS, CH_ROT};
use crate::asset_io::{export_glb, ExportOptions};
use crate::bvh::Bvh;
use crate::engine::Engine;
use crate::math::{Mat4, Vec3};
use crate::mesh::Mesh;
use crate::project_brs;
use crate::render_bridge::{bridge_send_scene, composite_to_png, render_path_trace, PtCamera, PtObject};
use crate::sim_proc::{
    bake_instances_mesh, generate_terrain_mesh, scatter_instances, sculpt_terrain_brush,
    ClothSim, GeoNodeChain, RigidBody, ScatterBatch,
};

impl Engine {
    // ------------------------------------------------------------------
    // Phase 14: Terrain & Geometry Nodes-lite
    // ------------------------------------------------------------------

    pub fn add_terrain_object(&mut self, segs: i32, height: f32, seed: i32) -> Result<String, String> {
        let mesh = generate_terrain_mesh(12.0, segs.clamp(8, 64) as usize, 0.24, height.clamp(0.2, 6.0), 4, seed.max(0) as u32);
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo("Terrain", mesh);
        if let Some(o) = self.scene.find_mut(id) {
            o.material.base_color = [0.34, 0.52, 0.28];
            o.material.roughness = 0.88;
        }
        self.sim.terrain_ids.push(id);
        self.scene.select_only(id);
        self.status_message = format!("Added Terrain ({} segs)", segs.clamp(8, 64));
        self.bump_overlay();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    pub fn sculpt_terrain_at_cursor(&mut self, radius: f32, strength: f32) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select a Terrain mesh")?;
        let wm_inv = self.scene.world_matrix(id).inverse().unwrap_or(Mat4::IDENTITY);
        let local_c = wm_inv.transform_point(self.cursor_pos);
        let sign = if self.sim.terrain_brush_raise { 1.0 } else { -1.0 };
        self.scene.push_undo();
        let o = self.scene.find_mut(id).ok_or("Object missing")?;
        let n = sculpt_terrain_brush(o.mesh_mut(), local_c, radius, strength.abs().max(0.05) * sign);
        let msg = if n > 0 {
            format!("Terrain {} {n} verts", if sign > 0.0 { "raised" } else { "lowered" })
        } else {
            "Move 3D Cursor over terrain first".to_string()
        };
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn run_geo_nodes_lite(&mut self, count: i32, noise_amp: f32, seed: i32) -> Result<String, String> {
        let chain = GeoNodeChain {
            grid_size: 12.0,
            grid_segs: 24,
            noise_amp: noise_amp.clamp(0.2, 4.5),
            noise_freq: 0.25,
            scatter_count: count.clamp(8, 400) as usize,
            seed: seed.max(1) as u32,
        };
        let proto = Mesh::cone(0.32, 1.1, 8);
        let (terrain, props) = chain.evaluate(&proto);
        self.scene.push_undo();
        let tid = self.scene.add_object_no_undo("GN_Terrain", terrain);
        if let Some(o) = self.scene.find_mut(tid) {
            o.material.base_color = [0.32, 0.48, 0.25];
            o.material.roughness = 0.9;
        }
        let pid = self.scene.add_object_no_undo("GN_Scatter", props);
        if let Some(o) = self.scene.find_mut(pid) {
            o.material.base_color = [0.18, 0.42, 0.20];
            o.material.roughness = 0.8;
        }
        self.sim.terrain_ids.push(tid);
        self.sim.geo_nodes = chain;
        self.scene.select_only(pid);
        self.status_message = format!("GeoNodes: Terrain + {} instances", count.clamp(8, 400));
        self.bump_overlay();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    pub fn scatter_active_object(&mut self, count: i32, radius: f32, seed: i32) -> Result<String, String> {
        let src_id = self.scene.active_id.ok_or("Select a mesh to scatter")?;
        let proto = (*self.scene.find(src_id).ok_or("Object missing")?.mesh).clone();
        let instances = scatter_instances(count.clamp(4, 300) as usize, radius.clamp(1.0, 14.0), seed.max(1) as u32, 0.35, 0.85, 0.25, 0.0);
        let merged = bake_instances_mesh(&proto, &instances);
        let col = self.scene.find(src_id).map(|o| o.material.base_color).unwrap_or([0.6, 0.7, 0.5]);
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo("Scatter", merged);
        if let Some(o) = self.scene.find_mut(id) {
            o.material.base_color = col;
        }
        self.sim.scatter_batches.push(ScatterBatch {
            seed: seed.max(1) as u32,
            count: instances.len(),
            radius,
            instances,
        });
        self.scene.select_only(id);
        self.status_message = format!("Scattered {} instances", count.clamp(4, 300));
        self.bump_overlay();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    /// True GPU Instanced Scatter: stores compact `[x, y, z, yaw, scale]` rows (20 bytes/instance)
    /// rendered in ONE `glDrawElementsInstanced` draw call (up to 4,096 instances!).
    pub fn scatter_gpu_instanced(&mut self, count: i32, radius: f32, seed: i32) -> Result<String, String> {
        let src_id = self.scene.active_id.ok_or("Select a mesh for GPU Instancing")?;
        let instances = scatter_instances(
            count.clamp(16, 4096) as usize,
            radius.clamp(2.0, 24.0),
            seed.max(1) as u32,
            0.35,
            0.95,
            0.25,
            0.0,
        );
        let packed: Vec<[f32; 5]> = instances
            .iter()
            .map(|i| [i.pos.x, i.pos.y, i.pos.z, i.yaw, i.scale])
            .collect();
        let rev = self.sim.gpu_instances.get(&src_id).map(|(r, _)| r + 1).unwrap_or(1);
        let n = packed.len();
        self.sim.gpu_instances.insert(src_id, (rev, packed));
        self.status_message = format!("GPU Instanced: {n} copies (1 draw call)");
        self.bump_overlay();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    // ------------------------------------------------------------------
    // Phase 14: Rigid Body Lite + Bake to Keyframes
    // ------------------------------------------------------------------

    pub fn add_rigid_body_active(&mut self, is_static: bool) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select an object")?;
        let radius = self
            .scene
            .find(id)
            .map(|o| o.world_bounds().radius().max(0.25))
            .unwrap_or(0.9);
        let rb = RigidBody {
            is_static,
            radius,
            ..RigidBody::default()
        };
        self.sim.rigid_bodies.insert(id, rb);
        self.status_message = if is_static { "Rigid Body (Static)" } else { "Rigid Body (Dynamic)" }.to_string();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    /// v4.5.0: Sets the collision shape primitive (`0=Box`, `1=Sphere`, `2=Capsule`)
    /// on the active rigid body (creating one if absent).
    pub fn set_active_collider(&mut self, shape_id: i32) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select an object")?;
        let shape = crate::sim_proc::CollisionShape::from_i32(shape_id);
        let rb = self.sim.rigid_bodies.entry(id).or_default();
        rb.shape = shape;
        let msg = format!("Collider: {}", shape.name());
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    /// v4.5.0: Spawns a radial burst of lightweight particle spheres with dynamic rigid bodies.
    pub fn spawn_particle_burst(&mut self, count: i32) -> Result<String, String> {
        let n = count.clamp(1, 24) as usize;
        let origin = self.cursor_pos;
        self.scene.push_undo();
        for i in 0..n {
            let angle = (i as f32 / n as f32) * std::f32::consts::TAU;
            let elev = 0.6 + ((i % 3) as f32) * 0.4;
            let mut m = crate::mesh::Mesh::uv_sphere(0.18, 10, 6);
            m.compute_smooth_normals();
            m.rebuild_wire_indices();
            m.compute_outline_normals();
            let pos = origin + Vec3::new(angle.cos() * 0.35, elev, angle.sin() * 0.35);
            let oid = self.scene.add_object_no_undo(&format!("Particle.{}", i + 1), m);
            if let Some(o) = self.scene.find_mut(oid) {
                o.transform.position = pos;
                o.material.base_color = [1.0, 0.72, 0.25];
            }
            self.sim.rigid_bodies.insert(
                oid,
                RigidBody {
                    is_static: false,
                    shape: crate::sim_proc::CollisionShape::Sphere,
                    radius: 0.18,
                    restitution: 0.62,
                    friction: 0.7,
                    vel: Vec3::new(angle.cos() * 2.2, 3.2 + (i % 4) as f32 * 0.5, angle.sin() * 2.2),
                },
            );
        }
        let msg = format!("Spawned {n} particles");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    /// v5.0.0: Runs curated Geometry Nodes procedural graph presets:
    /// `0 = Forest Patch`, `1 = Spiral Tower`, `2 = Crystal Cluster`, `3 = Stepped Canyon`.
    pub fn run_geonodes_preset(&mut self, preset: i32) -> Result<String, String> {
        let origin = self.cursor_pos;
        self.scene.push_undo();
        let label = match preset {
            0 => {
                // Forest Patch: FBM ground + 8 cone trees
                let ground = generate_terrain_mesh(8.0, 14, 0.25, 0.9, 3, 42);
                let gid = self.scene.add_object_no_undo("GN_ForestGround", ground);
                if let Some(o) = self.scene.find_mut(gid) {
                    o.transform.position = origin;
                    o.material.base_color = [0.22, 0.42, 0.18];
                }
                for i in 0..8 {
                    let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                    let r = 1.4 + ((i % 3) as f32) * 0.75;
                    let h = 1.2 + ((i * 7) % 5) as f32 * 0.22;
                    let mut cone = crate::mesh::Mesh::cone(0.38, h, 10);
                    cone.compute_flat_normals();
                    cone.rebuild_wire_indices();
                    cone.compute_outline_normals();
                    let tid = self.scene.add_object_no_undo(&format!("GN_Tree.{}", i + 1), cone);
                    if let Some(o) = self.scene.find_mut(tid) {
                        o.transform.position = origin + Vec3::new(a.cos() * r, h * 0.5, a.sin() * r);
                        o.material.base_color = [0.16, 0.52, 0.24];
                    }
                }
                "GeoNodes: Forest Patch (9 objs)"
            }
            1 => {
                // Spiral Tower: 10 stepped blocks spiraling upward
                for i in 0..10 {
                    let t = i as f32;
                    let a = t * 0.62;
                    let r = 1.1;
                    let mut b = crate::mesh::Mesh::cube(0.55);
                    b.rebuild_wire_indices();
                    b.compute_outline_normals();
                    let bid = self.scene.add_object_no_undo(&format!("GN_Step.{}", i + 1), b);
                    if let Some(o) = self.scene.find_mut(bid) {
                        o.transform.position = origin + Vec3::new(a.cos() * r, t * 0.42, a.sin() * r);
                        o.transform.rotation = Vec3::new(0.0, -a, 0.0);
                        o.transform.scale = Vec3::new(1.4, 0.45, 0.7);
                        o.material.base_color = [0.78, 0.74, 0.68];
                    }
                }
                "GeoNodes: Spiral Tower (10 steps)"
            }
            2 => {
                // Crystal Cluster: 6 angled crystal shards
                for i in 0..6 {
                    let a = (i as f32 / 6.0) * std::f32::consts::TAU;
                    let h = 1.1 + (i % 3) as f32 * 0.5;
                    let mut shard = crate::mesh::Mesh::cone(0.28, h, 6);
                    shard.compute_flat_normals();
                    shard.rebuild_wire_indices();
                    shard.compute_outline_normals();
                    let sid = self.scene.add_object_no_undo(&format!("GN_Crystal.{}", i + 1), shard);
                    if let Some(o) = self.scene.find_mut(sid) {
                        o.transform.position = origin + Vec3::new(a.cos() * 0.35, h * 0.42, a.sin() * 0.35);
                        o.transform.rotation = Vec3::new(a.sin() * 0.32, a, -a.cos() * 0.32);
                        o.material.base_color = [0.22, 0.85, 0.98];
                        o.material.roughness = 0.14;
                    }
                }
                "GeoNodes: Crystal Cluster (6 shards)"
            }
            _ => {
                // Stepped Canyon: terraced FBM terrain
                let mut m = generate_terrain_mesh(10.0, 20, 0.22, 2.8, 4, 99);
                for v in &mut m.vertices {
                    v.pos[1] = (v.pos[1] * 2.5).round() / 2.5;
                }
                m.compute_flat_normals();
                m.rebuild_wire_indices();
                m.compute_outline_normals();
                let cid = self.scene.add_object_no_undo("GN_Canyon", m);
                if let Some(o) = self.scene.find_mut(cid) {
                    o.transform.position = origin;
                    o.material.base_color = [0.72, 0.46, 0.28];
                }
                "GeoNodes: Stepped Canyon"
            }
        };
        self.status_message = label.to_string();
        self.bump_overlay();
        self.mark_dirty();
        Ok(label.to_string())
    }

    /// v5.6.0: Adds a subdivided water/fluid wave surface at the 3D cursor.
    pub fn add_fluid_surface(&mut self) -> Result<String, String> {
        let mut mesh = crate::mesh::Mesh::plane(8.0, 20);
        mesh.compute_smooth_normals();
        mesh.rebuild_wire_indices();
        mesh.compute_outline_normals();
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo("FluidWater", mesh);
        if let Some(o) = self.scene.find_mut(id) {
            o.transform.position = self.cursor_pos + Vec3::new(0.0, 0.25, 0.0);
            o.material.base_color = [0.14, 0.56, 0.88];
            o.material.roughness = 0.08;
            o.material.metallic = 0.15;
            o.material.alpha = 0.82;
            o.material.alpha_mode = crate::pbr::AlphaMode::Blend;
        }
        self.sim.fluid_ids.push(id);
        self.scene.select_only(id);
        self.status_message = "Added Fluid Water surface (20x20)".to_string();
        self.bump_overlay();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    /// v5.6.0: Advances multi-wave ripple simulation across all fluid surfaces.
    pub fn step_fluid_ripples(&mut self, dt: f32) -> Result<String, String> {
        if self.sim.fluid_ids.is_empty() {
            return Err("Add a Fluid Water surface first".to_string());
        }
        self.sim.fluid_time += dt.clamp(0.01, 0.5);
        let t = self.sim.fluid_time;
        let ids = self.sim.fluid_ids.clone();
        let mut updated = 0usize;
        for id in ids {
            if let Some(o) = self.scene.find_mut(id) {
                let m = o.mesh_mut();
                for v in &mut m.vertices {
                    let (x, z) = (v.pos[0], v.pos[2]);
                    let r = (x * x + z * z).sqrt();
                    let w1 = (r * 2.2 - t * 4.5).sin() * 0.14 * (1.0 / (1.0 + r * 0.18));
                    let w2 = (x * 1.4 + t * 2.8).sin() * 0.05;
                    let w3 = (z * 1.8 - t * 3.1).cos() * 0.04;
                    v.pos[1] = w1 + w2 + w3;
                }
                m.compute_smooth_normals();
                m.bump_revision();
                updated += 1;
            }
        }
        let msg = format!("Fluid ripple stepped ({updated} surface(s), t={t:.2}s)");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    /// v7.2.0: Generates procedural tapered Hair Curves ribbon strands with gravity droop.
    pub fn add_hair_curves(&mut self, strands: i32, length: f32) -> Result<String, String> {
        let count = strands.clamp(8, 160) as usize;
        let len = length.clamp(0.3, 3.0);
        let segs = 4usize;
        let mut vertices = Vec::with_capacity(count * (segs + 1) * 2);
        let mut indices = Vec::with_capacity(count * segs * 6);
        let mut seed: u32 = 0x51A7_1234;
        let mut next_r = || -> f32 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 16) as f32) / 65535.0
        };

        for s in 0..count {
            let ang = (s as f32 / count as f32) * std::f32::consts::TAU + (next_r() - 0.5) * 0.4;
            let rad = 0.08 + next_r().sqrt() * 0.55;
            let bx = ang.cos() * rad;
            let bz = ang.sin() * rad;
            let droop = 0.25 + next_r() * 0.45;
            let base_w = 0.032 + next_r() * 0.015;
            let tx = -ang.sin();
            let tz = ang.cos();
            let start_vi = vertices.len() as u32;

            for k in 0..=segs {
                let t = k as f32 / segs as f32;
                let w = base_w * (1.0 - t * 0.85);
                let out = t * t * droop * len;
                let cx = bx + ang.cos() * out;
                let cz = bz + ang.sin() * out;
                let cy = len * t - t * t * droop * 0.45 * len;
                vertices.push(crate::mesh::Vertex::new(
                    Vec3::new(cx - tx * w, cy, cz - tz * w),
                    Vec3::Y,
                    crate::math::Vec2::new(0.0, t),
                ));
                vertices.push(crate::mesh::Vertex::new(
                    Vec3::new(cx + tx * w, cy, cz + tz * w),
                    Vec3::Y,
                    crate::math::Vec2::new(1.0, t),
                ));
            }
            for k in 0..segs {
                let a = start_vi + (k * 2) as u32;
                let b = a + 1;
                let c = a + 2;
                let d = a + 3;
                indices.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }

        let mut mesh = crate::mesh::Mesh::new(vertices, indices, true);
        mesh.compute_smooth_normals();
        mesh.rebuild_wire_indices();
        mesh.compute_outline_normals();

        let anchor = self
            .scene
            .active_id
            .and_then(|id| self.scene.find(id))
            .map(|o| o.transform.position + Vec3::new(0.0, 0.55 * o.transform.scale.y, 0.0))
            .unwrap_or(self.cursor_pos);

        self.scene.push_undo();
        let id = self.scene.add_object_no_undo("HairCurves", mesh);
        if let Some(o) = self.scene.find_mut(id) {
            o.transform.position = anchor;
            o.material.base_color = [0.46, 0.28, 0.14];
            o.material.roughness = 0.58;
        }
        self.scene.select_only(id);
        let msg = format!("Added Hair Curves ({count} strands)");
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    /// v7.2.0: Applies a volume-preserving Soft Body squash-and-jiggle step to the active object.
    pub fn apply_soft_body_bounce(&mut self, intensity: f32) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select an object first")?;
        let amp = intensity.clamp(0.05, 0.65);
        self.scene.push_undo();
        let o = self.scene.find_mut(id).ok_or("Object not found")?;
        let m = o.mesh_mut();
        if m.vertices.is_empty() {
            return Err("Empty mesh".to_string());
        }
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        for v in &m.vertices {
            min_y = min_y.min(v.pos[1]);
            max_y = max_y.max(v.pos[1]);
        }
        let span = (max_y - min_y).max(0.001);
        for v in &mut m.vertices {
            let t = ((v.pos[1] - min_y) / span).clamp(0.0, 1.0);
            let squash = 1.0 - amp * 0.45 * (t * std::f32::consts::PI).sin();
            let bulge = 1.0 + amp * 0.55 * (t * std::f32::consts::PI).sin();
            let jiggle = (t * 4.2).sin() * amp * 0.08;
            v.pos[0] = v.pos[0] * bulge + jiggle;
            v.pos[2] *= bulge;
            v.pos[1] = min_y + (v.pos[1] - min_y) * squash;
        }
        m.compute_smooth_normals();
        m.bump_revision();
        let msg = format!("Soft Body bounce applied (amp={amp:.2})");
        self.status_message = msg.clone();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn step_rigid_bodies(&mut self, dt: f32) -> usize {
        let dt = dt.clamp(0.005, 0.05);
        let g = self.sim.gravity;
        let ids: Vec<u32> = self.sim.rigid_bodies.keys().copied().collect();
        let mut moved = 0usize;

        for &id in &ids {
            let Some(rb) = self.sim.rigid_bodies.get_mut(&id) else { continue };
            if rb.is_static {
                continue;
            }
            let Some(o) = self.scene.find_mut(id) else { continue };
            rb.vel.y += g * dt;
            o.transform.position += rb.vel * dt;
            let floor_y = rb.radius * 0.72;
            if o.transform.position.y < floor_y {
                o.transform.position.y = floor_y;
                if rb.vel.y < 0.0 {
                    rb.vel.y = -rb.vel.y * rb.restitution;
                    rb.vel.x *= rb.friction;
                    rb.vel.z *= rb.friction;
                }
            }
            moved += 1;
        }

        // Pairwise sphere-sphere impulse resolution
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                let (id_a, id_b) = (ids[i], ids[j]);
                let (Some(pa), Some(pb)) = (
                    self.scene.find(id_a).map(|o| o.transform.position),
                    self.scene.find(id_b).map(|o| o.transform.position),
                ) else { continue };
                let (Some(rba), Some(rbb)) = (
                    self.sim.rigid_bodies.get(&id_a).cloned(),
                    self.sim.rigid_bodies.get(&id_b).cloned(),
                ) else { continue };
                if rba.is_static && rbb.is_static {
                    continue;
                }
                let d = pb - pa;
                let dist = d.length();
                let min_d = (rba.radius + rbb.radius) * 0.72;
                if dist < min_d && dist > 1e-4 {
                    let n = d / dist;
                    let pen = min_d - dist;
                    let (sa, sb) = match (rba.is_static, rbb.is_static) {
                        (true, false) => (0.0, 1.0),
                        (false, true) => (1.0, 0.0),
                        _ => (0.5, 0.5),
                    };
                    if let Some(oa) = self.scene.find_mut(id_a) { oa.transform.position -= n * (pen * sa); }
                    if let Some(ob) = self.scene.find_mut(id_b) { ob.transform.position += n * (pen * sb); }
                    let rel_v = (rbb.vel - rba.vel).dot(n);
                    if rel_v < 0.0 {
                        let e = rba.restitution.min(rbb.restitution);
                        let j_imp = -(1.0 + e) * rel_v;
                        if let Some(a) = self.sim.rigid_bodies.get_mut(&id_a) { a.vel -= n * (j_imp * sa); }
                        if let Some(b) = self.sim.rigid_bodies.get_mut(&id_b) { b.vel += n * (j_imp * sb); }
                    }
                }
            }
        }
        self.sim.sim_time += dt;
        if moved > 0 {
            self.mark_dirty();
        }
        moved
    }

    /// Runs `frames` steps of Rigid Body Lite and bakes every body's motion to Phase 13 keyframes.
    pub fn bake_rigid_to_keyframes(&mut self, frames: i32) -> Result<String, String> {
        if self.sim.rigid_bodies.is_empty() {
            return Err("Add a Rigid Body first".to_string());
        }
        let n = frames.clamp(10, 120);
        let dt = 1.0 / (self.rig.anim.fps.max(1) as f32);
        let start = self.rig.anim.start as f32;
        let ids: Vec<u32> = self.sim.rigid_bodies.keys().copied().collect();
        let interp = self.rig.anim.default_interp;
        for f in 0..n {
            let fr = start + f as f32;
            for &id in &ids {
                if let Some(o) = self.scene.find(id) {
                    let p = o.transform.position;
                    let r = o.transform.rotation;
                    self.rig.anim.track_mut(id, CH_POS, -1).set_key(fr, p.x, interp);
                    self.rig.anim.track_mut(id, CH_POS + 1, -1).set_key(fr, p.y, interp);
                    self.rig.anim.track_mut(id, CH_POS + 2, -1).set_key(fr, p.z, interp);
                    self.rig.anim.track_mut(id, CH_ROT, -1).set_key(fr, r.x, interp);
                    self.rig.anim.track_mut(id, CH_ROT + 1, -1).set_key(fr, r.y, interp);
                    self.rig.anim.track_mut(id, CH_ROT + 2, -1).set_key(fr, r.z, interp);
                }
            }
            self.step_rigid_bodies(dt);
        }
        self.status_message = format!("Baked {n} frames for {} rigid body(ies)", ids.len());
        self.bump_overlay();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    // ------------------------------------------------------------------
    // Phase 14: Cloth / Soft Body Lite
    // ------------------------------------------------------------------

    pub fn add_cloth_object(&mut self) -> Result<String, String> {
        let cloth = ClothSim::new(14, 14, 2.8, 2.6, 3.2);
        let mesh = cloth.to_mesh();
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo("Cloth", mesh);
        if let Some(o) = self.scene.find_mut(id) {
            o.material.base_color = [0.78, 0.28, 0.34];
            o.material.roughness = 0.78;
        }
        self.sim.cloths.insert(id, cloth);
        self.scene.select_only(id);
        self.status_message = "Added Cloth (14x14 Verlet)".to_string();
        self.bump_overlay();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    pub fn step_cloth_sims(&mut self, steps: i32) -> Result<String, String> {
        if self.sim.cloths.is_empty() {
            return Err("Add a Cloth object first".to_string());
        }
        let n = steps.clamp(1, 30);
        let g = self.sim.gravity;
        let ids: Vec<u32> = self.sim.cloths.keys().copied().collect();
        for id in ids {
            if let Some(c) = self.sim.cloths.get_mut(&id) {
                for _ in 0..n {
                    c.step(0.016, g, 5);
                }
                if let Some(o) = self.scene.find_mut(id) {
                    c.sync_to_mesh(o.mesh_mut());
                }
            }
        }
        self.status_message = format!("Stepped cloth ({n} frames)");
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    // ------------------------------------------------------------------
    // Phase 15: CPU Path Tracer, Compositor & Blender Desktop Bridge
    // ------------------------------------------------------------------

    pub fn set_compositor(&mut self, exposure: f32, contrast: f32, saturation: f32, bloom: f32, denoise: f32) {
        let c = &mut self.compositor;
        c.exposure = exposure.clamp(0.2, 4.0);
        c.contrast = contrast.clamp(0.5, 2.0);
        c.saturation = saturation.clamp(0.0, 2.0);
        c.bloom = bloom.clamp(0.0, 1.5);
        c.denoise = denoise.clamp(0.0, 1.0);
        self.mark_dirty();
    }

    /// Renders the current viewport camera on CPU with multi-threaded BVH path tracing
    /// and returns PNG bytes after passing through the Compositor.
    pub fn render_path_trace_png(&self, w: u32, h: u32, samples: u32, transparent_bg: bool) -> Vec<u8> {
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
            if mesh.indices.len() < 3 {
                continue;
            }
            let bvh = Bvh::build(&mesh);
            objs.push(PtObject {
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
        let cam = PtCamera {
            eye: self.camera.eye(),
            fwd: self.camera.forward(),
            right: self.camera.right(),
            up: self.camera.up(),
            tan_half_fov: (self.camera.fovy_deg.to_radians() * 0.5).tan(),
            aspect: (w.max(1) as f32 / h.max(1) as f32).max(0.1),
            transparent_bg,
        };
        let sun = Vec3::new(0.55, 0.82, 0.50).normalized();
        let (hdr, alpha) = render_path_trace(&objs, &cam, w, h, samples, sun);
        composite_to_png(&hdr, &alpha, w, h, &self.compositor)
    }

    /// v5.3.0: Renders an AOV pass PNG (`0 = Depth`, `1 = Normal`, `2 = AO Mask`).
    pub fn render_aov_png(&self, pass: i32, w: u32, h: u32) -> Vec<u8> {
        let mut objs = Vec::new();
        for o in &self.scene.objects {
            if !o.visible || self.rig.cameras.contains_key(&o.id) {
                continue;
            }
            let model = self.scene.world_matrix(o.id);
            let Some(inv_model) = model.inverse() else { continue };
            let mesh = (*o.mesh).clone();
            if mesh.indices.len() < 3 {
                continue;
            }
            let bvh = Bvh::build(&mesh);
            objs.push(PtObject {
                mesh,
                bvh,
                model,
                inv_model,
                color: o.material.base_color,
                metallic: o.material.metallic,
                roughness: o.material.roughness,
                emission: [0.0; 3],
            });
        }
        let cam = PtCamera {
            eye: self.camera.eye(),
            fwd: self.camera.forward(),
            right: self.camera.right(),
            up: self.camera.up(),
            tan_half_fov: (self.camera.fovy_deg.to_radians() * 0.5).tan(),
            aspect: (w.max(1) as f32 / h.max(1) as f32).max(0.1),
            transparent_bg: false,
        };
        crate::render_bridge::render_aov_png(&objs, &cam, w, h, pass)
    }

    pub fn send_to_desktop_bridge(&self, host_port: &str, as_brs: bool) -> Result<String, String> {
        if as_brs {
            let data = project_brs::save_project(self);
            bridge_send_scene(host_port, "/sync", "scene.brs", &data)
        } else {
            let data = export_glb(&self.scene, &ExportOptions::default());
            bridge_send_scene(host_port, "/sync", "scene.glb", &data)
        }
    }

    pub fn sim_render_state_json(&self) -> String {
        let c = &self.compositor;
        format!(
            concat!(
                "{{\"rigid\":{},\"cloth\":{},\"terrains\":{},\"scatter\":{},\"raise\":{},",
                "\"compExp\":{:.2},\"compCon\":{:.2},\"compSat\":{:.2},\"compBloom\":{:.2},\"compDn\":{:.2}}}"
            ),
            self.sim.rigid_bodies.len(),
            self.sim.cloths.len(),
            self.sim.terrain_ids.len(),
            self.sim.scatter_batches.len(),
            self.sim.terrain_brush_raise,
            c.exposure,
            c.contrast,
            c.saturation,
            c.bloom,
            c.denoise
        )
    }
}
