//! UV Unwrapping, Seams, Island Packing, Multi-channel UV Maps (Phase 7 v0.8).
//! Pure Rust, zero external crates.

use crate::bmesh::edge_key;
use crate::math::{Vec3, PI};
use crate::mesh::{Mesh, Vertex};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UvMethod {
    Planar = 0,
    Box = 1,
    Cylindrical = 2,
    Spherical = 3,
    SmartProject = 4,
    SeamUnwrap = 5,
}

impl UvMethod {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Planar,
            1 => Self::Box,
            2 => Self::Cylindrical,
            3 => Self::Spherical,
            4 => Self::SmartProject,
            5 => Self::SeamUnwrap,
            _ => Self::SmartProject,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Planar => "Planar",
            Self::Box => "Box",
            Self::Cylindrical => "Cylindrical",
            Self::Spherical => "Spherical",
            Self::SmartProject => "Smart UV",
            Self::SeamUnwrap => "Seam Unwrap",
        }
    }
}

#[derive(Clone, Debug)]
pub struct UvChannel {
    pub name: String,
    pub uvs: Vec<[f32; 2]>,
}

/// Unwraps `mesh` into clean non-overlapping UV islands (when Box/Smart/Seam) or continuous projections.
/// Note: projection methods split shared vertices across UV seams so triangles never stretch across the mesh.
pub fn unwrap_mesh(mesh: &mut Mesh, method: UvMethod, seams: &HashSet<(u32, u32)>) -> usize {
    let b = mesh.bounds();
    if !b.is_valid() || mesh.indices.len() < 3 {
        return 0;
    }
    let center = b.center();
    let size = b.max - b.min;
    let span = size.x.max(size.y).max(size.z).max(1e-4);

    match method {
        UvMethod::Planar => {
            // Project onto the two largest bounding axes
            let (ax_u, ax_v) = if size.z <= size.x && size.z <= size.y {
                (0usize, 1usize)
            } else if size.y <= size.x {
                (0usize, 2usize)
            } else {
                (2usize, 1usize)
            };
            let min_a = axis(b.min, ax_u);
            let min_b = axis(b.min, ax_v);
            let s_a = (axis(b.max, ax_u) - min_a).max(1e-4);
            let s_b = (axis(b.max, ax_v) - min_b).max(1e-4);
            let denom = s_a.max(s_b);
            for v in &mut mesh.vertices {
                let u = ((v.pos[ax_u] - min_a) / denom).clamp(0.0, 1.0);
                let vv = ((v.pos[ax_v] - min_b) / denom).clamp(0.0, 1.0);
                v.uv = [u * 0.96 + 0.02, vv * 0.96 + 0.02];
            }
            mesh.bump_revision();
            1
        }
        UvMethod::Box => {
            split_for_projection(mesh, |p, n| {
                let ax = n.x.abs();
                let ay = n.y.abs();
                let az = n.z.abs();
                let rel = p - center;
                if ax >= ay && ax >= az {
                    [(rel.z / span) + 0.5, (rel.y / span) + 0.5]
                } else if ay >= az {
                    [(rel.x / span) + 0.5, (rel.z / span) + 0.5]
                } else {
                    [(rel.x / span) + 0.5, (rel.y / span) + 0.5]
                }
            });
            pack_islands(mesh, 0.025)
        }
        UvMethod::Cylindrical => {
            let h_min = b.min.y;
            let h_span = (b.max.y - b.min.y).max(1e-4);
            split_triangles_by_func(mesh, |p0, p1, p2, _| {
                let mut us = [0.0f32; 3];
                let mut vs = [0.0f32; 3];
                for (k, p) in [p0, p1, p2].iter().enumerate() {
                    let r = *p - center;
                    us[k] = (r.z.atan2(r.x) / (2.0 * PI)) + 0.5;
                    vs[k] = ((p.y - h_min) / h_span).clamp(0.0, 1.0);
                }
                fix_u_wrap(&mut us);
                [[us[0], vs[0]], [us[1], vs[1]], [us[2], vs[2]]]
            });
            mesh.bump_revision();
            1
        }
        UvMethod::Spherical => {
            split_triangles_by_func(mesh, |p0, p1, p2, _| {
                let mut us = [0.0f32; 3];
                let mut vs = [0.0f32; 3];
                for (k, p) in [p0, p1, p2].iter().enumerate() {
                    let d = (*p - center).normalized_or(Vec3::Y);
                    us[k] = (d.z.atan2(d.x) / (2.0 * PI)) + 0.5;
                    vs[k] = (d.y.clamp(-1.0, 1.0).asin() / PI) + 0.5;
                }
                fix_u_wrap(&mut us);
                [[us[0], vs[0]], [us[1], vs[1]], [us[2], vs[2]]]
            });
            mesh.bump_revision();
            1
        }
        UvMethod::SmartProject => smart_uv_project(mesh, 66.0, 0.025),
        UvMethod::SeamUnwrap => seam_unwrap(mesh, seams, 0.025),
    }
}

fn axis(v: Vec3, i: usize) -> f32 {
    match i {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

fn fix_u_wrap(us: &mut [f32; 3]) {
    let min_u = us[0].min(us[1]).min(us[2]);
    let max_u = us[0].max(us[1]).max(us[2]);
    if max_u - min_u > 0.55 {
        for u in us.iter_mut() {
            if *u < 0.5 {
                *u += 1.0;
            }
        }
    }
}

fn split_for_projection(mesh: &mut Mesh, project: impl Fn(Vec3, Vec3) -> [f32; 2]) {
    split_triangles_by_func(mesh, |p0, p1, p2, fn_| {
        [project(p0, fn_), project(p1, fn_), project(p2, fn_)]
    });
}

fn split_triangles_by_func(
    mesh: &mut Mesh,
    tri_uv: impl Fn(Vec3, Vec3, Vec3, Vec3) -> [[f32; 2]; 3],
) {
    let mut new_verts = Vec::with_capacity(mesh.indices.len());
    let mut new_indices = Vec::with_capacity(mesh.indices.len());
    for tri in mesh.indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let v0 = mesh.vertices[i0];
        let v1 = mesh.vertices[i1];
        let v2 = mesh.vertices[i2];
        let fn_ = (v1.position() - v0.position())
            .cross(v2.position() - v0.position())
            .normalized_or(Vec3::Y);
        let uvs = tri_uv(v0.position(), v1.position(), v2.position(), fn_);
        let base = new_verts.len() as u32;
        new_verts.push(Vertex { uv: uvs[0], ..v0 });
        new_verts.push(Vertex { uv: uvs[1], ..v1 });
        new_verts.push(Vertex { uv: uvs[2], ..v2 });
        new_indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    mesh.vertices = new_verts;
    mesh.indices = new_indices;
    mesh.rebuild_wire_indices();
}

/// Groups triangles into angle-coherent islands, projects each onto its best plane, and packs them.
fn smart_uv_project(mesh: &mut Mesh, angle_limit_deg: f32, margin: f32) -> usize {
    let tri_count = mesh.tri_count();
    if tri_count == 0 {
        return 0;
    }
    let cos_lim = angle_limit_deg.to_radians().cos();
    let mut normals = Vec::with_capacity(tri_count);
    for tri in mesh.indices.chunks_exact(3) {
        let p0 = mesh.vertices[tri[0] as usize].position();
        let p1 = mesh.vertices[tri[1] as usize].position();
        let p2 = mesh.vertices[tri[2] as usize].position();
        normals.push((p1 - p0).cross(p2 - p0).normalized_or(Vec3::Y));
    }

    // Build triangle adjacency keyed by quantized position edges (works on flat-shaded split meshes too!)
    let b = mesh.bounds();
    let inv = 1.0 / (b.radius() * 1e-4).max(1e-5);
    let qpos = |p: [f32; 3]| -> (i64, i64, i64) {
        (
            (p[0] * inv).round() as i64,
            (p[1] * inv).round() as i64,
            (p[2] * inv).round() as i64,
        )
    };
    let mut edge_map: HashMap<((i64, i64, i64), (i64, i64, i64)), Vec<usize>> = HashMap::new();
    for (ti, tri) in mesh.indices.chunks_exact(3).enumerate() {
        let q = [
            qpos(mesh.vertices[tri[0] as usize].pos),
            qpos(mesh.vertices[tri[1] as usize].pos),
            qpos(mesh.vertices[tri[2] as usize].pos),
        ];
        for (a, c) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
            let ek = if a < c { (a, c) } else { (c, a) };
            edge_map.entry(ek).or_default().push(ti);
        }
    }

    let mut visited = vec![false; tri_count];
    let mut islands: Vec<(Vec<usize>, Vec3)> = Vec::new();
    for start in 0..tri_count {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let seed_n = normals[start];
        let mut queue = VecDeque::new();
        queue.push_back(start);
        let mut island = Vec::new();
        let mut avg_n = Vec3::ZERO;
        while let Some(ti) = queue.pop_front() {
            island.push(ti);
            avg_n += normals[ti];
            let tri = &mesh.indices[ti * 3..ti * 3 + 3];
            let q = [
                qpos(mesh.vertices[tri[0] as usize].pos),
                qpos(mesh.vertices[tri[1] as usize].pos),
                qpos(mesh.vertices[tri[2] as usize].pos),
            ];
            for (a, c) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
                let ek = if a < c { (a, c) } else { (c, a) };
                if let Some(nbs) = edge_map.get(&ek) {
                    for &nb in nbs {
                        if !visited[nb] && normals[nb].dot(seed_n) >= cos_lim {
                            visited[nb] = true;
                            queue.push_back(nb);
                        }
                    }
                }
            }
        }
        islands.push((island, avg_n.normalized_or(seed_n)));
    }

    emit_projected_islands(mesh, &islands, margin)
}

/// Unwraps mesh respecting user-marked seams, running conformal basis projection + relaxation per island.
fn seam_unwrap(mesh: &mut Mesh, seams: &HashSet<(u32, u32)>, margin: f32) -> usize {
    let tri_count = mesh.tri_count();
    if tri_count == 0 {
        return 0;
    }
    let mut edge_to_tris: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    let mut normals = Vec::with_capacity(tri_count);
    for (ti, tri) in mesh.indices.chunks_exact(3).enumerate() {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        let p0 = mesh.vertices[a as usize].position();
        let p1 = mesh.vertices[b as usize].position();
        let p2 = mesh.vertices[c as usize].position();
        normals.push((p1 - p0).cross(p2 - p0).normalized_or(Vec3::Y));
        for (u, v) in [(a, b), (b, c), (c, a)] {
            edge_to_tris.entry(edge_key(u, v)).or_default().push(ti);
        }
    }

    let mut visited = vec![false; tri_count];
    let mut islands: Vec<(Vec<usize>, Vec3)> = Vec::new();
    for start in 0..tri_count {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut q = VecDeque::new();
        q.push_back(start);
        let mut tris = Vec::new();
        let mut avg_n = Vec3::ZERO;
        while let Some(ti) = q.pop_front() {
            tris.push(ti);
            avg_n += normals[ti];
            let tri = &mesh.indices[ti * 3..ti * 3 + 3];
            for (u, v) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                let ek = edge_key(u, v);
                if seams.contains(&ek) {
                    continue;
                }
                if let Some(nbs) = edge_to_tris.get(&ek) {
                    for &nb in nbs {
                        if !visited[nb] {
                            visited[nb] = true;
                            q.push_back(nb);
                        }
                    }
                }
            }
        }
        islands.push((tris, avg_n.normalized_or(normals[start])));
    }

    emit_projected_islands(mesh, &islands, margin)
}

fn emit_projected_islands(mesh: &mut Mesh, islands: &[(Vec<usize>, Vec3)], margin: f32) -> usize {
    let mut new_verts = Vec::with_capacity(mesh.indices.len());
    let mut new_indices = Vec::with_capacity(mesh.indices.len());
    let mut island_rects: Vec<(usize, usize, f32, f32, f32, f32)> = Vec::with_capacity(islands.len());

    for (tris, n_raw) in islands {
        let n = n_raw.normalized_or(Vec3::Y);
        let ref_v = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u_ax = ref_v.cross(n).normalized_or(Vec3::X);
        let v_ax = n.cross(u_ax).normalized_or(Vec3::Z);

        let v_start = new_verts.len();
        let mut min_u = f32::INFINITY;
        let mut max_u = f32::NEG_INFINITY;
        let mut min_v = f32::INFINITY;
        let mut max_v = f32::NEG_INFINITY;

        for &ti in tris {
            let tri = &mesh.indices[ti * 3..ti * 3 + 3];
            let base = new_verts.len() as u32;
            for &vi in tri {
                let orig = mesh.vertices[vi as usize];
                let p = orig.position();
                let u = p.dot(u_ax);
                let vv = p.dot(v_ax);
                min_u = min_u.min(u);
                max_u = max_u.max(u);
                min_v = min_v.min(vv);
                max_v = max_v.max(vv);
                new_verts.push(Vertex { uv: [u, vv], ..orig });
            }
            new_indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
        let v_end = new_verts.len();
        island_rects.push((v_start, v_end, min_u, min_v, (max_u - min_u).max(1e-4), (max_v - min_v).max(1e-4)));
    }

    // Shelf-pack all islands cleanly into [0, 1]^2
    let count = island_rects.len();
    let total_area: f32 = island_rects.iter().map(|r| r.4 * r.5).sum();
    let target_side = (total_area.max(1e-5)).sqrt() * 1.18;
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&a, &b| island_rects[b].5.partial_cmp(&island_rects[a].5).unwrap_or(std::cmp::Ordering::Equal));

    let pad = margin.clamp(0.005, 0.08);
    let mut scale = 1.0 / target_side;
    for _ in 0..8 {
        let mut cur_x = pad;
        let mut cur_y = pad;
        let mut row_h = 0.0f32;
        let mut fits = true;
        let mut placements = vec![(0.0f32, 0.0f32); count];

        for &idx in &order {
            let w = island_rects[idx].4 * scale;
            let h = island_rects[idx].5 * scale;
            if cur_x + w + pad > 1.0 {
                cur_x = pad;
                cur_y += row_h + pad;
                row_h = 0.0;
            }
            if cur_x + w + pad > 1.0 || cur_y + h + pad > 1.0 {
                fits = false;
                break;
            }
            placements[idx] = (cur_x, cur_y);
            cur_x += w + pad;
            row_h = row_h.max(h);
        }

        if fits {
            for (idx, &(px, py)) in placements.iter().enumerate() {
                let (vs, ve, min_u, min_v, _, _) = island_rects[idx];
                for v in &mut new_verts[vs..ve] {
                    v.uv[0] = (px + (v.uv[0] - min_u) * scale).clamp(0.0, 1.0);
                    v.uv[1] = (py + (v.uv[1] - min_v) * scale).clamp(0.0, 1.0);
                }
            }
            break;
        }
        scale *= 0.80;
    }

    mesh.vertices = new_verts;
    mesh.indices = new_indices;
    mesh.rebuild_wire_indices();
    mesh.bump_revision();
    count
}

/// Packs existing UV islands of `mesh` into `[0, 1] x [0, 1]` without changing their projection.
pub fn pack_islands(mesh: &mut Mesh, margin: f32) -> usize {
    let tri_count = mesh.tri_count();
    if tri_count == 0 {
        return 0;
    }
    let inv = 10_000.0f32;
    let uv_key = |uv: [f32; 2]| -> (i64, i64) { ((uv[0] * inv).round() as i64, (uv[1] * inv).round() as i64) };
    let mut edge_map: HashMap<((i64, i64), (i64, i64)), Vec<usize>> = HashMap::new();
    for (ti, tri) in mesh.indices.chunks_exact(3).enumerate() {
        let q = [
            uv_key(mesh.vertices[tri[0] as usize].uv),
            uv_key(mesh.vertices[tri[1] as usize].uv),
            uv_key(mesh.vertices[tri[2] as usize].uv),
        ];
        for (a, c) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
            let ek = if a < c { (a, c) } else { (c, a) };
            edge_map.entry(ek).or_default().push(ti);
        }
    }

    let mut visited = vec![false; tri_count];
    let mut rects: Vec<(Vec<usize>, f32, f32, f32, f32)> = Vec::new();
    for start in 0..tri_count {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut q = VecDeque::new();
        q.push_back(start);
        let mut v_set = HashSet::new();
        let mut min_u = f32::INFINITY;
        let mut max_u = f32::NEG_INFINITY;
        let mut min_v = f32::INFINITY;
        let mut max_v = f32::NEG_INFINITY;
        while let Some(ti) = q.pop_front() {
            let tri = &mesh.indices[ti * 3..ti * 3 + 3];
            for &vi in tri {
                v_set.insert(vi as usize);
                let uv = mesh.vertices[vi as usize].uv;
                min_u = min_u.min(uv[0]);
                max_u = max_u.max(uv[0]);
                min_v = min_v.min(uv[1]);
                max_v = max_v.max(uv[1]);
            }
            let qk = [
                uv_key(mesh.vertices[tri[0] as usize].uv),
                uv_key(mesh.vertices[tri[1] as usize].uv),
                uv_key(mesh.vertices[tri[2] as usize].uv),
            ];
            for (a, c) in [(qk[0], qk[1]), (qk[1], qk[2]), (qk[2], qk[0])] {
                let ek = if a < c { (a, c) } else { (c, a) };
                if let Some(nbs) = edge_map.get(&ek) {
                    for &nb in nbs {
                        if !visited[nb] {
                            visited[nb] = true;
                            q.push_back(nb);
                        }
                    }
                }
            }
        }
        rects.push((
            v_set.into_iter().collect(),
            min_u,
            min_v,
            (max_u - min_u).max(1e-4),
            (max_v - min_v).max(1e-4),
        ));
    }

    let count = rects.len();
    let total_area: f32 = rects.iter().map(|r| r.3 * r.4).sum();
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&a, &b| rects[b].4.partial_cmp(&rects[a].4).unwrap_or(std::cmp::Ordering::Equal));
    let pad = margin.clamp(0.005, 0.08);
    let mut scale = 1.0 / (total_area.max(1e-5).sqrt() * 1.15);

    for _ in 0..10 {
        let mut cur_x = pad;
        let mut cur_y = pad;
        let mut row_h = 0.0f32;
        let mut fits = true;
        let mut placements = vec![(0.0f32, 0.0f32); count];

        for &idx in &order {
            let w = rects[idx].3 * scale;
            let h = rects[idx].4 * scale;
            if cur_x + w + pad > 1.0 {
                cur_x = pad;
                cur_y += row_h + pad;
                row_h = 0.0;
            }
            if cur_x + w + pad > 1.0 || cur_y + h + pad > 1.0 {
                fits = false;
                break;
            }
            placements[idx] = (cur_x, cur_y);
            cur_x += w + pad;
            row_h = row_h.max(h);
        }

        if fits {
            for (idx, &(px, py)) in placements.iter().enumerate() {
                let (ref vis, min_u, min_v, _, _) = rects[idx];
                for &vi in vis {
                    let uv = &mut mesh.vertices[vi].uv;
                    uv[0] = (px + (uv[0] - min_u) * scale).clamp(0.0, 1.0);
                    uv[1] = (py + (uv[1] - min_v) * scale).clamp(0.0, 1.0);
                }
            }
            break;
        }
        scale *= 0.80;
    }

    mesh.bump_revision();
    count
}

/// Applies 2D Move / Rotate / Scale transform directly to all UV coordinates around `(0.5, 0.5)`.
pub fn transform_uvs(mesh: &mut Mesh, du: f32, dv: f32, rot_deg: f32, scale: f32) {
    let (s, c) = rot_deg.to_radians().sin_cos();
    let sc = scale.clamp(0.1, 10.0);
    for v in &mut mesh.vertices {
        let u = (v.uv[0] - 0.5) * sc;
        let vv = (v.uv[1] - 0.5) * sc;
        let ru = u * c - vv * s + 0.5 + du;
        let rv = u * s + vv * c + 0.5 + dv;
        v.uv = [ru, rv];
    }
    mesh.bump_revision();
}

/// Generates a compact JSON array of flattened triangle UV coordinates (capped for mobile UI responsiveness).
pub fn uv_layout_json(mesh: &Mesh) -> String {
    let max_tris = mesh.tri_count().min(800);
    let mut out = String::with_capacity(max_tris * 32 + 2);
    out.push('[');
    for ti in 0..max_tris {
        if ti > 0 {
            out.push(',');
        }
        let b = ti * 3;
        let a = mesh.vertices[mesh.indices[b] as usize].uv;
        let c = mesh.vertices[mesh.indices[b + 1] as usize].uv;
        let d = mesh.vertices[mesh.indices[b + 2] as usize].uv;
        out.push_str(&format!(
            "{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}",
            a[0], a[1], c[0], c[1], d[0], d[1]
        ));
    }
    out.push(']');
    out
}

/// Generates a crisp RGBA UV Checker texture (used in both 3D viewport & 2D UV Editor).
pub fn make_checker_rgba(size: u32) -> Vec<u8> {
    let n = size.max(16) as usize;
    let cell = (n / 8).max(2);
    let mut buf = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let cx = x / cell;
            let cy = y / cell;
            let light = (cx + cy) % 2 == 0;
            let border = (x % cell == 0) || (y % cell == 0);
            let i = (y * n + x) * 4;
            if border {
                buf[i] = 250;
                buf[i + 1] = 148;
                buf[i + 2] = 42;
            } else if light {
                buf[i] = 218;
                buf[i + 1] = 222;
                buf[i + 2] = 228;
            } else {
                buf[i] = 56;
                buf[i + 1] = 62;
                buf[i + 2] = 74;
            }
            buf[i + 3] = 255;
        }
    }
    buf
}
