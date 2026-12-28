//! Fast AABB Bounding Volume Hierarchy (`BVH`) with O(N) refit,
//! ray-triangle acceleration, sphere vertex queries (for Sculpt Mode),
//! and Gribb-Hartmann frustum culling. Pure Rust, zero external crates.

use crate::math::{Aabb, Mat4, Ray, Vec3};
use crate::mesh::Mesh;

const LEAF_MAX_TRIS: usize = 8;

#[derive(Clone, Debug)]
struct BvhNode {
    bounds: Aabb,
    left: u32,
    right: u32,
    first: u32,
    count: u32, // > 0 => leaf
}

#[derive(Clone, Debug, Default)]
pub struct Bvh {
    nodes: Vec<BvhNode>,
    tri_indices: Vec<usize>,
    pub mesh_revision: u64,
}

impl Bvh {
    pub fn build(mesh: &Mesh) -> Self {
        let tri_count = mesh.tri_count();
        let tri_indices: Vec<usize> = (0..tri_count).collect();
        let mut tri_bounds: Vec<Aabb> = Vec::with_capacity(tri_count);
        let mut centroids: Vec<Vec3> = Vec::with_capacity(tri_count);

        for ti in 0..tri_count {
            let b = tri_aabb(mesh, ti);
            centroids.push(b.center());
            tri_bounds.push(b);
        }

        let mut bvh = Self {
            nodes: Vec::with_capacity(tri_count * 2 + 1),
            tri_indices,
            mesh_revision: mesh.revision,
        };
        if tri_count > 0 {
            let mut order = std::mem::take(&mut bvh.tri_indices);
            bvh.build_node(&mut order, &tri_bounds, &centroids, 0, tri_count);
            bvh.tri_indices = order;
        }
        bvh
    }

    fn build_node(
        &mut self,
        order: &mut [usize],
        tri_bounds: &[Aabb],
        centroids: &[Vec3],
        first: usize,
        count: usize,
    ) -> u32 {
        let mut bounds = Aabb::EMPTY;
        let mut cbounds = Aabb::EMPTY;
        for &ti in &order[first..first + count] {
            bounds.include(tri_bounds[ti].min);
            bounds.include(tri_bounds[ti].max);
            cbounds.include(centroids[ti]);
        }

        let node_id = self.nodes.len() as u32;
        self.nodes.push(BvhNode {
            bounds,
            left: 0,
            right: 0,
            first: first as u32,
            count: count as u32,
        });

        if count <= LEAF_MAX_TRIS {
            return node_id;
        }

        let ext = cbounds.max - cbounds.min;
        let axis = if ext.x >= ext.y && ext.x >= ext.z {
            0
        } else if ext.y >= ext.z {
            1
        } else {
            2
        };

        let slice = &mut order[first..first + count];
        slice.sort_by(|&a, &b| {
            let ca = axis_val(centroids[a], axis);
            let cb = axis_val(centroids[b], axis);
            ca.partial_cmp(&cb).unwrap_or(std::cmp::Ordering::Equal)
        });

        let mid = count / 2;
        if mid == 0 || mid == count {
            return node_id;
        }
        let left = self.build_node(order, tri_bounds, centroids, first, mid);
        let right = self.build_node(order, tri_bounds, centroids, first + mid, count - mid);
        self.nodes[node_id as usize].left = left;
        self.nodes[node_id as usize].right = right;
        self.nodes[node_id as usize].count = 0;
        node_id
    }

    /// Bottom-up O(N) refit after vertices move (e.g. Sculpt brush stroke).
    pub fn refit(&mut self, mesh: &Mesh) {
        if self.nodes.is_empty() {
            return;
        }
        if mesh.tri_count() != self.tri_indices.len() {
            *self = Self::build(mesh);
            return;
        }
        for i in (0..self.nodes.len()).rev() {
            if self.nodes[i].count > 0 {
                let mut b = Aabb::EMPTY;
                let first = self.nodes[i].first as usize;
                let count = self.nodes[i].count as usize;
                for &ti in &self.tri_indices[first..first + count] {
                    let tb = tri_aabb(mesh, ti);
                    b.include(tb.min);
                    b.include(tb.max);
                }
                self.nodes[i].bounds = b;
            } else {
                let lb = self.nodes[self.nodes[i].left as usize].bounds;
                let rb = self.nodes[self.nodes[i].right as usize].bounds;
                let mut b = lb;
                b.include(rb.min);
                b.include(rb.max);
                self.nodes[i].bounds = b;
            }
        }
        self.mesh_revision = mesh.revision;
    }

    /// Returns `(triangle_index, hit_t, local_hit_point)`.
    pub fn raycast(&self, mesh: &Mesh, ray: Ray) -> Option<(usize, f32, Vec3)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        stack[0] = 0;
        let mut best: Option<(usize, f32)> = None;

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            let Some(bt) = node.bounds.intersect_ray(ray) else {
                continue;
            };
            if best.is_some_and(|b| bt >= b.1) {
                continue;
            }
            if node.count > 0 {
                let first = node.first as usize;
                let end = first + node.count as usize;
                for &ti in &self.tri_indices[first..end] {
                    let base = ti * 3;
                    if base + 2 >= mesh.indices.len() {
                        continue;
                    }
                    let v0 = mesh.vertices[mesh.indices[base] as usize].position();
                    let v1 = mesh.vertices[mesh.indices[base + 1] as usize].position();
                    let v2 = mesh.vertices[mesh.indices[base + 2] as usize].position();
                    if let Some(t) = ray.intersect_triangle(v0, v1, v2) {
                        if best.is_none_or(|b| t < b.1) {
                            best = Some((ti, t));
                        }
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.left;
                stack[sp + 1] = node.right;
                sp += 2;
            }
        }

        best.map(|(ti, t)| (ti, t, ray.at(t)))
    }

    /// Collects candidate unique vertex indices belonging to triangles overlapping sphere `(center, radius)`.
    pub fn query_sphere(&self, mesh: &Mesh, center: Vec3, radius: f32, out_verts: &mut Vec<u32>) {
        out_verts.clear();
        if self.nodes.is_empty() || radius <= 0.0 {
            return;
        }
        let r_sq = radius * radius;
        let s_min = center - Vec3::new(radius, radius, radius);
        let s_max = center + Vec3::new(radius, radius, radius);
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        stack[0] = 0;

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if !aabb_overlap(node.bounds, s_min, s_max) {
                continue;
            }
            if node.count > 0 {
                let first = node.first as usize;
                let end = first + node.count as usize;
                for &ti in &self.tri_indices[first..end] {
                    let base = ti * 3;
                    if base + 2 >= mesh.indices.len() {
                        continue;
                    }
                    for k in 0..3 {
                        let vi = mesh.indices[base + k];
                        let p = mesh.vertices[vi as usize].position();
                        if (p - center).length_sq() <= r_sq * 1.25 {
                            out_verts.push(vi);
                        }
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.left;
                stack[sp + 1] = node.right;
                sp += 2;
            }
        }
        out_verts.sort_unstable();
        out_verts.dedup();
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}

#[inline]
fn axis_val(v: Vec3, axis: usize) -> f32 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

#[inline]
fn aabb_overlap(a: Aabb, b_min: Vec3, b_max: Vec3) -> bool {
    a.max.x >= b_min.x
        && a.min.x <= b_max.x
        && a.max.y >= b_min.y
        && a.min.y <= b_max.y
        && a.max.z >= b_min.z
        && a.min.z <= b_max.z
}

fn tri_aabb(mesh: &Mesh, ti: usize) -> Aabb {
    let base = ti * 3;
    let mut b = Aabb::EMPTY;
    if base + 2 < mesh.indices.len() {
        b.include(mesh.vertices[mesh.indices[base] as usize].position());
        b.include(mesh.vertices[mesh.indices[base + 1] as usize].position());
        b.include(mesh.vertices[mesh.indices[base + 2] as usize].position());
    }
    b
}

/// Gribb-Hartmann 6-plane frustum culling test for a world-space AABB.
pub fn frustum_intersects_aabb(vp: Mat4, bounds: Aabb) -> bool {
    if !bounds.is_valid() {
        return false;
    }
    let m = &vp.m;
    // Column-major matrix rows
    let r0 = [m[0], m[4], m[8], m[12]];
    let r1 = [m[1], m[5], m[9], m[13]];
    let r2 = [m[2], m[6], m[10], m[14]];
    let r3 = [m[3], m[7], m[11], m[15]];

    let planes = [
        [r3[0] + r0[0], r3[1] + r0[1], r3[2] + r0[2], r3[3] + r0[3]], // Left
        [r3[0] - r0[0], r3[1] - r0[1], r3[2] - r0[2], r3[3] - r0[3]], // Right
        [r3[0] + r1[0], r3[1] + r1[1], r3[2] + r1[2], r3[3] + r1[3]], // Bottom
        [r3[0] - r1[0], r3[1] - r1[1], r3[2] - r1[2], r3[3] - r1[3]], // Top
        [r3[0] + r2[0], r3[1] + r2[1], r3[2] + r2[2], r3[3] + r2[3]], // Near
        [r3[0] - r2[0], r3[1] - r2[1], r3[2] - r2[2], r3[3] - r2[3]], // Far
    ];

    for p in planes {
        // Choose positive vertex (most aligned with plane normal)
        let px = if p[0] >= 0.0 { bounds.max.x } else { bounds.min.x };
        let py = if p[1] >= 0.0 { bounds.max.y } else { bounds.min.y };
        let pz = if p[2] >= 0.0 { bounds.max.z } else { bounds.min.z };
        if p[0] * px + p[1] * py + p[2] * pz + p[3] < 0.0 {
            return false;
        }
    }
    true
}
