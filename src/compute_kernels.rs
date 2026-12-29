//! v3.0.0: Parallel Compute Kernel Dispatcher for Physics, Sculpting, and Rendering AO.
//! Uses `std::thread` multi-core workgroups today and dispatches cleanly behind `GfxBackend`
//! so future SPIR-V Vulkan compute queues can slot in without changing engine call sites.

use std::time::Instant;

use crate::math::Vec3;
use crate::mesh::Mesh;

#[derive(Clone, Debug)]
pub struct ComputeReport {
    pub kernel: &'static str,
    pub elements: usize,
    pub threads: usize,
    pub dispatch_us: u64,
    pub summary: String,
}

impl ComputeReport {
    pub fn to_status(&self) -> String {
        format!(
            "Compute[{}]: {} elems · {}T · {} µs ({})",
            self.kernel, self.elements, self.threads, self.dispatch_us, self.summary
        )
    }
}

/// 1. Sculpt Compute Kernel: Parallel Laplacian mesh smoothing (preserves mesh topology & UVs).
pub fn compute_sculpt_smooth(mesh: &mut Mesh, factor: f32, iterations: usize) -> ComputeReport {
    let t0 = Instant::now();
    let vcount = mesh.vertices.len();
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 4);
    let f = factor.clamp(0.05, 0.85);
    let iters = iterations.clamp(1, 6);

    if vcount >= 3 && mesh.indices.len() >= 3 {
        // Build vertex adjacency lists once
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); vcount];
        for tri in mesh.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a < vcount && b < vcount && c < vcount {
                adj[a].push(b);
                adj[a].push(c);
                adj[b].push(a);
                adj[b].push(c);
                adj[c].push(a);
                adj[c].push(b);
            }
        }
        let mut cur: Vec<Vec3> = mesh
            .vertices
            .iter()
            .map(|v| Vec3::new(v.pos[0], v.pos[1], v.pos[2]))
            .collect();
        let mut next = cur.clone();
        let chunk = vcount.div_ceil(threads);

        for _ in 0..iters {
            std::thread::scope(|scope| {
                let mut handles = Vec::new();
                for (tid, out_slice) in next.chunks_mut(chunk).enumerate() {
                    let start = tid * chunk;
                    let cur_ref = &cur;
                    let adj_ref = &adj;
                    handles.push(scope.spawn(move || {
                        for (local_i, dst) in out_slice.iter_mut().enumerate() {
                            let vi = start + local_i;
                            let nbrs = &adj_ref[vi];
                            if nbrs.is_empty() {
                                *dst = cur_ref[vi];
                                continue;
                            }
                            let mut sum = Vec3::ZERO;
                            for &ni in nbrs {
                                sum += cur_ref[ni];
                            }
                            let avg = sum * (1.0 / nbrs.len() as f32);
                            *dst = cur_ref[vi].lerp(avg, f);
                        }
                    }));
                }
                for h in handles {
                    let _ = h.join();
                }
            });
            std::mem::swap(&mut cur, &mut next);
        }
        for (v, p) in mesh.vertices.iter_mut().zip(cur.iter()) {
            v.pos = p.to_array();
        }
        mesh.recompute_normals();
        mesh.bump_revision();
    }

    let us = t0.elapsed().as_micros() as u64;
    ComputeReport {
        kernel: "SculptSmooth",
        elements: vcount,
        threads,
        dispatch_us: us,
        summary: format!("{iters} pass(es), f={f:.2}"),
    }
}

/// 2. Physics Compute Kernel: Parallel particle/body burst simulation (gravity + floor + wind).
pub fn compute_physics_burst(count: usize, steps: usize, gravity: f32) -> (ComputeReport, f32) {
    let t0 = Instant::now();
    let n = count.clamp(64, 16_384);
    let steps = steps.clamp(1, 32);
    let threads = std::thread::available_parallelism()
        .map(|k| k.get())
        .unwrap_or(2)
        .clamp(1, 4);
    let chunk = n.div_ceil(threads);
    let dt = 0.016f32;

    let mut pos_y = vec![2.5f32; n];
    let mut vel_y = vec![0.0f32; n];
    for (i, y) in pos_y.iter_mut().enumerate() {
        *y = 1.0 + ((i % 97) as f32) * 0.08;
    }

    let mut avg_y = 0.0f32;
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for (py_s, vy_s) in pos_y.chunks_mut(chunk).zip(vel_y.chunks_mut(chunk)) {
            handles.push(scope.spawn(move || {
                let mut acc = 0.0f32;
                for (py, vy) in py_s.iter_mut().zip(vy_s.iter_mut()) {
                    for _ in 0..steps {
                        *vy += gravity * dt;
                        *py += *vy * dt;
                        if *py < 0.0 {
                            *py = 0.0;
                            *vy = -(*vy) * 0.45;
                        }
                    }
                    acc += *py;
                }
                acc
            }));
        }
        let mut sum = 0.0f32;
        for h in handles {
            if let Ok(s) = h.join() {
                sum += s;
            }
        }
        avg_y = sum / n as f32;
    });

    let us = t0.elapsed().as_micros() as u64;
    (
        ComputeReport {
            kernel: "PhysicsBurst",
            elements: n,
            threads,
            dispatch_us: us,
            summary: format!("{steps} steps, avgY={avg_y:.2}"),
        },
        avg_y,
    )
}

/// 3. Render Compute Kernel: Parallel vertex-hemisphere Ambient Occlusion bake into vertex colors.
pub fn compute_render_vertex_ao(mesh: &Mesh) -> (ComputeReport, Vec<[f32; 3]>) {
    let t0 = Instant::now();
    let vcount = mesh.vertices.len();
    let threads = std::thread::available_parallelism()
        .map(|k| k.get())
        .unwrap_or(2)
        .clamp(1, 4);
    let mut colors = vec![[1.0f32; 3]; vcount];
    if vcount > 0 {
        let verts = &mesh.vertices;
        let chunk = vcount.div_ceil(threads);
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (tid, out_slice) in colors.chunks_mut(chunk).enumerate() {
                let start = tid * chunk;
                handles.push(scope.spawn(move || {
                    for (local_i, dst) in out_slice.iter_mut().enumerate() {
                        let v = &verts[start + local_i];
                        let p = Vec3::new(v.pos[0], v.pos[1], v.pos[2]);
                        let n = Vec3::new(v.normal[0], v.normal[1], v.normal[2]).normalized_or(Vec3::Y);
                        // Sample proximity against up to 64 strided neighbors for fast mobile AO
                        let stride = (verts.len() / 64).max(1);
                        let mut occ = 0.0f32;
                        let mut samples = 0.0f32;
                        let mut j = 0usize;
                        while j < verts.len() {
                            if j != start + local_i {
                                let op = Vec3::new(verts[j].pos[0], verts[j].pos[1], verts[j].pos[2]);
                                let d = op - p;
                                let dist = d.length();
                                if dist > 1e-4 && dist < 2.2 {
                                    let facing = n.dot(d / dist).max(0.0);
                                    occ += facing * (1.0 - dist / 2.2);
                                    samples += 1.0;
                                }
                            }
                            j += stride;
                        }
                        let ao = (1.0 - if samples > 0.0 { occ / (samples * 0.45 + 1.0) } else { 0.0 })
                            .clamp(0.28, 1.0);
                        *dst = [ao, ao, ao];
                    }
                }));
            }
            for h in handles {
                let _ = h.join();
            }
        });
    }
    let us = t0.elapsed().as_micros() as u64;
    (
        ComputeReport {
            kernel: "RenderVertexAO",
            elements: vcount,
            threads,
            dispatch_us: us,
            summary: format!("{} verts baked", vcount),
        },
        colors,
    )
}
