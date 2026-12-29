//! Non-destructive Modifier Stack (Phase 5 v0.6).
//! Pure Rust, zero external crates.
//! Supports: Mirror, Subdivision Surface (Catmull-Clark & Simple), Solidify,
//! Array (Linear & Radial), Bevel, Decimate (Quadric Error Metrics),
//! Displace (3D FBM Noise), Simple Deform (Twist/Bend/Taper/Stretch),
//! Remesh (Voxel Surface Nets & Smooth), Triangulate, and Weighted Normal.

use crate::bmesh::BMesh;
use crate::math::{Mat4, Quat, Vec2, Vec3, EPS, PI};
use crate::mesh::{Mesh, Vertex};
use std::collections::{HashMap, HashSet};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ModifierKind {
    Mirror = 0,
    Subsurf = 1,
    Solidify = 2,
    Array = 3,
    Bevel = 4,
    Decimate = 5,
    Displace = 6,
    SimpleDeform = 7,
    Remesh = 8,
    Triangulate = 9,
    WeightedNormal = 10,
    Wave = 11,
    Spherify = 12,
}

impl ModifierKind {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Mirror,
            1 => Self::Subsurf,
            2 => Self::Solidify,
            3 => Self::Array,
            4 => Self::Bevel,
            5 => Self::Decimate,
            6 => Self::Displace,
            7 => Self::SimpleDeform,
            8 => Self::Remesh,
            9 => Self::Triangulate,
            10 => Self::WeightedNormal,
            11 => Self::Wave,
            12 => Self::Spherify,
            _ => Self::Mirror,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Mirror => "Mirror",
            Self::Subsurf => "Subsurf",
            Self::Solidify => "Solidify",
            Self::Array => "Array",
            Self::Bevel => "Bevel",
            Self::Decimate => "Decimate",
            Self::Displace => "Displace",
            Self::SimpleDeform => "Deform",
            Self::Remesh => "Remesh",
            Self::Triangulate => "Triangulate",
            Self::WeightedNormal => "WeightedNorm",
            Self::Wave => "Wave",
            Self::Spherify => "Spherify",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Modifier {
    pub id: u32,
    pub kind: ModifierKind,
    pub enabled: bool,
    /// Primary float parameter (thickness, width, ratio, strength, angle, merge threshold).
    pub param1: f32,
    /// Secondary float parameter (offset, scale, radius).
    pub param2: f32,
    /// Primary integer parameter (levels, count, segments, resolution, seed).
    pub count: i32,
    /// Sub-mode (e.g., Subsurf: 0=Catmull-Clark 1=Simple; Array: 0=Linear 1=Radial;
    /// Deform: 0=Twist 1=Bend 2=Taper 3=Stretch; Remesh: 0=Voxel 1=Smooth).
    pub sub_mode: i32,
    /// Axis flags bitmask (bit0=X, bit1=Y, bit2=Z, bit3=Clipping).
    pub flags: u8,
}

impl Modifier {
    pub fn default_of(id: u32, kind: ModifierKind) -> Self {
        match kind {
            ModifierKind::Mirror => Self {
                id,
                kind,
                enabled: true,
                param1: 0.01, // merge threshold
                param2: 0.0,
                count: 1,
                sub_mode: 0,
                flags: 0b0000_1001, // X axis + Clipping
            },
            ModifierKind::Subsurf => Self {
                id,
                kind,
                enabled: true,
                param1: 0.0,
                param2: 0.0,
                count: 1,    // levels 1..3
                sub_mode: 0, // 0 = Catmull-Clark, 1 = Simple
                flags: 0,
            },
            ModifierKind::Solidify => Self {
                id,
                kind,
                enabled: true,
                param1: 0.14, // thickness
                param2: -1.0, // offset (-1 inward, 0 centered, +1 outward)
                count: 1,
                sub_mode: 0,
                flags: 0,
            },
            ModifierKind::Array => Self {
                id,
                kind,
                enabled: true,
                param1: 2.2, // linear spacing or radial radius
                param2: 0.0,
                count: 3,    // copies 2..16
                sub_mode: 0, // 0 = Linear, 1 = Radial
                flags: 0b0001, // X axis (or Y for radial)
            },
            ModifierKind::Bevel => Self {
                id,
                kind,
                enabled: true,
                param1: 0.12, // width
                param2: 30.0, // angle threshold deg
                count: 2,     // segments 1..4
                sub_mode: 0,
                flags: 0,
            },
            ModifierKind::Decimate => Self {
                id,
                kind,
                enabled: true,
                param1: 0.5, // target ratio 0.1..1.0
                param2: 0.0,
                count: 0,
                sub_mode: 0,
                flags: 0,
            },
            ModifierKind::Displace => Self {
                id,
                kind,
                enabled: true,
                param1: 0.18, // strength
                param2: 1.8,  // frequency scale
                count: 42,    // noise seed
                sub_mode: 0,
                flags: 0,
            },
            ModifierKind::SimpleDeform => Self {
                id,
                kind,
                enabled: true,
                param1: 45.0, // angle deg (Twist/Bend) or factor*45 (Taper/Stretch)
                param2: 0.0,
                count: 0,
                sub_mode: 0, // 0=Twist, 1=Bend, 2=Taper, 3=Stretch
                flags: 0b0010, // Y axis
            },
            ModifierKind::Remesh => Self {
                id,
                kind,
                enabled: true,
                param1: 0.0,
                param2: 0.5,
                count: 16,   // voxel resolution 8..32
                sub_mode: 0, // 0 = Voxel, 1 = Smooth
                flags: 0,
            },
            ModifierKind::Triangulate => Self {
                id,
                kind,
                enabled: true,
                param1: 0.0,
                param2: 0.0,
                count: 0,
                sub_mode: 0,
                flags: 0,
            },
            ModifierKind::WeightedNormal => Self {
                id,
                kind,
                enabled: true,
                param1: 1.0,
                param2: 0.0,
                count: 0,
                sub_mode: 0,
                flags: 0,
            },
            ModifierKind::Wave => Self {
                id,
                kind,
                enabled: true,
                param1: 0.25, // amplitude
                param2: 2.2,  // frequency
                count: 0,
                sub_mode: 0,
                flags: 0,
            },
            ModifierKind::Spherify => Self {
                id,
                kind,
                enabled: true,
                param1: 0.85, // factor
                param2: 1.2,  // target radius
                count: 0,
                sub_mode: 0,
                flags: 0,
            },
        }
    }

    pub fn summary(&self) -> String {
        match self.kind {
            ModifierKind::Mirror => {
                let mut ax = String::new();
                if self.flags & 1 != 0 { ax.push('X'); }
                if self.flags & 2 != 0 { ax.push('Y'); }
                if self.flags & 4 != 0 { ax.push('Z'); }
                if ax.is_empty() { ax.push('-'); }
                format!("{ax}{}", if self.flags & 8 != 0 { " Clip" } else { "" })
            }
            ModifierKind::Subsurf => format!(
                "{} L{}",
                if self.sub_mode == 0 { "CC" } else { "Simple" },
                self.count.clamp(1, 3)
            ),
            ModifierKind::Solidify => format!("t={:.2}", self.param1),
            ModifierKind::Array => format!(
                "{} x{} ({:.1})",
                if self.sub_mode == 0 { "Lin" } else { "Rad" },
                self.count.clamp(2, 16),
                self.param1
            ),
            ModifierKind::Bevel => format!("w={:.2} s={}", self.param1, self.count.clamp(1, 4)),
            ModifierKind::Decimate => format!("{:.0}%", self.param1.clamp(0.1, 1.0) * 100.0),
            ModifierKind::Displace => format!("s={:.2} f={:.1}", self.param1, self.param2),
            ModifierKind::SimpleDeform => {
                let m = match self.sub_mode {
                    1 => "Bend",
                    2 => "Taper",
                    3 => "Stretch",
                    _ => "Twist",
                };
                format!("{m} {:.0}°", self.param1)
            }
            ModifierKind::Remesh => format!(
                "{} r={}",
                if self.sub_mode == 0 { "Voxel" } else { "Smooth" },
                self.count.clamp(8, 36)
            ),
            ModifierKind::Triangulate => "Tris".to_string(),
            ModifierKind::WeightedNormal => "Area×Ang".to_string(),
            ModifierKind::Wave => format!("a={:.2} f={:.1}", self.param1, self.param2),
            ModifierKind::Spherify => format!("{:.0}% r={:.1}", self.param1 * 100.0, self.param2),
        }
    }
}

/// Evaluates the full stack of enabled modifiers non-destructively over `base`.
pub fn evaluate_stack(base: &Mesh, stack: &[Modifier]) -> Mesh {
    if stack.iter().all(|m| !m.enabled) {
        return base.clone();
    }
    let mut cur = base.clone();
    for m in stack {
        if !m.enabled {
            continue;
        }
        cur = apply_modifier(&cur, m);
    }
    cur.revision = base.revision.wrapping_add(1).max(1);
    cur
}

pub fn apply_modifier(mesh: &Mesh, m: &Modifier) -> Mesh {
    if mesh.vertices.is_empty() || mesh.indices.len() < 3 {
        return mesh.clone();
    }
    let mut out = match m.kind {
        ModifierKind::Mirror => apply_mirror(mesh, m.flags, m.param1),
        ModifierKind::Subsurf => apply_subsurf(mesh, m.count.clamp(1, 3) as usize, m.sub_mode == 0),
        ModifierKind::Solidify => apply_solidify(mesh, m.param1, m.param2),
        ModifierKind::Array => apply_array(mesh, m.count.clamp(2, 16) as usize, m.sub_mode, m.param1, m.flags),
        ModifierKind::Bevel => apply_bevel(mesh, m.param1, m.count.clamp(1, 4) as usize, m.param2),
        ModifierKind::Decimate => apply_decimate_qem(mesh, m.param1.clamp(0.1, 1.0)),
        ModifierKind::Displace => apply_displace(mesh, m.param1, m.param2.max(0.1), m.count as u32),
        ModifierKind::SimpleDeform => apply_simple_deform(mesh, m.sub_mode, m.param1, m.flags),
        ModifierKind::Remesh => {
            if m.sub_mode == 1 {
                apply_smooth_remesh(mesh, 4)
            } else {
                voxel_remesh(mesh, m.count.clamp(8, 36) as usize)
            }
        }
        ModifierKind::Triangulate => apply_triangulate(mesh),
        ModifierKind::WeightedNormal => apply_weighted_normals(mesh),
        ModifierKind::Wave => apply_wave(mesh, m.param1, m.param2),
        ModifierKind::Spherify => apply_spherify(mesh, m.param1, m.param2),
    };
    out.smooth_shaded = mesh.smooth_shaded;
    if m.kind != ModifierKind::WeightedNormal {
        if out.smooth_shaded {
            out.compute_smooth_normals();
        } else {
            out.compute_flat_normals();
        }
    }
    out.rebuild_wire_indices();
    out.compute_outline_normals();
    out
}

fn apply_wave(mesh: &Mesh, amp: f32, freq: f32) -> Mesh {
    let mut out = mesh.clone();
    let f = freq.max(0.1);
    for v in &mut out.vertices {
        let r = (v.pos[0] * v.pos[0] + v.pos[2] * v.pos[2]).sqrt();
        v.pos[1] += (r * f).sin() * amp;
    }
    out
}

fn apply_spherify(mesh: &Mesh, factor: f32, radius: f32) -> Mesh {
    let mut out = mesh.clone();
    let t = factor.clamp(0.0, 1.0);
    let r = radius.max(0.05);
    for v in &mut out.vertices {
        let p = Vec3::new(v.pos[0], v.pos[1], v.pos[2]);
        let dir = p.normalized_or(Vec3::Y);
        let sp = dir * r;
        let res = p.lerp(sp, t);
        v.pos = res.to_array();
    }
    out
}

// --- 1. Mirror ---
fn apply_mirror(mesh: &Mesh, flags: u8, merge_eps: f32) -> Mesh {
    let mut verts = mesh.vertices.clone();
    let mut indices = mesh.indices.clone();
    let clip = (flags & 8) != 0;
    let eps = merge_eps.clamp(0.0001, 0.25);

    let axes = [
        (flags & 1 != 0, 0usize),
        (flags & 2 != 0, 1usize),
        (flags & 4 != 0, 2usize),
    ];
    for (enabled, ax) in axes {
        if !enabled {
            continue;
        }
        if clip {
            for v in &mut verts {
                if v.pos[ax].abs() < eps {
                    v.pos[ax] = 0.0;
                }
            }
        }
        let base_v = verts.len() as u32;
        let base_i = indices.len();
        for i in 0..verts.len() {
            let mut mv = verts[i];
            mv.pos[ax] = -mv.pos[ax];
            mv.normal[ax] = -mv.normal[ax];
            mv.outline_normal[ax] = -mv.outline_normal[ax];
            verts.push(mv);
        }
        for t in (0..base_i).step_by(3) {
            let a = indices[t] + base_v;
            let b = indices[t + 1] + base_v;
            let c = indices[t + 2] + base_v;
            // Flip winding for negative scale mirror
            indices.extend_from_slice(&[a, c, b]);
        }
    }
    let mut out = Mesh {
        vertices: verts,
        indices,
        wire_indices: Vec::new(),
        smooth_shaded: mesh.smooth_shaded,
        revision: mesh.revision + 1,
    };
    if merge_eps > 1e-4 {
        out.weld_positions(eps);
    }
    out
}

// --- 2. Subdivision Surface (Catmull-Clark & Simple) ---
const MAX_SUBSURF_VERTS: usize = 60_000;

fn apply_subsurf(mesh: &Mesh, levels: usize, catmull_clark: bool) -> Mesh {
    let mut bm = BMesh::from_mesh(mesh);
    bm.smooth_shaded = mesh.smooth_shaded;

    for _ in 0..levels {
        if bm.verts.len() * 4 > MAX_SUBSURF_VERTS || bm.faces.len() * 4 > MAX_SUBSURF_VERTS {
            break;
        }
        let orig_v = bm.verts.len();
        let orig_f = bm.faces.len();
        if orig_f == 0 {
            break;
        }

        // 1. Face points
        let mut face_pts: Vec<u32> = Vec::with_capacity(orig_f);
        let mut face_pos_cache: Vec<Vec3> = Vec::with_capacity(orig_f);
        for fi in 0..orig_f {
            let fv = &bm.faces[fi].verts;
            let n = fv.len().max(1) as f32;
            let mut p = Vec3::ZERO;
            let mut uv = Vec2::ZERO;
            for &vi in fv {
                p += bm.verts[vi as usize].pos;
                uv = uv + bm.verts[vi as usize].uv;
            }
            p *= 1.0 / n;
            uv = uv * (1.0 / n);
            let id = bm.verts.len() as u32;
            bm.verts.push(crate::bmesh::BMVert { pos: p, uv });
            face_pts.push(id);
            face_pos_cache.push(p);
        }

        // 2. Edge points & topology maps
        let e2f = bm.edge_to_faces();
        let mut edge_pts: HashMap<(u32, u32), u32> = HashMap::with_capacity(e2f.len());
        let mut vert_edges: Vec<Vec<(u32, u32)>> = vec![Vec::new(); orig_v];
        let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); orig_v];

        for (fi, f) in bm.faces.iter().take(orig_f).enumerate() {
            for &vi in &f.verts {
                vert_faces[vi as usize].push(fi);
            }
        }
        for (&ek, fis) in &e2f {
            vert_edges[ek.0 as usize].push(ek);
            vert_edges[ek.1 as usize].push(ek);
            let p0 = bm.verts[ek.0 as usize].pos;
            let p1 = bm.verts[ek.1 as usize].pos;
            let uv = (bm.verts[ek.0 as usize].uv + bm.verts[ek.1 as usize].uv) * 0.5;
            let mid = (p0 + p1) * 0.5;
            let ep = if catmull_clark && fis.len() == 2 {
                let fp_sum = face_pos_cache[fis[0]] + face_pos_cache[fis[1]];
                (p0 + p1 + fp_sum) * 0.25
            } else {
                mid
            };
            let id = bm.verts.len() as u32;
            bm.verts.push(crate::bmesh::BMVert { pos: ep, uv });
            edge_pts.insert(ek, id);
        }

        // 3. Relocate original vertices for Catmull-Clark
        if catmull_clark {
            let mut new_pos = Vec::with_capacity(orig_v);
            for vi in 0..orig_v {
                let p = bm.verts[vi].pos;
                let es = &vert_edges[vi];
                let fs = &vert_faces[vi];
                let boundary_es: Vec<(u32, u32)> = es
                    .iter()
                    .copied()
                    .filter(|ek| e2f.get(ek).map(|v| v.len()).unwrap_or(0) == 1)
                    .collect();
                if !boundary_es.is_empty() {
                    let mut sum = p * 2.0;
                    let mut cnt = 2.0f32;
                    for ek in boundary_es.iter().take(2) {
                        let other = if ek.0 as usize == vi { ek.1 } else { ek.0 };
                        sum += bm.verts[other as usize].pos;
                        cnt += 1.0;
                    }
                    new_pos.push(sum * (1.0 / cnt));
                } else if !fs.is_empty() && es.len() >= 3 {
                    let n = es.len() as f32;
                    let mut f_avg = Vec3::ZERO;
                    for &fi in fs {
                        f_avg += face_pos_cache[fi];
                    }
                    f_avg *= 1.0 / fs.len() as f32;

                    let mut r_avg = Vec3::ZERO;
                    for &ek in es {
                        r_avg += (bm.verts[ek.0 as usize].pos + bm.verts[ek.1 as usize].pos) * 0.5;
                    }
                    r_avg *= 1.0 / n;

                    new_pos.push((f_avg + r_avg * 2.0 + p * (n - 3.0)) * (1.0 / n));
                } else {
                    new_pos.push(p);
                }
            }
            for (vi, pos) in new_pos.into_iter().enumerate() {
                bm.verts[vi].pos = pos;
            }
        }

        // 4. Split each face into n quads
        let mut next_faces = Vec::with_capacity(orig_f * 4);
        for fi in 0..orig_f {
            let fv = bm.faces[fi].verts.clone();
            let smooth = bm.faces[fi].smooth;
            let fp = face_pts[fi];
            let n = fv.len();
            for i in 0..n {
                let prev = fv[(i + n - 1) % n];
                let cur = fv[i];
                let next = fv[(i + 1) % n];
                let e_prev = edge_pts[&crate::bmesh::edge_key(prev, cur)];
                let e_next = edge_pts[&crate::bmesh::edge_key(cur, next)];
                next_faces.push(crate::bmesh::BMFace {
                    verts: vec![cur, e_next, fp, e_prev],
                    smooth,
                });
            }
        }
        bm.faces = next_faces;
    }

    bm.to_mesh()
}

// --- 3. Solidify ---
fn apply_solidify(mesh: &Mesh, thickness: f32, offset: f32) -> Mesh {
    let t = thickness.clamp(0.005, 2.0);
    let off = offset.clamp(-1.0, 1.0);
    let mut base = mesh.clone();
    base.weld_positions(1e-4);
    base.compute_smooth_normals();

    let v_count = base.vertices.len();
    let mut verts = Vec::with_capacity(v_count * 2);
    let outer_shift = t * (off + 1.0) * 0.5;
    let inner_shift = t * (off - 1.0) * 0.5;

    for v in &base.vertices {
        let n = v.norm();
        verts.push(Vertex::new(v.position() + n * outer_shift, n, Vec2::new(v.uv[0], v.uv[1])));
    }
    for v in &base.vertices {
        let n = v.norm();
        verts.push(Vertex::new(v.position() + n * inner_shift, -n, Vec2::new(v.uv[0], v.uv[1])));
    }

    let mut indices = Vec::with_capacity(base.indices.len() * 2 + 128);
    let mut directed_edges: HashMap<(u32, u32), (usize, u32, u32)> = HashMap::new();

    for tri in base.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        indices.extend_from_slice(&[a, b, c]);
        indices.extend_from_slice(&[a + v_count as u32, c + v_count as u32, b + v_count as u32]);
        for (u, w) in [(a, b), (b, c), (c, a)] {
            let ek = if u < w { (u, w) } else { (w, u) };
            let entry = directed_edges.entry(ek).or_insert((0, u, w));
            entry.0 += 1;
        }
    }

    // Stitch boundary rim quads
    for (cnt, u, w) in directed_edges.values() {
        if *cnt == 1 {
            let u2 = *u + v_count as u32;
            let w2 = *w + v_count as u32;
            indices.extend_from_slice(&[*u, u2, *w, *w, u2, w2]);
        }
    }

    Mesh::new(verts, indices, mesh.smooth_shaded)
}

// --- 4. Array (Linear / Radial) ---
fn apply_array(mesh: &Mesh, count: usize, mode: i32, spacing: f32, flags: u8) -> Mesh {
    let mut verts = Vec::with_capacity(mesh.vertices.len() * count);
    let mut indices = Vec::with_capacity(mesh.indices.len() * count);
    let dir = if flags & 2 != 0 {
        Vec3::Y
    } else if flags & 4 != 0 {
        Vec3::Z
    } else {
        Vec3::X
    };
    let axis = if mode == 1 {
        if flags & 1 != 0 { Vec3::X } else if flags & 4 != 0 { Vec3::Z } else { Vec3::Y }
    } else {
        dir
    };

    for i in 0..count {
        let mat = if mode == 1 {
            let ang = (i as f32 / count as f32) * 2.0 * PI;
            let q = Quat::from_axis_angle(axis, ang);
            let radial = if axis.y.abs() > 0.5 { Vec3::X } else { Vec3::Y };
            let pos = q.rotate_vec(radial * spacing);
            Mat4::from_trs(pos, q, Vec3::ONE)
        } else {
            Mat4::from_translation(dir * (spacing * i as f32))
        };
        let nmat = mat.normal_mat3();
        let base_v = verts.len() as u32;
        for v in &mesh.vertices {
            let np = mat.transform_point(v.position());
            let n = v.norm();
            let nn = Vec3::new(
                nmat[0] * n.x + nmat[3] * n.y + nmat[6] * n.z,
                nmat[1] * n.x + nmat[4] * n.y + nmat[7] * n.z,
                nmat[2] * n.x + nmat[5] * n.y + nmat[8] * n.z,
            )
            .normalized_or(n);
            verts.push(Vertex::new(np, nn, Vec2::new(v.uv[0], v.uv[1])));
        }
        for &ix in &mesh.indices {
            indices.push(base_v + ix);
        }
    }
    Mesh::new(verts, indices, mesh.smooth_shaded)
}

// --- 5. Non-destructive Bevel ---
fn apply_bevel(mesh: &Mesh, width: f32, segments: usize, angle_deg: f32) -> Mesh {
    let mut bm = BMesh::from_mesh(mesh);
    let e2f = bm.edge_to_faces();
    let cos_thr = angle_deg.clamp(5.0, 120.0).to_radians().cos();
    let mut sharp_edges = Vec::new();
    for (&ek, fis) in &e2f {
        if fis.len() == 2 {
            let n0 = bm.face_normal(fis[0]);
            let n1 = bm.face_normal(fis[1]);
            if n0.dot(n1) < cos_thr {
                sharp_edges.push(ek);
            }
        }
    }
    if !sharp_edges.is_empty() {
        let _ = bm.bevel_edges(&sharp_edges, width, segments);
    }
    bm.to_mesh()
}

// --- 6. Decimate (Quadric Error Metrics) ---
#[derive(Copy, Clone, Debug, Default)]
struct Quadric([f64; 10]);

impl Quadric {
    fn from_plane(a: f64, b: f64, c: f64, d: f64) -> Self {
        Self([
            a * a, a * b, a * c, a * d,
                   b * b, b * c, b * d,
                          c * c, c * d,
                                 d * d,
        ])
    }
    fn add(self, o: Self) -> Self {
        let mut r = [0.0f64; 10];
        for i in 0..10 {
            r[i] = self.0[i] + o.0[i];
        }
        Self(r)
    }
    fn eval(&self, p: Vec3) -> f64 {
        let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
        let q = &self.0;
        q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9]
    }
}

fn apply_decimate_qem(mesh: &Mesh, ratio: f32) -> Mesh {
    let mut work = mesh.clone();
    work.weld_positions(1e-4);
    let orig_tris = work.tri_count();
    let target_tris = ((orig_tris as f32 * ratio).round() as usize).clamp(4, orig_tris);
    if target_tris >= orig_tris {
        return work;
    }

    let mut pos: Vec<Vec3> = work.vertices.iter().map(|v| v.position()).collect();
    let mut uvs: Vec<Vec2> = work.vertices.iter().map(|v| Vec2::new(v.uv[0], v.uv[1])).collect();
    let mut tris: Vec<[u32; 3]> = work
        .indices
        .chunks_exact(3)
        .map(|c| [c[0], c[1], c[2]])
        .collect();
    let mut alive_tri = vec![true; tris.len()];
    let mut quadrics = vec![Quadric::default(); pos.len()];

    for t in &tris {
        let p0 = pos[t[0] as usize];
        let p1 = pos[t[1] as usize];
        let p2 = pos[t[2] as usize];
        let n = (p1 - p0).cross(p2 - p0).normalized_or(Vec3::ZERO);
        if n.length_sq() < 1e-6 {
            continue;
        }
        let d = -n.dot(p0);
        let q = Quadric::from_plane(n.x as f64, n.y as f64, n.z as f64, d as f64);
        quadrics[t[0] as usize] = quadrics[t[0] as usize].add(q);
        quadrics[t[1] as usize] = quadrics[t[1] as usize].add(q);
        quadrics[t[2] as usize] = quadrics[t[2] as usize].add(q);
    }

    let mut remap: Vec<u32> = (0..pos.len() as u32).collect();
    let find = |mut x: u32, r: &Vec<u32>| -> u32 {
        while r[x as usize] != x {
            x = r[x as usize];
        }
        x
    };

    let mut alive_count = tris.len();
    let max_iters = orig_tris.saturating_sub(target_tris).min(4000);
    for _ in 0..max_iters {
        if alive_count <= target_tris {
            break;
        }
        // Sample candidate edges and pick lowest QEM collapse cost
        let mut best: Option<(f64, u32, u32, Vec3)> = None;
        let stride = (tris.len() / 220).max(1);
        let mut seen = HashSet::new();
        for (ti, t) in tris.iter().enumerate().step_by(stride) {
            if !alive_tri[ti] {
                continue;
            }
            let a0 = find(t[0], &remap);
            let b0 = find(t[1], &remap);
            let c0 = find(t[2], &remap);
            for (u, v) in [(a0, b0), (b0, c0), (c0, a0)] {
                if u == v {
                    continue;
                }
                let ek = if u < v { (u, v) } else { (v, u) };
                if !seen.insert(ek) {
                    continue;
                }
                let q = quadrics[ek.0 as usize].add(quadrics[ek.1 as usize]);
                let p0 = pos[ek.0 as usize];
                let p1 = pos[ek.1 as usize];
                let mid = (p0 + p1) * 0.5;
                let (c_mid, c_p0, c_p1) = (q.eval(mid), q.eval(p0), q.eval(p1));
                let (cost, opt_p) = if c_mid <= c_p0 && c_mid <= c_p1 {
                    (c_mid, mid)
                } else if c_p0 <= c_p1 {
                    (c_p0, p0)
                } else {
                    (c_p1, p1)
                };
                // Bias slightly against collapsing huge edges
                let score = cost + (p0 - p1).length_sq() as f64 * 1e-4;
                if best.is_none_or(|b| score < b.0) {
                    best = Some((score, ek.0, ek.1, opt_p));
                }
            }
        }
        let Some((_, keep, drop_v, opt_p)) = best else {
            break;
        };
        pos[keep as usize] = opt_p;
        uvs[keep as usize] = (uvs[keep as usize] + uvs[drop_v as usize]) * 0.5;
        quadrics[keep as usize] = quadrics[keep as usize].add(quadrics[drop_v as usize]);
        remap[drop_v as usize] = keep;

        let mut removed_any = false;
        for (ti, t) in tris.iter_mut().enumerate() {
            if !alive_tri[ti] {
                continue;
            }
            for v in t.iter_mut() {
                let rv = find(*v, &remap);
                *v = rv;
            }
            if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
                alive_tri[ti] = false;
                alive_count = alive_count.saturating_sub(1);
                removed_any = true;
            }
        }
        if !removed_any {
            break;
        }
    }

    // Compact used vertices
    let mut new_verts = Vec::new();
    let mut new_indices = Vec::new();
    let mut used_map: HashMap<u32, u32> = HashMap::new();
    for (ti, t) in tris.iter().enumerate() {
        if !alive_tri[ti] {
            continue;
        }
        for &old_v in t {
            let rv = find(old_v, &remap);
            let nid = *used_map.entry(rv).or_insert_with(|| {
                let id = new_verts.len() as u32;
                new_verts.push(Vertex::new(pos[rv as usize], Vec3::Y, uvs[rv as usize]));
                id
            });
            new_indices.push(nid);
        }
    }
    if new_indices.len() < 3 {
        return mesh.clone();
    }
    Mesh::new(new_verts, new_indices, mesh.smooth_shaded)
}

// --- 7. Displace (3D FBM Noise) ---
fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374761393)
        .wrapping_add((y as u32).wrapping_mul(668265263))
        .wrapping_add((z as u32).wrapping_mul(2147483647))
        .wrapping_add(seed.wrapping_mul(1274126177));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0 * 2.0 - 1.0
}

fn value_noise3(p: Vec3, seed: u32) -> f32 {
    let ix = p.x.floor() as i32;
    let iy = p.y.floor() as i32;
    let iz = p.z.floor() as i32;
    let fx = p.x - ix as f32;
    let fy = p.y - iy as f32;
    let fz = p.z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);

    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c000 = hash3(ix, iy, iz, seed);
    let c100 = hash3(ix + 1, iy, iz, seed);
    let c010 = hash3(ix, iy + 1, iz, seed);
    let c110 = hash3(ix + 1, iy + 1, iz, seed);
    let c001 = hash3(ix, iy, iz + 1, seed);
    let c101 = hash3(ix + 1, iy, iz + 1, seed);
    let c011 = hash3(ix, iy + 1, iz + 1, seed);
    let c111 = hash3(ix + 1, iy + 1, iz + 1, seed);

    let x00 = lerp(c000, c100, ux);
    let x10 = lerp(c010, c110, ux);
    let x01 = lerp(c001, c101, ux);
    let x11 = lerp(c011, c111, ux);
    lerp(lerp(x00, x10, uy), lerp(x01, x11, uy), uz)
}

fn apply_displace(mesh: &Mesh, strength: f32, freq: f32, seed: u32) -> Mesh {
    let mut out = mesh.clone();
    out.compute_outline_normals();
    for v in &mut out.vertices {
        let p = v.position() * freq;
        let n_val = value_noise3(p, seed) * 0.65
            + value_noise3(p * 2.07, seed.wrapping_add(17)) * 0.35;
        let dir = Vec3::new(v.outline_normal[0], v.outline_normal[1], v.outline_normal[2])
            .normalized_or(v.norm());
        let np = v.position() + dir * (n_val * strength);
        v.pos = np.to_array();
    }
    out
}

// --- 8. Simple Deform (Twist, Bend, Taper, Stretch) ---
fn apply_simple_deform(mesh: &Mesh, mode: i32, deg_or_param: f32, flags: u8) -> Mesh {
    let mut out = mesh.clone();
    let b = out.bounds();
    if !b.is_valid() {
        return out;
    }
    let axis = if flags & 1 != 0 {
        0
    } else if flags & 4 != 0 {
        2
    } else {
        1
    };
    let (min_v, max_v) = match axis {
        0 => (b.min.x, b.max.x),
        2 => (b.min.z, b.max.z),
        _ => (b.min.y, b.max.y),
    };
    let span = (max_v - min_v).max(EPS);
    let mid = (min_v + max_v) * 0.5;
    let rad = deg_or_param.to_radians();
    let factor = (deg_or_param / 45.0).clamp(-2.5, 2.5);

    for v in &mut out.vertices {
        let mut p = v.position();
        let u = match axis {
            0 => p.x - mid,
            2 => p.z - mid,
            _ => p.y - mid,
        };
        let t = u / (span * 0.5); // -1..+1
        match mode {
            0 => {
                // Twist
                let (s, c) = (t * rad * 0.5).sin_cos();
                match axis {
                    0 => { let (y, z) = (p.y, p.z); p.y = y * c - z * s; p.z = y * s + z * c; }
                    2 => { let (x, y) = (p.x, p.y); p.x = x * c - y * s; p.y = x * s + y * c; }
                    _ => { let (x, z) = (p.x, p.z); p.x = x * c - z * s; p.z = x * s + z * c; }
                }
            }
            1 => {
                // Bend
                let ang = t * rad * 0.5;
                if ang.abs() > 1e-4 {
                    let radius = (span * 0.5) / (rad.abs() * 0.5).max(1e-4);
                    let sign = if rad >= 0.0 { 1.0 } else { -1.0 };
                    let (s, c) = ang.sin_cos();
                    match axis {
                        0 => {
                            let r = radius + sign * p.y;
                            p.x = mid + s * r;
                            p.y = sign * (c * r - radius);
                        }
                        _ => {
                            let r = radius + sign * p.x;
                            p.y = mid + s * r;
                            p.x = sign * (c * r - radius);
                        }
                    }
                }
            }
            2 => {
                // Taper
                let s = (1.0 + t * factor * 0.45).max(0.05);
                match axis {
                    0 => { p.y *= s; p.z *= s; }
                    2 => { p.x *= s; p.y *= s; }
                    _ => { p.x *= s; p.z *= s; }
                }
            }
            _ => {
                // Stretch
                let sx = (1.0 + factor * 0.35).max(0.1);
                let sy = 1.0 / sx.sqrt();
                match axis {
                    0 => { p.x = mid + u * sx; p.y *= sy; p.z *= sy; }
                    2 => { p.z = mid + u * sx; p.x *= sy; p.y *= sy; }
                    _ => { p.y = mid + u * sx; p.x *= sy; p.z *= sy; }
                }
            }
        }
        v.pos = p.to_array();
    }
    out
}

// --- 9. Remesh (Voxel Surface Nets & Smooth Remesh) ---
/// Builds a clean quad/tri surface around `mesh` using a bounded SDF grid + Surface Nets!
/// Reused by both the non-destructive Remesh modifier and Sculpt Mode Voxel Remesh.
pub fn voxel_remesh(mesh: &Mesh, resolution: usize) -> Mesh {
    let b = mesh.bounds();
    if !b.is_valid() || mesh.tri_count() == 0 {
        return mesh.clone();
    }
    let res = resolution.clamp(8, 36);
    let size = b.max - b.min;
    let max_dim = size.x.max(size.y).max(size.z).max(0.1);
    let pad = max_dim * 0.14;
    let origin = b.min - Vec3::new(pad, pad, pad);
    let cell = (max_dim + pad * 2.0) / res as f32;
    let nx = res + 1;
    let ny = res + 1;
    let nz = res + 1;
    let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;

    // Collect triangles once
    let tris: Vec<(Vec3, Vec3, Vec3)> = mesh
        .indices
        .chunks_exact(3)
        .filter_map(|c| {
            let a = mesh.vertices.get(c[0] as usize)?.position();
            let b = mesh.vertices.get(c[1] as usize)?.position();
            let cc = mesh.vertices.get(c[2] as usize)?.position();
            Some((a, b, cc))
        })
        .collect();

    // Compute unsigned distance field + fast winding parity along +X ray
    let mut inside = vec![false; nx * ny * nz];
    for z in 0..nz {
        let pz = origin.z + z as f32 * cell;
        for y in 0..ny {
            let py = origin.y + y as f32 * cell;
            let mut hits_x = Vec::new();
            for &(a, bb, c) in &tris {
                let min_y = a.y.min(bb.y).min(c.y);
                let max_y = a.y.max(bb.y).max(c.y);
                let min_z = a.z.min(bb.z).min(c.z);
                let max_z = a.z.max(bb.z).max(c.z);
                if py < min_y || py > max_y || pz < min_z || pz > max_z {
                    continue;
                }
                // Project onto YZ plane and test ray along +X
                let (e1, e2) = (bb - a, c - a);
                let det = e1.y * e2.z - e1.z * e2.y;
                if det.abs() < 1e-7 {
                    continue;
                }
                let inv = 1.0 / det;
                let ty = py - a.y;
                let tz = pz - a.z;
                let u = (ty * e2.z - tz * e2.y) * inv;
                let v = (e1.y * tz - e1.z * ty) * inv;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                    hits_x.push(a.x + u * e1.x + v * e2.x);
                }
            }
            if hits_x.is_empty() {
                continue;
            }
            hits_x.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for x in 0..nx {
                let px = origin.x + x as f32 * cell;
                let mut count = 0usize;
                for &hx in &hits_x {
                    if hx > px {
                        count += 1;
                    }
                }
                inside[idx(x, y, z)] = (count % 2) == 1;
            }
        }
    }

    // Surface Nets: emit one vertex per surface cell, centered on voxel center
    let mut cell_to_vert: HashMap<(usize, usize, usize), u32> = HashMap::new();
    let mut verts: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for z in 0..res {
        for y in 0..res {
            for x in 0..res {
                let mut occ = 0u8;
                let mut cx = 0.0f32;
                let mut cy = 0.0f32;
                let mut cz = 0.0f32;
                for dz in 0..2 {
                    for dy in 0..2 {
                        for dx in 0..2 {
                            if inside[idx(x + dx, y + dy, z + dz)] {
                                occ += 1;
                                cx += dx as f32;
                                cy += dy as f32;
                                cz += dz as f32;
                            }
                        }
                    }
                }
                if occ > 0 && occ < 8 {
                    let wp = origin
                        + Vec3::new(
                            (x as f32 + cx / occ as f32) * cell,
                            (y as f32 + cy / occ as f32) * cell,
                            (z as f32 + cz / occ as f32) * cell,
                        );
                    let id = verts.len() as u32;
                    let uv = Vec2::new((x as f32) / res as f32, (y as f32) / res as f32);
                    verts.push(Vertex::new(wp, Vec3::Y, uv));
                    cell_to_vert.insert((x, y, z), id);
                }
            }
        }
    }

    // Emit quads across sign-changing interior grid edges
    let mut add_quad = |a: u32, b: u32, c: u32, d: u32, flip: bool| {
        if flip {
            indices.extend_from_slice(&[a, c, b, a, d, c]);
        } else {
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    };

    for z in 1..res {
        for y in 1..res {
            for x in 1..res {
                let v0 = inside[idx(x, y, z)];
                if x < res && v0 != inside[idx(x + 1, y, z)] {
                    if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
                        cell_to_vert.get(&(x, y - 1, z - 1)),
                        cell_to_vert.get(&(x, y, z - 1)),
                        cell_to_vert.get(&(x, y, z)),
                        cell_to_vert.get(&(x, y - 1, z)),
                    ) {
                        add_quad(a, b, c, d, v0);
                    }
                }
                if y < res && v0 != inside[idx(x, y + 1, z)] {
                    if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
                        cell_to_vert.get(&(x - 1, y, z - 1)),
                        cell_to_vert.get(&(x - 1, y, z)),
                        cell_to_vert.get(&(x, y, z)),
                        cell_to_vert.get(&(x, y, z - 1)),
                    ) {
                        add_quad(a, b, c, d, v0);
                    }
                }
                if z < res && v0 != inside[idx(x, y, z + 1)] {
                    if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
                        cell_to_vert.get(&(x - 1, y - 1, z)),
                        cell_to_vert.get(&(x, y - 1, z)),
                        cell_to_vert.get(&(x, y, z)),
                        cell_to_vert.get(&(x - 1, y, z)),
                    ) {
                        add_quad(a, b, c, d, v0);
                    }
                }
            }
        }
    }

    if indices.len() < 3 {
        return mesh.clone();
    }
    let mut out = Mesh::new(verts, indices, true);
    crate::edit::smooth_vertices(&mut out, 0.45, 2);
    out
}

fn apply_smooth_remesh(mesh: &Mesh, iters: usize) -> Mesh {
    let mut out = mesh.clone();
    out.weld_positions(1e-4);
    crate::edit::smooth_vertices(&mut out, 0.5, iters);
    out
}

fn apply_triangulate(mesh: &Mesh) -> Mesh {
    let mut bm = BMesh::from_mesh(mesh);
    bm.triangulate();
    bm.to_mesh()
}

fn apply_weighted_normals(mesh: &Mesh) -> Mesh {
    let mut out = mesh.clone();
    let mut accum = vec![Vec3::ZERO; out.vertices.len()];
    for tri in out.indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= out.vertices.len() || i1 >= out.vertices.len() || i2 >= out.vertices.len() {
            continue;
        }
        let p = [
            out.vertices[i0].position(),
            out.vertices[i1].position(),
            out.vertices[i2].position(),
        ];
        let area_n = (p[1] - p[0]).cross(p[2] - p[0]);
        if area_n.length_sq() < 1e-12 {
            continue;
        }
        let ids = [i0, i1, i2];
        for c in 0..3 {
            let e1 = (p[(c + 1) % 3] - p[c]).normalized_or(Vec3::X);
            let e2 = (p[(c + 2) % 3] - p[c]).normalized_or(Vec3::Y);
            let angle = e1.dot(e2).clamp(-1.0, 1.0).acos();
            // Area * Angle weighting
            accum[ids[c]] += area_n * angle;
        }
    }
    for (v, n) in out.vertices.iter_mut().zip(accum) {
        let nn = n.normalized_or(v.norm());
        v.normal = nn.to_array();
        v.outline_normal = nn.to_array();
    }
    out.smooth_shaded = true;
    out
}
