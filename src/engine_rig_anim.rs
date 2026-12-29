//! Engine methods for Phase 12 (v1.3 Rigging & Skinning) and Phase 13 (v1.4 Animation & Cameras).

use crate::animation::*;
use crate::armature::{auto_weights, heat_color, ArmatureData, SkinData, MAX_BONES};
use crate::bvh::Bvh;
use crate::engine::Engine;
use crate::math::{Mat4, Quat, Ray, Vec3};
use crate::mesh::Mesh;
use crate::rig_state::CameraObj;

fn tf9(o: &crate::scene::SceneObject) -> [f32; 9] {
    let t = &o.transform;
    [t.position.x, t.position.y, t.position.z, t.rotation.x, t.rotation.y, t.rotation.z, t.scale.x, t.scale.y, t.scale.z]
}

fn bone6(a: &ArmatureData) -> Vec<[f32; 6]> {
    a.bones
        .iter()
        .map(|b| [b.pose_rot.x, b.pose_rot.y, b.pose_rot.z, b.pose_loc.x, b.pose_loc.y, b.pose_loc.z])
        .collect()
}

impl Engine {
    // ---------------------------------------------------------------- housekeeping
    /// Drops side-table entries whose objects no longer exist.
    pub fn rig_gc(&mut self) {
        let alive: std::collections::HashSet<u32> = self.scene.objects.iter().map(|o| o.id).collect();
        let r = &mut self.rig;
        r.armatures.retain(|id, _| alive.contains(id));
        r.skins.retain(|id, s| alive.contains(id) && alive.contains(&s.armature_id));
        r.cameras.retain(|id, _| alive.contains(id));
        if r.active_cam.is_some_and(|c| !alive.contains(&c)) {
            r.active_cam = r.cameras.keys().next().copied();
            if r.active_cam.is_none() {
                r.cam_view = false;
            }
        }
        r.anim.tracks.retain(|t| alive.contains(&t.obj));
        if r.wp_active && self.scene.active_id.is_none_or(|a| !r.skins.contains_key(&a)) {
            r.wp_active = false;
        }
    }

    /// Armature id of the active object (or of the armature driving the active skinned mesh).
    pub fn active_armature_id(&self) -> Option<u32> {
        let a = self.scene.active_id?;
        if self.rig.armatures.contains_key(&a) {
            return Some(a);
        }
        self.rig.skins.get(&a).map(|s| s.armature_id).filter(|id| self.rig.armatures.contains_key(id))
    }

    fn arm_mut(&mut self) -> Result<&mut ArmatureData, String> {
        let id = self.active_armature_id().ok_or("Select an Armature first")?;
        self.rig.armatures.get_mut(&id).ok_or_else(|| "Select an Armature first".to_string())
    }

    fn touch_rig(&mut self) {
        self.bump_overlay();
        self.mark_dirty();
    }

    // ---------------------------------------------------------------- armature ops
    pub fn add_armature_object(&mut self) -> Result<String, String> {
        let mut mesh = Mesh::icosphere(0.09, 1);
        mesh.bump_revision();
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo("Armature", mesh);
        self.rig.armatures.insert(id, ArmatureData::starter());
        if let Some(o) = self.scene.find_mut(id) {
            o.material.base_color = [0.35, 0.8, 0.95];
        }
        self.scene.select_only(id);
        self.status_message = "Added Armature (3 bones, X-Ray)".to_string();
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    /// v4.7.0: Spawns a 15-bone humanoid skeleton preset ready for Auto-Rig skinning.
    pub fn add_humanoid_armature(&mut self) -> Result<String, String> {
        let mut mesh = Mesh::icosphere(0.09, 1);
        mesh.bump_revision();
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo("HumanoidRig", mesh);
        self.rig.armatures.insert(id, ArmatureData::humanoid());
        if let Some(o) = self.scene.find_mut(id) {
            o.material.base_color = [0.25, 0.92, 0.65];
        }
        self.scene.select_only(id);
        self.status_message = "Added Humanoid Rig (15 bones)".to_string();
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    pub fn armature_add_bone(&mut self) -> Result<String, String> {
        let a = self.arm_mut()?;
        let parent = if a.bones.is_empty() { None } else { Some(a.active_bone.min(a.bones.len() - 1)) };
        let i = a.add_bone(parent)?;
        let msg = format!("Added bone #{i}");
        self.status_message = msg.clone();
        self.touch_rig();
        Ok(msg)
    }

    pub fn armature_delete_bone(&mut self) -> Result<String, String> {
        let id = self.active_armature_id().ok_or("Select an Armature first")?;
        let a = self.rig.armatures.get_mut(&id).ok_or("Select an Armature first")?;
        if a.bones.is_empty() {
            return Err("No bones".to_string());
        }
        let removed = a.remove_bone(a.active_bone);
        // Re-index every skin that uses this armature.
        for s in self.rig.skins.values_mut().filter(|s| s.armature_id == id) {
            for v in 0..s.idx.len() {
                for k in 0..4 {
                    if s.w[v][k] > 0.0 {
                        let b = s.idx[v][k] as usize;
                        if removed.contains(&b) {
                            s.w[v][k] = 0.0;
                        } else {
                            s.idx[v][k] = (b - removed.iter().filter(|&&r| r < b).count()) as u8;
                        }
                    }
                }
            }
            s.bump();
        }
        let msg = format!("Deleted {} bone(s)", removed.len());
        self.status_message = msg.clone();
        self.touch_rig();
        Ok(msg)
    }

    pub fn armature_select_bone(&mut self, idx: i32) -> Result<String, String> {
        let a = self.arm_mut()?;
        if idx < 0 || idx as usize >= a.bones.len() {
            return Err("Bone out of range".to_string());
        }
        a.active_bone = idx as usize;
        let n = a.bones[idx as usize].name.clone();
        self.touch_rig();
        Ok(format!("Active bone: {n}"))
    }

    pub fn armature_set_rest(&mut self, v: [f32; 7]) -> Result<String, String> {
        let a = self.arm_mut()?;
        a.clamp_active();
        let i = a.active_bone;
        let b = a.bones.get_mut(i).ok_or("No bone")?;
        b.head = Vec3::new(v[0], v[1], v[2]);
        b.tail = Vec3::new(v[3], v[4], v[5]);
        if (b.tail - b.head).length() < 0.02 {
            b.tail = b.head + Vec3::new(0.0, 0.02, 0.0);
        }
        b.roll = v[6];
        a.bump();
        self.touch_rig();
        Ok("Bone updated".to_string())
    }

    pub fn armature_set_pose(&mut self, v: [f32; 9]) -> Result<String, String> {
        let a = self.arm_mut()?;
        let i = a.active_bone;
        let b = a.bones.get_mut(i).ok_or("No bone")?;
        b.pose_loc = Vec3::new(v[0], v[1], v[2]);
        b.pose_rot = Vec3::new(v[3].to_radians(), v[4].to_radians(), v[5].to_radians());
        b.pose_scale = Vec3::new(v[6].clamp(0.05, 20.0), v[7].clamp(0.05, 20.0), v[8].clamp(0.05, 20.0));
        a.bump();
        self.autokey_active_bone();
        self.touch_rig();
        Ok("Pose updated".to_string())
    }

    pub fn armature_set_xray(&mut self, on: bool) -> Result<String, String> {
        self.arm_mut()?.xray = on;
        self.touch_rig();
        Ok(if on { "Bone X-Ray on" } else { "Bone X-Ray off" }.to_string())
    }

    pub fn armature_reset_pose(&mut self) -> Result<String, String> {
        self.arm_mut()?.reset_pose();
        self.touch_rig();
        Ok("Rest Pose".to_string())
    }

    // ---------------------------------------------------------------- skinning
    /// Active = Armature, other selected meshes get automatic weights (or active mesh + selected Armature).
    pub fn parent_auto_weights(&mut self) -> Result<String, String> {
        let sel = self.scene.selected_ids.clone();
        let active = self.scene.active_id.ok_or("Select a mesh and an Armature")?;
        let arm_id = if self.rig.armatures.contains_key(&active) {
            active
        } else {
            sel.iter().copied().find(|id| self.rig.armatures.contains_key(id)).ok_or("Select a mesh and an Armature")?
        };
        let meshes: Vec<u32> = sel
            .iter()
            .copied()
            .filter(|id| {
                *id != arm_id
                    && !self.rig.armatures.contains_key(id)
                    && !self.rig.cameras.contains_key(id)
                    && self.scene.find(*id).is_some_and(|o| o.light.is_none())
            })
            .collect();
        if meshes.is_empty() {
            return Err("Select a mesh together with the Armature".to_string());
        }
        let arm = self.rig.armatures.get(&arm_id).ok_or("Armature missing")?.clone();
        if arm.bones.is_empty() {
            return Err("Armature has no bones".to_string());
        }
        let wa_inv = self.scene.world_matrix(arm_id).inverse().unwrap_or(Mat4::IDENTITY);
        self.scene.push_undo();
        let mut total = 0usize;
        for mid in &meshes {
            let wm = self.scene.world_matrix(*mid);
            let to_arm = wa_inv * wm;
            let Some(o) = self.scene.find(*mid) else { continue };
            let verts: Vec<Vec3> = o.mesh.vertices.iter().map(|v| to_arm.transform_point(Vec3::new(v.pos[0], v.pos[1], v.pos[2]))).collect();
            total += verts.len();
            let skin = auto_weights(&verts, &arm, arm_id);
            self.rig.skins.insert(*mid, skin);
        }
        let msg = format!("Automatic Weights: {} mesh(es), {} verts, {} bones", meshes.len(), total, arm.bones.len());
        self.status_message = msg.clone();
        self.touch_rig();
        Ok(msg)
    }

    /// Per-mesh matrices (mesh-local space) for the GPU LBS vertex shader.
    pub fn skin_matrices_for(&self, mesh_id: u32) -> Option<Vec<Mat4>> {
        let skin = self.rig.skins.get(&mesh_id)?;
        let arm = self.rig.armatures.get(&skin.armature_id)?;
        let wa = self.scene.world_matrix(skin.armature_id);
        let wm = self.scene.world_matrix(mesh_id);
        let wm_inv = wm.inverse()?;
        let wa_inv = wa.inverse()?;
        let pre = wm_inv * wa;
        let post = wa_inv * wm;
        let mut m: Vec<Mat4> = arm.skin_matrices().into_iter().map(|s| pre * s * post).collect();
        m.truncate(MAX_BONES);
        Some(m)
    }

    pub fn weight_paint_enable(&mut self, on: bool) -> Result<String, String> {
        if !on {
            self.rig.wp_active = false;
            self.touch_rig();
            return Ok("Weight Paint off".to_string());
        }
        let id = self.scene.active_id.ok_or("Select a skinned mesh")?;
        if !self.rig.skins.contains_key(&id) {
            return Err("Mesh has no weights: use Auto Weights first".to_string());
        }
        if self.mode != crate::scene::InteractionMode::Object {
            let _ = self.set_mode(crate::scene::InteractionMode::Object);
        }
        let bvh = self.scene.find(id).map(|o| Bvh::build(&o.mesh));
        self.paint_bvh = bvh;
        self.rig.wp_active = true;
        self.touch_rig();
        Ok("Weight Paint (touch the mesh, active bone)".to_string())
    }

    pub fn set_weight_brush(&mut self, radius: f32, strength: f32, subtract: bool) {
        self.rig.wp_radius = radius.clamp(0.05, 2.5);
        self.rig.wp_strength = strength.clamp(0.02, 1.0);
        self.rig.wp_subtract = subtract;
        self.mark_dirty();
    }

    pub fn weight_paint_touch(&mut self, phase: i32, sx: f32, sy: f32, pressure: f32) -> bool {
        if !self.rig.wp_active {
            return false;
        }
        if phase == 2 {
            return true;
        }
        let Some(id) = self.scene.active_id else { return false };
        let Some(arm_id) = self.rig.skins.get(&id).map(|s| s.armature_id) else { return false };
        let bone = self.rig.armatures.get(&arm_id).map(|a| a.active_bone).unwrap_or(0);
        let Some(ray) = self.camera.screen_ray(sx, sy) else { return false };
        let wm = self.scene.world_matrix(id);
        let Some(wm_inv) = wm.inverse() else { return false };
        let lray = Ray::new(wm_inv.transform_point(ray.origin), wm_inv.transform_vector(ray.dir));
        let rebuild = self
            .scene
            .find(id)
            .is_some_and(|o| self.paint_bvh.as_ref().is_none_or(|b| b.mesh_revision != o.mesh.revision));
        if rebuild {
            self.paint_bvh = self.scene.find(id).map(|o| Bvh::build(&o.mesh));
        }
        let hit = match (self.scene.find(id), self.paint_bvh.as_ref()) {
            (Some(o), Some(b)) => b.raycast(&o.mesh, lray),
            _ => None,
        };
        let Some((_, _, hp)) = hit else { return false };
        if phase == 0 {
            self.scene.push_undo();
        }
        let r = self.rig.wp_radius;
        let amt = self.rig.wp_strength * pressure.clamp(0.1, 1.0) * 0.35 * if self.rig.wp_subtract { -1.0 } else { 1.0 };
        let near: Vec<(usize, f32)> = match self.scene.find(id) {
            Some(o) => o
                .mesh
                .vertices
                .iter()
                .enumerate()
                .filter_map(|(i, v)| {
                    let d = (Vec3::new(v.pos[0], v.pos[1], v.pos[2]) - hp).length();
                    if d < r {
                        let f = 1.0 - d / r;
                        Some((i, f * f * (3.0 - 2.0 * f)))
                    } else {
                        None
                    }
                })
                .collect(),
            None => return false,
        };
        if let Some(s) = self.rig.skins.get_mut(&id) {
            for (i, f) in near {
                s.add_weight(i, bone, amt * f);
            }
            s.bump();
        }
        self.mark_dirty();
        true
    }

    pub fn weight_normalize(&mut self) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select a skinned mesh")?;
        let s = self.rig.skins.get_mut(&id).ok_or("Mesh has no weights")?;
        s.normalize();
        self.touch_rig();
        Ok("Weights normalized".to_string())
    }

    /// v3.8.0: Mirrors vertex skin weights from -X to +X across the object local X=0 plane.
    pub fn weight_mirror_x(&mut self) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select a skinned mesh")?;
        let verts: Vec<Vec3> = self
            .scene
            .find(id)
            .ok_or("Select a skinned mesh")?
            .mesh
            .vertices
            .iter()
            .map(|v| Vec3::new(v.pos[0], v.pos[1], v.pos[2]))
            .collect();
        let s = self.rig.skins.get_mut(&id).ok_or("Mesh has no weights")?;
        let mirrored = s.mirror_weights_x(&verts, 0.08);
        self.touch_rig();
        let msg = format!("Mirrored weights: {mirrored} verts");
        self.status_message = msg.clone();
        Ok(msg)
    }

    /// v3.9.0: Adds a procedural constraint to the active bone and evaluates constraints immediately.
    pub fn add_bone_constraint(&mut self, kind: i32, influence: f32) -> Result<String, String> {
        let ck = crate::armature::ConstraintKind::from_i32(kind);
        let a = self.arm_mut()?;
        if a.bones.is_empty() {
            return Err("Armature has no bones".to_string());
        }
        a.clamp_active();
        let bone = a.active_bone;
        let target = if a.bones[bone].parent >= 0 {
            a.bones[bone].parent as usize
        } else if bone > 0 {
            bone - 1
        } else {
            bone
        };
        a.constraints.push(crate::armature::BoneConstraint {
            kind: ck,
            bone,
            target,
            influence: influence.clamp(0.0, 1.0),
            limit_rad: 45.0f32.to_radians(),
            floor_y: 0.0,
        });
        a.apply_constraints();
        let count = a.constraints.len();
        self.touch_rig();
        let msg = format!("Constraint added: {} (total {count})", ck.name());
        self.status_message = msg.clone();
        Ok(msg)
    }

    /// v3.9.0: Clears all bone constraints on the active armature.
    pub fn clear_bone_constraints(&mut self) -> Result<String, String> {
        let a = self.arm_mut()?;
        let n = a.constraints.len();
        a.constraints.clear();
        a.bump();
        self.touch_rig();
        let msg = format!("Cleared {n} constraint(s)");
        self.status_message = msg.clone();
        Ok(msg)
    }

    /// v4.4.0: Captures active mesh vertices as a Shape Key (index 0 = Basis).
    pub fn add_shape_key(&mut self, name: &str) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select a mesh first")?;
        let positions: Vec<[f32; 3]> = self
            .scene
            .find(id)
            .ok_or("Mesh not found")?
            .mesh
            .vertices
            .iter()
            .map(|v| v.pos)
            .collect();
        let keys = self.rig.shape_keys.entry(id).or_default();
        let kname = if !name.trim().is_empty() {
            name.trim().to_string()
        } else if keys.is_empty() {
            "Basis".to_string()
        } else {
            format!("Key {}", keys.len())
        };
        let weight = if keys.is_empty() { 1.0 } else { 0.0 };
        keys.push(crate::rig_state::ShapeKey { name: kname.clone(), positions, weight });
        let total = keys.len();
        self.status_message = format!("Shape Key: {kname} ({total})");
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    /// v4.4.0: Sets a Shape Key blend weight and evaluates Basis + sum(w_i * delta_i).
    pub fn set_shape_key_weight(&mut self, index: i32, weight: f32) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select a mesh first")?;
        let keys = self.rig.shape_keys.get_mut(&id).ok_or("No shape keys on mesh")?;
        let idx = index.max(0) as usize;
        if idx >= keys.len() {
            return Err("Shape key index out of range".to_string());
        }
        let w = weight.clamp(0.0, 1.0);
        keys[idx].weight = w;
        let kname = keys[idx].name.clone();
        let basis = keys[0].positions.clone();
        let mut blended = basis.clone();
        for (ki, k) in keys.iter().enumerate().skip(1) {
            if k.weight <= 1e-4 { continue; }
            for (vi, dst) in blended.iter_mut().enumerate() {
                if vi < k.positions.len() && vi < basis.len() {
                    dst[0] += (k.positions[vi][0] - basis[vi][0]) * k.weight;
                    dst[1] += (k.positions[vi][1] - basis[vi][1]) * k.weight;
                    dst[2] += (k.positions[vi][2] - basis[vi][2]) * k.weight;
                }
            }
            let _ = ki;
        }
        if let Some(o) = self.scene.find_mut(id) {
            let m = o.mesh_mut();
            for (v, p) in m.vertices.iter_mut().zip(blended.iter()) {
                v.pos = *p;
            }
            m.recompute_normals();
            m.bump_revision();
        }
        self.status_message = format!("Shape Key {kname}: {:.0}%", w * 100.0);
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    /// v4.4.0: Clears all Shape Keys on the active mesh.
    pub fn clear_shape_keys(&mut self) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select a mesh first")?;
        let n = self.rig.shape_keys.remove(&id).map(|v| v.len()).unwrap_or(0);
        self.status_message = format!("Cleared {n} shape key(s)");
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    /// v4.8.0: Saves the current animation tracks as a reusable NLA action clip.
    pub fn save_nla_clip(&mut self, name: &str) -> Result<String, String> {
        if self.rig.anim.tracks.is_empty() {
            return Err("No keyframes to save as clip".to_string());
        }
        let cname = if !name.trim().is_empty() {
            name.trim().to_string()
        } else {
            format!("Action {}", self.rig.nla_clips.len() + 1)
        };
        let clip = crate::rig_state::NlaClip {
            name: cname.clone(),
            start_frame: self.rig.anim.start as f32,
            end_frame: self.rig.anim.end as f32,
            tracks: self.rig.anim.tracks.clone(),
        };
        self.rig.nla_clips.push(clip);
        let total = self.rig.nla_clips.len();
        self.status_message = format!("NLA Clip saved: {cname} ({total})");
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    /// v4.8.0: Chains a saved NLA clip onto the active timeline shifted by `offset_frames`.
    pub fn apply_nla_clip(&mut self, index: i32, offset_frames: f32) -> Result<String, String> {
        if self.rig.nla_clips.is_empty() {
            return Err("No saved NLA clips".to_string());
        }
        let idx = (index.max(0) as usize).min(self.rig.nla_clips.len() - 1);
        let clip = self.rig.nla_clips[idx].clone();
        let mut added = 0usize;
        for src_t in &clip.tracks {
            let dst_t = if let Some(existing) = self
                .rig
                .anim
                .tracks
                .iter_mut()
                .find(|t| t.obj == src_t.obj && t.chan == src_t.chan && t.bone == src_t.bone)
            {
                existing
            } else {
                self.rig.anim.tracks.push(crate::animation::Track {
                    obj: src_t.obj,
                    chan: src_t.chan,
                    bone: src_t.bone,
                    keys: Vec::new(),
                });
                self.rig.anim.tracks.last_mut().unwrap()
            };
            for k in &src_t.keys {
                dst_t.set_key(k.frame + offset_frames, k.value, k.interp);
                added += 1;
            }
        }
        self.status_message = format!("NLA chained {}: +{added} keys @+{offset_frames:.0}f", clip.name);
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    /// v4.8.0: Clears all saved NLA action clips.
    pub fn clear_nla_clips(&mut self) -> Result<String, String> {
        let n = self.rig.nla_clips.len();
        self.rig.nla_clips.clear();
        self.status_message = format!("Cleared {n} NLA clip(s)");
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    /// v4.9.0: Bakes a smooth 360° Y-axis turntable rotation on the active object.
    pub fn bake_turntable_keyframes(&mut self, frames: i32) -> Result<String, String> {
        let id = self.scene.active_id.ok_or("Select an object for turntable")?;
        let f_end = frames.clamp(12, 240);
        self.rig.anim.start = 1;
        self.rig.anim.end = f_end;
        let rot_y_chan = crate::animation::CH_ROT + 1;
        let tr = if let Some(t) = self
            .rig
            .anim
            .tracks
            .iter_mut()
            .find(|t| t.obj == id && t.chan == rot_y_chan && t.bone == -1)
        {
            t
        } else {
            self.rig.anim.tracks.push(crate::animation::Track {
                obj: id,
                chan: rot_y_chan,
                bone: -1,
                keys: Vec::new(),
            });
            self.rig.anim.tracks.last_mut().unwrap()
        };
        tr.keys.clear();
        tr.set_key(1.0, 0.0, crate::animation::Interp::Linear);
        tr.set_key(f_end as f32, std::f32::consts::TAU, crate::animation::Interp::Linear);
        self.status_message = format!("Turntable 360° baked (1..{f_end}f)");
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    pub fn solve_ik_to_cursor(&mut self, chain: i32) -> Result<String, String> {
        let id = self.active_armature_id().ok_or("Select an Armature first")?;
        let wa_inv = self.scene.world_matrix(id).inverse().unwrap_or(Mat4::IDENTITY);
        let target = wa_inv.transform_point(self.cursor_pos);
        self.rig.ik_chain = chain.clamp(1, 4) as usize;
        let n = self.rig.ik_chain;
        let a = self.rig.armatures.get_mut(&id).ok_or("Select an Armature first")?;
        a.clamp_active();
        let tip = a.active_bone;
        let err = a.solve_ik(tip, n, target)?;
        self.autokey_active_bone();
        let msg = format!("IK ({} bones) residual {:.3}", n, err);
        self.status_message = msg.clone();
        self.touch_rig();
        Ok(msg)
    }

    pub fn pose_save(&mut self, name: &str) -> Result<String, String> {
        let i = self.arm_mut()?.save_pose(name);
        self.touch_rig();
        Ok(format!("Saved pose #{}", i + 1))
    }

    pub fn pose_apply(&mut self, idx: i32) -> Result<String, String> {
        if idx < 0 {
            return Err("Pose not found".to_string());
        }
        self.arm_mut()?.apply_pose(idx as usize)?;
        self.autokey_active_bone();
        self.touch_rig();
        Ok("Pose applied".to_string())
    }

    pub fn pose_delete(&mut self, idx: i32) -> Result<String, String> {
        let a = self.arm_mut()?;
        if idx < 0 || idx as usize >= a.poses.len() {
            return Err("Pose not found".to_string());
        }
        a.poses.remove(idx as usize);
        self.touch_rig();
        Ok("Pose deleted".to_string())
    }

    // ---------------------------------------------------------------- cameras
    pub fn add_camera_object(&mut self) -> Result<String, String> {
        let mut mesh = Mesh::cube(0.28);
        mesh.bump_revision();
        self.scene.push_undo();
        let id = self.scene.add_object_no_undo("Camera", mesh);
        let eye = self.camera.eye();
        let (r, u, f) = (self.camera.right(), self.camera.up(), self.camera.forward());
        let rot = Quat::from_mat3_cols(r, u, -f).to_euler_xyz();
        if let Some(o) = self.scene.find_mut(id) {
            o.transform.position = eye;
            o.transform.rotation = rot;
            o.material.base_color = [0.12, 0.12, 0.14];
        }
        self.rig.cameras.insert(id, CameraObj::default());
        if self.rig.active_cam.is_none() {
            self.rig.active_cam = Some(id);
        }
        self.scene.select_only(id);
        self.status_message = "Added Camera from current view".to_string();
        self.touch_rig();
        Ok(self.status_message.clone())
    }

    pub fn update_active_camera(&mut self, focal: f32, dof: bool, focus: f32, fstop: f32) -> Result<String, String> {
        let id = self.scene.active_id.filter(|i| self.rig.cameras.contains_key(i)).ok_or("Select a Camera object")?;
        if let Some(c) = self.rig.cameras.get_mut(&id) {
            c.focal_mm = focal.clamp(8.0, 400.0);
            c.dof = dof;
            c.focus_dist = focus.clamp(0.1, 1000.0);
            c.fstop = fstop.clamp(0.7, 32.0);
        }
        self.autokey_value(id, CH_FOCAL, -1, focal.clamp(8.0, 400.0));
        self.sync_view_to_camera();
        self.touch_rig();
        Ok("Camera updated".to_string())
    }

    pub fn set_camera_view(&mut self, on: bool) -> Result<String, String> {
        if on {
            if self.rig.active_cam.is_none() {
                self.rig.active_cam = self.scene.active_id.filter(|i| self.rig.cameras.contains_key(i)).or_else(|| self.rig.cameras.keys().next().copied());
            }
            if self.rig.active_cam.is_none() {
                return Err("Add a Camera object first".to_string());
            }
            self.rig.cam_view = true;
            self.sync_view_to_camera();
        } else {
            self.rig.cam_view = false;
        }
        self.touch_rig();
        Ok(if on { "Camera View" } else { "Free View" }.to_string())
    }

    pub fn cycle_camera(&mut self) -> Result<String, String> {
        let ids: Vec<u32> = self.rig.cameras.keys().copied().collect();
        if ids.is_empty() {
            return Err("Add a Camera object first".to_string());
        }
        let cur = self.rig.active_cam.and_then(|c| ids.iter().position(|&i| i == c)).unwrap_or(ids.len() - 1);
        let next = ids[(cur + 1) % ids.len()];
        self.rig.active_cam = Some(next);
        if self.rig.cam_view {
            self.sync_view_to_camera();
        }
        let name = self.scene.find(next).map(|o| o.name.clone()).unwrap_or_default();
        self.touch_rig();
        Ok(format!("Active camera: {name}"))
    }

    pub fn set_safe_frames(&mut self, on: bool) {
        self.rig.safe_frames = on;
        self.mark_dirty();
    }

    /// Aligns the orbit viewport with the active camera object (position, direction, focal length).
    pub fn sync_view_to_camera(&mut self) {
        if !self.rig.cam_view {
            return;
        }
        let Some(id) = self.rig.active_cam else { return };
        let Some(c) = self.rig.cameras.get(&id).cloned() else { return };
        if self.scene.find(id).is_none() {
            return;
        }
        let wm = self.scene.world_matrix(id);
        let eye = wm.transform_point(Vec3::ZERO);
        let fwd = wm.transform_vector(Vec3::new(0.0, 0.0, -1.0)).normalized_or(Vec3::new(0.0, 0.0, -1.0));
        let dist = c.focus_dist.clamp(0.5, 60.0);
        let v = -fwd;
        let cam = &mut self.camera;
        cam.target = eye + fwd * dist;
        cam.distance = dist;
        cam.fovy_deg = c.fovy_deg().clamp(5.0, 120.0);
        cam.ortho = false;
        match cam.up_axis {
            crate::camera::UpAxis::YUp => {
                cam.pitch = v.y.clamp(-1.0, 1.0).asin();
                cam.yaw = v.x.atan2(v.z);
            }
            crate::camera::UpAxis::ZUp => {
                cam.pitch = v.z.clamp(-1.0, 1.0).asin();
                cam.yaw = v.x.atan2(-v.y);
            }
        }
    }

    // ---------------------------------------------------------------- animation
    pub fn anim_set_frame(&mut self, f: f32) {
        self.rig.anim.frame = f;
        self.rig.anim.clamp_frame();
        self.apply_animation();
    }

    /// Advances playback; returns the new frame, or `-1.0` when nothing changed.
    pub fn anim_tick(&mut self, dt_ms: f32) -> f32 {
        if self.rig.anim.advance(dt_ms) {
            self.apply_animation();
            self.rig.anim.frame
        } else if !self.rig.anim.playing && self.rig.anim.frame < 0.0 {
            -1.0
        } else {
            -1.0
        }
    }

    pub fn anim_set_playing(&mut self, on: bool) {
        if on {
            let a = &mut self.rig.anim;
            if a.frame >= a.end as f32 {
                a.frame = a.start as f32;
            }
        }
        self.rig.anim.playing = on;
        self.mark_dirty();
    }

    pub fn anim_set_config(&mut self, fps: i32, start: i32, end: i32, looping: bool, autokey: bool) {
        let a = &mut self.rig.anim;
        a.fps = match fps {
            f if f <= 24 => 24,
            f if f <= 30 => 30,
            _ => 60,
        };
        a.start = start.clamp(0, 100_000);
        a.end = end.clamp(a.start, 100_000);
        a.looping = looping;
        let was = a.autokey;
        a.autokey = autokey;
        a.clamp_frame();
        if autokey && !was {
            self.autokey_snapshot();
        }
        self.mark_dirty();
    }

    pub fn autokey_snapshot(&mut self) {
        self.rig.last_tf.clear();
        self.rig.last_bones.clear();
        for o in &self.scene.objects {
            self.rig.last_tf.insert(o.id, tf9(o));
        }
        for (id, a) in &self.rig.armatures {
            self.rig.last_bones.insert(*id, bone6(a));
        }
    }

    /// Evaluates every track at the current frame and writes the values to the scene.
    pub fn apply_animation(&mut self) {
        let f = self.rig.anim.frame;
        let vals: Vec<(u32, u16, i32, f32)> = self
            .rig
            .anim
            .tracks
            .iter()
            .filter_map(|t| t.eval(f).map(|v| (t.obj, t.chan, t.bone, v)))
            .collect();
        let mut bone_touched: Vec<u32> = Vec::new();
        for (obj, chan, bone, v) in vals {
            match chan {
                0..=11 | 12 => {
                    if let Some(o) = self.scene.find_mut(obj) {
                        match chan {
                            0 => o.transform.position.x = v,
                            1 => o.transform.position.y = v,
                            2 => o.transform.position.z = v,
                            3 => o.transform.rotation.x = v,
                            4 => o.transform.rotation.y = v,
                            5 => o.transform.rotation.z = v,
                            6 => o.transform.scale.x = v,
                            7 => o.transform.scale.y = v,
                            8 => o.transform.scale.z = v,
                            9..=11 => o.material.base_color[(chan - 9) as usize] = v.clamp(0.0, 1.0),
                            _ => {
                                if let Some(l) = o.light.as_mut() {
                                    l.intensity = v.clamp(0.0, 60.0);
                                }
                            }
                        }
                    }
                }
                13..=18 => {
                    if let Some(a) = self.rig.armatures.get_mut(&obj) {
                        if let Some(b) = a.bones.get_mut(bone.max(0) as usize) {
                            match chan {
                                13 => b.pose_rot.x = v,
                                14 => b.pose_rot.y = v,
                                15 => b.pose_rot.z = v,
                                16 => b.pose_loc.x = v,
                                17 => b.pose_loc.y = v,
                                _ => b.pose_loc.z = v,
                            }
                            if !bone_touched.contains(&obj) {
                                bone_touched.push(obj);
                            }
                        }
                    }
                }
                CH_FOCAL => {
                    if let Some(c) = self.rig.cameras.get_mut(&obj) {
                        c.focal_mm = v.clamp(8.0, 400.0);
                    }
                }
                _ => {}
            }
        }
        for id in bone_touched {
            if let Some(a) = self.rig.armatures.get_mut(&id) {
                a.bump();
            }
        }
        if self.rig.anim.autokey || !self.rig.last_tf.is_empty() {
            self.autokey_snapshot();
        }
        self.sync_view_to_camera();
        self.bump_overlay();
        self.mark_dirty();
    }

    fn key_value(&mut self, obj: u32, chan: u16, bone: i32, value: f32) {
        let f = self.rig.anim.frame.round();
        let interp = self.rig.anim.default_interp;
        self.rig.anim.track_mut(obj, chan, bone).set_key(f, value, interp);
    }

    fn autokey_value(&mut self, obj: u32, chan: u16, bone: i32, value: f32) {
        if self.rig.anim.autokey && self.rig.anim.find_track(obj, chan, bone).is_some() {
            self.key_value(obj, chan, bone, value);
        } else if self.rig.anim.autokey {
            self.key_value(obj, chan, bone, value);
        }
    }

    fn autokey_active_bone(&mut self) {
        if !self.rig.anim.autokey {
            return;
        }
        let Some(id) = self.active_armature_id() else { return };
        let Some(a) = self.rig.armatures.get(&id) else { return };
        let Some(b) = a.bones.get(a.active_bone).cloned() else { return };
        let bi = a.active_bone as i32;
        let vals = [
            (CH_BONE_ROT, b.pose_rot.x), (CH_BONE_ROT + 1, b.pose_rot.y), (CH_BONE_ROT + 2, b.pose_rot.z),
            (CH_BONE_LOC, b.pose_loc.x), (CH_BONE_LOC + 1, b.pose_loc.y), (CH_BONE_LOC + 2, b.pose_loc.z),
        ];
        for (c, v) in vals {
            self.key_value(id, c, bi, v);
        }
    }

    /// Insert keys for the selected objects. kind: 0 Loc, 1 Rot, 2 Scale, 3 Loc+Rot+Scale, 4 Color,
    /// 5 Light intensity, 6 Active bone pose, 7 Camera focal length, 8 All bones pose.
    pub fn insert_keyframe(&mut self, kind: i32) -> Result<String, String> {
        let ids = self.scene.selected_ids.clone();
        if ids.is_empty() {
            return Err("Select an object to keyframe".to_string());
        }
        let mut n = 0;
        for id in ids {
            let Some(o) = self.scene.find(id) else { continue };
            let t = tf9(o);
            let col = o.material.base_color;
            let li = o.light.as_ref().map(|l| l.intensity);
            let mut jobs: Vec<(u16, i32, f32)> = Vec::new();
            let groups: &[u16] = match kind {
                0 => &[0],
                1 => &[1],
                2 => &[2],
                3 => &[0, 1, 2],
                _ => &[],
            };
            for g in groups {
                for k in 0..3 {
                    jobs.push((g * 3 + k, -1, t[(*g * 3 + k) as usize]));
                }
            }
            match kind {
                4 => (0..3).for_each(|k| jobs.push((CH_COLOR + k, -1, col[k as usize]))),
                5 => match li {
                    Some(v) => jobs.push((CH_LIGHT, -1, v)),
                    None => return Err("Active object is not a Light".to_string()),
                },
                6 | 8 => {
                    let Some(a) = self.rig.armatures.get(&id) else {
                        return Err("Select an Armature to key bones".to_string());
                    };
                    let range: Vec<usize> = if kind == 6 { vec![a.active_bone] } else { (0..a.bones.len()).collect() };
                    for bi in range {
                        let Some(b) = a.bones.get(bi) else { continue };
                        for k in 0..3u16 {
                            jobs.push((CH_BONE_ROT + k, bi as i32, [b.pose_rot.x, b.pose_rot.y, b.pose_rot.z][k as usize]));
                            jobs.push((CH_BONE_LOC + k, bi as i32, [b.pose_loc.x, b.pose_loc.y, b.pose_loc.z][k as usize]));
                        }
                    }
                }
                7 => match self.rig.cameras.get(&id) {
                    Some(c) => jobs.push((CH_FOCAL, -1, c.focal_mm)),
                    None => return Err("Select a Camera object".to_string()),
                },
                _ => {}
            }
            for (c, b, v) in jobs {
                self.key_value(id, c, b, v);
                n += 1;
            }
        }
        if n == 0 {
            return Err("Nothing to key".to_string());
        }
        self.autokey_snapshot();
        let msg = format!("Inserted {n} keys @ frame {}", self.rig.anim.frame.round() as i32);
        self.status_message = msg.clone();
        self.touch_rig();
        Ok(msg)
    }

    /// Deletes keys at the current frame (`kind` same groups as insert; `-1` = all channels).
    pub fn delete_keyframe(&mut self) -> Result<String, String> {
        let f = self.rig.anim.frame.round();
        let ids = self.scene.selected_ids.clone();
        let mut n = 0;
        for t in self.rig.anim.tracks.iter_mut().filter(|t| ids.contains(&t.obj)) {
            if t.remove_key_at(f) {
                n += 1;
            }
        }
        self.rig.anim.cleanup();
        if n == 0 {
            return Err("No keyframes at this frame".to_string());
        }
        let msg = format!("Deleted {n} keys @ frame {}", f as i32);
        self.touch_rig();
        Ok(msg)
    }

    pub fn anim_set_interp(&mut self, interp: i32) -> Result<String, String> {
        let it = Interp::from_i32(interp);
        self.rig.anim.default_interp = it;
        let f = self.rig.anim.frame.round();
        let ids = self.scene.selected_ids.clone();
        let mut n = 0;
        for t in self.rig.anim.tracks.iter_mut().filter(|t| ids.contains(&t.obj)) {
            for k in t.keys.iter_mut().filter(|k| (k.frame - f).abs() < 0.01) {
                k.interp = it;
                n += 1;
            }
        }
        self.touch_rig();
        Ok(format!("Interpolation set ({n} keys)"))
    }

    pub fn anim_clear_selected(&mut self) -> Result<String, String> {
        let ids = self.scene.selected_ids.clone();
        let before = self.rig.anim.tracks.len();
        self.rig.anim.tracks.retain(|t| !ids.contains(&t.obj));
        self.touch_rig();
        Ok(format!("Cleared {} tracks", before - self.rig.anim.tracks.len()))
    }

    /// Commits transform / bone edits of the selection as keys when Auto-Key is on.
    pub fn autokey_commit(&mut self) -> bool {
        if !self.rig.anim.autokey {
            return false;
        }
        let ids = self.scene.selected_ids.clone();
        let mut jobs: Vec<(u32, u16, i32, f32)> = Vec::new();
        for id in &ids {
            let Some(o) = self.scene.find(*id) else { continue };
            let cur = tf9(o);
            if let Some(prev) = self.rig.last_tf.get(id) {
                for g in 0..3usize {
                    if (0..3).any(|k| (cur[g * 3 + k] - prev[g * 3 + k]).abs() > 1e-4) {
                        for k in 0..3usize {
                            jobs.push((*id, (g * 3 + k) as u16, -1, cur[g * 3 + k]));
                        }
                    }
                }
            }
            if let (Some(a), Some(prev)) = (self.rig.armatures.get(id), self.rig.last_bones.get(id)) {
                for (bi, (b, p)) in bone6(a).iter().zip(prev.iter()).enumerate() {
                    if (0..6).any(|k| (b[k] - p[k]).abs() > 1e-4) {
                        for k in 0..3usize {
                            jobs.push((*id, CH_BONE_ROT + k as u16, bi as i32, b[k]));
                            jobs.push((*id, CH_BONE_LOC + k as u16, bi as i32, b[3 + k]));
                        }
                    }
                }
            }
        }
        let changed = !jobs.is_empty();
        for (id, c, b, v) in jobs {
            self.key_value(id, c, b, v);
        }
        self.autokey_snapshot();
        if changed {
            self.touch_rig();
        }
        changed
    }

    pub fn anim_move_key(&mut self, track: i32, key: i32, frame: f32, value: f32) -> Result<String, String> {
        let t = self.rig.anim.tracks.get_mut(track.max(0) as usize).ok_or("Track not found")?;
        let k = t.keys.get_mut(key.max(0) as usize).ok_or("Key not found")?;
        k.frame = frame.round().max(0.0);
        k.value = value;
        t.keys.sort_by(|a, b| a.frame.partial_cmp(&b.frame).unwrap_or(std::cmp::Ordering::Equal));
        t.keys.dedup_by(|a, b| (a.frame - b.frame).abs() < 0.001);
        self.apply_animation();
        Ok("Key moved".to_string())
    }

    /// Curves of the active object for the Graph Editor view.
    pub fn graph_json(&self) -> String {
        let Some(id) = self.scene.active_id else { return "{\"tracks\":[]}".to_string() };
        let a = &self.rig.anim;
        let mut out = String::from("{\"tracks\":[");
        let mut first = true;
        for (ti, t) in a.tracks.iter().enumerate().filter(|(_, t)| t.obj == id) {
            if !first {
                out.push(',');
            }
            first = false;
            let (lo, hi) = (a.start as f32, a.end.max(a.start + 1) as f32);
            out.push_str(&format!("{{\"i\":{},\"c\":{},\"b\":{},\"keys\":[", ti, t.chan, t.bone));
            for (ki, k) in t.keys.iter().enumerate() {
                if ki > 0 {
                    out.push(',');
                }
                out.push_str(&format!("[{:.2},{:.4},{}]", k.frame, k.value, k.interp as i32));
            }
            out.push_str("],\"curve\":[");
            let n = 64;
            for s in 0..=n {
                if s > 0 {
                    out.push(',');
                }
                let fr = lo + (hi - lo) * s as f32 / n as f32;
                out.push_str(&format!("{:.4}", t.eval(fr).unwrap_or(0.0)));
            }
            out.push_str("]}");
        }
        out.push_str(&format!("],\"start\":{},\"end\":{},\"frame\":{:.2}}}", a.start, a.end, a.frame));
        out
    }

    // ---------------------------------------------------------------- JSON for UI
    pub fn rig_state_json(&self) -> String {
        let r = &self.rig;
        let active = self.scene.active_id;
        let arm = self.active_armature_id().and_then(|i| r.armatures.get(&i));
        let mut bones = String::from("[");
        let (mut act, mut xray, mut rest, mut pose) = (0usize, true, [0.0f32; 7], [0.0f32, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        let mut poses = String::from("[");
        if let Some(a) = arm {
            for (i, b) in a.bones.iter().enumerate() {
                if i > 0 {
                    bones.push(',');
                }
                bones.push_str(&format!("{{\"n\":\"{}\",\"p\":{}}}", Engine::json_escape(&b.name), b.parent));
            }
            act = a.active_bone;
            xray = a.xray;
            if let Some(b) = a.bones.get(act) {
                rest = [b.head.x, b.head.y, b.head.z, b.tail.x, b.tail.y, b.tail.z, b.roll.to_degrees()];
                pose = [
                    b.pose_loc.x, b.pose_loc.y, b.pose_loc.z,
                    b.pose_rot.x.to_degrees(), b.pose_rot.y.to_degrees(), b.pose_rot.z.to_degrees(),
                    b.pose_scale.x, b.pose_scale.y, b.pose_scale.z,
                ];
            }
            for (i, p) in a.poses.iter().enumerate() {
                if i > 0 {
                    poses.push(',');
                }
                poses.push_str(&format!("\"{}\"", Engine::json_escape(&p.name)));
            }
        }
        bones.push(']');
        poses.push(']');
        let join = |v: &[f32]| v.iter().map(|x| format!("{:.4}", x)).collect::<Vec<_>>().join(",");
        let cam = active.and_then(|i| r.cameras.get(&i));
        let (cf, cd, cfo, cfs) = cam.map(|c| (c.focal_mm, c.dof, c.focus_dist, c.fstop)).unwrap_or((50.0, false, 6.0, 2.8));
        let a = &r.anim;
        let keys: String = active
            .map(|id| a.key_frames_of(id).iter().map(|f| format!("{}", *f as i32)).collect::<Vec<_>>().join(","))
            .unwrap_or_default();
        let on_key = active.is_some_and(|id| a.key_frames_of(id).iter().any(|f| (*f - a.frame.round()).abs() < 0.01));
        format!(
            concat!(
                "{{\"isArm\":{},\"bones\":{},\"active\":{},\"xray\":{},\"rest\":[{}],\"pose\":[{}],\"poses\":{},",
                "\"skinned\":{},\"wp\":{},\"wpRadius\":{:.2},\"wpStr\":{:.2},\"wpSub\":{},\"ik\":{},",
                "\"isCam\":{},\"focal\":{:.1},\"dof\":{},\"focus\":{:.2},\"fstop\":{:.1},\"camView\":{},\"safe\":{},\"camCount\":{},",
                "\"frame\":{:.2},\"start\":{},\"end\":{},\"fps\":{},\"playing\":{},\"loop\":{},\"auto\":{},\"interp\":{},",
                "\"keys\":[{}],\"onKey\":{}}}"
            ),
            arm.is_some(), bones, act, xray, join(&rest), join(&pose), poses,
            active.is_some_and(|i| r.skins.contains_key(&i)), r.wp_active, r.wp_radius, r.wp_strength, r.wp_subtract, r.ik_chain,
            cam.is_some(), cf, cd, cfo, cfs, r.cam_view, r.safe_frames, r.cameras.len(),
            a.frame, a.start, a.end, a.fps, a.playing, a.looping, a.autokey, a.default_interp as i32,
            keys, on_key
        )
    }

    /// Heat colours of the active bone for the Weight Paint overlay.
    pub fn weight_heat_for(&self, mesh_id: u32) -> Option<(u64, Vec<[f32; 3]>)> {
        if !self.rig.wp_active {
            return None;
        }
        let s = self.rig.skins.get(&mesh_id)?;
        let bone = self.rig.armatures.get(&s.armature_id)?.active_bone;
        Some((s.revision ^ ((bone as u64 + 1) << 48), s.heat_colors(bone)))
    }
}

/// Re-exported for unit tests.
pub fn heat_for_weight(w: f32) -> [f32; 3] {
    heat_color(w)
}

#[allow(dead_code)]
pub fn empty_skin(armature_id: u32, verts: usize) -> SkinData {
    SkinData::empty(armature_id, verts)
}
