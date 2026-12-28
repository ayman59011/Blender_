//! Curves (Bézier, Path, Circle), Parallel-Transport Bevel Sweep, Spin/Lathe,
//! Extruded/Beveled 3D Text, and Procedural Architectural/Mechanical Generators.
//! Pure Rust, zero external crates.

use crate::math::{Vec2, Vec3, PI};
use crate::mesh::{Mesh, Vertex};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CurveType {
    Bezier = 0,
    Path = 1,
    Circle = 2,
}

impl CurveType {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Path,
            2 => Self::Circle,
            _ => Self::Bezier,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CurveData {
    pub curve_type: CurveType,
    pub points: Vec<Vec3>,
    pub closed: bool,
    pub bevel_radius: f32,
    pub bevel_segments: usize,
    pub resolution: usize,
}

impl CurveData {
    pub fn default_of(curve_type: CurveType) -> Self {
        match curve_type {
            CurveType::Bezier => Self {
                curve_type,
                points: vec![
                    Vec3::new(-1.8, 0.0, 0.0),
                    Vec3::new(-0.8, 1.5, 0.0),
                    Vec3::new(0.8, -0.8, 0.6),
                    Vec3::new(1.8, 0.9, 0.0),
                ],
                closed: false,
                bevel_radius: 0.14,
                bevel_segments: 10,
                resolution: 24,
            },
            CurveType::Path => Self {
                curve_type,
                points: vec![
                    Vec3::new(-2.0, 0.0, -0.6),
                    Vec3::new(-0.8, 0.7, 0.6),
                    Vec3::new(0.4, 0.2, -0.5),
                    Vec3::new(1.5, 1.1, 0.4),
                    Vec3::new(2.2, 0.4, -0.2),
                ],
                closed: false,
                bevel_radius: 0.12,
                bevel_segments: 10,
                resolution: 24,
            },
            CurveType::Circle => Self {
                curve_type,
                points: vec![
                    Vec3::new(1.2, 0.0, 0.0),
                    Vec3::new(0.0, 0.0, 1.2),
                    Vec3::new(-1.2, 0.0, 0.0),
                    Vec3::new(0.0, 0.0, -1.2),
                ],
                closed: true,
                bevel_radius: 0.16,
                bevel_segments: 12,
                resolution: 32,
            },
        }
    }

    pub fn sample_points(&self) -> Vec<Vec3> {
        let res = self.resolution.clamp(6, 96);
        match self.curve_type {
            CurveType::Bezier => {
                if self.points.len() < 4 {
                    return self.points.clone();
                }
                let (p0, p1, p2, p3) = (self.points[0], self.points[1], self.points[2], self.points[3]);
                (0..=res)
                    .map(|i| {
                        let t = i as f32 / res as f32;
                        let u = 1.0 - t;
                        p0 * (u * u * u)
                            + p1 * (3.0 * u * u * t)
                            + p2 * (3.0 * u * t * t)
                            + p3 * (t * t * t)
                    })
                    .collect()
            }
            CurveType::Circle => {
                let r = self
                    .points
                    .first()
                    .map(|p| p.length().max(0.1))
                    .unwrap_or(1.2);
                (0..res)
                    .map(|i| {
                        let a = (i as f32 / res as f32) * 2.0 * PI;
                        Vec3::new(a.cos() * r, 0.0, a.sin() * r)
                    })
                    .collect()
            }
            CurveType::Path => {
                let n = self.points.len();
                if n < 2 {
                    return self.points.clone();
                }
                let segs = if self.closed { n } else { n - 1 };
                let per_seg = (res / segs.max(1)).max(3);
                let mut out = Vec::new();
                for s in 0..segs {
                    let p1 = self.points[s];
                    let p2 = self.points[(s + 1) % n];
                    let p0 = if self.closed {
                        self.points[(s + n - 1) % n]
                    } else if s == 0 {
                        p1 + (p1 - p2)
                    } else {
                        self.points[s - 1]
                    };
                    let p3 = if self.closed {
                        self.points[(s + 2) % n]
                    } else if s + 2 >= n {
                        p2 + (p2 - p1)
                    } else {
                        self.points[s + 2]
                    };
                    let steps = if s + 1 == segs && !self.closed { per_seg + 1 } else { per_seg };
                    for k in 0..steps {
                        let t = k as f32 / per_seg as f32;
                        out.push(catmull_rom(p0, p1, p2, p3, t));
                    }
                }
                out
            }
        }
    }
}

fn catmull_rom(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    (p1 * 2.0
        + (p2 - p0) * t
        + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2
        + (-p0 + p1 * 3.0 - p2 * 3.0 + p3) * t3)
        * 0.5
}

/// Sweeps a circular bevel profile along a `CurveData` using parallel-transport (Bishop) frames.
pub fn curve_to_mesh(curve: &CurveData) -> Mesh {
    let spine = curve.sample_points();
    let n = spine.len();
    if n < 2 {
        return Mesh::cube(0.4);
    }
    let radius = curve.bevel_radius.clamp(0.02, 2.0);
    let sides = curve.bevel_segments.clamp(4, 32);
    let closed = curve.closed || curve.curve_type == CurveType::Circle;

    let mut tangents = Vec::with_capacity(n);
    for i in 0..n {
        let prev = if closed { spine[(i + n - 1) % n] } else if i == 0 { spine[0] } else { spine[i - 1] };
        let next = if closed { spine[(i + 1) % n] } else if i + 1 >= n { spine[n - 1] } else { spine[i + 1] };
        tangents.push((next - prev).normalized_or(Vec3::X));
    }

    // Parallel transport frame avoids twisting flips at inflections
    let mut normal = {
        let ref_v = if tangents[0].y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        tangents[0].cross(ref_v).normalized_or(Vec3::Z)
    };
    let mut frames = Vec::with_capacity(n);
    for &t in &tangents {
        let ortho = (normal - t * normal.dot(t)).normalized_or(normal);
        let binormal = t.cross(ortho).normalized_or(Vec3::Z);
        normal = ortho;
        frames.push((ortho, binormal));
    }

    let mut vertices = Vec::with_capacity((n + 1) * (sides + 1));
    let mut indices = Vec::new();
    let ring_count = if closed { n + 1 } else { n };

    for r in 0..ring_count {
        let ri = r % n;
        let v = r as f32 / n as f32;
        let center = spine[ri];
        let (fn_, fb) = frames[ri];
        for s in 0..=sides {
            let u = s as f32 / sides as f32;
            let a = u * 2.0 * PI;
            let (sa, ca) = a.sin_cos();
            let dir = (fn_ * ca + fb * sa).normalized();
            vertices.push(Vertex::new(center + dir * radius, dir, Vec2::new(u, v)));
        }
    }

    let stride = (sides + 1) as u32;
    for r in 0..(ring_count as u32 - 1) {
        for s in 0..sides as u32 {
            let a = r * stride + s;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    // Cap ends when curve is open
    if !closed {
        let start_center = vertices.len() as u32;
        let n0 = -tangents[0];
        vertices.push(Vertex::new(spine[0], n0, Vec2::new(0.5, 0.5)));
        for s in 0..sides as u32 {
            indices.extend_from_slice(&[start_center, s + 1, s]);
        }

        let end_ring = (n - 1) as u32 * stride;
        let end_center = vertices.len() as u32;
        let n1 = tangents[n - 1];
        vertices.push(Vertex::new(spine[n - 1], n1, Vec2::new(0.5, 0.5)));
        for s in 0..sides as u32 {
            indices.extend_from_slice(&[end_center, end_ring + s, end_ring + s + 1]);
        }
    }

    Mesh::new(vertices, indices, true)
}

/// Revolves a profile curve around the Y axis (Spin / Lathe) to create vases, columns, goblets.
pub fn spin_lathe(profile: &[Vec2], segments: usize, angle_rad: f32) -> Mesh {
    let segs = segments.clamp(4, 64);
    let ang = angle_rad.clamp(0.1, 2.0 * PI);
    let closed = (ang - 2.0 * PI).abs() < 1e-3;
    let pts = if profile.len() >= 2 {
        profile.to_vec()
    } else {
        // Default vase silhouette
        vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(0.55, 0.0),
            Vec2::new(0.75, 0.45),
            Vec2::new(0.38, 1.05),
            Vec2::new(0.48, 1.55),
            Vec2::new(0.62, 1.85),
            Vec2::new(0.50, 1.85),
            Vec2::new(0.34, 1.45),
            Vec2::new(0.0, 0.15),
        ]
    };

    let rows = pts.len();
    let cols = segs + 1;
    let mut vertices = Vec::with_capacity(rows * cols);
    let mut indices = Vec::new();

    for (ri, &p) in pts.iter().enumerate() {
        let v = ri as f32 / (rows - 1).max(1) as f32;
        for c in 0..cols {
            let u = c as f32 / segs as f32;
            let theta = if closed && c == segs { 0.0 } else { u * ang };
            let (s, co) = theta.sin_cos();
            let pos = Vec3::new(p.x * co, p.y, p.x * s);
            vertices.push(Vertex::new(pos, Vec3::new(co, 0.0, s), Vec2::new(u, v)));
        }
    }

    for r in 0..(rows as u32 - 1) {
        for c in 0..segs as u32 {
            let a = r * cols as u32 + c;
            let b = a + 1;
            let d = a + cols as u32;
            let e = d + 1;
            indices.extend_from_slice(&[a, b, d, b, e, d]);
        }
    }

    let mut mesh = Mesh::new(vertices, indices, true);
    mesh.weld_positions(1e-4);
    mesh.compute_smooth_normals();
    mesh
}

// --- Procedural Generators (Phase 4 v0.5) ---

pub fn generate_gear(teeth: usize, outer_r: f32, root_r: f32, hole_r: f32, thickness: f32) -> Mesh {
    let t_count = teeth.clamp(5, 48);
    let steps = t_count * 4;
    let h = thickness * 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let mut outer_pts = Vec::with_capacity(steps);
    let mut inner_pts = Vec::with_capacity(steps);
    for i in 0..steps {
        let a = (i as f32 / steps as f32) * 2.0 * PI;
        let phase = i % 4;
        let r = if phase == 1 || phase == 2 { outer_r } else { root_r };
        let (s, c) = a.sin_cos();
        outer_pts.push(Vec2::new(c * r, s * r));
        inner_pts.push(Vec2::new(c * hole_r, s * hole_r));
    }

    // Top & bottom rings
    let push_quad = |verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, n: Vec3| {
        let base = verts.len() as u32;
        verts.push(Vertex::new(p0, n, Vec2::new(0.0, 0.0)));
        verts.push(Vertex::new(p1, n, Vec2::new(1.0, 0.0)));
        verts.push(Vertex::new(p2, n, Vec2::new(1.0, 1.0)));
        verts.push(Vertex::new(p3, n, Vec2::new(0.0, 1.0)));
        idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    for i in 0..steps {
        let j = (i + 1) % steps;
        let (oi, oj) = (outer_pts[i], outer_pts[j]);
        let (ii, ij) = (inner_pts[i], inner_pts[j]);
        // Top (+Y)
        push_quad(
            &mut vertices, &mut indices,
            Vec3::new(ii.x, h, ii.y), Vec3::new(oi.x, h, oi.y),
            Vec3::new(oj.x, h, oj.y), Vec3::new(ij.x, h, ij.y),
            Vec3::Y,
        );
        // Bottom (-Y)
        push_quad(
            &mut vertices, &mut indices,
            Vec3::new(oi.x, -h, oi.y), Vec3::new(ii.x, -h, ii.y),
            Vec3::new(ij.x, -h, ij.y), Vec3::new(oj.x, -h, oj.y),
            -Vec3::Y,
        );
        // Outer tooth side
        let d = Vec3::new(oj.x - oi.x, 0.0, oj.y - oi.y);
        let n_out = Vec3::new(d.z, 0.0, -d.x).normalized_or(Vec3::X);
        push_quad(
            &mut vertices, &mut indices,
            Vec3::new(oi.x, -h, oi.y), Vec3::new(oj.x, -h, oj.y),
            Vec3::new(oj.x, h, oj.y), Vec3::new(oi.x, h, oi.y),
            n_out,
        );
        // Inner bore side
        let di = Vec3::new(ij.x - ii.x, 0.0, ij.y - ii.y);
        let n_in = Vec3::new(-di.z, 0.0, di.x).normalized_or(-Vec3::X);
        push_quad(
            &mut vertices, &mut indices,
            Vec3::new(ij.x, -h, ij.y), Vec3::new(ii.x, -h, ii.y),
            Vec3::new(ii.x, h, ii.y), Vec3::new(ij.x, h, ij.y),
            n_in,
        );
    }

    Mesh::new(vertices, indices, false)
}

pub fn generate_pipe(outer_r: f32, inner_r: f32, length: f32, segs: usize) -> Mesh {
    let s = segs.clamp(8, 48);
    let h = length * 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let push_quad = |verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, n: Vec3| {
        let base = verts.len() as u32;
        verts.push(Vertex::new(p0, n, Vec2::new(0.0, 0.0)));
        verts.push(Vertex::new(p1, n, Vec2::new(1.0, 0.0)));
        verts.push(Vertex::new(p2, n, Vec2::new(1.0, 1.0)));
        verts.push(Vertex::new(p3, n, Vec2::new(0.0, 1.0)));
        idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    for i in 0..s {
        let a0 = (i as f32 / s as f32) * 2.0 * PI;
        let a1 = ((i + 1) as f32 / s as f32) * 2.0 * PI;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let n_out = Vec3::new((c0 + c1) * 0.5, 0.0, (s0 + s1) * 0.5).normalized();

        push_quad(
            &mut vertices, &mut indices,
            Vec3::new(c0 * outer_r, -h, s0 * outer_r), Vec3::new(c1 * outer_r, -h, s1 * outer_r),
            Vec3::new(c1 * outer_r, h, s1 * outer_r), Vec3::new(c0 * outer_r, h, s0 * outer_r),
            n_out,
        );
        push_quad(
            &mut vertices, &mut indices,
            Vec3::new(c1 * inner_r, -h, s1 * inner_r), Vec3::new(c0 * inner_r, -h, s0 * inner_r),
            Vec3::new(c0 * inner_r, h, s0 * inner_r), Vec3::new(c1 * inner_r, h, s1 * inner_r),
            -n_out,
        );
        push_quad(
            &mut vertices, &mut indices,
            Vec3::new(c0 * inner_r, h, s0 * inner_r), Vec3::new(c0 * outer_r, h, s0 * outer_r),
            Vec3::new(c1 * outer_r, h, s1 * outer_r), Vec3::new(c1 * inner_r, h, s1 * inner_r),
            Vec3::Y,
        );
        push_quad(
            &mut vertices, &mut indices,
            Vec3::new(c0 * outer_r, -h, s0 * outer_r), Vec3::new(c0 * inner_r, -h, s0 * inner_r),
            Vec3::new(c1 * inner_r, -h, s1 * inner_r), Vec3::new(c1 * outer_r, -h, s1 * outer_r),
            -Vec3::Y,
        );
    }

    Mesh::new(vertices, indices, false)
}

fn append_box(verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, min: Vec3, max: Vec3) {
    let faces = [
        (Vec3::Z, [Vec3::new(min.x, min.y, max.z), Vec3::new(max.x, min.y, max.z), Vec3::new(max.x, max.y, max.z), Vec3::new(min.x, max.y, max.z)]),
        (-Vec3::Z, [Vec3::new(max.x, min.y, min.z), Vec3::new(min.x, min.y, min.z), Vec3::new(min.x, max.y, min.z), Vec3::new(max.x, max.y, min.z)]),
        (Vec3::X, [Vec3::new(max.x, min.y, max.z), Vec3::new(max.x, min.y, min.z), Vec3::new(max.x, max.y, min.z), Vec3::new(max.x, max.y, max.z)]),
        (-Vec3::X, [Vec3::new(min.x, min.y, min.z), Vec3::new(min.x, min.y, max.z), Vec3::new(min.x, max.y, max.z), Vec3::new(min.x, max.y, min.z)]),
        (Vec3::Y, [Vec3::new(min.x, max.y, max.z), Vec3::new(max.x, max.y, max.z), Vec3::new(max.x, max.y, min.z), Vec3::new(min.x, max.y, min.z)]),
        (-Vec3::Y, [Vec3::new(min.x, min.y, min.z), Vec3::new(max.x, min.y, min.z), Vec3::new(max.x, min.y, max.z), Vec3::new(min.x, min.y, max.z)]),
    ];
    let uvs = [Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(1.0, 1.0), Vec2::new(0.0, 1.0)];
    for (n, c) in faces {
        let base = verts.len() as u32;
        for k in 0..4 {
            verts.push(Vertex::new(c[k], n, uvs[k]));
        }
        idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

pub fn generate_stairs(steps: usize, width: f32, step_h: f32, step_d: f32) -> Mesh {
    let n = steps.clamp(2, 24);
    let hw = width * 0.5;
    let total_d = n as f32 * step_d;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for i in 0..n {
        let z0 = -total_d * 0.5 + i as f32 * step_d;
        let z1 = z0 + step_d;
        let y1 = (i + 1) as f32 * step_h;
        append_box(&mut vertices, &mut indices, Vec3::new(-hw, 0.0, z0), Vec3::new(hw, y1, z1));
    }
    Mesh::new(vertices, indices, false)
}

pub fn generate_arch(outer_r: f32, inner_r: f32, depth: f32, segs: usize, leg_h: f32) -> Mesh {
    let s = segs.clamp(6, 36);
    let hd = depth * 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let push_quad = |verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, n: Vec3| {
        let base = verts.len() as u32;
        verts.push(Vertex::new(p0, n, Vec2::new(0.0, 0.0)));
        verts.push(Vertex::new(p1, n, Vec2::new(1.0, 0.0)));
        verts.push(Vertex::new(p2, n, Vec2::new(1.0, 1.0)));
        verts.push(Vertex::new(p3, n, Vec2::new(0.0, 1.0)));
        idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    // Left & right pillars
    append_box(&mut vertices, &mut indices, Vec3::new(-outer_r, 0.0, -hd), Vec3::new(-inner_r, leg_h, hd));
    append_box(&mut vertices, &mut indices, Vec3::new(inner_r, 0.0, -hd), Vec3::new(outer_r, leg_h, hd));

    // Semicircular arch span
    for i in 0..s {
        let a0 = (i as f32 / s as f32) * PI;
        let a1 = ((i + 1) as f32 / s as f32) * PI;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let i0 = Vec2::new(c0 * inner_r, leg_h + s0 * inner_r);
        let i1 = Vec2::new(c1 * inner_r, leg_h + s1 * inner_r);
        let o0 = Vec2::new(c0 * outer_r, leg_h + s0 * outer_r);
        let o1 = Vec2::new(c1 * outer_r, leg_h + s1 * outer_r);

        // Front (+Z)
        push_quad(&mut vertices, &mut indices, Vec3::new(i0.x, i0.y, hd), Vec3::new(o0.x, o0.y, hd), Vec3::new(o1.x, o1.y, hd), Vec3::new(i1.x, i1.y, hd), Vec3::Z);
        // Back (-Z)
        push_quad(&mut vertices, &mut indices, Vec3::new(o0.x, o0.y, -hd), Vec3::new(i0.x, i0.y, -hd), Vec3::new(i1.x, i1.y, -hd), Vec3::new(o1.x, o1.y, -hd), -Vec3::Z);
        // Outer rim
        let n_out = Vec3::new((c0 + c1) * 0.5, (s0 + s1) * 0.5, 0.0).normalized();
        push_quad(&mut vertices, &mut indices, Vec3::new(o0.x, o0.y, hd), Vec3::new(o0.x, o0.y, -hd), Vec3::new(o1.x, o1.y, -hd), Vec3::new(o1.x, o1.y, hd), n_out);
        // Inner soffit
        push_quad(&mut vertices, &mut indices, Vec3::new(i0.x, i0.y, -hd), Vec3::new(i0.x, i0.y, hd), Vec3::new(i1.x, i1.y, hd), Vec3::new(i1.x, i1.y, -hd), -n_out);
    }

    Mesh::new(vertices, indices, false)
}

fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x as u32).wrapping_mul(374761393)
        ^ (y as u32).wrapping_mul(668265263)
        ^ seed.wrapping_mul(1442695041);
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0
}

fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2(ix, iy, seed);
    let b = hash2(ix + 1, iy, seed);
    let c = hash2(ix, iy + 1, seed);
    let d = hash2(ix + 1, iy + 1, seed);
    a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy
}

pub fn generate_terrain(size: f32, segs: usize, height: f32, seed: u32) -> Mesh {
    let n = segs.clamp(6, 40);
    let mut vertices = Vec::with_capacity((n + 1) * (n + 1));
    let mut indices = Vec::with_capacity(n * n * 6);
    for z in 0..=n {
        let v = z as f32 / n as f32;
        let pz = (v - 0.5) * size;
        for x in 0..=n {
            let u = x as f32 / n as f32;
            let px = (u - 0.5) * size;
            let h = value_noise(u * 4.0, v * 4.0, seed) * 0.62
                + value_noise(u * 8.0, v * 8.0, seed.wrapping_add(17)) * 0.28
                + value_noise(u * 16.0, v * 16.0, seed.wrapping_add(53)) * 0.10;
            let edge_falloff = 1.0 - ((u - 0.5).abs().max((v - 0.5).abs()) * 1.6).powi(2).min(0.6);
            vertices.push(Vertex::new(Vec3::new(px, h * height * edge_falloff, pz), Vec3::Y, Vec2::new(u, v)));
        }
    }
    let stride = (n + 1) as u32;
    for z in 0..n as u32 {
        for x in 0..n as u32 {
            let a = z * stride + x;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let mut m = Mesh::new(vertices, indices, true);
    m.compute_smooth_normals();
    m
}

/// Generates a stylized sculpted monkey-head test mesh ("Suzanne-lite") for shading & edit testing.
pub fn generate_suzanne_lite(scale: f32) -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let add_ellipsoid = |verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, center: Vec3, rad: Vec3, seg: usize, ring: usize| {
        let base = verts.len() as u32;
        for r in 0..=ring {
            let v = r as f32 / ring as f32;
            let phi = v * PI;
            let (sp, cp) = phi.sin_cos();
            for s in 0..=seg {
                let u = s as f32 / seg as f32;
                let theta = u * 2.0 * PI;
                let (st, ct) = theta.sin_cos();
                let n = Vec3::new(sp * ct, cp, sp * st);
                let p = center + Vec3::new(n.x * rad.x, n.y * rad.y, n.z * rad.z);
                verts.push(Vertex::new(p * scale, n, Vec2::new(u, v)));
            }
        }
        let stride = (seg + 1) as u32;
        for r in 0..ring as u32 {
            for s in 0..seg as u32 {
                let a = base + r * stride + s;
                let b = a + 1;
                let c = a + stride;
                let d = c + 1;
                if r != 0 {
                    idxs.extend_from_slice(&[a, b, c]);
                }
                if r != (ring - 1) as u32 {
                    idxs.extend_from_slice(&[b, d, c]);
                }
            }
        }
    };

    // Cranium
    add_ellipsoid(&mut vertices, &mut indices, Vec3::new(0.0, 0.25, -0.05), Vec3::new(0.68, 0.64, 0.62), 18, 12);
    // Brow ridge
    add_ellipsoid(&mut vertices, &mut indices, Vec3::new(0.0, 0.34, 0.44), Vec3::new(0.54, 0.16, 0.24), 14, 8);
    // Muzzle / Snout
    add_ellipsoid(&mut vertices, &mut indices, Vec3::new(0.0, -0.18, 0.56), Vec3::new(0.42, 0.30, 0.36), 14, 10);
    // Chin / Jaw
    add_ellipsoid(&mut vertices, &mut indices, Vec3::new(0.0, -0.44, 0.30), Vec3::new(0.32, 0.16, 0.28), 10, 6);
    // Left & Right Ears
    add_ellipsoid(&mut vertices, &mut indices, Vec3::new(-0.82, 0.28, -0.08), Vec3::new(0.28, 0.34, 0.12), 12, 8);
    add_ellipsoid(&mut vertices, &mut indices, Vec3::new(0.82, 0.28, -0.08), Vec3::new(0.28, 0.34, 0.12), 12, 8);
    // Left & Right Eyes (slightly protruding spheres)
    add_ellipsoid(&mut vertices, &mut indices, Vec3::new(-0.24, 0.18, 0.52), Vec3::new(0.14, 0.14, 0.12), 10, 6);
    add_ellipsoid(&mut vertices, &mut indices, Vec3::new(0.24, 0.18, 0.52), Vec3::new(0.14, 0.14, 0.12), 10, 6);

    let mut m = Mesh::new(vertices, indices, true);
    m.compute_smooth_normals();
    m
}

// --- Built-in Extruded & Beveled 3D Vector Stroke Text (ASCII A-Z, 0-9, punctuation) ---

fn glyph_strokes(ch: char) -> &'static [(f32, f32, f32, f32)] {
    match ch.to_ascii_uppercase() {
        'A' => &[(0.0, 0.0, 0.5, 1.0), (0.5, 1.0, 1.0, 0.0), (0.2, 0.36, 0.8, 0.36)],
        'B' => &[(0.05, 0.0, 0.05, 1.0), (0.05, 1.0, 0.8, 1.0), (0.8, 1.0, 0.9, 0.78), (0.9, 0.78, 0.75, 0.52), (0.05, 0.52, 0.75, 0.52), (0.75, 0.52, 0.95, 0.28), (0.95, 0.28, 0.8, 0.0), (0.8, 0.0, 0.05, 0.0)],
        'C' => &[(0.95, 0.85, 0.65, 1.0), (0.65, 1.0, 0.25, 1.0), (0.25, 1.0, 0.05, 0.7), (0.05, 0.7, 0.05, 0.3), (0.05, 0.3, 0.25, 0.0), (0.25, 0.0, 0.65, 0.0), (0.65, 0.0, 0.95, 0.15)],
        'D' => &[(0.05, 0.0, 0.05, 1.0), (0.05, 1.0, 0.65, 1.0), (0.65, 1.0, 0.95, 0.72), (0.95, 0.72, 0.95, 0.28), (0.95, 0.28, 0.65, 0.0), (0.65, 0.0, 0.05, 0.0)],
        'E' => &[(0.05, 0.0, 0.05, 1.0), (0.05, 1.0, 0.92, 1.0), (0.05, 0.5, 0.78, 0.5), (0.05, 0.0, 0.92, 0.0)],
        'F' => &[(0.05, 0.0, 0.05, 1.0), (0.05, 1.0, 0.92, 1.0), (0.05, 0.5, 0.78, 0.5)],
        'G' => &[(0.95, 0.85, 0.6, 1.0), (0.6, 1.0, 0.22, 1.0), (0.22, 1.0, 0.05, 0.7), (0.05, 0.7, 0.05, 0.3), (0.05, 0.3, 0.22, 0.0), (0.22, 0.0, 0.88, 0.0), (0.88, 0.0, 0.88, 0.45), (0.88, 0.45, 0.52, 0.45)],
        'H' => &[(0.08, 0.0, 0.08, 1.0), (0.92, 0.0, 0.92, 1.0), (0.08, 0.5, 0.92, 0.5)],
        'I' => &[(0.2, 1.0, 0.8, 1.0), (0.5, 1.0, 0.5, 0.0), (0.2, 0.0, 0.8, 0.0)],
        'J' => &[(0.25, 1.0, 0.92, 1.0), (0.72, 1.0, 0.72, 0.2), (0.72, 0.2, 0.48, 0.0), (0.48, 0.0, 0.18, 0.0), (0.18, 0.0, 0.05, 0.2)],
        'K' => &[(0.08, 0.0, 0.08, 1.0), (0.92, 1.0, 0.1, 0.48), (0.35, 0.62, 0.95, 0.0)],
        'L' => &[(0.1, 1.0, 0.1, 0.0), (0.1, 0.0, 0.92, 0.0)],
        'M' => &[(0.05, 0.0, 0.05, 1.0), (0.05, 1.0, 0.5, 0.38), (0.5, 0.38, 0.95, 1.0), (0.95, 1.0, 0.95, 0.0)],
        'N' => &[(0.08, 0.0, 0.08, 1.0), (0.08, 1.0, 0.92, 0.0), (0.92, 0.0, 0.92, 1.0)],
        'O' => &[(0.25, 1.0, 0.75, 1.0), (0.75, 1.0, 0.95, 0.75), (0.95, 0.75, 0.95, 0.25), (0.95, 0.25, 0.75, 0.0), (0.75, 0.0, 0.25, 0.0), (0.25, 0.0, 0.05, 0.25), (0.05, 0.25, 0.05, 0.75), (0.05, 0.75, 0.25, 1.0)],
        'P' => &[(0.08, 0.0, 0.08, 1.0), (0.08, 1.0, 0.78, 1.0), (0.78, 1.0, 0.94, 0.8), (0.94, 0.8, 0.78, 0.52), (0.78, 0.52, 0.08, 0.52)],
        'Q' => &[(0.25, 1.0, 0.75, 1.0), (0.75, 1.0, 0.95, 0.75), (0.95, 0.75, 0.95, 0.25), (0.95, 0.25, 0.75, 0.0), (0.75, 0.0, 0.25, 0.0), (0.25, 0.0, 0.05, 0.25), (0.05, 0.25, 0.05, 0.75), (0.05, 0.75, 0.25, 1.0), (0.58, 0.28, 1.0, -0.04)],
        'R' => &[(0.08, 0.0, 0.08, 1.0), (0.08, 1.0, 0.78, 1.0), (0.78, 1.0, 0.94, 0.8), (0.94, 0.8, 0.78, 0.52), (0.78, 0.52, 0.08, 0.52), (0.52, 0.52, 0.95, 0.0)],
        'S' => &[(0.92, 0.86, 0.72, 1.0), (0.72, 1.0, 0.24, 1.0), (0.24, 1.0, 0.06, 0.78), (0.06, 0.78, 0.24, 0.54), (0.24, 0.54, 0.76, 0.46), (0.76, 0.46, 0.94, 0.24), (0.94, 0.24, 0.74, 0.0), (0.74, 0.0, 0.22, 0.0), (0.22, 0.0, 0.06, 0.16)],
        'T' => &[(0.0, 1.0, 1.0, 1.0), (0.5, 1.0, 0.5, 0.0)],
        'U' => &[(0.08, 1.0, 0.08, 0.24), (0.08, 0.24, 0.3, 0.0), (0.3, 0.0, 0.7, 0.0), (0.7, 0.0, 0.92, 0.24), (0.92, 0.24, 0.92, 1.0)],
        'V' => &[(0.0, 1.0, 0.5, 0.0), (0.5, 0.0, 1.0, 1.0)],
        'W' => &[(0.0, 1.0, 0.24, 0.0), (0.24, 0.0, 0.5, 0.62), (0.5, 0.62, 0.76, 0.0), (0.76, 0.0, 1.0, 1.0)],
        'X' => &[(0.06, 0.0, 0.94, 1.0), (0.06, 1.0, 0.94, 0.0)],
        'Y' => &[(0.06, 1.0, 0.5, 0.48), (0.94, 1.0, 0.5, 0.48), (0.5, 0.48, 0.5, 0.0)],
        'Z' => &[(0.06, 1.0, 0.94, 1.0), (0.94, 1.0, 0.06, 0.0), (0.06, 0.0, 0.94, 0.0)],
        '0' => &[(0.22, 1.0, 0.78, 1.0), (0.78, 1.0, 0.94, 0.75), (0.94, 0.75, 0.94, 0.25), (0.94, 0.25, 0.78, 0.0), (0.78, 0.0, 0.22, 0.0), (0.22, 0.0, 0.06, 0.25), (0.06, 0.25, 0.06, 0.75), (0.06, 0.75, 0.22, 1.0), (0.2, 0.2, 0.8, 0.8)],
        '1' => &[(0.25, 0.78, 0.55, 1.0), (0.55, 1.0, 0.55, 0.0), (0.2, 0.0, 0.85, 0.0)],
        '2' => &[(0.1, 0.8, 0.35, 1.0), (0.35, 1.0, 0.78, 1.0), (0.78, 1.0, 0.92, 0.72), (0.92, 0.72, 0.08, 0.0), (0.08, 0.0, 0.94, 0.0)],
        '3' => &[(0.1, 1.0, 0.86, 1.0), (0.86, 1.0, 0.86, 0.52), (0.35, 0.52, 0.86, 0.52), (0.86, 0.52, 0.86, 0.0), (0.86, 0.0, 0.1, 0.0)],
        '4' => &[(0.78, 0.0, 0.78, 1.0), (0.78, 1.0, 0.06, 0.35), (0.06, 0.35, 0.98, 0.35)],
        '5' => &[(0.9, 1.0, 0.12, 1.0), (0.12, 1.0, 0.12, 0.54), (0.12, 0.54, 0.82, 0.54), (0.82, 0.54, 0.92, 0.26), (0.92, 0.26, 0.74, 0.0), (0.74, 0.0, 0.12, 0.0)],
        '6' => &[(0.86, 0.9, 0.55, 1.0), (0.55, 1.0, 0.15, 0.8), (0.15, 0.8, 0.1, 0.2), (0.1, 0.2, 0.32, 0.0), (0.32, 0.0, 0.8, 0.0), (0.8, 0.0, 0.92, 0.28), (0.92, 0.28, 0.76, 0.5), (0.76, 0.5, 0.12, 0.5)],
        '7' => &[(0.06, 1.0, 0.94, 1.0), (0.94, 1.0, 0.32, 0.0)],
        '8' => &[(0.22, 1.0, 0.78, 1.0), (0.78, 1.0, 0.9, 0.76), (0.9, 0.76, 0.76, 0.5), (0.76, 0.5, 0.24, 0.5), (0.24, 0.5, 0.1, 0.76), (0.1, 0.76, 0.22, 1.0), (0.24, 0.5, 0.08, 0.24), (0.08, 0.24, 0.22, 0.0), (0.22, 0.0, 0.78, 0.0), (0.78, 0.0, 0.92, 0.24), (0.92, 0.24, 0.76, 0.5)],
        '9' => &[(0.88, 0.5, 0.2, 0.5), (0.2, 0.5, 0.08, 0.75), (0.08, 0.75, 0.26, 1.0), (0.26, 1.0, 0.8, 1.0), (0.8, 1.0, 0.92, 0.75), (0.92, 0.75, 0.86, 0.18), (0.86, 0.18, 0.58, 0.0), (0.58, 0.0, 0.14, 0.0)],
        '-' => &[(0.18, 0.5, 0.82, 0.5)],
        '+' => &[(0.18, 0.5, 0.82, 0.5), (0.5, 0.18, 0.5, 0.82)],
        '.' => &[(0.42, 0.0, 0.58, 0.0), (0.5, 0.0, 0.5, 0.14)],
        '!' => &[(0.5, 1.0, 0.5, 0.28), (0.5, 0.0, 0.5, 0.12)],
        '_' => &[(0.05, 0.0, 0.95, 0.0)],
        '/' => &[(0.15, 0.0, 0.85, 1.0)],
        _ => &[],
    }
}

/// Converts ASCII text into an extruded, optionally beveled 3D polygon mesh.
pub fn text_to_mesh(text: &str, size: f32, depth: f32, bevel: f32) -> Mesh {
    let s = size.clamp(0.2, 8.0);
    let hd = (depth.clamp(0.05, 3.0)) * 0.5;
    let stroke_r = (s * 0.075 + bevel.clamp(0.0, 0.15)).clamp(0.02, 0.35);
    let chars: Vec<char> = text.chars().take(24).collect();
    if chars.is_empty() {
        return Mesh::cube(0.5);
    }

    let advance = s * 0.92;
    let total_w = chars.len() as f32 * advance;
    let start_x = -total_w * 0.5;

    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for (ci, ch) in chars.iter().enumerate() {
        let ox = start_x + ci as f32 * advance;
        for &(x0, y0, x1, y1) in glyph_strokes(*ch) {
            let a = Vec2::new(ox + x0 * s * 0.72, (y0 - 0.5) * s);
            let b = Vec2::new(ox + x1 * s * 0.72, (y1 - 0.5) * s);
            let dir = b - a;
            let len = dir.length();
            if len < 1e-4 {
                continue;
            }
            let d = dir * (1.0 / len);
            let perp = Vec2::new(-d.y, d.x) * stroke_r;
            let ext = d * (stroke_r * 0.5);
            let c = [a - ext - perp, b + ext - perp, b + ext + perp, a - ext + perp];

            let push_quad = |verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, n: Vec3| {
                let base = verts.len() as u32;
                verts.push(Vertex::new(p0, n, Vec2::new(0.0, 0.0)));
                verts.push(Vertex::new(p1, n, Vec2::new(1.0, 0.0)));
                verts.push(Vertex::new(p2, n, Vec2::new(1.0, 1.0)));
                verts.push(Vertex::new(p3, n, Vec2::new(0.0, 1.0)));
                idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            };

            // Front (+Z) & Back (-Z)
            push_quad(&mut vertices, &mut indices, Vec3::new(c[0].x, c[0].y, hd), Vec3::new(c[1].x, c[1].y, hd), Vec3::new(c[2].x, c[2].y, hd), Vec3::new(c[3].x, c[3].y, hd), Vec3::Z);
            push_quad(&mut vertices, &mut indices, Vec3::new(c[1].x, c[1].y, -hd), Vec3::new(c[0].x, c[0].y, -hd), Vec3::new(c[3].x, c[3].y, -hd), Vec3::new(c[2].x, c[2].y, -hd), -Vec3::Z);
            // 4 Side walls
            for k in 0..4 {
                let kn = (k + 1) % 4;
                let edge = c[kn] - c[k];
                let n = Vec3::new(edge.y, -edge.x, 0.0).normalized_or(Vec3::Y);
                push_quad(
                    &mut vertices, &mut indices,
                    Vec3::new(c[k].x, c[k].y, -hd), Vec3::new(c[kn].x, c[kn].y, -hd),
                    Vec3::new(c[kn].x, c[kn].y, hd), Vec3::new(c[k].x, c[k].y, hd),
                    n,
                );
            }
        }
    }

    if vertices.is_empty() {
        return Mesh::cube(0.5);
    }
    Mesh::new(vertices, indices, false)
}
