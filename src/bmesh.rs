//! Editable quad/n-gon polygon mesh (`BMesh`) for Edit Mode topology modeling.
//! Pure Rust, zero external dependencies.

use crate::math::{Mat4, Ray, Vec2, Vec3, EPS};
use crate::mesh::{Mesh, Vertex};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SelectElement {
    Vertex = 0,
    Edge = 1,
    Face = 2,
}

impl SelectElement {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Edge,
            2 => Self::Face,
            _ => Self::Vertex,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FalloffType {
    Smooth = 0,
    Sphere = 1,
    Sharp = 2,
    Linear = 3,
}

impl FalloffType {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Sphere,
            2 => Self::Sharp,
            3 => Self::Linear,
            _ => Self::Smooth,
        }
    }

    pub fn eval(self, t_norm: f32) -> f32 {
        // t_norm = 0 at center, 1 at radius boundary
        let u = (1.0 - t_norm).clamp(0.0, 1.0);
        match self {
            Self::Smooth => u * u * (3.0 - 2.0 * u),
            Self::Sphere => (1.0 - t_norm * t_norm).max(0.0).sqrt(),
            Self::Sharp => u * u,
            Self::Linear => u,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BMVert {
    pub pos: Vec3,
    pub uv: Vec2,
}

#[derive(Clone, Debug)]
pub struct BMFace {
    pub verts: Vec<u32>,
    pub smooth: bool,
}

#[derive(Clone, Debug)]
pub struct ManifoldReport {
    pub verts: usize,
    pub edges: usize,
    pub faces: usize,
    pub tris: usize,
    pub quads: usize,
    pub ngons: usize,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub isolated_verts: usize,
    pub watertight: bool,
    pub volume: f32,
    pub surface_area: f32,
}

impl ManifoldReport {
    pub fn summary(&self) -> String {
        let status = if self.watertight {
            "Manifold ✓"
        } else {
            "Non-Manifold ⚠"
        };
        format!(
            "{status} | V:{} E:{} F:{} (T:{} Q:{} N:{}) | Bound:{} NM:{} Iso:{} | Vol:{:.3} Area:{:.3}",
            self.verts,
            self.edges,
            self.faces,
            self.tris,
            self.quads,
            self.ngons,
            self.boundary_edges,
            self.non_manifold_edges,
            self.isolated_verts,
            self.volume.abs(),
            self.surface_area
        )
    }
}

#[inline]
pub fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a < b { (a, b) } else { (b, a) }
}

#[derive(Clone, Debug, Default)]
pub struct BMesh {
    pub verts: Vec<BMVert>,
    pub faces: Vec<BMFace>,
    pub smooth_shaded: bool,
}

impl BMesh {
    /// Builds an editable polygon mesh from a triangle `Mesh`, welding coincident vertices
    /// and automatically merging coplanar triangle pairs back into clean quads!
    pub fn from_mesh(mesh: &Mesh) -> Self {
        let b = mesh.bounds();
        let eps = (b.radius() * 1e-4).max(1e-5);
        let inv = 1.0 / eps;

        let mut map: HashMap<(i64, i64, i64), u32> = HashMap::new();
        let mut verts: Vec<BMVert> = Vec::new();
        let mut remap: Vec<u32> = Vec::with_capacity(mesh.vertices.len());

        for v in &mesh.vertices {
            let key = (
                (v.pos[0] * inv).round() as i64,
                (v.pos[1] * inv).round() as i64,
                (v.pos[2] * inv).round() as i64,
            );
            let idx = *map.entry(key).or_insert_with(|| {
                let id = verts.len() as u32;
                verts.push(BMVert {
                    pos: v.position(),
                    uv: Vec2::new(v.uv[0], v.uv[1]),
                });
                id
            });
            remap.push(idx);
        }

        let mut faces = Vec::with_capacity(mesh.tri_count());
        for tri in mesh.indices.chunks_exact(3) {
            let a = remap[tri[0] as usize];
            let b = remap[tri[1] as usize];
            let c = remap[tri[2] as usize];
            if a != b && b != c && c != a {
                faces.push(BMFace {
                    verts: vec![a, b, c],
                    smooth: mesh.smooth_shaded,
                });
            }
        }

        let mut bm = Self {
            verts,
            faces,
            smooth_shaded: mesh.smooth_shaded,
        };
        bm.quadrangulate(8.0);
        bm
    }

    /// Converts BMesh back to renderable indexed triangle `Mesh`, keeping true polygon edges
    /// in `wire_indices` (so quad diagonals don't clutter Edit Mode wireframe!).
    pub fn to_mesh(&self) -> Mesh {
        let mut vertices = Vec::with_capacity(self.verts.len());
        for v in &self.verts {
            vertices.push(Vertex::new(v.pos, Vec3::Y, v.uv));
        }

        let mut indices = Vec::new();
        let mut poly_edges: HashSet<(u32, u32)> = HashSet::new();
        let mut wire_indices = Vec::new();

        for f in &self.faces {
            if f.verts.len() < 3 {
                continue;
            }
            for i in 0..f.verts.len() {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % f.verts.len()];
                let ek = edge_key(a, b);
                if poly_edges.insert(ek) {
                    wire_indices.push(a);
                    wire_indices.push(b);
                }
            }
            let tris = self.triangulate_face_indices(&f.verts);
            for [a, b, c] in tris {
                indices.push(a);
                indices.push(b);
                indices.push(c);
            }
        }

        if self.smooth_shaded {
            let mut m = Mesh {
                vertices,
                indices,
                wire_indices,
                smooth_shaded: true,
                revision: 1,
            };
            m.compute_smooth_normals();
            m
        } else {
            // Flat-shaded unshared vertices while preserving TRUE polygon wireframe edges!
            let mut flat_verts = Vec::with_capacity(indices.len());
            let mut flat_indices = Vec::with_capacity(indices.len());
            let mut edge_to_flat: HashMap<(u32, u32), (u32, u32)> = HashMap::new();

            for f in &self.faces {
                if f.verts.len() < 3 {
                    continue;
                }
                let n = self.face_normal_of(&f.verts).to_array();
                let mut local_map: HashMap<u32, u32> = HashMap::new();
                for &vi in &f.verts {
                    if let Some(bv) = self.verts.get(vi as usize) {
                        let fv = flat_verts.len() as u32;
                        let mut v = Vertex::new(bv.pos, Vec3::new(n[0], n[1], n[2]), bv.uv);
                        v.outline_normal = n;
                        flat_verts.push(v);
                        local_map.insert(vi, fv);
                    }
                }
                for i in 0..f.verts.len() {
                    let a = f.verts[i];
                    let b = f.verts[(i + 1) % f.verts.len()];
                    let ek = edge_key(a, b);
                    if !edge_to_flat.contains_key(&ek) {
                        if let (Some(&fa), Some(&fb)) = (local_map.get(&a), local_map.get(&b)) {
                            edge_to_flat.insert(ek, (fa, fb));
                        }
                    }
                }
                for [a, b, c] in self.triangulate_face_indices(&f.verts) {
                    if let (Some(&fa), Some(&fb), Some(&fc)) =
                        (local_map.get(&a), local_map.get(&b), local_map.get(&c))
                    {
                        flat_indices.push(fa);
                        flat_indices.push(fb);
                        flat_indices.push(fc);
                    }
                }
            }

            let mut flat_wire = Vec::with_capacity(edge_to_flat.len() * 2);
            for (fa, fb) in edge_to_flat.values() {
                flat_wire.push(*fa);
                flat_wire.push(*fb);
            }

            let mut m = Mesh {
                vertices: flat_verts,
                indices: flat_indices,
                wire_indices: flat_wire,
                smooth_shaded: false,
                revision: 1,
            };
            m.compute_outline_normals();
            m
        }
    }

    pub fn triangulate_face_indices(&self, fverts: &[u32]) -> Vec<[u32; 3]> {
        let n = fverts.len();
        if n < 3 {
            return Vec::new();
        }
        if n == 3 {
            return vec![[fverts[0], fverts[1], fverts[2]]];
        }
        if n == 4 {
            return vec![
                [fverts[0], fverts[1], fverts[2]],
                [fverts[0], fverts[2], fverts[3]],
            ];
        }

        // Ear-clipping projection onto best-fit plane for arbitrary concave n-gons
        let normal = self.face_normal_of(fverts);
        let ref_v = if normal.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u = normal.cross(ref_v).normalized_or(Vec3::X);
        let v = normal.cross(u).normalized_or(Vec3::Z);
        let origin = self.verts[fverts[0] as usize].pos;

        let proj: Vec<Vec2> = fverts
            .iter()
            .map(|&vi| {
                let d = self.verts[vi as usize].pos - origin;
                Vec2::new(d.dot(u), d.dot(v))
            })
            .collect();

        let area: f32 = (0..n)
            .map(|i| {
                let a = proj[i];
                let b = proj[(i + 1) % n];
                a.x * b.y - b.x * a.y
            })
            .sum();
        let ccw = area >= 0.0;

        let mut rem: Vec<usize> = (0..n).collect();
        let mut tris = Vec::with_capacity(n - 2);
        let mut guard = n * n;

        while rem.len() > 3 && guard > 0 {
            guard -= 1;
            let mut clipped = false;
            let m = rem.len();
            for i in 0..m {
                let ia = rem[(i + m - 1) % m];
                let ib = rem[i];
                let ic = rem[(i + 1) % m];
                let a = proj[ia];
                let b = proj[ib];
                let c = proj[ic];
                let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
                if (ccw && cross <= 1e-7) || (!ccw && cross >= -1e-7) {
                    continue;
                }
                let mut inside = false;
                for (j, &ip) in rem.iter().enumerate() {
                    if j == i || j == (i + m - 1) % m || j == (i + 1) % m {
                        continue;
                    }
                    if point_in_tri_2d(proj[ip], a, b, c) {
                        inside = true;
                        break;
                    }
                }
                if !inside {
                    tris.push([fverts[ia], fverts[ib], fverts[ic]]);
                    rem.remove(i);
                    clipped = true;
                    break;
                }
            }
            if !clipped {
                break;
            }
        }
        // Remaining convex/degenerate loop via fan
        for i in 1..(rem.len().saturating_sub(1)) {
            tris.push([fverts[rem[0]], fverts[rem[i]], fverts[rem[i + 1]]]);
        }
        tris
    }

    pub fn face_normal_of(&self, fverts: &[u32]) -> Vec3 {
        // Newell's method handles arbitrary polygons cleanly
        let mut n = Vec3::ZERO;
        let len = fverts.len();
        for i in 0..len {
            let a = self.verts.get(fverts[i] as usize).map(|v| v.pos).unwrap_or(Vec3::ZERO);
            let b = self.verts.get(fverts[(i + 1) % len] as usize).map(|v| v.pos).unwrap_or(Vec3::ZERO);
            n.x += (a.y - b.y) * (a.z + b.z);
            n.y += (a.z - b.z) * (a.x + b.x);
            n.z += (a.x - b.x) * (a.y + b.y);
        }
        n.normalized_or(Vec3::Y)
    }

    pub fn face_normal(&self, face_idx: usize) -> Vec3 {
        self.faces
            .get(face_idx)
            .map(|f| self.face_normal_of(&f.verts))
            .unwrap_or(Vec3::Y)
    }

    pub fn face_center(&self, face_idx: usize) -> Vec3 {
        let Some(f) = self.faces.get(face_idx) else {
            return Vec3::ZERO;
        };
        if f.verts.is_empty() {
            return Vec3::ZERO;
        }
        let mut sum = Vec3::ZERO;
        for &vi in &f.verts {
            if let Some(v) = self.verts.get(vi as usize) {
                sum += v.pos;
            }
        }
        sum / (f.verts.len() as f32)
    }

    pub fn edge_list(&self) -> Vec<(u32, u32)> {
        let mut set = HashSet::new();
        let mut out = Vec::new();
        for f in &self.faces {
            for i in 0..f.verts.len() {
                let ek = edge_key(f.verts[i], f.verts[(i + 1) % f.verts.len()]);
                if set.insert(ek) {
                    out.push(ek);
                }
            }
        }
        out
    }

    pub fn edge_to_faces(&self) -> HashMap<(u32, u32), Vec<usize>> {
        let mut map: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            for i in 0..f.verts.len() {
                let ek = edge_key(f.verts[i], f.verts[(i + 1) % f.verts.len()]);
                map.entry(ek).or_default().push(fi);
            }
        }
        map
    }

    pub fn vert_adjacency(&self) -> Vec<Vec<u32>> {
        let mut adj: Vec<Vec<u32>> = vec![Vec::new(); self.verts.len()];
        for (a, b) in self.edge_list() {
            if !adj[a as usize].contains(&b) {
                adj[a as usize].push(b);
            }
            if !adj[b as usize].contains(&a) {
                adj[b as usize].push(a);
            }
        }
        adj
    }

    // --- Topology Selection ---

    pub fn select_linked_verts(&self, seed: &[u32]) -> HashSet<u32> {
        let adj = self.vert_adjacency();
        let mut visited = HashSet::new();
        let mut q = VecDeque::new();
        for &s in seed {
            if (s as usize) < self.verts.len() && visited.insert(s) {
                q.push_back(s);
            }
        }
        while let Some(v) = q.pop_front() {
            for &nb in &adj[v as usize] {
                if visited.insert(nb) {
                    q.push_back(nb);
                }
            }
        }
        visited
    }

    pub fn select_edge_loop(&self, seed: (u32, u32)) -> HashSet<(u32, u32)> {
        let ek = edge_key(seed.0, seed.1);
        let e2f = self.edge_to_faces();
        let adj = self.vert_adjacency();
        let mut visited = HashSet::new();
        visited.insert(ek);

        let walk_dir = |start_v: u32, prev_v: u32, visited: &mut HashSet<(u32, u32)>| {
            let mut cur_v = start_v;
            let mut from_v = prev_v;
            for _ in 0..256 {
                let nbs = &adj[cur_v as usize];
                if nbs.len() != 4 {
                    break;
                }
                let incoming = edge_key(from_v, cur_v);
                let inc_faces = e2f.get(&incoming).cloned().unwrap_or_default();
                // Next loop edge is the neighbor edge NOT sharing any face with `incoming`.
                let mut next_v = None;
                for &cand in nbs {
                    if cand == from_v {
                        continue;
                    }
                    let ce = edge_key(cur_v, cand);
                    let cf = e2f.get(&ce).cloned().unwrap_or_default();
                    let shares_face = cf.iter().any(|fi| inc_faces.contains(fi));
                    if !shares_face {
                        next_v = Some(cand);
                        break;
                    }
                }
                let Some(nv) = next_v else {
                    break;
                };
                let ne = edge_key(cur_v, nv);
                if !visited.insert(ne) {
                    break;
                }
                from_v = cur_v;
                cur_v = nv;
            }
        };

        walk_dir(ek.1, ek.0, &mut visited);
        walk_dir(ek.0, ek.1, &mut visited);
        visited
    }

    pub fn select_edge_ring(&self, seed: (u32, u32)) -> HashSet<(u32, u32)> {
        let ek = edge_key(seed.0, seed.1);
        let e2f = self.edge_to_faces();
        let mut visited = HashSet::new();
        let mut q = VecDeque::new();
        visited.insert(ek);
        q.push_back(ek);

        while let Some(cur_e) = q.pop_front() {
            let Some(adj_faces) = e2f.get(&cur_e) else {
                continue;
            };
            for &fi in adj_faces {
                let f = &self.faces[fi];
                if f.verts.len() != 4 {
                    continue;
                }
                // Find index of cur_e in this quad; opposite edge is (idx + 2) % 4
                for i in 0..4 {
                    let e = edge_key(f.verts[i], f.verts[(i + 1) % 4]);
                    if e == cur_e {
                        let opp = edge_key(f.verts[(i + 2) % 4], f.verts[(i + 3) % 4]);
                        if visited.insert(opp) {
                            q.push_back(opp);
                        }
                        break;
                    }
                }
            }
        }
        visited
    }

    pub fn raycast_face(&self, local_ray: Ray) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (fi, f) in self.faces.iter().enumerate() {
            for [a, b, c] in self.triangulate_face_indices(&f.verts) {
                let v0 = self.verts[a as usize].pos;
                let v1 = self.verts[b as usize].pos;
                let v2 = self.verts[c as usize].pos;
                if let Some(t) = local_ray.intersect_triangle(v0, v1, v2) {
                    if best.is_none_or(|b| t < b.1) {
                        best = Some((fi, t));
                    }
                }
            }
        }
        best
    }

    pub fn compute_proportional_weights(
        &self,
        seed_verts: &HashSet<u32>,
        radius: f32,
        falloff: FalloffType,
    ) -> HashMap<u32, f32> {
        let mut weights = HashMap::new();
        if seed_verts.is_empty() || radius <= EPS {
            for &v in seed_verts {
                weights.insert(v, 1.0);
            }
            return weights;
        }
        let seeds: Vec<Vec3> = seed_verts
            .iter()
            .filter_map(|&vi| self.verts.get(vi as usize).map(|v| v.pos))
            .collect();
        for (vi, v) in self.verts.iter().enumerate() {
            let vid = vi as u32;
            if seed_verts.contains(&vid) {
                weights.insert(vid, 1.0);
                continue;
            }
            let min_d = seeds
                .iter()
                .map(|&sp| (v.pos - sp).length())
                .fold(f32::INFINITY, f32::min);
            if min_d <= radius {
                let w = falloff.eval(min_d / radius);
                if w > 1e-4 {
                    weights.insert(vid, w);
                }
            }
        }
        weights
    }

    // --- Core Edit Mode Modeling Operators ---

    /// Extrudes a region of faces along their average normal (or individual face normals).
    pub fn extrude_faces(
        &mut self,
        face_ids: &[usize],
        distance: f32,
        along_normals: bool,
    ) -> Result<Vec<usize>, String> {
        let sel_set: HashSet<usize> = face_ids
            .iter()
            .copied()
            .filter(|&fi| fi < self.faces.len())
            .collect();
        if sel_set.is_empty() {
            return Err("No faces selected to extrude".to_string());
        }

        // Compute oriented boundary edges of selected face region
        let mut directed_count: HashMap<(u32, u32), usize> = HashMap::new();
        let mut ordered_boundary: Vec<(u32, u32)> = Vec::new();
        for &fi in &sel_set {
            let fv = &self.faces[fi].verts;
            for i in 0..fv.len() {
                let a = fv[i];
                let b = fv[(i + 1) % fv.len()];
                *directed_count.entry(edge_key(a, b)).or_insert(0) += 1;
                ordered_boundary.push((a, b));
            }
        }
        let boundary: Vec<(u32, u32)> = ordered_boundary
            .into_iter()
            .filter(|&(a, b)| directed_count.get(&edge_key(a, b)).copied().unwrap_or(0) == 1)
            .collect();

        // Collect all unique verts belonging to selected faces and compute extrusion direction
        let mut avg_n = Vec3::ZERO;
        let mut region_verts: HashSet<u32> = HashSet::new();
        let mut vert_normal_accum: HashMap<u32, Vec3> = HashMap::new();
        for &fi in &sel_set {
            let fn_ = self.face_normal(fi);
            avg_n += fn_;
            for &vi in &self.faces[fi].verts {
                region_verts.insert(vi);
                *vert_normal_accum.entry(vi).or_insert(Vec3::ZERO) += fn_;
            }
        }
        avg_n = avg_n.normalized_or(Vec3::Y);

        // Duplicate boundary vertices (interior vertices of multi-face region stay unique and move)
        let mut boundary_verts: HashSet<u32> = HashSet::new();
        for &(a, b) in &boundary {
            boundary_verts.insert(a);
            boundary_verts.insert(b);
        }

        let mut dup_map: HashMap<u32, u32> = HashMap::new();
        for &vi in &boundary_verts {
            let orig = self.verts[vi as usize].clone();
            let dir = if along_normals {
                vert_normal_accum
                    .get(&vi)
                    .copied()
                    .unwrap_or(avg_n)
                    .normalized_or(avg_n)
            } else {
                avg_n
            };
            let new_id = self.verts.len() as u32;
            self.verts.push(BMVert {
                pos: orig.pos + dir * distance,
                uv: orig.uv,
            });
            dup_map.insert(vi, new_id);
        }

        // Move interior vertices
        for &vi in &region_verts {
            if !boundary_verts.contains(&vi) {
                let dir = if along_normals {
                    vert_normal_accum
                        .get(&vi)
                        .copied()
                        .unwrap_or(avg_n)
                        .normalized_or(avg_n)
                } else {
                    avg_n
                };
                self.verts[vi as usize].pos += dir * distance;
            }
        }

        // Remap selected faces to new duplicated boundary verts
        let mut new_top_faces = Vec::with_capacity(sel_set.len());
        for &fi in &sel_set {
            for vi in &mut self.faces[fi].verts {
                if let Some(&nv) = dup_map.get(vi) {
                    *vi = nv;
                }
            }
            new_top_faces.push(fi);
        }

        // Build side quad walls connecting old boundary edge -> new boundary edge
        for (a, b) in boundary {
            let na = dup_map[&a];
            let nb = dup_map[&b];
            self.faces.push(BMFace {
                verts: vec![a, b, nb, na],
                smooth: self.smooth_shaded,
            });
        }

        Ok(new_top_faces)
    }

    pub fn extrude_edges(
        &mut self,
        edges: &[(u32, u32)],
        delta: Vec3,
    ) -> Result<Vec<(u32, u32)>, String> {
        if edges.is_empty() {
            return Err("No edges selected to extrude".to_string());
        }
        let mut dup_map: HashMap<u32, u32> = HashMap::new();
        for &(a, b) in edges {
            for vi in [a, b] {
                if !dup_map.contains_key(&vi) && (vi as usize) < self.verts.len() {
                    let orig = self.verts[vi as usize].clone();
                    let nid = self.verts.len() as u32;
                    self.verts.push(BMVert {
                        pos: orig.pos + delta,
                        uv: orig.uv,
                    });
                    dup_map.insert(vi, nid);
                }
            }
        }
        let mut new_edges = Vec::with_capacity(edges.len());
        for &(a, b) in edges {
            if let (Some(&na), Some(&nb)) = (dup_map.get(&a), dup_map.get(&b)) {
                self.faces.push(BMFace {
                    verts: vec![a, b, nb, na],
                    smooth: self.smooth_shaded,
                });
                new_edges.push(edge_key(na, nb));
            }
        }
        Ok(new_edges)
    }

    pub fn extrude_verts(&mut self, vert_ids: &[u32], delta: Vec3) -> Result<Vec<u32>, String> {
        if vert_ids.is_empty() {
            return Err("No vertices selected to extrude".to_string());
        }
        let mut out = Vec::with_capacity(vert_ids.len());
        for &vi in vert_ids {
            if let Some(orig) = self.verts.get(vi as usize).cloned() {
                let nid = self.verts.len() as u32;
                self.verts.push(BMVert {
                    pos: orig.pos + delta,
                    uv: orig.uv,
                });
                out.push(nid);
            }
        }
        Ok(out)
    }

    /// Insets each selected face toward its centroid and connects the border with quads.
    pub fn inset_faces(&mut self, face_ids: &[usize], thickness: f32) -> Result<Vec<usize>, String> {
        let t = thickness.clamp(0.05, 0.85);
        let mut new_inner = Vec::new();
        let mut added = 0usize;
        for &fi in face_ids {
            let Some(orig_verts) = self.faces.get(fi).map(|f| f.verts.clone()) else {
                continue;
            };
            if orig_verts.len() < 3 {
                continue;
            }
            let smooth = self.faces[fi].smooth;
            let c = self.face_center(fi);
            let mut inner = Vec::with_capacity(orig_verts.len());
            for &vi in &orig_verts {
                let ov = &self.verts[vi as usize];
                let nid = self.verts.len() as u32;
                self.verts.push(BMVert {
                    pos: ov.pos.lerp(c, t),
                    uv: ov.uv,
                });
                inner.push(nid);
            }
            let n = orig_verts.len();
            for i in 0..n {
                let a = orig_verts[i];
                let b = orig_verts[(i + 1) % n];
                let ib = inner[(i + 1) % n];
                let ia = inner[i];
                self.faces.push(BMFace {
                    verts: vec![a, b, ib, ia],
                    smooth,
                });
            }
            self.faces[fi].verts = inner;
            new_inner.push(fi);
            added += 1;
        }
        if added == 0 {
            return Err("No valid faces selected to inset".to_string());
        }
        Ok(new_inner)
    }

    /// Chamfers / bevels selected edges with `width` and `segments` rounded steps.
    pub fn bevel_edges(
        &mut self,
        edges: &[(u32, u32)],
        width: f32,
        segments: usize,
    ) -> Result<usize, String> {
        let edge_set: HashSet<(u32, u32)> = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
        if edge_set.is_empty() {
            return Err("No edges selected to bevel".to_string());
        }
        let w = width.clamp(0.02, 0.42);
        let segs = segments.clamp(1, 4);
        let e2f = self.edge_to_faces();

        // Map (face_idx, vert_id) -> pulled-in corner vert for every face touching a beveled edge
        let mut pulled: HashMap<(usize, u32), u32> = HashMap::new();
        let mut faces_touched: HashSet<usize> = HashSet::new();
        for &ek in &edge_set {
            if let Some(fs) = e2f.get(&ek) {
                for &fi in fs {
                    faces_touched.insert(fi);
                }
            }
        }

        for &fi in &faces_touched {
            let fv = self.faces[fi].verts.clone();
            let c = self.face_center(fi);
            let n = fv.len();
            let mut updated = fv.clone();
            for i in 0..n {
                let vi = fv[i];
                let prev_e = edge_key(fv[(i + n - 1) % n], vi);
                let next_e = edge_key(vi, fv[(i + 1) % n]);
                if edge_set.contains(&prev_e) || edge_set.contains(&next_e) {
                    let ov = self.verts[vi as usize].clone();
                    let nid = self.verts.len() as u32;
                    self.verts.push(BMVert {
                        pos: ov.pos.lerp(c, w),
                        uv: ov.uv,
                    });
                    pulled.insert((fi, vi), nid);
                    updated[i] = nid;
                }
            }
            self.faces[fi].verts = updated;
        }

        let mut beveled = 0usize;
        let mut corner_loops: HashMap<u32, Vec<u32>> = HashMap::new();

        for &ek in &edge_set {
            let Some(fs) = e2f.get(&ek) else {
                continue;
            };
            if fs.len() != 2 {
                continue;
            }
            let (f0, f1) = (fs[0], fs[1]);
            let (Some(&a0), Some(&b0), Some(&a1), Some(&b1)) = (
                pulled.get(&(f0, ek.0)),
                pulled.get(&(f0, ek.1)),
                pulled.get(&(f1, ek.0)),
                pulled.get(&(f1, ek.1)),
            ) else {
                continue;
            };

            corner_loops.entry(ek.0).or_default().extend([a0, a1]);
            corner_loops.entry(ek.1).or_default().extend([b0, b1]);

            let mid_a = (self.verts[ek.0 as usize].pos + self.verts[a0 as usize].pos + self.verts[a1 as usize].pos) / 3.0;
            let mid_b = (self.verts[ek.1 as usize].pos + self.verts[b0 as usize].pos + self.verts[b1 as usize].pos) / 3.0;
            let n0 = self.face_normal(f0);
            let n1 = self.face_normal(f1);
            let bevel_n = (n0 + n1).normalized_or(Vec3::Y);

            // Build `segs` interpolated bevel strips
            let mut prev_a = a0;
            let mut prev_b = b0;
            for s in 1..=segs {
                let (cur_a, cur_b) = if s == segs {
                    (a1, b1)
                } else {
                    let t = s as f32 / segs as f32;
                    let arch = (t * std::f32::consts::PI).sin() * w * 0.18;
                    let pa = self.verts[a0 as usize].pos.lerp(self.verts[a1 as usize].pos, t)
                        + (self.verts[ek.0 as usize].pos - mid_a).normalized_or(bevel_n) * arch;
                    let pb = self.verts[b0 as usize].pos.lerp(self.verts[b1 as usize].pos, t)
                        + (self.verts[ek.1 as usize].pos - mid_b).normalized_or(bevel_n) * arch;
                    let ia = self.verts.len() as u32;
                    self.verts.push(BMVert { pos: pa, uv: self.verts[ek.0 as usize].uv });
                    let ib = self.verts.len() as u32;
                    self.verts.push(BMVert { pos: pb, uv: self.verts[ek.1 as usize].uv });
                    (ia, ib)
                };
                // Orient strip to align with average of adjacent face normals
                let mut quad = vec![prev_a, cur_a, cur_b, prev_b];
                if self.face_normal_of(&quad).dot(bevel_n) < 0.0 {
                    quad.reverse();
                }
                self.faces.push(BMFace {
                    verts: quad,
                    smooth: self.smooth_shaded,
                });
                prev_a = cur_a;
                prev_b = cur_b;
            }
            beveled += 1;
        }

        // Cap corner junctions where 3+ beveled edges meet (e.g. cube corners)
        for (vi, mut pts) in corner_loops {
            pts.sort_unstable();
            pts.dedup();
            if pts.len() >= 3 {
                let orig_pos = self.verts[vi as usize].pos;
                let center: Vec3 = pts.iter().map(|&id| self.verts[id as usize].pos).fold(Vec3::ZERO, |a, b| a + b) / (pts.len() as f32);
                let out_dir = (orig_pos - center).normalized_or(Vec3::Y);
                let ref_v = if out_dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                let u = out_dir.cross(ref_v).normalized_or(Vec3::X);
                let v = out_dir.cross(u).normalized_or(Vec3::Z);
                pts.sort_by(|&a, &b| {
                    let da = self.verts[a as usize].pos - center;
                    let db = self.verts[b as usize].pos - center;
                    da.dot(v).atan2(da.dot(u)).partial_cmp(&db.dot(v).atan2(db.dot(u))).unwrap_or(std::cmp::Ordering::Equal)
                });
                let mut fverts = pts;
                if self.face_normal_of(&fverts).dot(out_dir) < 0.0 {
                    fverts.reverse();
                }
                self.faces.push(BMFace {
                    verts: fverts,
                    smooth: self.smooth_shaded,
                });
            }
        }

        self.remove_orphan_verts();
        if beveled == 0 {
            return Err("Selected edges need 2 adjacent faces to bevel".to_string());
        }
        Ok(beveled)
    }

    /// Bevels (truncates) selected vertices into corner polygon caps.
    pub fn bevel_verts(&mut self, vert_ids: &[u32], width: f32) -> Result<usize, String> {
        let v_set: HashSet<u32> = vert_ids.iter().copied().collect();
        if v_set.is_empty() {
            return Err("No vertices selected to bevel".to_string());
        }
        let w = width.clamp(0.05, 0.45);
        let adj = self.vert_adjacency();
        let mut cut_map: HashMap<(u32, u32), u32> = HashMap::new(); // (target_v, neighbor_v) -> cut_vert

        for &vi in &v_set {
            if (vi as usize) >= self.verts.len() {
                continue;
            }
            let vp = self.verts[vi as usize].pos;
            let vuv = self.verts[vi as usize].uv;
            for &nb in &adj[vi as usize] {
                let np = self.verts[nb as usize].pos;
                let nid = self.verts.len() as u32;
                self.verts.push(BMVert {
                    pos: vp.lerp(np, w),
                    uv: vuv,
                });
                cut_map.insert((vi, nb), nid);
            }
        }

        // Replace beveled corner inside every incident face with its two cut points
        for f in &mut self.faces {
            let orig = f.verts.clone();
            let n = orig.len();
            let mut next = Vec::with_capacity(n + 2);
            for i in 0..n {
                let cur = orig[i];
                if v_set.contains(&cur) {
                    let prev = orig[(i + n - 1) % n];
                    let nxt = orig[(i + 1) % n];
                    if let (Some(&cp), Some(&cn)) = (cut_map.get(&(cur, prev)), cut_map.get(&(cur, nxt))) {
                        next.push(cp);
                        next.push(cn);
                    }
                } else {
                    next.push(cur);
                }
            }
            f.verts = next;
        }

        let mut count = 0usize;
        for &vi in &v_set {
            let mut ring: Vec<u32> = adj
                .get(vi as usize)
                .map(|nbs| nbs.iter().filter_map(|&nb| cut_map.get(&(vi, nb)).copied()).collect())
                .unwrap_or_default();
            if ring.len() >= 3 {
                let vp = self.verts[vi as usize].pos;
                let center = ring.iter().map(|&id| self.verts[id as usize].pos).fold(Vec3::ZERO, |a, b| a + b) / (ring.len() as f32);
                let out_dir = (vp - center).normalized_or(Vec3::Y);
                let ref_v = if out_dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                let u = out_dir.cross(ref_v).normalized_or(Vec3::X);
                let v = out_dir.cross(u).normalized_or(Vec3::Z);
                ring.sort_by(|&a, &b| {
                    let da = self.verts[a as usize].pos - center;
                    let db = self.verts[b as usize].pos - center;
                    da.dot(v).atan2(da.dot(u)).partial_cmp(&db.dot(v).atan2(db.dot(u))).unwrap_or(std::cmp::Ordering::Equal)
                });
                if self.face_normal_of(&ring).dot(out_dir) < 0.0 {
                    ring.reverse();
                }
                self.faces.push(BMFace {
                    verts: ring,
                    smooth: self.smooth_shaded,
                });
                count += 1;
            }
        }
        self.remove_orphan_verts();
        Ok(count)
    }

    /// Loop Cut & Slide (`Ctrl+R`): splits the quad edge ring containing `seed_edge` into `cuts + 1` bands.
    pub fn loop_cut_quad_ring(
        &mut self,
        seed_edge: (u32, u32),
        cuts: usize,
        slide: f32,
    ) -> Result<Vec<(u32, u32)>, String> {
        let num_cuts = cuts.clamp(1, 8);
        let slide_off = slide.clamp(-0.75, 0.75) * 0.5;
        let ring = self.select_edge_ring(seed_edge);
        if ring.is_empty() {
            return Err("No quad edge ring found".to_string());
        }

        // For each edge in the ring, generate `num_cuts` split vertices ordered by canonical (e.0 -> e.1)
        let mut edge_splits: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for &ek in &ring {
            let p0 = self.verts[ek.0 as usize].pos;
            let p1 = self.verts[ek.1 as usize].pos;
            let uv0 = self.verts[ek.0 as usize].uv;
            let uv1 = self.verts[ek.1 as usize].uv;
            let mut ids = Vec::with_capacity(num_cuts);
            for k in 1..=num_cuts {
                let base_t = k as f32 / (num_cuts + 1) as f32;
                let t = (base_t + slide_off).clamp(0.05, 0.95);
                let id = self.verts.len() as u32;
                self.verts.push(BMVert {
                    pos: p0.lerp(p1, t),
                    uv: Vec2::new(uv0.x + (uv1.x - uv0.x) * t, uv0.y + (uv1.y - uv0.y) * t),
                });
                ids.push(id);
            }
            edge_splits.insert(ek, ids);
        }

        let mut new_faces = Vec::new();
        let mut new_loop_edges = Vec::new();

        for f in &self.faces {
            if f.verts.len() != 4 {
                new_faces.push(f.clone());
                continue;
            }
            let e_idx = (0..4).find(|&i| ring.contains(&edge_key(f.verts[i], f.verts[(i + 1) % 4])));
            let Some(i) = e_idx else {
                new_faces.push(f.clone());
                continue;
            };
            let v0 = f.verts[i];
            let v1 = f.verts[(i + 1) % 4];
            let v2 = f.verts[(i + 2) % 4];
            let v3 = f.verts[(i + 3) % 4];

            let ek0 = edge_key(v0, v1);
            let ek2 = edge_key(v3, v2);
            if !edge_splits.contains_key(&ek0) || !edge_splits.contains_key(&ek2) {
                new_faces.push(f.clone());
                continue;
            }

            let mut s0 = edge_splits[&ek0].clone();
            if v0 != ek0.0 {
                s0.reverse();
            }
            let mut s2 = edge_splits[&ek2].clone();
            if v3 != ek2.0 {
                s2.reverse();
            }

            let mut col_a = Vec::with_capacity(num_cuts + 2);
            col_a.push(v0);
            col_a.extend_from_slice(&s0);
            col_a.push(v1);

            let mut col_b = Vec::with_capacity(num_cuts + 2);
            col_b.push(v3);
            col_b.extend_from_slice(&s2);
            col_b.push(v2);

            for k in 0..=num_cuts {
                new_faces.push(BMFace {
                    verts: vec![col_a[k], col_a[k + 1], col_b[k + 1], col_b[k]],
                    smooth: f.smooth,
                });
                if k < num_cuts {
                    new_loop_edges.push(edge_key(col_a[k + 1], col_b[k + 1]));
                }
            }
        }

        self.faces = new_faces;
        Ok(new_loop_edges)
    }

    /// Slices all faces crossed by a cutting plane (Knife tool projected from screen stroke).
    pub fn knife_cut_plane(&mut self, origin: Vec3, normal: Vec3) -> Result<usize, String> {
        let n = normal.normalized_or(Vec3::X);
        let dist = |p: Vec3| (p - origin).dot(n);
        let eps = 1e-4;

        let mut split_cache: HashMap<(u32, u32), u32> = HashMap::new();
        let mut out_faces = Vec::with_capacity(self.faces.len() + 8);
        let mut cut_count = 0usize;

        for f in self.faces.clone() {
            if f.verts.len() < 3 {
                continue;
            }
            let mut front = Vec::new();
            let mut back = Vec::new();
            let len = f.verts.len();

            for i in 0..len {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % len];
                let pa = self.verts[a as usize].pos;
                let pb = self.verts[b as usize].pos;
                let da = dist(pa);
                let db = dist(pb);

                if da >= -eps {
                    front.push(a);
                }
                if da <= eps {
                    back.push(a);
                }
                if (da > eps && db < -eps) || (da < -eps && db > eps) {
                    let ek = edge_key(a, b);
                    let mid = *split_cache.entry(ek).or_insert_with(|| {
                        let t = (da / (da - db)).clamp(0.0, 1.0);
                        let id = self.verts.len() as u32;
                        let uva = self.verts[a as usize].uv;
                        let uvb = self.verts[b as usize].uv;
                        self.verts.push(BMVert {
                            pos: pa.lerp(pb, t),
                            uv: Vec2::new(uva.x + (uvb.x - uva.x) * t, uva.y + (uvb.y - uva.y) * t),
                        });
                        id
                    });
                    front.push(mid);
                    back.push(mid);
                }
            }

            if front.len() >= 3 && back.len() >= 3 && !(front == f.verts || back == f.verts) {
                out_faces.push(BMFace { verts: front, smooth: f.smooth });
                out_faces.push(BMFace { verts: back, smooth: f.smooth });
                cut_count += 1;
            } else {
                out_faces.push(f);
            }
        }

        if cut_count == 0 {
            return Err("Knife line did not intersect any faces".to_string());
        }
        self.faces = out_faces;
        Ok(cut_count)
    }

    pub fn merge_at_center(&mut self, vert_ids: &[u32]) -> Result<u32, String> {
        let targets: HashSet<u32> = vert_ids
            .iter()
            .copied()
            .filter(|&vi| (vi as usize) < self.verts.len())
            .collect();
        if targets.len() < 2 {
            return Err("Select at least 2 vertices to merge".to_string());
        }
        let mut center = Vec3::ZERO;
        let mut min_id = u32::MAX;
        for &vi in &targets {
            center += self.verts[vi as usize].pos;
            min_id = min_id.min(vi);
        }
        center = center / (targets.len() as f32);
        self.verts[min_id as usize].pos = center;

        for f in &mut self.faces {
            for vi in &mut f.verts {
                if targets.contains(vi) {
                    *vi = min_id;
                }
            }
            dedup_consecutive(&mut f.verts);
        }
        self.faces.retain(|f| f.verts.len() >= 3);
        let new_id = self.remap_and_compact_keep(min_id);
        Ok(new_id)
    }

    pub fn merge_by_distance(&mut self, threshold: f32) -> usize {
        let eps = threshold.max(1e-5);
        let inv = 1.0 / eps;
        let mut map: HashMap<(i64, i64, i64), u32> = HashMap::new();
        let mut remap = Vec::with_capacity(self.verts.len());
        let mut merged = 0usize;

        for (i, v) in self.verts.iter().enumerate() {
            let key = (
                (v.pos.x * inv).round() as i64,
                (v.pos.y * inv).round() as i64,
                (v.pos.z * inv).round() as i64,
            );
            let target = *map.entry(key).or_insert(i as u32);
            if target != i as u32 {
                merged += 1;
            }
            remap.push(target);
        }

        if merged == 0 {
            return 0;
        }
        for f in &mut self.faces {
            for vi in &mut f.verts {
                *vi = remap[*vi as usize];
            }
            dedup_consecutive(&mut f.verts);
        }
        self.faces.retain(|f| f.verts.len() >= 3);
        self.remove_orphan_verts();
        merged
    }

    pub fn delete_faces(&mut self, face_ids: &[usize]) -> usize {
        let del: HashSet<usize> = face_ids.iter().copied().collect();
        let before = self.faces.len();
        let mut idx = 0usize;
        self.faces.retain(|_| {
            let keep = !del.contains(&idx);
            idx += 1;
            keep
        });
        let removed = before - self.faces.len();
        self.remove_orphan_verts();
        removed
    }

    pub fn delete_edges(&mut self, edges: &[(u32, u32)]) -> usize {
        let del: HashSet<(u32, u32)> = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
        let before = self.faces.len();
        self.faces.retain(|f| {
            !(0..f.verts.len()).any(|i| del.contains(&edge_key(f.verts[i], f.verts[(i + 1) % f.verts.len()])))
        });
        let removed = before - self.faces.len();
        self.remove_orphan_verts();
        removed
    }

    pub fn delete_verts(&mut self, vert_ids: &[u32]) -> usize {
        let del: HashSet<u32> = vert_ids.iter().copied().collect();
        let before = self.faces.len();
        self.faces.retain(|f| !f.verts.iter().any(|v| del.contains(v)));
        let removed = before - self.faces.len();
        self.remove_orphan_verts();
        removed
    }

    /// Dissolves selected adjacent faces into a single n-gon face along their outer boundary.
    pub fn dissolve_faces(&mut self, face_ids: &[usize]) -> Result<usize, String> {
        let sel: HashSet<usize> = face_ids
            .iter()
            .copied()
            .filter(|&fi| fi < self.faces.len())
            .collect();
        if sel.len() < 2 {
            return Err("Select at least 2 adjacent faces to dissolve".to_string());
        }
        let mut edge_count: HashMap<(u32, u32), usize> = HashMap::new();
        let mut dir_edges: Vec<(u32, u32)> = Vec::new();
        let mut avg_smooth = false;
        for &fi in &sel {
            avg_smooth |= self.faces[fi].smooth;
            let fv = &self.faces[fi].verts;
            for i in 0..fv.len() {
                let a = fv[i];
                let b = fv[(i + 1) % fv.len()];
                *edge_count.entry(edge_key(a, b)).or_insert(0) += 1;
                dir_edges.push((a, b));
            }
        }
        let boundary: Vec<(u32, u32)> = dir_edges
            .into_iter()
            .filter(|&(a, b)| edge_count.get(&edge_key(a, b)).copied().unwrap_or(0) == 1)
            .collect();
        if boundary.len() < 3 {
            return Err("Cannot dissolve closed shell".to_string());
        }
        let mut next_map: HashMap<u32, u32> = HashMap::new();
        for (a, b) in &boundary {
            next_map.insert(*a, *b);
        }
        let start = boundary[0].0;
        let mut loop_verts = vec![start];
        let mut cur = start;
        for _ in 0..boundary.len() + 1 {
            let Some(&nxt) = next_map.get(&cur) else {
                break;
            };
            if nxt == start {
                break;
            }
            loop_verts.push(nxt);
            cur = nxt;
        }
        if loop_verts.len() != boundary.len() {
            return Err("Selected faces must form a single simple boundary".to_string());
        }
        self.delete_faces(face_ids);
        self.faces.push(BMFace {
            verts: loop_verts,
            smooth: avg_smooth,
        });
        Ok(self.faces.len() - 1)
    }

    /// Creates a new polygon face connecting the selected vertices ordered around their best-fit plane.
    pub fn fill_face(&mut self, vert_ids: &[u32]) -> Result<usize, String> {
        let mut unique: Vec<u32> = vert_ids
            .iter()
            .copied()
            .filter(|&vi| (vi as usize) < self.verts.len())
            .collect();
        unique.sort_unstable();
        unique.dedup();
        if unique.len() < 3 {
            return Err("Select at least 3 vertices to fill a face".to_string());
        }
        let center = unique
            .iter()
            .map(|&vi| self.verts[vi as usize].pos)
            .fold(Vec3::ZERO, |a, b| a + b)
            / (unique.len() as f32);

        // Estimate plane normal via covariance / first cross product
        let mut n = Vec3::ZERO;
        for i in 1..(unique.len() - 1) {
            let a = self.verts[unique[0] as usize].pos;
            let b = self.verts[unique[i] as usize].pos;
            let c = self.verts[unique[i + 1] as usize].pos;
            n += (b - a).cross(c - a);
        }
        n = n.normalized_or(Vec3::Y);
        let ref_v = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u = n.cross(ref_v).normalized_or(Vec3::X);
        let v = n.cross(u).normalized_or(Vec3::Z);

        unique.sort_by(|&a, &b| {
            let da = self.verts[a as usize].pos - center;
            let db = self.verts[b as usize].pos - center;
            da.dot(v)
                .atan2(da.dot(u))
                .partial_cmp(&db.dot(v).atan2(db.dot(u)))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        self.faces.push(BMFace {
            verts: unique,
            smooth: self.smooth_shaded,
        });
        Ok(self.faces.len() - 1)
    }

    /// v6.6.0: Fills a selected vertex loop with a clean radial grid fan around a centroid vertex.
    pub fn grid_fill(&mut self, vert_ids: &[u32]) -> Result<usize, String> {
        let mut unique: Vec<u32> = vert_ids
            .iter()
            .copied()
            .filter(|&vi| (vi as usize) < self.verts.len())
            .collect();
        unique.sort_unstable();
        unique.dedup();
        if unique.len() < 3 {
            return Err("Select at least 3 vertices for Grid Fill".to_string());
        }
        let center = unique
            .iter()
            .map(|&vi| self.verts[vi as usize].pos)
            .fold(Vec3::ZERO, |a, b| a + b)
            / (unique.len() as f32);

        let mut n = Vec3::ZERO;
        for i in 1..(unique.len() - 1) {
            let a = self.verts[unique[0] as usize].pos;
            let b = self.verts[unique[i] as usize].pos;
            let c = self.verts[unique[i + 1] as usize].pos;
            n += (b - a).cross(c - a);
        }
        n = n.normalized_or(Vec3::Y);
        let ref_v = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u = n.cross(ref_v).normalized_or(Vec3::X);
        let v = n.cross(u).normalized_or(Vec3::Z);

        unique.sort_by(|&a, &b| {
            let da = self.verts[a as usize].pos - center;
            let db = self.verts[b as usize].pos - center;
            da.dot(v)
                .atan2(da.dot(u))
                .partial_cmp(&db.dot(v).atan2(db.dot(u)))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let c_idx = self.verts.len() as u32;
        self.verts.push(BMVert {
            pos: center,
            uv: crate::math::Vec2::new(0.5, 0.5),
        });
        let len = unique.len();
        for i in 0..len {
            let a = unique[i];
            let b = unique[(i + 1) % len];
            self.faces.push(BMFace {
                verts: vec![a, b, c_idx],
                smooth: self.smooth_shaded,
            });
        }
        Ok(len)
    }

    /// Bridges two disjoint selected edge loops with quad faces.
    pub fn bridge_edge_loops(&mut self, edges: &[(u32, u32)]) -> Result<usize, String> {
        if edges.len() < 6 {
            return Err("Select two edge loops (at least 3 edges each) to bridge".to_string());
        }
        let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
        for &(a, b) in edges {
            adj.entry(a).or_default().push(b);
            adj.entry(b).or_default().push(a);
        }

        // Extract connected components as ordered vertex loops
        let mut visited: HashSet<u32> = HashSet::new();
        let mut loops: Vec<Vec<u32>> = Vec::new();
        for &start in adj.keys() {
            if visited.contains(&start) {
                continue;
            }
            let mut loop_v = Vec::new();
            let mut cur = start;
            let mut prev = u32::MAX;
            for _ in 0..512 {
                if !visited.insert(cur) {
                    break;
                }
                loop_v.push(cur);
                let nxt = adj[&cur]
                    .iter()
                    .copied()
                    .find(|&nb| nb != prev && !visited.contains(&nb));
                prev = cur;
                match nxt {
                    Some(nv) => cur = nv,
                    None => break,
                }
            }
            if loop_v.len() >= 3 {
                loops.push(loop_v);
            }
        }

        if loops.len() != 2 {
            return Err(format!("Expected exactly 2 edge loops, found {}", loops.len()));
        }
        let a = &loops[0];
        let mut b = loops[1].clone();
        if a.len() != b.len() {
            return Err(format!(
                "Edge loops must have same vertex count ({} vs {})",
                a.len(),
                b.len()
            ));
        }

        // Align loop B direction and rotation offset for minimal twist
        let n = a.len();
        let score = |cand: &[u32]| -> f32 {
            (0..n)
                .map(|i| (self.verts[a[i] as usize].pos - self.verts[cand[i] as usize].pos).length_sq())
                .sum()
        };
        let mut best_b = b.clone();
        let mut best_s = score(&b);
        for _ in 0..2 {
            for rot in 0..n {
                let mut rotated = b.clone();
                rotated.rotate_left(rot);
                let sc = score(&rotated);
                if sc < best_s {
                    best_s = sc;
                    best_b = rotated;
                }
            }
            b.reverse();
        }

        for i in 0..n {
            let j = (i + 1) % n;
            self.faces.push(BMFace {
                verts: vec![a[i], a[j], best_b[j], best_b[i]],
                smooth: self.smooth_shaded,
            });
        }
        Ok(n)
    }

    // --- Topology Conversion & Analysis (Phase 4 v0.5) ---

    pub fn triangulate(&mut self) -> usize {
        let mut out = Vec::with_capacity(self.faces.len() * 2);
        let mut changed = 0usize;
        for f in &self.faces {
            if f.verts.len() <= 3 {
                out.push(f.clone());
            } else {
                for [a, b, c] in self.triangulate_face_indices(&f.verts) {
                    out.push(BMFace {
                        verts: vec![a, b, c],
                        smooth: f.smooth,
                    });
                }
                changed += 1;
            }
        }
        self.faces = out;
        changed
    }

    /// Merges adjacent coplanar triangle pairs sharing a diagonal edge into clean quads.
    pub fn quadrangulate(&mut self, max_angle_deg: f32) -> usize {
        let cos_limit = max_angle_deg.to_radians().cos();
        let e2f = self.edge_to_faces();
        let mut used: HashSet<usize> = HashSet::new();
        let mut out = Vec::with_capacity(self.faces.len());
        let mut pairs = 0usize;

        // Gather candidate triangle pairs sharing an edge, scored by coplanarity and quad quality
        let mut candidates: Vec<(f32, usize, usize, (u32, u32))> = Vec::new();
        for (&ek, fs) in &e2f {
            if fs.len() != 2 {
                continue;
            }
            let (f0, f1) = (fs[0], fs[1]);
            if self.faces[f0].verts.len() != 3 || self.faces[f1].verts.len() != 3 {
                continue;
            }
            let n0 = self.face_normal(f0);
            let n1 = self.face_normal(f1);
            let dot = n0.dot(n1);
            if dot >= cos_limit {
                candidates.push((dot, f0, f1, ek));
            }
        }
        // Prefer sharpest/most-coplanar pairs first
        candidates.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        for (_, f0, f1, ek) in candidates {
            if used.contains(&f0) || used.contains(&f1) {
                continue;
            }
            let v0 = &self.faces[f0].verts;
            let v1 = &self.faces[f1].verts;
            let opp0 = v0.iter().copied().find(|&x| x != ek.0 && x != ek.1);
            let opp1 = v1.iter().copied().find(|&x| x != ek.0 && x != ek.1);
            let (Some(o0), Some(o1)) = (opp0, opp1) else {
                continue;
            };
            if o0 == o1 {
                continue;
            }
            // Build oriented quad following v0's winding order
            let i_o0 = v0.iter().position(|&x| x == o0).unwrap();
            let a = v0[i_o0];
            let b = v0[(i_o0 + 1) % 3];
            let c = o1;
            let d = v0[(i_o0 + 2) % 3];

            // Verify convexity via consistent cross signs against f0 normal
            let fn_ = self.face_normal(f0);
            let q = [a, b, c, d];
            let convex = (0..4).all(|k| {
                let p_prev = self.verts[q[(k + 3) % 4] as usize].pos;
                let p_cur = self.verts[q[k] as usize].pos;
                let p_next = self.verts[q[(k + 1) % 4] as usize].pos;
                (p_next - p_cur).cross(p_cur - p_prev).dot(fn_) <= 1e-4
            });
            if !convex {
                continue;
            }

            used.insert(f0);
            used.insert(f1);
            out.push(BMFace {
                verts: vec![a, b, c, d],
                smooth: self.faces[f0].smooth,
            });
            pairs += 1;
        }

        for (fi, f) in self.faces.iter().enumerate() {
            if !used.contains(&fi) {
                out.push(f.clone());
            }
        }
        self.faces = out;
        pairs
    }

    pub fn check_manifold(&self) -> ManifoldReport {
        let e2f = self.edge_to_faces();
        let mut boundary_edges = 0usize;
        let mut non_manifold_edges = 0usize;
        for fs in e2f.values() {
            if fs.len() == 1 {
                boundary_edges += 1;
            } else if fs.len() > 2 {
                non_manifold_edges += 1;
            }
        }
        let mut used_verts = HashSet::new();
        let mut tris = 0usize;
        let mut quads = 0usize;
        let mut ngons = 0usize;
        let mut volume = 0.0f32;
        let mut area = 0.0f32;

        for f in &self.faces {
            match f.verts.len() {
                3 => tris += 1,
                4 => quads += 1,
                n if n > 4 => ngons += 1,
                _ => {}
            }
            for &vi in &f.verts {
                used_verts.insert(vi);
            }
            for [a, b, c] in self.triangulate_face_indices(&f.verts) {
                let p0 = self.verts[a as usize].pos;
                let p1 = self.verts[b as usize].pos;
                let p2 = self.verts[c as usize].pos;
                area += (p1 - p0).cross(p2 - p0).length() * 0.5;
                volume += p0.dot(p1.cross(p2)) / 6.0;
            }
        }

        let isolated_verts = self.verts.len().saturating_sub(used_verts.len());
        ManifoldReport {
            verts: self.verts.len(),
            edges: e2f.len(),
            faces: self.faces.len(),
            tris,
            quads,
            ngons,
            boundary_edges,
            non_manifold_edges,
            isolated_verts,
            watertight: boundary_edges == 0 && non_manifold_edges == 0 && !self.faces.is_empty(),
            volume,
            surface_area: area,
        }
    }

    pub fn remove_orphan_verts(&mut self) {
        let mut used = vec![false; self.verts.len()];
        for f in &self.faces {
            for &vi in &f.verts {
                if (vi as usize) < used.len() {
                    used[vi as usize] = true;
                }
            }
        }
        if used.iter().all(|&u| u) {
            return;
        }
        let mut remap = vec![0u32; self.verts.len()];
        let mut new_verts = Vec::with_capacity(self.verts.len());
        for (i, v) in self.verts.drain(..).enumerate() {
            if used[i] {
                remap[i] = new_verts.len() as u32;
                new_verts.push(v);
            }
        }
        self.verts = new_verts;
        for f in &mut self.faces {
            for vi in &mut f.verts {
                *vi = remap[*vi as usize];
            }
        }
    }

    fn remap_and_compact_keep(&mut self, keep_id: u32) -> u32 {
        let mut used = vec![false; self.verts.len()];
        for f in &self.faces {
            for &vi in &f.verts {
                if (vi as usize) < used.len() {
                    used[vi as usize] = true;
                }
            }
        }
        if (keep_id as usize) < used.len() {
            used[keep_id as usize] = true;
        }
        let mut remap = vec![0u32; self.verts.len()];
        let mut new_verts = Vec::with_capacity(self.verts.len());
        for (i, v) in self.verts.drain(..).enumerate() {
            if used[i] {
                remap[i] = new_verts.len() as u32;
                new_verts.push(v);
            }
        }
        self.verts = new_verts;
        for f in &mut self.faces {
            for vi in &mut f.verts {
                *vi = remap[*vi as usize];
            }
        }
        remap.get(keep_id as usize).copied().unwrap_or(0)
    }

    pub fn transform_bounds(&self, model: Mat4) -> (Vec3, Vec3) {
        let mut mn = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
        let mut mx = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for v in &self.verts {
            let p = model.transform_point(v.pos);
            mn = mn.min(p);
            mx = mx.max(p);
        }
        (mn, mx)
    }
}

fn dedup_consecutive(v: &mut Vec<u32>) {
    v.dedup();
    if v.len() >= 2 && v.first() == v.last() {
        v.pop();
    }
}

fn point_in_tri_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let sign = |p1: Vec2, p2: Vec2, p3: Vec2| {
        (p1.x - p3.x) * (p2.y - p3.y) - (p2.x - p3.x) * (p1.y - p3.y)
    };
    let d1 = sign(p, a, b);
    let d2 = sign(p, b, c);
    let d3 = sign(p, c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

/// Ray-cast point-in-polygon test in 2D screen space for Lasso Select.
pub fn point_in_polygon_2d(pt: Vec2, poly: &[Vec2]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let pi = poly[i];
        let pj = poly[j];
        let intersect = ((pi.y > pt.y) != (pj.y > pt.y))
            && (pt.x < (pj.x - pi.x) * (pt.y - pi.y) / (pj.y - pi.y + 1e-9) + pi.x);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}
