//! Phase 12 (v1.3): Armature / Bones, Linear Blend Skinning data, automatic weights,
//! weight painting helpers, FABRIK IK and Pose Library. Pure Rust, no external crates.

use crate::math::{Mat4, Quat, Vec3};

/// Upper bound of bones that fit in the GLES3 `uniform mat4 uBones[]` array.
pub const MAX_BONES: usize = 48;

#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub name: String,
    /// Parent bone index (always `< self index`) or `-1` for a root bone.
    pub parent: i32,
    pub head: Vec3,
    pub tail: Vec3,
    pub roll: f32,
    pub pose_loc: Vec3,
    /// Euler XYZ in radians.
    pub pose_rot: Vec3,
    pub pose_scale: Vec3,
}

impl Bone {
    pub fn new(name: &str, parent: i32, head: Vec3, tail: Vec3) -> Self {
        Self {
            name: name.to_string(),
            parent,
            head,
            tail,
            roll: 0.0,
            pose_loc: Vec3::ZERO,
            pose_rot: Vec3::ZERO,
            pose_scale: Vec3::ONE,
        }
    }

    pub fn length(&self) -> f32 {
        (self.tail - self.head).length().max(1e-4)
    }

    /// Rest matrix in armature space (origin = head, local +Y toward tail, `roll` around Y).
    pub fn rest_matrix(&self) -> Mat4 {
        let y = (self.tail - self.head).normalized_or(Vec3::Y);
        let helper = if y.y.abs() < 0.99 { Vec3::Y } else { Vec3::Z };
        let x = helper.cross(y).normalized_or(Vec3::X);
        let z = x.cross(y).normalized_or(Vec3::Z);
        let (s, c) = self.roll.sin_cos();
        let xr = x * c + z * s;
        let zr = z * c - x * s;
        Mat4::from_basis(self.head, xr, y, zr)
    }

    pub fn pose_local(&self) -> Mat4 {
        Mat4::from_trs(
            self.pose_loc,
            Quat::from_euler_xyz(self.pose_rot.x, self.pose_rot.y, self.pose_rot.z),
            self.pose_scale,
        )
    }

    pub fn is_rest(&self) -> bool {
        self.pose_loc.length_sq() < 1e-10
            && self.pose_rot.length_sq() < 1e-10
            && (self.pose_scale - Vec3::ONE).length_sq() < 1e-10
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PoseEntry {
    pub name: String,
    /// Per bone: loc xyz, rot xyz, scale xyz.
    pub data: Vec<[f32; 9]>,
}

/// v3.9.0: Procedural bone constraints evaluated on armature pose.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ConstraintKind {
    CopyLocation = 0,
    CopyRotation = 1,
    TrackTo = 2,
    LimitRotation = 3,
    Floor = 4,
}

impl ConstraintKind {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::CopyLocation,
            1 => Self::CopyRotation,
            2 => Self::TrackTo,
            3 => Self::LimitRotation,
            _ => Self::Floor,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::CopyLocation => "CopyLoc",
            Self::CopyRotation => "CopyRot",
            Self::TrackTo => "TrackTo",
            Self::LimitRotation => "LimitRot",
            Self::Floor => "Floor",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoneConstraint {
    pub kind: ConstraintKind,
    pub bone: usize,
    pub target: usize,
    pub influence: f32,
    pub limit_rad: f32,
    pub floor_y: f32,
}

#[derive(Clone, Debug)]
pub struct ArmatureData {
    pub bones: Vec<Bone>,
    pub xray: bool,
    pub active_bone: usize,
    pub poses: Vec<PoseEntry>,
    pub constraints: Vec<BoneConstraint>,
    /// Bumped on every pose/rest change so GPU matrix caches know to refresh.
    pub revision: u64,
}

impl Default for ArmatureData {
    fn default() -> Self {
        Self {
            bones: Vec::new(),
            xray: true,
            active_bone: 0,
            poses: Vec::new(),
            constraints: Vec::new(),
            revision: 1,
        }
    }
}

fn inv(m: Mat4) -> Mat4 {
    m.inverse().unwrap_or(Mat4::IDENTITY)
}

impl ArmatureData {
    /// A 3-bone spine/arm style starter chain.
    pub fn starter() -> Self {
        let mut a = Self::default();
        a.bones.push(Bone::new("Bone", -1, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.8, 0.0)));
        a.bones.push(Bone::new("Bone.001", 0, Vec3::new(0.0, 0.8, 0.0), Vec3::new(0.0, 1.6, 0.0)));
        a.bones.push(Bone::new("Bone.002", 1, Vec3::new(0.0, 1.6, 0.0), Vec3::new(0.0, 2.3, 0.0)));
        a.active_bone = 2;
        a
    }

    /// v4.7.0: 15-bone humanoid skeleton ready for Auto-Rig skinning & animation.
    pub fn humanoid() -> Self {
        let mut a = Self::default();
        // Spine chain (0..4)
        a.bones.push(Bone::new("Hips", -1, Vec3::new(0.0, 0.90, 0.0), Vec3::new(0.0, 1.08, 0.0)));
        a.bones.push(Bone::new("Spine", 0, Vec3::new(0.0, 1.08, 0.0), Vec3::new(0.0, 1.28, 0.0)));
        a.bones.push(Bone::new("Chest", 1, Vec3::new(0.0, 1.28, 0.0), Vec3::new(0.0, 1.50, 0.0)));
        a.bones.push(Bone::new("Neck", 2, Vec3::new(0.0, 1.50, 0.0), Vec3::new(0.0, 1.62, 0.0)));
        a.bones.push(Bone::new("Head", 3, Vec3::new(0.0, 1.62, 0.0), Vec3::new(0.0, 1.85, 0.0)));
        // Left arm (5..7)
        a.bones.push(Bone::new("Shoulder.L", 2, Vec3::new(0.08, 1.46, 0.0), Vec3::new(0.22, 1.46, 0.0)));
        a.bones.push(Bone::new("UpperArm.L", 5, Vec3::new(0.22, 1.46, 0.0), Vec3::new(0.48, 1.46, 0.0)));
        a.bones.push(Bone::new("Forearm.L", 6, Vec3::new(0.48, 1.46, 0.0), Vec3::new(0.74, 1.46, 0.0)));
        // Right arm (8..10)
        a.bones.push(Bone::new("Shoulder.R", 2, Vec3::new(-0.08, 1.46, 0.0), Vec3::new(-0.22, 1.46, 0.0)));
        a.bones.push(Bone::new("UpperArm.R", 8, Vec3::new(-0.22, 1.46, 0.0), Vec3::new(-0.48, 1.46, 0.0)));
        a.bones.push(Bone::new("Forearm.R", 9, Vec3::new(-0.48, 1.46, 0.0), Vec3::new(-0.74, 1.46, 0.0)));
        // Left leg (11..12)
        a.bones.push(Bone::new("Thigh.L", 0, Vec3::new(0.11, 0.90, 0.0), Vec3::new(0.11, 0.48, 0.0)));
        a.bones.push(Bone::new("Shin.L", 11, Vec3::new(0.11, 0.48, 0.0), Vec3::new(0.11, 0.04, 0.0)));
        // Right leg (13..14)
        a.bones.push(Bone::new("Thigh.R", 0, Vec3::new(-0.11, 0.90, 0.0), Vec3::new(-0.11, 0.48, 0.0)));
        a.bones.push(Bone::new("Shin.R", 13, Vec3::new(-0.11, 0.48, 0.0), Vec3::new(-0.11, 0.04, 0.0)));
        a.active_bone = 0;
        a
    }

    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn clamp_active(&mut self) {
        if self.bones.is_empty() {
            self.active_bone = 0;
        } else if self.active_bone >= self.bones.len() {
            self.active_bone = self.bones.len() - 1;
        }
    }

    /// Evaluates procedural bone constraints (CopyLoc, CopyRot, TrackTo, LimitRot, Floor).
    pub fn apply_constraints(&mut self) {
        let len = self.bones.len();
        for c in &self.constraints {
            if c.bone >= len || c.target >= len {
                continue;
            }
            let inf = c.influence.clamp(0.0, 1.0);
            match c.kind {
                ConstraintKind::CopyLocation => {
                    let tgt = self.bones[c.target].pose_loc;
                    let cur = self.bones[c.bone].pose_loc;
                    self.bones[c.bone].pose_loc = cur.lerp(tgt, inf);
                }
                ConstraintKind::CopyRotation => {
                    let tgt = self.bones[c.target].pose_rot;
                    let cur = self.bones[c.bone].pose_rot;
                    self.bones[c.bone].pose_rot = cur.lerp(tgt, inf);
                }
                ConstraintKind::TrackTo => {
                    let dir = self.bones[c.target].head + self.bones[c.target].pose_loc
                        - (self.bones[c.bone].head + self.bones[c.bone].pose_loc);
                    if dir.length_sq() > 1e-6 {
                        let yaw = dir.x.atan2(dir.z);
                        let pitch = -dir.y.atan2((dir.x * dir.x + dir.z * dir.z).sqrt());
                        let cur = self.bones[c.bone].pose_rot;
                        self.bones[c.bone].pose_rot = cur.lerp(Vec3::new(pitch, yaw, cur.z), inf);
                    }
                }
                ConstraintKind::LimitRotation => {
                    let lim = c.limit_rad.max(0.05);
                    let r = &mut self.bones[c.bone].pose_rot;
                    r.x = r.x.clamp(-lim, lim);
                    r.y = r.y.clamp(-lim, lim);
                    r.z = r.z.clamp(-lim, lim);
                }
                ConstraintKind::Floor => {
                    if self.bones[c.bone].pose_loc.y < c.floor_y {
                        self.bones[c.bone].pose_loc.y = c.floor_y;
                    }
                }
            }
        }
        self.bump();
    }

    /// Armature-space matrices of every bone in the current pose.
    pub fn pose_matrices(&self) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = Vec::with_capacity(self.bones.len());
        for (i, b) in self.bones.iter().enumerate() {
            let rest = b.rest_matrix();
            let m = if b.parent >= 0 && (b.parent as usize) < i {
                let p = b.parent as usize;
                out[p] * inv(self.bones[p].rest_matrix()) * rest * b.pose_local()
            } else {
                rest * b.pose_local()
            };
            out.push(m);
        }
        out
    }

    /// Skin matrices (`pose * inverse(rest)`), identity in rest pose.
    pub fn skin_matrices(&self) -> Vec<Mat4> {
        self.pose_matrices()
            .into_iter()
            .zip(self.bones.iter())
            .map(|(p, b)| p * inv(b.rest_matrix()))
            .collect()
    }

    /// Posed head/tail positions in armature space.
    pub fn posed_segments(&self) -> Vec<(Vec3, Vec3)> {
        self.pose_matrices()
            .iter()
            .zip(self.bones.iter())
            .map(|(m, b)| {
                (m.transform_point(Vec3::ZERO), m.transform_point(Vec3::new(0.0, b.length(), 0.0)))
            })
            .collect()
    }

    /// Appends a child bone starting at the tail of `parent` (or at the origin for roots).
    pub fn add_bone(&mut self, parent: Option<usize>) -> Result<usize, String> {
        if self.bones.len() >= MAX_BONES {
            return Err(format!("Max {MAX_BONES} bones per armature"));
        }
        let (par, head, dir) = match parent {
            Some(p) if p < self.bones.len() => {
                let b = &self.bones[p];
                (p as i32, b.tail, (b.tail - b.head).normalized_or(Vec3::Y))
            }
            _ => (-1, Vec3::ZERO, Vec3::Y),
        };
        let len = parent.map(|p| self.bones[p.min(self.bones.len() - 1)].length() * 0.8).unwrap_or(0.8);
        let name = if self.bones.is_empty() { "Bone".to_string() } else { format!("Bone.{:03}", self.bones.len()) };
        self.bones.push(Bone::new(&name, par, head, head + dir * len.max(0.2)));
        self.active_bone = self.bones.len() - 1;
        self.bump();
        Ok(self.active_bone)
    }

    /// Removes a bone and all descendants. Returns the sorted removed indices.
    pub fn remove_bone(&mut self, idx: usize) -> Vec<usize> {
        if idx >= self.bones.len() {
            return Vec::new();
        }
        let mut dead = vec![false; self.bones.len()];
        dead[idx] = true;
        for i in 0..self.bones.len() {
            let p = self.bones[i].parent;
            if p >= 0 && dead[p as usize] {
                dead[i] = true;
            }
        }
        let mut remap = vec![-1i32; self.bones.len()];
        let mut n = 0;
        for (i, d) in dead.iter().enumerate() {
            if !*d {
                remap[i] = n;
                n += 1;
            }
        }
        let removed: Vec<usize> = dead.iter().enumerate().filter(|(_, d)| **d).map(|(i, _)| i).collect();
        let old = std::mem::take(&mut self.bones);
        for (i, mut b) in old.into_iter().enumerate() {
            if dead[i] {
                continue;
            }
            if b.parent >= 0 {
                b.parent = remap[b.parent as usize];
            }
            self.bones.push(b);
        }
        for p in &mut self.poses {
            let mut k = 0;
            p.data.retain(|_| {
                let keep = !dead[k];
                k += 1;
                keep
            });
        }
        self.active_bone = self.active_bone.min(self.bones.len().saturating_sub(1));
        self.bump();
        removed
    }

    pub fn reset_pose(&mut self) {
        for b in &mut self.bones {
            b.pose_loc = Vec3::ZERO;
            b.pose_rot = Vec3::ZERO;
            b.pose_scale = Vec3::ONE;
        }
        self.bump();
    }

    pub fn is_rest_pose(&self) -> bool {
        self.bones.iter().all(Bone::is_rest)
    }

    pub fn save_pose(&mut self, name: &str) -> usize {
        let data = self
            .bones
            .iter()
            .map(|b| {
                [
                    b.pose_loc.x, b.pose_loc.y, b.pose_loc.z,
                    b.pose_rot.x, b.pose_rot.y, b.pose_rot.z,
                    b.pose_scale.x, b.pose_scale.y, b.pose_scale.z,
                ]
            })
            .collect();
        let name = if name.trim().is_empty() { format!("Pose {}", self.poses.len() + 1) } else { name.trim().to_string() };
        self.poses.push(PoseEntry { name, data });
        self.poses.len() - 1
    }

    pub fn apply_pose(&mut self, idx: usize) -> Result<(), String> {
        let p = self.poses.get(idx).ok_or("Pose not found")?.clone();
        for (b, d) in self.bones.iter_mut().zip(p.data.iter()) {
            b.pose_loc = Vec3::new(d[0], d[1], d[2]);
            b.pose_rot = Vec3::new(d[3], d[4], d[5]);
            b.pose_scale = Vec3::new(d[6], d[7], d[8]);
        }
        self.bump();
        Ok(())
    }

    /// FABRIK chain IK. Solves `tip` (plus up to `chain_len - 1` parents) so the tip tail reaches
    /// `target` (armature space). Returns the final tip distance to the target.
    pub fn solve_ik(&mut self, tip: usize, chain_len: usize, target: Vec3) -> Result<f32, String> {
        if tip >= self.bones.len() {
            return Err("Bone not found".to_string());
        }
        let mut chain = vec![tip];
        while chain.len() < chain_len.clamp(1, 4) {
            let p = self.bones[*chain.last().unwrap()].parent;
            if p < 0 {
                break;
            }
            chain.push(p as usize);
        }
        chain.reverse(); // root -> tip
        let segs = self.posed_segments();
        let mut joints: Vec<Vec3> = chain.iter().map(|&i| segs[i].0).collect();
        joints.push(segs[*chain.last().unwrap()].1);
        let lens: Vec<f32> = (0..chain.len()).map(|i| (joints[i + 1] - joints[i]).length().max(1e-4)).collect();
        let root = joints[0];
        let total: f32 = lens.iter().sum();
        let n = joints.len();
        if (target - root).length() >= total {
            let d = (target - root).normalized();
            for i in 1..n {
                joints[i] = joints[i - 1] + d * lens[i - 1];
            }
        } else {
            for _ in 0..24 {
                joints[n - 1] = target;
                for i in (0..n - 1).rev() {
                    let d = (joints[i] - joints[i + 1]).normalized_or(Vec3::Y);
                    joints[i] = joints[i + 1] + d * lens[i];
                }
                joints[0] = root;
                for i in 1..n {
                    let d = (joints[i] - joints[i - 1]).normalized_or(Vec3::Y);
                    joints[i] = joints[i - 1] + d * lens[i - 1];
                }
                if (joints[n - 1] - target).length() < 1e-4 {
                    break;
                }
            }
        }
        // Convert joint positions to bone rotations, root first.
        for (k, &bi) in chain.iter().enumerate() {
            let mats = self.pose_matrices();
            let cur = mats[bi];
            let head = cur.transform_point(Vec3::ZERO);
            let d_cur = cur.transform_vector(Vec3::Y).normalized_or(Vec3::Y);
            let d_new = (joints[k + 1] - joints[k]).normalized_or(d_cur);
            let axis = d_cur.cross(d_new);
            let dot = d_cur.dot(d_new).clamp(-1.0, 1.0);
            if axis.length() < 1e-6 && dot > 0.0 {
                continue;
            }
            let axis_n = if axis.length() < 1e-6 { Vec3::X } else { axis.normalized() };
            let q = Quat::from_axis_angle(axis_n, dot.acos());
            let w_new = Mat4::from_translation(head) * q.to_mat4() * Mat4::from_translation(-head) * cur;
            let b = &self.bones[bi];
            let base = if b.parent >= 0 {
                let p = b.parent as usize;
                mats[p] * inv(self.bones[p].rest_matrix()) * b.rest_matrix()
            } else {
                b.rest_matrix()
            };
            let local = inv(base) * w_new;
            let (t, r, s) = local.decompose_trs();
            let b = &mut self.bones[bi];
            b.pose_loc = t;
            b.pose_rot = r.to_euler_xyz();
            b.pose_scale = s;
        }
        self.bump();
        let end = self.posed_segments()[tip].1;
        Ok((end - target).length())
    }
}

/// Per-vertex top-4 bone influences (Linear Blend Skinning data).
#[derive(Clone, Debug)]
pub struct SkinData {
    pub armature_id: u32,
    pub idx: Vec<[u8; 4]>,
    pub w: Vec<[f32; 4]>,
    pub revision: u64,
}

impl SkinData {
    pub fn empty(armature_id: u32, verts: usize) -> Self {
        Self { armature_id, idx: vec![[0; 4]; verts], w: vec![[0.0; 4]; verts], revision: 1 }
    }

    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn weight_of(&self, v: usize, bone: usize) -> f32 {
        let (Some(ix), Some(w)) = (self.idx.get(v), self.w.get(v)) else {
            return 0.0;
        };
        (0..4).filter(|&k| ix[k] as usize == bone && w[k] > 0.0).map(|k| w[k]).sum()
    }

    /// Adds `delta` to the influence of `bone` on vertex `v` (replacing the weakest slot if full).
    pub fn add_weight(&mut self, v: usize, bone: usize, delta: f32) {
        if v >= self.idx.len() || bone > 255 {
            return;
        }
        let ix = &mut self.idx[v];
        let w = &mut self.w[v];
        let slot = (0..4).find(|&k| w[k] > 0.0 && ix[k] as usize == bone).or_else(|| {
            if delta <= 0.0 {
                return None;
            }
            let k = (0..4).min_by(|&a, &b| w[a].partial_cmp(&w[b]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
            ix[k] = bone as u8;
            w[k] = 0.0;
            Some(k)
        });
        let Some(k) = slot else { return };
        w[k] = (w[k] + delta).clamp(0.0, 1.0);
        let sum: f32 = w.iter().sum();
        if sum > 1.0 {
            // Others give way to the painted bone.
            let others: f32 = (0..4).filter(|&j| j != k).map(|j| w[j]).sum();
            if others > 1e-6 {
                let scale = ((1.0 - w[k]) / others).max(0.0);
                for j in 0..4 {
                    if j != k {
                        w[j] *= scale;
                    }
                }
            }
        }
    }

    /// Normalizes so each skinned vertex sums to 1.
    pub fn normalize(&mut self) {
        for w in &mut self.w {
            let s: f32 = w.iter().sum();
            if s > 1e-6 {
                for x in w.iter_mut() {
                    *x /= s;
                }
            }
        }
        self.bump();
    }

    /// v3.8.0: Mirrors bone weights from vertices with x < 0 onto matching vertices with x > 0.
    pub fn mirror_weights_x(&mut self, verts: &[Vec3], eps: f32) -> usize {
        let n = self.idx.len().min(verts.len());
        let max_d2 = eps.max(0.01) * eps.max(0.01);
        let mut updates: Vec<(usize, [u8; 4], [f32; 4])> = Vec::new();
        for (i, &vi) in verts.iter().enumerate().take(n) {
            if vi.x <= 1e-4 {
                continue;
            }
            let target = Vec3::new(-vi.x, vi.y, vi.z);
            let mut best = None;
            let mut best_d2 = max_d2;
            for (j, &vj) in verts.iter().enumerate().take(n) {
                if vj.x >= 1e-4 {
                    continue;
                }
                let d2 = (vj - target).length_sq();
                if d2 <= best_d2 {
                    best_d2 = d2;
                    best = Some(j);
                }
            }
            if let Some(src) = best {
                updates.push((i, self.idx[src], self.w[src]));
            }
        }
        let count = updates.len();
        for (dst, idx, w) in updates {
            self.idx[dst] = idx;
            self.w[dst] = w;
        }
        if count > 0 {
            self.normalize();
        }
        count
    }

    pub fn heat_colors(&self, bone: usize) -> Vec<[f32; 3]> {
        (0..self.idx.len()).map(|v| heat_color(self.weight_of(v, bone))).collect()
    }
}

/// Blender-style weight heat map: blue → cyan → green → yellow → red.
pub fn heat_color(w: f32) -> [f32; 3] {
    let w = w.clamp(0.0, 1.0);
    let stops: [(f32, [f32; 3]); 5] = [
        (0.0, [0.0, 0.0, 1.0]),
        (0.25, [0.0, 1.0, 1.0]),
        (0.5, [0.0, 1.0, 0.0]),
        (0.75, [1.0, 1.0, 0.0]),
        (1.0, [1.0, 0.0, 0.0]),
    ];
    for i in 0..4 {
        let (a, ca) = stops[i];
        let (b, cb) = stops[i + 1];
        if w <= b {
            let t = (w - a) / (b - a);
            return [ca[0] + (cb[0] - ca[0]) * t, ca[1] + (cb[1] - ca[1]) * t, ca[2] + (cb[2] - ca[2]) * t];
        }
    }
    [1.0, 0.0, 0.0]
}

fn dist_point_segment(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 1e-12 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).length()
}

/// Automatic weights (heat-lite): inverse-distance falloff to the 4 nearest bone segments.
/// `verts` are in armature space and bones are taken in their rest position.
pub fn auto_weights(verts: &[Vec3], arm: &ArmatureData, armature_id: u32) -> SkinData {
    let mut skin = SkinData::empty(armature_id, verts.len());
    if arm.bones.is_empty() {
        return skin;
    }
    for (vi, &p) in verts.iter().enumerate() {
        let mut d: Vec<(usize, f32)> = arm
            .bones
            .iter()
            .enumerate()
            .map(|(i, b)| (i, dist_point_segment(p, b.head, b.tail)))
            .collect();
        d.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let dmin = d[0].1 + 0.02;
        let mut ws = [0.0f32; 4];
        let mut ids = [0u8; 4];
        let mut sum = 0.0;
        for k in 0..d.len().min(4) {
            let r = dmin / (d[k].1 + 0.02);
            let w = r.powi(4);
            if w < 0.02 && k > 0 {
                continue;
            }
            ids[k] = d[k].0 as u8;
            ws[k] = w;
            sum += w;
        }
        if sum > 0.0 {
            for w in &mut ws {
                *w /= sum;
            }
        }
        skin.idx[vi] = ids;
        skin.w[vi] = ws;
    }
    skin
}

/// CPU reference of the GPU Linear Blend Skinning (used by tests and glTF-free validation).
pub fn skin_point(p: Vec3, idx: [u8; 4], w: [f32; 4], mats: &[Mat4]) -> Vec3 {
    let sum: f32 = w.iter().sum();
    let mut out = Vec3::ZERO;
    for k in 0..4 {
        if w[k] > 0.0 {
            if let Some(m) = mats.get(idx[k] as usize) {
                out += m.transform_point(p) * w[k];
            }
        }
    }
    if sum < 1.0 {
        out += p * (1.0 - sum);
    } else if sum > 1.0 {
        out = out * (1.0 / sum);
    }
    out
}
