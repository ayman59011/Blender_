use crate::math::{Aabb, Mat4, Vec2, Vec3, PI};
use std::collections::HashSet;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// Averaged position-grouped normal used to extrude crack-free selection outlines.
    pub outline_normal: [f32; 3],
}

impl Vertex {
    #[inline]
    pub fn new(pos: Vec3, normal: Vec3, uv: Vec2) -> Self {
        let n = normal.to_array();
        Self {
            pos: pos.to_array(),
            normal: n,
            uv: [uv.x, uv.y],
            outline_normal: n,
        }
    }

    #[inline]
    pub fn position(&self) -> Vec3 {
        Vec3::new(self.pos[0], self.pos[1], self.pos[2])
    }

    #[inline]
    pub fn norm(&self) -> Vec3 {
        Vec3::new(self.normal[0], self.normal[1], self.normal[2])
    }
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub wire_indices: Vec<u32>,
    pub smooth_shaded: bool,
    pub revision: u64,
}

impl Default for Mesh {
    fn default() -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            wire_indices: Vec::new(),
            smooth_shaded: false,
            revision: 1,
        }
    }
}

impl Mesh {
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>, smooth_shaded: bool) -> Self {
        let mut m = Self {
            vertices,
            indices,
            wire_indices: Vec::new(),
            smooth_shaded,
            revision: 1,
        };
        m.rebuild_wire_indices();
        m.compute_outline_normals();
        m
    }

    pub fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn tri_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn bounds(&self) -> Aabb {
        let mut aabb = Aabb::EMPTY;
        for v in &self.vertices {
            aabb.include(v.position());
        }
        aabb
    }

    pub fn world_bounds(&self, model: Mat4) -> Aabb {
        let mut aabb = Aabb::EMPTY;
        for v in &self.vertices {
            aabb.include(model.transform_point(v.position()));
        }
        aabb
    }

    pub fn rebuild_wire_indices(&mut self) {
        let mut edges = HashSet::with_capacity(self.indices.len());
        let mut out = Vec::with_capacity(self.indices.len() * 2);
        for tri in self.indices.chunks_exact(3) {
            let pairs = [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])];
            for (a, b) in pairs {
                let key = if a < b { (a, b) } else { (b, a) };
                if edges.insert(key) {
                    out.push(a);
                    out.push(b);
                }
            }
        }
        self.wire_indices = out;
    }

    /// Computes watertight, position-averaged outward normals for selection silhouette extrusion
    /// so hard-edged flat-shaded meshes (cubes, cones, icospheres) don't crack at corners.
    pub fn compute_outline_normals(&mut self) {
        use std::collections::HashMap;
        let b = self.bounds();
        let scale = b.radius().max(1e-3);
        let eps = (scale * 1e-4).max(1e-6);
        let inv = 1.0 / eps;

        let key_of = |p: [f32; 3]| -> (i64, i64, i64) {
            (
                (p[0] * inv).round() as i64,
                (p[1] * inv).round() as i64,
                (p[2] * inv).round() as i64,
            )
        };

        let mut accum: HashMap<(i64, i64, i64), Vec3> = HashMap::new();
        for tri in self.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= self.vertices.len() || i1 >= self.vertices.len() || i2 >= self.vertices.len() {
                continue;
            }
            let p = [
                self.vertices[i0].position(),
                self.vertices[i1].position(),
                self.vertices[i2].position(),
            ];
            let fn_area = (p[1] - p[0]).cross(p[2] - p[0]);
            if fn_area.length_sq() < 1e-12 {
                continue;
            }
            let fn_dir = fn_area.normalized();
            let ids = [i0, i1, i2];
            for c in 0..3 {
                let e1 = (p[(c + 1) % 3] - p[c]).normalized_or(Vec3::X);
                let e2 = (p[(c + 2) % 3] - p[c]).normalized_or(Vec3::Y);
                let angle = e1.dot(e2).clamp(-1.0, 1.0).acos();
                let k = key_of(self.vertices[ids[c]].pos);
                *accum.entry(k).or_insert(Vec3::ZERO) += fn_dir * angle;
            }
        }

        for v in &mut self.vertices {
            let k = key_of(v.pos);
            let n = accum
                .get(&k)
                .copied()
                .map(|a| a.normalized_or(v.norm()))
                .unwrap_or_else(|| v.norm());
            v.outline_normal = n.to_array();
        }
    }

    pub fn recompute_normals(&mut self) {
        if self.smooth_shaded {
            self.compute_smooth_normals();
        } else {
            self.compute_flat_normals();
        }
        self.bump_revision();
    }

    pub fn compute_smooth_normals(&mut self) {
        // Group coincident vertex positions so split-vertex meshes (cubes, imported OBJs) smooth nicely.
        let mut accum = vec![Vec3::ZERO; self.vertices.len()];
        for tri in self.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= self.vertices.len() || i1 >= self.vertices.len() || i2 >= self.vertices.len() {
                continue;
            }
            let p0 = self.vertices[i0].position();
            let p1 = self.vertices[i1].position();
            let p2 = self.vertices[i2].position();
            let n = (p1 - p0).cross(p2 - p0);
            accum[i0] += n;
            accum[i1] += n;
            accum[i2] += n;
        }
        for (v, n) in self.vertices.iter_mut().zip(accum) {
            let nn = n.normalized_or(Vec3::Y);
            v.normal = nn.to_array();
        }
        self.smooth_shaded = true;
        self.compute_outline_normals();
    }

    /// Converts indexed triangles to unshared vertices with crisp flat face normals.
    pub fn compute_flat_normals(&mut self) {
        let mut new_verts = Vec::with_capacity(self.indices.len());
        let mut new_indices = Vec::with_capacity(self.indices.len());
        for tri in self.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= self.vertices.len() || i1 >= self.vertices.len() || i2 >= self.vertices.len() {
                continue;
            }
            let v0 = self.vertices[i0];
            let v1 = self.vertices[i1];
            let v2 = self.vertices[i2];
            let n = (v1.position() - v0.position())
                .cross(v2.position() - v0.position())
                .normalized_or(Vec3::Y)
                .to_array();
            let base = new_verts.len() as u32;
            new_verts.push(Vertex { normal: n, outline_normal: n, ..v0 });
            new_verts.push(Vertex { normal: n, outline_normal: n, ..v1 });
            new_verts.push(Vertex { normal: n, outline_normal: n, ..v2 });
            new_indices.push(base);
            new_indices.push(base + 1);
            new_indices.push(base + 2);
        }
        self.vertices = new_verts;
        self.indices = new_indices;
        self.smooth_shaded = false;
        self.rebuild_wire_indices();
        self.compute_outline_normals();
    }

    pub fn set_shading(&mut self, smooth: bool) {
        if smooth {
            self.weld_positions(1e-4);
            self.compute_smooth_normals();
            self.rebuild_wire_indices();
        } else {
            self.compute_flat_normals();
        }
        self.bump_revision();
    }

    /// Weld vertices with identical rounded positions so smooth shading and Laplacian smooth work seamlessly.
    pub fn weld_positions(&mut self, eps: f32) {
        use std::collections::HashMap;
        let inv = 1.0 / eps.max(1e-6);
        let mut map: HashMap<(i64, i64, i64), u32> = HashMap::new();
        let mut new_verts: Vec<Vertex> = Vec::new();
        let mut remap = Vec::with_capacity(self.vertices.len());

        for v in &self.vertices {
            let key = (
                (v.pos[0] * inv).round() as i64,
                (v.pos[1] * inv).round() as i64,
                (v.pos[2] * inv).round() as i64,
            );
            let idx = *map.entry(key).or_insert_with(|| {
                let id = new_verts.len() as u32;
                new_verts.push(*v);
                id
            });
            remap.push(idx);
        }
        let mut new_indices = Vec::with_capacity(self.indices.len());
        for tri in self.indices.chunks_exact(3) {
            let a = remap[tri[0] as usize];
            let b = remap[tri[1] as usize];
            let c = remap[tri[2] as usize];
            if a != b && b != c && c != a {
                new_indices.push(a);
                new_indices.push(b);
                new_indices.push(c);
            }
        }
        self.vertices = new_verts;
        self.indices = new_indices;
        self.rebuild_wire_indices();
        self.bump_revision();
    }

    // --- Primitive Generators (matching Blender classics) ---

    pub fn cube(size: f32) -> Self {
        let h = size * 0.5;
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            // +Z
            ([0.0, 0.0, 1.0], [[-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h]]),
            // -Z
            ([0.0, 0.0, -1.0], [[h, -h, -h], [-h, -h, -h], [-h, h, -h], [h, h, -h]]),
            // +X
            ([1.0, 0.0, 0.0], [[h, -h, h], [h, -h, -h], [h, h, -h], [h, h, h]]),
            // -X
            ([-1.0, 0.0, 0.0], [[-h, -h, -h], [-h, -h, h], [-h, h, h], [-h, h, -h]]),
            // +Y
            ([0.0, 1.0, 0.0], [[-h, h, h], [h, h, h], [h, h, -h], [-h, h, -h]]),
            // -Y
            ([0.0, -1.0, 0.0], [[-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h]]),
        ];
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut vertices = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);
        for (n, corners) in &faces {
            let base = vertices.len() as u32;
            for i in 0..4 {
                vertices.push(Vertex {
                    pos: corners[i],
                    normal: *n,
                    uv: uvs[i],
                    outline_normal: *n,
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        Self::new(vertices, indices, false)
    }

    pub fn plane(size: f32, subdivisions: usize) -> Self {
        let sub = subdivisions.max(1);
        let mut vertices = Vec::with_capacity((sub + 1) * (sub + 1));
        let mut indices = Vec::with_capacity(sub * sub * 6);
        for z in 0..=sub {
            let v = z as f32 / sub as f32;
            let pz = (v - 0.5) * size;
            for x in 0..=sub {
                let u = x as f32 / sub as f32;
                let px = (u - 0.5) * size;
                vertices.push(Vertex::new(Vec3::new(px, 0.0, pz), Vec3::Y, Vec2::new(u, v)));
            }
        }
        let stride = (sub + 1) as u32;
        for z in 0..sub as u32 {
            for x in 0..sub as u32 {
                let a = z * stride + x;
                let b = a + 1;
                let c = a + stride;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        Self::new(vertices, indices, true)
    }

    pub fn uv_sphere(radius: f32, segments: usize, rings: usize) -> Self {
        let seg = segments.max(6);
        let rng = rings.max(4);
        let mut vertices = Vec::with_capacity((rng + 1) * (seg + 1));
        let mut indices = Vec::with_capacity(rng * seg * 6);
        for r in 0..=rng {
            let v = r as f32 / rng as f32;
            let phi = v * PI;
            let (sp, cp) = phi.sin_cos();
            for s in 0..=seg {
                let u = s as f32 / seg as f32;
                let theta = u * 2.0 * PI;
                let (st, ct) = theta.sin_cos();
                let n = Vec3::new(sp * ct, cp, sp * st);
                vertices.push(Vertex::new(n * radius, n, Vec2::new(u, v)));
            }
        }
        let stride = (seg + 1) as u32;
        for r in 0..rng as u32 {
            for s in 0..seg as u32 {
                let a = r * stride + s;
                let b = a + 1;
                let c = a + stride;
                let d = c + 1;
                if r != 0 {
                    indices.extend_from_slice(&[a, b, c]);
                }
                if r != (rng - 1) as u32 {
                    indices.extend_from_slice(&[b, d, c]);
                }
            }
        }
        let mut mesh = Self::new(vertices, indices, true);
        mesh.weld_positions(1e-4);
        mesh.compute_smooth_normals();
        mesh
    }

    pub fn icosphere(radius: f32, subdivisions: usize) -> Self {
        let t = (1.0 + 5.0f32.sqrt()) * 0.5;
        let base_pos = vec![
            Vec3::new(-1.0, t, 0.0).normalized(),
            Vec3::new(1.0, t, 0.0).normalized(),
            Vec3::new(-1.0, -t, 0.0).normalized(),
            Vec3::new(1.0, -t, 0.0).normalized(),
            Vec3::new(0.0, -1.0, t).normalized(),
            Vec3::new(0.0, 1.0, t).normalized(),
            Vec3::new(0.0, -1.0, -t).normalized(),
            Vec3::new(0.0, 1.0, -t).normalized(),
            Vec3::new(t, 0.0, -1.0).normalized(),
            Vec3::new(t, 0.0, 1.0).normalized(),
            Vec3::new(-t, 0.0, -1.0).normalized(),
            Vec3::new(-t, 0.0, 1.0).normalized(),
        ];
        let mut tris: Vec<[u32; 3]> = vec![
            [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
            [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
            [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
            [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
        ];
        let mut pos = base_pos;
        use std::collections::HashMap;
        for _ in 0..subdivisions.min(3) {
            let mut mid_cache: HashMap<(u32, u32), u32> = HashMap::new();
            let mut next = Vec::with_capacity(tris.len() * 4);
            let mut get_mid = |a: u32, b: u32, pos: &mut Vec<Vec3>| -> u32 {
                let key = if a < b { (a, b) } else { (b, a) };
                if let Some(&id) = mid_cache.get(&key) {
                    return id;
                }
                let m = (pos[a as usize] + pos[b as usize]).normalized();
                let id = pos.len() as u32;
                pos.push(m);
                mid_cache.insert(key, id);
                id
            };
            for [a, b, c] in tris {
                let ab = get_mid(a, b, &mut pos);
                let bc = get_mid(b, c, &mut pos);
                let ca = get_mid(c, a, &mut pos);
                next.push([a, ab, ca]);
                next.push([b, bc, ab]);
                next.push([c, ca, bc]);
                next.push([ab, bc, ca]);
            }
            tris = next;
        }
        let vertices: Vec<Vertex> = pos
            .into_iter()
            .map(|n| {
                let u = 0.5 + n.z.atan2(n.x) / (2.0 * PI);
                let v = 0.5 - n.y.clamp(-1.0, 1.0).asin() / PI;
                Vertex::new(n * radius, n, Vec2::new(u, v))
            })
            .collect();
        let mut indices = Vec::with_capacity(tris.len() * 3);
        for [a, b, c] in tris {
            indices.extend_from_slice(&[a, b, c]);
        }
        let mut mesh = Self::new(vertices, indices, false);
        mesh.compute_flat_normals();
        mesh
    }

    pub fn cylinder(radius: f32, height: f32, segments: usize) -> Self {
        let seg = segments.max(6);
        let h = height * 0.5;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        // Side
        for i in 0..=seg {
            let u = i as f32 / seg as f32;
            let a = u * 2.0 * PI;
            let (s, c) = a.sin_cos();
            let n = Vec3::new(c, 0.0, s);
            vertices.push(Vertex::new(Vec3::new(c * radius, -h, s * radius), n, Vec2::new(u, 0.0)));
            vertices.push(Vertex::new(Vec3::new(c * radius, h, s * radius), n, Vec2::new(u, 1.0)));
        }
        for i in 0..seg as u32 {
            let base = i * 2;
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }

        // Top cap
        let top_center = vertices.len() as u32;
        vertices.push(Vertex::new(Vec3::new(0.0, h, 0.0), Vec3::Y, Vec2::new(0.5, 0.5)));
        for i in 0..=seg {
            let a = (i as f32 / seg as f32) * 2.0 * PI;
            let (s, c) = a.sin_cos();
            vertices.push(Vertex::new(
                Vec3::new(c * radius, h, s * radius),
                Vec3::Y,
                Vec2::new(0.5 + 0.5 * c, 0.5 + 0.5 * s),
            ));
        }
        for i in 0..seg as u32 {
            indices.extend_from_slice(&[top_center, top_center + 2 + i, top_center + 1 + i]);
        }

        // Bottom cap
        let bot_center = vertices.len() as u32;
        vertices.push(Vertex::new(Vec3::new(0.0, -h, 0.0), -Vec3::Y, Vec2::new(0.5, 0.5)));
        for i in 0..=seg {
            let a = (i as f32 / seg as f32) * 2.0 * PI;
            let (s, c) = a.sin_cos();
            vertices.push(Vertex::new(
                Vec3::new(c * radius, -h, s * radius),
                -Vec3::Y,
                Vec2::new(0.5 + 0.5 * c, 0.5 + 0.5 * s),
            ));
        }
        for i in 0..seg as u32 {
            indices.extend_from_slice(&[bot_center, bot_center + 1 + i, bot_center + 2 + i]);
        }

        Self::new(vertices, indices, true)
    }

    pub fn cone(radius: f32, height: f32, segments: usize) -> Self {
        let seg = segments.max(6);
        let h = height * 0.5;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        let slope = radius / height.max(0.001);
        for i in 0..seg {
            let a0 = (i as f32 / seg as f32) * 2.0 * PI;
            let a1 = ((i + 1) as f32 / seg as f32) * 2.0 * PI;
            let am = (a0 + a1) * 0.5;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let (sm, cm) = am.sin_cos();

            let base = vertices.len() as u32;
            let n0 = Vec3::new(c0, slope, s0).normalized();
            let n1 = Vec3::new(c1, slope, s1).normalized();
            let nm = Vec3::new(cm, slope, sm).normalized();
            vertices.push(Vertex::new(Vec3::new(c0 * radius, -h, s0 * radius), n0, Vec2::new(0.0, 0.0)));
            vertices.push(Vertex::new(Vec3::new(c1 * radius, -h, s1 * radius), n1, Vec2::new(1.0, 0.0)));
            vertices.push(Vertex::new(Vec3::new(0.0, h, 0.0), nm, Vec2::new(0.5, 1.0)));
            indices.extend_from_slice(&[base, base + 2, base + 1]);
        }

        let bot_center = vertices.len() as u32;
        vertices.push(Vertex::new(Vec3::new(0.0, -h, 0.0), -Vec3::Y, Vec2::new(0.5, 0.5)));
        for i in 0..=seg {
            let a = (i as f32 / seg as f32) * 2.0 * PI;
            let (s, c) = a.sin_cos();
            vertices.push(Vertex::new(
                Vec3::new(c * radius, -h, s * radius),
                -Vec3::Y,
                Vec2::new(0.5 + 0.5 * c, 0.5 + 0.5 * s),
            ));
        }
        for i in 0..seg as u32 {
            indices.extend_from_slice(&[bot_center, bot_center + 1 + i, bot_center + 2 + i]);
        }

        Self::new(vertices, indices, false)
    }

    pub fn torus(major_radius: f32, minor_radius: f32, major_seg: usize, minor_seg: usize) -> Self {
        let maj = major_seg.max(8);
        let min = minor_seg.max(6);
        let mut vertices = Vec::with_capacity((maj + 1) * (min + 1));
        let mut indices = Vec::with_capacity(maj * min * 6);
        for i in 0..=maj {
            let u = i as f32 / maj as f32;
            let theta = u * 2.0 * PI;
            let (st, ct) = theta.sin_cos();
            for j in 0..=min {
                let v = j as f32 / min as f32;
                let phi = v * 2.0 * PI;
                let (sp, cp) = phi.sin_cos();
                let r = major_radius + minor_radius * cp;
                let pos = Vec3::new(r * ct, minor_radius * sp, r * st);
                let normal = Vec3::new(cp * ct, sp, cp * st).normalized();
                vertices.push(Vertex::new(pos, normal, Vec2::new(u, v)));
            }
        }
        let stride = (min + 1) as u32;
        for i in 0..maj as u32 {
            for j in 0..min as u32 {
                let a = i * stride + j;
                let b = a + stride;
                let c = a + 1;
                let d = b + 1;
                indices.extend_from_slice(&[a, c, b, c, d, b]);
            }
        }
        Self::new(vertices, indices, true)
    }
}
