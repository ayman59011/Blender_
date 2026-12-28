//! Organic Sculpting Engine (Phase 6 v0.7).
//! Pure Rust, zero external crates.
//! Includes 12 brushes, X/Y/Z + Radial symmetry, Stylus pressure & tilt modulation,
//! memory-efficient Delta Undo/Redo, Vertex Masking, Face Sets, and lightweight local Dyntopo.

use crate::bvh::Bvh;
use crate::math::{Quat, Vec3, PI};
use crate::mesh::{Mesh, Vertex};
use std::collections::HashMap;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SculptBrush {
    Draw = 0,
    ClayStrips = 1,
    Grab = 2,
    SnakeHook = 3,
    Smooth = 4,
    Inflate = 5,
    Pinch = 6,
    Flatten = 7,
    Crease = 8,
    Scrape = 9,
    Mask = 10,
    FaceSet = 11,
}

impl SculptBrush {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Draw,
            1 => Self::ClayStrips,
            2 => Self::Grab,
            3 => Self::SnakeHook,
            4 => Self::Smooth,
            5 => Self::Inflate,
            6 => Self::Pinch,
            7 => Self::Flatten,
            8 => Self::Crease,
            9 => Self::Scrape,
            10 => Self::Mask,
            11 => Self::FaceSet,
            _ => Self::Draw,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Draw => "Draw",
            Self::ClayStrips => "Clay",
            Self::Grab => "Grab",
            Self::SnakeHook => "SnakeHook",
            Self::Smooth => "Smooth",
            Self::Inflate => "Inflate",
            Self::Pinch => "Pinch",
            Self::Flatten => "Flatten",
            Self::Crease => "Crease",
            Self::Scrape => "Scrape",
            Self::Mask => "Mask",
            Self::FaceSet => "FaceSet",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SculptSettings {
    pub brush: SculptBrush,
    pub radius: f32,
    pub strength: f32,
    pub invert: bool,
    pub sym_x: bool,
    pub sym_y: bool,
    pub sym_z: bool,
    pub radial_sym: u8,
    pub dyntopo: bool,
    pub use_pressure: bool,
    pub palm_reject: bool,
    pub remesh_res: i32,
    pub active_face_set: u16,
}

impl Default for SculptSettings {
    fn default() -> Self {
        Self {
            brush: SculptBrush::Draw,
            radius: 0.65,
            strength: 0.45,
            invert: false,
            sym_x: true,
            sym_y: false,
            sym_z: false,
            radial_sym: 1,
            dyntopo: false,
            use_pressure: true,
            palm_reject: true,
            remesh_res: 20,
            active_face_set: 1,
        }
    }
}

/// Compact per-stroke Delta Undo record: stores ONLY vertices touched during the stroke!
#[derive(Clone, Debug)]
pub struct SculptDelta {
    pub object_id: u32,
    /// `(vertex_idx, old_pos, new_pos)`
    pub pos_deltas: Vec<(u32, Vec3, Vec3)>,
    /// `(vertex_idx, old_mask, new_mask)`
    pub mask_deltas: Vec<(u32, f32, f32)>,
    /// `(tri_idx, old_set, new_set)`
    pub face_set_deltas: Vec<(usize, u16, u16)>,
}

/// Active stroke accumulator (merges multiple move samples into one Delta Undo entry).
#[derive(Clone, Debug)]
pub struct ActiveStroke {
    pub object_id: u32,
    pub start_hit_local: Vec3,
    pub last_hit_local: Vec3,
    pub grab_initial: Vec<(u32, Vec3, f32)>, // (vid, start_pos, falloff_weight)
    pub orig_pos: HashMap<u32, Vec3>,
    pub orig_mask: HashMap<u32, f32>,
    pub orig_face_sets: HashMap<usize, u16>,
}

/// Sculpt runtime state stored on `Engine` while sculpting an object.
#[derive(Clone, Debug, Default)]
pub struct SculptSession {
    pub object_id: Option<u32>,
    pub mask: Vec<f32>,
    pub face_sets: Vec<u16>,
    pub hover_hit_world: Option<Vec3>,
    pub hover_normal_world: Option<Vec3>,
    pub active_stroke: Option<ActiveStroke>,
    pub undo_deltas: Vec<SculptDelta>,
    pub redo_deltas: Vec<SculptDelta>,
}

impl SculptSession {
    pub fn ensure_buffers(&mut self, vert_count: usize, tri_count: usize) {
        if self.mask.len() != vert_count {
            self.mask.resize(vert_count, 0.0);
        }
        if self.face_sets.len() != tri_count {
            self.face_sets.resize(tri_count, 0);
        }
    }

    pub fn clear_mask(&mut self) {
        for m in &mut self.mask {
            *m = 0.0;
        }
    }

    pub fn invert_mask(&mut self) {
        for m in &mut self.mask {
            *m = (1.0 - *m).clamp(0.0, 1.0);
        }
    }

    pub fn smooth_mask(&mut self, mesh: &Mesh) {
        if self.mask.len() != mesh.vertices.len() {
            return;
        }
        let n = self.mask.len();
        let mut sum = vec![0.0f32; n];
        let mut cnt = vec![0u32; n];
        for tri in mesh.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            sum[a] += self.mask[b] + self.mask[c];
            cnt[a] += 2;
            sum[b] += self.mask[a] + self.mask[c];
            cnt[b] += 2;
            sum[c] += self.mask[a] + self.mask[b];
            cnt[c] += 2;
        }
        for i in 0..n {
            if cnt[i] > 0 {
                self.mask[i] = self.mask[i] * 0.5 + (sum[i] / cnt[i] as f32) * 0.5;
            }
        }
    }

    pub fn push_finished_stroke(&mut self, mesh: &Mesh) {
        let Some(stroke) = self.active_stroke.take() else {
            return;
        };
        let mut pos_deltas = Vec::with_capacity(stroke.orig_pos.len());
        for (vi, old_p) in stroke.orig_pos {
            if let Some(v) = mesh.vertices.get(vi as usize) {
                let np = v.position();
                if (np - old_p).length_sq() > 1e-10 {
                    pos_deltas.push((vi, old_p, np));
                }
            }
        }
        let mut mask_deltas = Vec::with_capacity(stroke.orig_mask.len());
        for (vi, old_m) in stroke.orig_mask {
            if let Some(&nm) = self.mask.get(vi as usize) {
                if (nm - old_m).abs() > 1e-5 {
                    mask_deltas.push((vi, old_m, nm));
                }
            }
        }
        let mut face_set_deltas = Vec::with_capacity(stroke.orig_face_sets.len());
        for (ti, old_s) in stroke.orig_face_sets {
            if let Some(&ns) = self.face_sets.get(ti) {
                if ns != old_s {
                    face_set_deltas.push((ti, old_s, ns));
                }
            }
        }
        if !pos_deltas.is_empty() || !mask_deltas.is_empty() || !face_set_deltas.is_empty() {
            self.undo_deltas.push(SculptDelta {
                object_id: stroke.object_id,
                pos_deltas,
                mask_deltas,
                face_set_deltas,
            });
            if self.undo_deltas.len() > 64 {
                self.undo_deltas.remove(0);
            }
            self.redo_deltas.clear();
        }
    }

    pub fn undo_delta(&mut self, mesh: &mut Mesh) -> bool {
        let Some(delta) = self.undo_deltas.pop() else {
            return false;
        };
        for &(vi, old_p, _) in &delta.pos_deltas {
            if let Some(v) = mesh.vertices.get_mut(vi as usize) {
                v.pos = old_p.to_array();
            }
        }
        for &(vi, old_m, _) in &delta.mask_deltas {
            if let Some(m) = self.mask.get_mut(vi as usize) {
                *m = old_m;
            }
        }
        for &(ti, old_s, _) in &delta.face_set_deltas {
            if let Some(fs) = self.face_sets.get_mut(ti) {
                *fs = old_s;
            }
        }
        mesh.recompute_normals();
        self.redo_deltas.push(delta);
        true
    }

    pub fn redo_delta(&mut self, mesh: &mut Mesh) -> bool {
        let Some(delta) = self.redo_deltas.pop() else {
            return false;
        };
        for &(vi, _, new_p) in &delta.pos_deltas {
            if let Some(v) = mesh.vertices.get_mut(vi as usize) {
                v.pos = new_p.to_array();
            }
        }
        for &(vi, _, new_m) in &delta.mask_deltas {
            if let Some(m) = self.mask.get_mut(vi as usize) {
                *m = new_m;
            }
        }
        for &(ti, _, new_s) in &delta.face_set_deltas {
            if let Some(fs) = self.face_sets.get_mut(ti) {
                *fs = new_s;
            }
        }
        mesh.recompute_normals();
        self.undo_deltas.push(delta);
        true
    }
}

/// Generates mirrored & radial symmetry hit points + normals for a single brush dab.
pub fn symmetry_dabs(center: Vec3, normal: Vec3, cfg: &SculptSettings) -> Vec<(Vec3, Vec3)> {
    let mut base = vec![(center, normal)];
    if cfg.sym_x {
        let more: Vec<_> = base
            .iter()
            .map(|&(p, n)| (Vec3::new(-p.x, p.y, p.z), Vec3::new(-n.x, n.y, n.z)))
            .collect();
        base.extend(more);
    }
    if cfg.sym_y {
        let more: Vec<_> = base
            .iter()
            .map(|&(p, n)| (Vec3::new(p.x, -p.y, p.z), Vec3::new(n.x, -n.y, n.z)))
            .collect();
        base.extend(more);
    }
    if cfg.sym_z {
        let more: Vec<_> = base
            .iter()
            .map(|&(p, n)| (Vec3::new(p.x, p.y, -p.z), Vec3::new(n.x, n.y, -n.z)))
            .collect();
        base.extend(more);
    }
    let rad = cfg.radial_sym.clamp(1, 12);
    if rad > 1 {
        let orig = base.clone();
        for k in 1..rad {
            let ang = (k as f32 / rad as f32) * 2.0 * PI;
            let q = Quat::from_axis_angle(Vec3::Y, ang);
            for &(p, n) in &orig {
                base.push((q.rotate_vec(p), q.rotate_vec(n)));
            }
        }
    }
    base
}

#[inline]
fn brush_falloff(dist_norm: f32) -> f32 {
    let u = (1.0 - dist_norm).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Applies one brush dab to `mesh` using `bvh` for fast vertex lookup and records Delta Undo info.
pub fn apply_brush_dab(
    mesh: &mut Mesh,
    bvh: &mut Bvh,
    session: &mut SculptSession,
    hit_local: Vec3,
    hit_normal: Vec3,
    delta_local: Vec3,
    pressure: f32,
    tilt: f32,
    cfg: &SculptSettings,
    is_first_dab: bool,
) -> usize {
    session.ensure_buffers(mesh.vertices.len(), mesh.tri_count());
    let eff_pressure = if cfg.use_pressure {
        pressure.clamp(0.1, 1.0)
    } else {
        1.0
    };
    let sign = if cfg.invert { -1.0 } else { 1.0 };
    // Subtle tilt modulation gives wider flatter clay strokes at oblique stylus angles
    let tilt_factor = 1.0 + tilt.clamp(0.0, 1.2) * 0.25;
    let radius = (cfg.radius * tilt_factor).max(0.05);
    let strength = cfg.strength.clamp(0.02, 1.0) * eff_pressure;
    let dabs = symmetry_dabs(hit_local, hit_normal.normalized_or(Vec3::Y), cfg);

    let mut verts_buf = Vec::new();
    let mut touched = 0usize;

    // Initialize Grab / SnakeHook start vertices once on stroke begin
    if is_first_dab && matches!(cfg.brush, SculptBrush::Grab | SculptBrush::SnakeHook) {
        let mut init_list = Vec::new();
        for &(dc, _) in &dabs {
            bvh.query_sphere(mesh, dc, radius, &mut verts_buf);
            for &vi in &verts_buf {
                let p = mesh.vertices[vi as usize].position();
                let d = (p - dc).length() / radius;
                if d < 1.0 {
                    let mask_w = 1.0 - session.mask[vi as usize];
                    let w = brush_falloff(d) * mask_w * strength;
                    if w > 1e-4 {
                        init_list.push((vi, p, w));
                    }
                }
            }
        }
        if let Some(ref mut stroke) = session.active_stroke {
            stroke.grab_initial = init_list;
        }
    }

    if matches!(cfg.brush, SculptBrush::Grab | SculptBrush::SnakeHook) {
        let move_vec = if cfg.brush == SculptBrush::SnakeHook {
            delta_local + hit_normal.normalized_or(Vec3::Y) * (delta_local.length() * 0.25 * sign)
        } else {
            delta_local
        };
        let list = session
            .active_stroke
            .as_ref()
            .map(|s| s.grab_initial.clone())
            .unwrap_or_default();
        for (vi, start_p, w) in list {
            if let Some(v) = mesh.vertices.get_mut(vi as usize) {
                if let Some(ref mut stroke) = session.active_stroke {
                    stroke.orig_pos.entry(vi).or_insert(start_p);
                }
                let next = if cfg.brush == SculptBrush::SnakeHook {
                    v.position() + move_vec * w
                } else {
                    start_p + move_vec * w
                };
                v.pos = next.to_array();
                touched += 1;
            }
        }
        if touched > 0 {
            mesh.compute_smooth_normals();
            mesh.bump_revision();
            bvh.refit(mesh);
        }
        return touched;
    }

    for (dc, dn) in dabs {
        bvh.query_sphere(mesh, dc, radius, &mut verts_buf);
        if verts_buf.is_empty() {
            continue;
        }

        // Precompute average plane / neighbor positions for Flatten, Scrape, Smooth
        let mut avg_pos = Vec3::ZERO;
        let mut avg_norm = Vec3::ZERO;
        if matches!(cfg.brush, SculptBrush::Flatten | SculptBrush::Scrape | SculptBrush::Smooth) {
            let mut cnt = 0.0f32;
            for &vi in &verts_buf {
                let v = &mesh.vertices[vi as usize];
                avg_pos += v.position();
                avg_norm += v.norm();
                cnt += 1.0;
            }
            if cnt > 0.0 {
                avg_pos *= 1.0 / cnt;
                avg_norm = avg_norm.normalized_or(dn);
            }
        }

        for &vi in &verts_buf {
            let cur_p = mesh.vertices[vi as usize].position();
            let cur_n = mesh.vertices[vi as usize].norm().normalized_or(dn);
            let dist_n = (cur_p - dc).length() / radius;
            if dist_n >= 1.0 {
                continue;
            }
            let fw = brush_falloff(dist_n);
            let mask_val = session.mask[vi as usize];

            if cfg.brush == SculptBrush::Mask {
                if let Some(ref mut stroke) = session.active_stroke {
                    stroke.orig_mask.entry(vi).or_insert(mask_val);
                }
                let next_m = (mask_val + sign * fw * strength * 0.45).clamp(0.0, 1.0);
                session.mask[vi as usize] = next_m;
                touched += 1;
                continue;
            }

            if cfg.brush == SculptBrush::FaceSet {
                continue; // handled per-triangle below
            }

            let unmasked = 1.0 - mask_val;
            if unmasked <= 1e-4 {
                continue;
            }
            let w = fw * strength * unmasked;
            let disp = match cfg.brush {
                SculptBrush::Draw => dn * (sign * w * radius * 0.16),
                SculptBrush::ClayStrips => {
                    let ridge = 1.0 - (dist_n * 0.85).powi(2);
                    dn * (sign * w * ridge * radius * 0.14)
                }
                SculptBrush::Inflate => cur_n * (sign * w * radius * 0.14),
                SculptBrush::Pinch => (dc - cur_p) * (sign * w * 0.25),
                SculptBrush::Crease => {
                    let pinch = (dc - cur_p) * (w * 0.22);
                    let push = -dn * (sign * w * fw * radius * 0.18);
                    pinch + push
                }
                SculptBrush::Flatten => {
                    let plane_d = (cur_p - avg_pos).dot(avg_norm);
                    -avg_norm * (plane_d * w * 0.55)
                }
                SculptBrush::Scrape => {
                    let plane_d = (cur_p - avg_pos).dot(avg_norm);
                    if (sign > 0.0 && plane_d > 0.0) || (sign < 0.0 && plane_d < 0.0) {
                        -avg_norm * (plane_d * w * 0.65)
                    } else {
                        Vec3::ZERO
                    }
                }
                SculptBrush::Smooth => (avg_pos - cur_p) * (w * 0.22),
                _ => Vec3::ZERO,
            };

            if disp.length_sq() > 1e-10 {
                if let Some(ref mut stroke) = session.active_stroke {
                    stroke.orig_pos.entry(vi).or_insert(cur_p);
                }
                mesh.vertices[vi as usize].pos = (cur_p + disp).to_array();
                touched += 1;
            }
        }

        // Face Set painting on overlapping triangles
        if cfg.brush == SculptBrush::FaceSet {
            let r_sq = radius * radius;
            let fsid = if cfg.invert { 0 } else { cfg.active_face_set.max(1) };
            for ti in 0..mesh.tri_count() {
                let b = ti * 3;
                let c = (mesh.vertices[mesh.indices[b] as usize].position()
                    + mesh.vertices[mesh.indices[b + 1] as usize].position()
                    + mesh.vertices[mesh.indices[b + 2] as usize].position())
                    * (1.0 / 3.0);
                if (c - dc).length_sq() <= r_sq {
                    if let Some(ref mut stroke) = session.active_stroke {
                        stroke.orig_face_sets.entry(ti).or_insert(session.face_sets[ti]);
                    }
                    session.face_sets[ti] = fsid;
                    touched += 1;
                }
            }
        }
    }

    // Optional lightweight Dyntopo: split oversized triangles under brush (capped for mobile safety)
    if cfg.dyntopo && touched > 0 && mesh.tri_count() < 28_000 {
        let split_edge_sq = (radius * 0.55).powi(2);
        let mut new_indices = Vec::with_capacity(mesh.indices.len() + 64);
        let mut did_split = false;
        for tri in mesh.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0], tri[1], tri[2]);
            let p0 = mesh.vertices[i0 as usize].position();
            let p1 = mesh.vertices[i1 as usize].position();
            let p2 = mesh.vertices[i2 as usize].position();
            let c = (p0 + p1 + p2) * (1.0 / 3.0);
            let e01 = (p1 - p0).length_sq();
            let e12 = (p2 - p1).length_sq();
            let e20 = (p0 - p2).length_sq();
            let max_e = e01.max(e12).max(e20);
            if (c - hit_local).length_sq() <= radius * radius && max_e > split_edge_sq {
                let (a, b, opp) = if e01 >= e12 && e01 >= e20 {
                    (i0, i1, i2)
                } else if e12 >= e20 {
                    (i1, i2, i0)
                } else {
                    (i2, i0, i1)
                };
                let va = mesh.vertices[a as usize];
                let vb = mesh.vertices[b as usize];
                let mid = Vertex::new(
                    (va.position() + vb.position()) * 0.5,
                    (va.norm() + vb.norm()).normalized_or(hit_normal),
                    crate::math::Vec2::new((va.uv[0] + vb.uv[0]) * 0.5, (va.uv[1] + vb.uv[1]) * 0.5),
                );
                let mid_id = mesh.vertices.len() as u32;
                mesh.vertices.push(mid);
                session.mask.push((session.mask[a as usize] + session.mask[b as usize]) * 0.5);
                new_indices.extend_from_slice(&[a, mid_id, opp, mid_id, b, opp]);
                did_split = true;
            } else {
                new_indices.extend_from_slice(&[i0, i1, i2]);
            }
        }
        if did_split {
            mesh.indices = new_indices;
            mesh.rebuild_wire_indices();
            session.face_sets.resize(mesh.tri_count(), 0);
            *bvh = Bvh::build(mesh);
        }
    }

    if touched > 0 {
        if !matches!(cfg.brush, SculptBrush::Mask | SculptBrush::FaceSet) {
            mesh.compute_smooth_normals();
            bvh.refit(mesh);
        }
        mesh.bump_revision();
    }
    touched
}
