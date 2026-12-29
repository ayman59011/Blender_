//! Phase 14 (v1.5): Lightweight Simulation & Procedural Generation.
//! Pure Rust, zero external crates: FBM Terrain, Scatter/Instancing, Rigid Body Lite,
//! Verlet Cloth simulation, and Geometry Nodes-lite (`Grid -> Noise -> Scatter -> Instance`).

use std::collections::BTreeMap;

use crate::math::{Mat4, Quat, Vec3};
use crate::mesh::{Mesh, Vertex};

// =====================================================================
// Deterministic Noise & FBM (used by Terrain & Geometry Nodes-lite)
// =====================================================================

#[inline]
fn hash2(ix: i32, iz: i32, seed: u32) -> f32 {
    let mut h = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iz as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

pub fn value_noise2(x: f32, z: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = smoothstep(x - ix as f32);
    let fz = smoothstep(z - iz as f32);
    let v00 = hash2(ix, iz, seed);
    let v10 = hash2(ix + 1, iz, seed);
    let v01 = hash2(ix, iz + 1, seed);
    let v11 = hash2(ix + 1, iz + 1, seed);
    let a = v00 + (v10 - v00) * fx;
    let b = v01 + (v11 - v01) * fx;
    a + (b - a) * fz
}

pub fn fbm2(x: f32, z: f32, octaves: usize, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut freq = 1.0f32;
    let mut norm = 0.0f32;
    for i in 0..octaves.clamp(1, 6) {
        sum += value_noise2(x * freq, z * freq, seed.wrapping_add(i as u32 * 97)) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

/// Generates a subdivided terrain grid mesh displaced with multi-octave FBM noise.
pub fn generate_terrain_mesh(
    size: f32,
    segs: usize,
    noise_scale: f32,
    height: f32,
    octaves: usize,
    seed: u32,
) -> Mesh {
    let n = segs.clamp(4, 96);
    let half = size.max(1.0) * 0.5;
    let mut verts: Vec<Vertex> = Vec::with_capacity((n + 1) * (n + 1));
    let mut indices: Vec<u32> = Vec::with_capacity(n * n * 6);
    for gz in 0..=n {
        let vz = gz as f32 / n as f32;
        let z = -half + vz * size;
        for gx in 0..=n {
            let vx = gx as f32 / n as f32;
            let x = -half + vx * size;
            let y = (fbm2(x * noise_scale, z * noise_scale, octaves, seed) - 0.35) * height;
            verts.push(Vertex {
                pos: [x, y, z],
                normal: [0.0, 1.0, 0.0],
                uv: [vx * 4.0, vz * 4.0],
                outline_normal: [0.0, 1.0, 0.0],
            });
        }
    }
    let row = n + 1;
    for gz in 0..n {
        for gx in 0..n {
            let a = (gz * row + gx) as u32;
            let b = a + 1;
            let c = a + row as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let mut m = Mesh::new(verts, indices, true);
    m.bump_revision();
    m
}

/// Raises (`strength > 0`) or lowers (`strength < 0`) terrain vertices inside `radius`.
pub fn sculpt_terrain_brush(mesh: &mut Mesh, center: Vec3, radius: f32, strength: f32) -> usize {
    let r = radius.max(0.05);
    let mut touched = 0usize;
    for v in &mut mesh.vertices {
        let dx = v.pos[0] - center.x;
        let dz = v.pos[2] - center.z;
        let d = (dx * dx + dz * dz).sqrt();
        if d < r {
            let f = smoothstep(1.0 - d / r);
            v.pos[1] += strength * f;
            touched += 1;
        }
    }
    if touched > 0 {
        mesh.recompute_normals();
        mesh.bump_revision();
    }
    touched
}

// =====================================================================
// Scatter / Instancing (lightweight transform batches + merged preview)
// =====================================================================

#[derive(Clone, Debug)]
pub struct ScatterInstance {
    pub pos: Vec3,
    pub yaw: f32,
    pub scale: f32,
}

#[derive(Clone, Debug)]
pub struct ScatterBatch {
    pub seed: u32,
    pub count: usize,
    pub radius: f32,
    pub instances: Vec<ScatterInstance>,
}

/// Deterministic RNG (xorshift32).
struct Rng(u32);
impl Rng {
    fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x9E37_79B9 } else { seed })
    }
    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x & 0x00FF_FFFF) as f32 / 16_777_215.0
    }
}

/// Generates scattered transforms across a terrain mesh (or flat circle if `surface` is None).
pub fn scatter_instances(
    count: usize,
    radius: f32,
    seed: u32,
    scale_min: f32,
    scale_max: f32,
    noise_scale: f32,
    terrain_height: f32,
) -> Vec<ScatterInstance> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count.min(4096));
    let r = radius.max(0.5);
    let s0 = scale_min.max(0.05);
    let s1 = scale_max.max(s0);
    for _ in 0..count.min(4096) {
        let a = rng.next_f32() * std::f32::consts::TAU;
        let rad = rng.next_f32().sqrt() * r;
        let x = a.cos() * rad;
        let z = a.sin() * rad;
        let y = if terrain_height.abs() > 1e-4 {
            (fbm2(x * noise_scale, z * noise_scale, 4, seed) - 0.35) * terrain_height
        } else {
            0.0
        };
        let yaw = rng.next_f32() * std::f32::consts::TAU;
        let scale = s0 + (s1 - s0) * rng.next_f32();
        out.push(ScatterInstance { pos: Vec3::new(x, y, z), yaw, scale });
    }
    out
}

/// Builds a single combined mesh from instanced copies (one draw call, tiny RAM).
pub fn bake_instances_mesh(proto: &Mesh, instances: &[ScatterInstance]) -> Mesh {
    let cap_v = proto.vertices.len().saturating_mul(instances.len());
    let cap_i = proto.indices.len().saturating_mul(instances.len());
    let mut verts = Vec::with_capacity(cap_v);
    let mut indices = Vec::with_capacity(cap_i);
    for inst in instances {
        let m = Mat4::from_trs(
            inst.pos,
            Quat::from_euler_xyz(0.0, inst.yaw, 0.0),
            Vec3::new(inst.scale, inst.scale, inst.scale),
        );
        let base = verts.len() as u32;
        for v in &proto.vertices {
            let p = m.transform_point(Vec3::new(v.pos[0], v.pos[1], v.pos[2]));
            let n = m
                .transform_vector(Vec3::new(v.normal[0], v.normal[1], v.normal[2]))
                .normalized_or(Vec3::Y);
            verts.push(Vertex {
                pos: p.to_array(),
                normal: n.to_array(),
                uv: v.uv,
                outline_normal: n.to_array(),
            });
        }
        for &idx in &proto.indices {
            indices.push(base + idx);
        }
    }
    let mut m = Mesh::new(verts, indices, proto.smooth_shaded);
    m.bump_revision();
    m
}

// =====================================================================
// Rigid Body Lite (gravity, floor plane, sphere/box impulse collisions)
// =====================================================================

/// v4.5.0: Collision shape primitives for rigid bodies.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CollisionShape {
    Box = 0,
    Sphere = 1,
    Capsule = 2,
}

impl CollisionShape {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Sphere,
            2 => Self::Capsule,
            _ => Self::Box,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Sphere => "Sphere",
            Self::Capsule => "Capsule",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RigidBody {
    pub is_static: bool,
    pub shape: CollisionShape,
    pub radius: f32,
    pub restitution: f32,
    pub friction: f32,
    pub vel: Vec3,
}

impl Default for RigidBody {
    fn default() -> Self {
        Self {
            is_static: false,
            shape: CollisionShape::Box,
            radius: 0.9,
            restitution: 0.42,
            friction: 0.85,
            vel: Vec3::ZERO,
        }
    }
}

// =====================================================================
// Cloth / Soft Body Lite (Verlet integration + distance constraints)
// =====================================================================

#[derive(Clone, Debug)]
pub struct ClothSim {
    pub cols: usize,
    pub rows: usize,
    pub pos: Vec<Vec3>,
    pub prev: Vec<Vec3>,
    pub pinned: Vec<bool>,
    pub rest_x: f32,
    pub rest_y: f32,
    pub rest_d: f32,
    pub wind: Vec3,
}

impl ClothSim {
    pub fn new(cols: usize, rows: usize, width: f32, height: f32, top_y: f32) -> Self {
        let c = cols.clamp(4, 24);
        let r = rows.clamp(4, 24);
        let rx = width / (c - 1) as f32;
        let ry = height / (r - 1) as f32;
        let rd = (rx * rx + ry * ry).sqrt();
        let mut pos = Vec::with_capacity(c * r);
        let mut pinned = Vec::with_capacity(c * r);
        for j in 0..r {
            for i in 0..c {
                let x = -width * 0.5 + i as f32 * rx;
                let y = top_y - j as f32 * ry * 0.4;
                let z = j as f32 * ry * 0.92 - height * 0.25;
                pos.push(Vec3::new(x, y, z));
                // Pin the two top corners (curtain/flag style).
                pinned.push(j == 0 && (i == 0 || i == c - 1 || i == c / 2));
            }
        }
        let prev = pos.clone();
        Self {
            cols: c,
            rows: r,
            pos,
            prev,
            pinned,
            rest_x: rx,
            rest_y: ry,
            rest_d: rd,
            wind: Vec3::new(0.8, 0.0, 0.4),
        }
    }

    pub fn step(&mut self, dt: f32, gravity: f32, substeps: usize) {
        let dt = dt.clamp(0.002, 0.05);
        let dt2 = dt * dt;
        let damp = 0.985;
        let n = self.pos.len();
        for i in 0..n {
            if self.pinned[i] {
                continue;
            }
            let p = self.pos[i];
            let v = (p - self.prev[i]) * damp;
            self.prev[i] = p;
            let acc = Vec3::new(self.wind.x, gravity, self.wind.z);
            self.pos[i] = p + v + acc * dt2;
            if self.pos[i].y < 0.02 {
                self.pos[i].y = 0.02;
            }
        }
        let (c, r) = (self.cols, self.rows);
        for _ in 0..substeps.clamp(2, 12) {
            for j in 0..r {
                for i in 0..c {
                    let a = j * c + i;
                    if i + 1 < c {
                        self.satisfy(a, a + 1, self.rest_x);
                    }
                    if j + 1 < r {
                        self.satisfy(a, a + c, self.rest_y);
                    }
                    if i + 1 < c && j + 1 < r {
                        self.satisfy(a, a + c + 1, self.rest_d);
                        self.satisfy(a + 1, a + c, self.rest_d);
                    }
                }
            }
        }
    }

    fn satisfy(&mut self, a: usize, b: usize, rest: f32) {
        let pa = self.pos[a];
        let pb = self.pos[b];
        let d = pb - pa;
        let len = d.length();
        if len < 1e-5 {
            return;
        }
        let diff = (len - rest) / len;
        let pin_a = self.pinned[a];
        let pin_b = self.pinned[b];
        if !pin_a && !pin_b {
            self.pos[a] = pa + d * (diff * 0.5);
            self.pos[b] = pb - d * (diff * 0.5);
        } else if !pin_a {
            self.pos[a] = pa + d * diff;
        } else if !pin_b {
            self.pos[b] = pb - d * diff;
        }
    }

    pub fn to_mesh(&self) -> Mesh {
        let (c, r) = (self.cols, self.rows);
        let mut verts = Vec::with_capacity(c * r);
        let mut indices = Vec::with_capacity((c - 1) * (r - 1) * 6);
        for j in 0..r {
            for i in 0..c {
                let p = self.pos[j * c + i];
                verts.push(Vertex {
                    pos: p.to_array(),
                    normal: [0.0, 1.0, 0.0],
                    uv: [i as f32 / (c - 1) as f32, j as f32 / (r - 1) as f32],
                    outline_normal: [0.0, 1.0, 0.0],
                });
            }
        }
        for j in 0..r - 1 {
            for i in 0..c - 1 {
                let a = (j * c + i) as u32;
                let b = a + 1;
                let d = a + c as u32;
                let e = d + 1;
                indices.extend_from_slice(&[a, d, b, b, d, e]);
            }
        }
        let mut m = Mesh::new(verts, indices, true);
        m.bump_revision();
        m
    }

    pub fn sync_to_mesh(&self, mesh: &mut Mesh) {
        if mesh.vertices.len() != self.pos.len() {
            *mesh = self.to_mesh();
            return;
        }
        for (v, p) in mesh.vertices.iter_mut().zip(self.pos.iter()) {
            v.pos = p.to_array();
        }
        mesh.recompute_normals();
        mesh.bump_revision();
    }
}

// =====================================================================
// Geometry Nodes-lite (`Grid -> Noise -> Scatter -> Instance`)
// =====================================================================

#[derive(Clone, Debug)]
pub struct GeoNodeChain {
    pub grid_size: f32,
    pub grid_segs: usize,
    pub noise_amp: f32,
    pub noise_freq: f32,
    pub scatter_count: usize,
    pub seed: u32,
}

impl Default for GeoNodeChain {
    fn default() -> Self {
        Self {
            grid_size: 12.0,
            grid_segs: 24,
            noise_amp: 1.8,
            noise_freq: 0.25,
            scatter_count: 60,
            seed: 42,
        }
    }
}

impl GeoNodeChain {
    /// Evaluates `Grid -> Noise -> Scatter -> Instance` returning `(terrain, scattered_props)`.
    pub fn evaluate(&self, proto: &Mesh) -> (Mesh, Mesh) {
        let terrain = generate_terrain_mesh(
            self.grid_size,
            self.grid_segs,
            self.noise_freq,
            self.noise_amp,
            4,
            self.seed,
        );
        let inst = scatter_instances(
            self.scatter_count,
            self.grid_size * 0.45,
            self.seed,
            0.25,
            0.65,
            self.noise_freq,
            self.noise_amp,
        );
        let props = bake_instances_mesh(proto, &inst);
        (terrain, props)
    }
}

// =====================================================================
// Persistent Simulation State (bundled into Engine + .brs v7)
// =====================================================================

#[derive(Clone, Debug, Default)]
pub struct SimState {
    pub rigid_bodies: BTreeMap<u32, RigidBody>,
    pub cloths: BTreeMap<u32, ClothSim>,
    pub scatter_batches: Vec<ScatterBatch>,
    /// True GPU Instancing buffers keyed by object id: `(revision, [[x, y, z, yaw, scale], ...])`
    pub gpu_instances: BTreeMap<u32, (u64, Vec<[f32; 5]>)>,
    pub terrain_ids: Vec<u32>,
    pub terrain_brush_raise: bool,
    pub fluid_ids: Vec<u32>,
    pub fluid_time: f32,
    pub geo_nodes: GeoNodeChain,
    pub gravity: f32,
    pub sim_time: f32,
}

impl SimState {
    pub fn new() -> Self {
        Self {
            gravity: -9.81,
            terrain_brush_raise: true,
            ..Self::default()
        }
    }
}
