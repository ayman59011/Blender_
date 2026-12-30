//! Vertex Paint & Texture Paint + Procedural Texture Baking (Phase 8 v0.9).
//! Pure Rust, zero external crates.
//! Supports: Mix/Add/Multiply/Erase blend modes, Soft/Hard/Square/Noise brush alphas,
//! Eyedropper, Flood Fill, Blur, Smear, Symmetry X/Y/Z, BVH + Barycentric UV painting,
//! and AO / Normal / Cavity baking (including High->Low poly BVH baking).

use crate::bvh::Bvh;
use crate::math::{Ray, Vec2, Vec3, PI};
use crate::mesh::Mesh;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BlendMode {
    Mix = 0,
    Add = 1,
    Multiply = 2,
    Erase = 3,
}

impl BlendMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Add,
            2 => Self::Multiply,
            3 => Self::Erase,
            _ => Self::Mix,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BrushAlpha {
    Soft = 0,
    Hard = 1,
    Square = 2,
    Noise = 3,
}

impl BrushAlpha {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Hard,
            2 => Self::Square,
            3 => Self::Noise,
            _ => Self::Soft,
        }
    }

    pub fn eval(self, dx_norm: f32, dy_norm: f32, seed: u32) -> f32 {
        let d = (dx_norm * dx_norm + dy_norm * dy_norm).sqrt();
        match self {
            Self::Soft => {
                if d >= 1.0 { 0.0 } else {
                    let u = 1.0 - d;
                    u * u * (3.0 - 2.0 * u)
                }
            }
            Self::Hard => if d <= 0.92 { 1.0 } else { 0.0 },
            Self::Square => if dx_norm.abs() <= 0.9 && dy_norm.abs() <= 0.9 { 1.0 } else { 0.0 },
            Self::Noise => {
                if d >= 1.0 { 0.0 } else {
                    let u = 1.0 - d;
                    let ix = (dx_norm * 19.0).round() as i32;
                    let iy = (dy_norm * 19.0).round() as i32;
                    let mut h = (ix as u32).wrapping_mul(374761393)
                        .wrapping_add((iy as u32).wrapping_mul(668265263))
                        .wrapping_add(seed.wrapping_mul(1274126177));
                    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
                    h ^= h >> 16;
                    let n = (h & 0xFF) as f32 / 255.0;
                    (u * u * (0.35 + 0.65 * n)).clamp(0.0, 1.0)
                }
            }
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PaintTool {
    Brush = 0,
    Blur = 1,
    Smear = 2,
    Eyedropper = 3,
    Fill = 4,
}

impl PaintTool {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Blur,
            2 => Self::Smear,
            3 => Self::Eyedropper,
            4 => Self::Fill,
            _ => Self::Brush,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PaintSettings {
    pub color: [f32; 3],
    pub radius: f32,
    pub strength: f32,
    pub blend: BlendMode,
    pub alpha: BrushAlpha,
    pub tool: PaintTool,
    pub sym_x: bool,
    pub sym_y: bool,
    pub sym_z: bool,
    pub use_pressure: bool,
}

impl Default for PaintSettings {
    fn default() -> Self {
        Self {
            color: [0.95, 0.42, 0.14],
            radius: 0.45,
            strength: 0.75,
            blend: BlendMode::Mix,
            alpha: BrushAlpha::Soft,
            tool: PaintTool::Brush,
            sym_x: true,
            sym_y: false,
            sym_z: false,
            use_pressure: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PaintTexture {
    pub width: u32,
    pub height: u32,
    /// RGBA8 row-major pixels (`width * height * 4`).
    pub pixels: Vec<u8>,
    pub revision: u64,
}

impl PaintTexture {
    pub fn new_solid(width: u32, height: u32, color: [f32; 3]) -> Self {
        let w = width.clamp(16, 1024);
        let h = height.clamp(16, 1024);
        let r = (color[0].clamp(0.0, 1.0) * 255.0) as u8;
        let g = (color[1].clamp(0.0, 1.0) * 255.0) as u8;
        let b = (color[2].clamp(0.0, 1.0) * 255.0) as u8;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for px in pixels.chunks_exact_mut(4) {
            px[0] = r;
            px[1] = g;
            px[2] = b;
            px[3] = 255;
        }
        Self { width: w, height: h, pixels, revision: 1 }
    }

    pub fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1).max(1);
    }

    pub fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        let uu = u.rem_euclid(1.0);
        let vv = v.rem_euclid(1.0);
        let px = ((uu * (self.width as f32 - 1.0)).round() as u32).min(self.width - 1);
        let py = ((vv * (self.height as f32 - 1.0)).round() as u32).min(self.height - 1);
        let i = ((py * self.width + px) * 4) as usize;
        [
            self.pixels[i] as f32 / 255.0,
            self.pixels[i + 1] as f32 / 255.0,
            self.pixels[i + 2] as f32 / 255.0,
        ]
    }

    pub fn fill(&mut self, color: [f32; 3]) {
        let r = (color[0].clamp(0.0, 1.0) * 255.0) as u8;
        let g = (color[1].clamp(0.0, 1.0) * 255.0) as u8;
        let b = (color[2].clamp(0.0, 1.0) * 255.0) as u8;
        for px in self.pixels.chunks_exact_mut(4) {
            px[0] = r;
            px[1] = g;
            px[2] = b;
            px[3] = 255;
        }
        self.bump_revision();
    }

    /// v4.3.0: Mirrors left half of the texture horizontally onto the right half.
    pub fn mirror_horizontal(&mut self) {
        let w = self.width as usize;
        let h = self.height as usize;
        let half = w / 2;
        for y in 0..h {
            for x in 0..half {
                let src = (y * w + x) * 4;
                let dst = (y * w + (w - 1 - x)) * 4;
                for c in 0..4 {
                    self.pixels[dst + c] = self.pixels[src + c];
                }
            }
        }
        self.bump_revision();
    }

    /// v4.3.0: Applies a single 3x3 box blur pass for soft painted transitions.
    pub fn box_blur(&mut self) {
        let w = self.width as usize;
        let h = self.height as usize;
        let src = self.pixels.clone();
        for y in 1..h.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let mut acc = [0u32; 3];
                for dy in -1isize..=1 {
                    for dx in -1isize..=1 {
                        let i = (((y as isize + dy) as usize) * w + (x as isize + dx) as usize) * 4;
                        acc[0] += src[i] as u32;
                        acc[1] += src[i + 1] as u32;
                        acc[2] += src[i + 2] as u32;
                    }
                }
                let o = (y * w + x) * 4;
                self.pixels[o] = (acc[0] / 9) as u8;
                self.pixels[o + 1] = (acc[1] / 9) as u8;
                self.pixels[o + 2] = (acc[2] / 9) as u8;
            }
        }
        self.bump_revision();
    }

    /// v4.3.0: Inverts RGB channels while preserving alpha (useful for roughness/mask maps).
    pub fn invert_rgb(&mut self) {
        for px in self.pixels.chunks_exact_mut(4) {
            px[0] = 255 - px[0];
            px[1] = 255 - px[1];
            px[2] = 255 - px[2];
        }
        self.bump_revision();
    }

    /// v6.8.0: Composites a solid tint layer over the texture using the given blend mode & opacity.
    pub fn apply_tint_layer(&mut self, color: [f32; 3], opacity: f32, mode: BlendMode) {
        let w = opacity.clamp(0.0, 1.0);
        for px in self.pixels.chunks_exact_mut(4) {
            let dst = [px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0];
            let out = blend_rgb(dst, color, w, mode);
            px[0] = (out[0].clamp(0.0, 1.0) * 255.0) as u8;
            px[1] = (out[1].clamp(0.0, 1.0) * 255.0) as u8;
            px[2] = (out[2].clamp(0.0, 1.0) * 255.0) as u8;
        }
        self.bump_revision();
    }

    /// v6.8.0: Adds a deterministic procedural grain / wear layer onto the texture.
    pub fn apply_grain_layer(&mut self, amount: f32, seed: u32) {
        let amp = amount.clamp(0.0, 0.5);
        let mut s = seed ^ 0x9E37_79B9;
        for px in self.pixels.chunks_exact_mut(4) {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (((s >> 24) as f32) / 255.0 - 0.5) * 2.0 * amp;
            px[0] = ((px[0] as f32 / 255.0 + n).clamp(0.0, 1.0) * 255.0) as u8;
            px[1] = ((px[1] as f32 / 255.0 + n).clamp(0.0, 1.0) * 255.0) as u8;
            px[2] = ((px[2] as f32 / 255.0 + n).clamp(0.0, 1.0) * 255.0) as u8;
        }
        self.bump_revision();
    }
}

#[inline]
pub fn blend_rgb(dst: [f32; 3], src: [f32; 3], w: f32, mode: BlendMode) -> [f32; 3] {
    let t = w.clamp(0.0, 1.0);
    let mix = |a: f32, b: f32| a + (b - a) * t;
    match mode {
        BlendMode::Mix => [mix(dst[0], src[0]), mix(dst[1], src[1]), mix(dst[2], src[2])],
        BlendMode::Add => [
            (dst[0] + src[0] * t).clamp(0.0, 1.0),
            (dst[1] + src[1] * t).clamp(0.0, 1.0),
            (dst[2] + src[2] * t).clamp(0.0, 1.0),
        ],
        BlendMode::Multiply => [
            mix(dst[0], dst[0] * src[0]),
            mix(dst[1], dst[1] * src[1]),
            mix(dst[2], dst[2] * src[2]),
        ],
        BlendMode::Erase => [mix(dst[0], 1.0), mix(dst[1], 1.0), mix(dst[2], 1.0)],
    }
}

fn sym_points(p: Vec3, cfg: &PaintSettings) -> Vec<Vec3> {
    let mut pts = vec![p];
    if cfg.sym_x {
        let more: Vec<Vec3> = pts.iter().map(|v| Vec3::new(-v.x, v.y, v.z)).collect();
        pts.extend(more);
    }
    if cfg.sym_y {
        let more: Vec<Vec3> = pts.iter().map(|v| Vec3::new(v.x, -v.y, v.z)).collect();
        pts.extend(more);
    }
    if cfg.sym_z {
        let more: Vec<Vec3> = pts.iter().map(|v| Vec3::new(v.x, v.y, -v.z)).collect();
        pts.extend(more);
    }
    pts
}

/// Applies one Vertex Paint dab. Returns `Some(picked_rgb)` for Eyedropper.
pub fn apply_vertex_paint_dab(
    mesh: &Mesh,
    vcolors: &mut Vec<[f32; 3]>,
    mask: &[f32],
    hit_local: Vec3,
    pressure: f32,
    cfg: &PaintSettings,
    smear_color: &mut Option<[f32; 3]>,
    seed: u32,
) -> Option<[f32; 3]> {
    if vcolors.len() != mesh.vertices.len() {
        vcolors.resize(mesh.vertices.len(), [1.0, 1.0, 1.0]);
    }
    let eff_p = if cfg.use_pressure { pressure.clamp(0.1, 1.0) } else { 1.0 };
    let r = cfg.radius.max(0.05);
    let strength = cfg.strength.clamp(0.02, 1.0) * eff_p;

    match cfg.tool {
        PaintTool::Fill => {
            for (i, c) in vcolors.iter_mut().enumerate() {
                let m = 1.0 - mask.get(i).copied().unwrap_or(0.0);
                *c = blend_rgb(*c, cfg.color, strength * m, cfg.blend);
            }
            return None;
        }
        PaintTool::Eyedropper => {
            let mut best = None;
            let mut best_d = f32::INFINITY;
            for (i, v) in mesh.vertices.iter().enumerate() {
                let d = (v.position() - hit_local).length_sq();
                if d < best_d {
                    best_d = d;
                    best = Some(vcolors[i]);
                }
            }
            return best;
        }
        _ => {}
    }

    let dabs = sym_points(hit_local, cfg);
    for dc in dabs {
        let mut avg = [0.0f32; 3];
        let mut cnt = 0.0f32;
        if cfg.tool == PaintTool::Blur || (cfg.tool == PaintTool::Smear && smear_color.is_none()) {
            for (i, v) in mesh.vertices.iter().enumerate() {
                if (v.position() - dc).length() <= r {
                    avg[0] += vcolors[i][0];
                    avg[1] += vcolors[i][1];
                    avg[2] += vcolors[i][2];
                    cnt += 1.0;
                }
            }
            if cnt > 0.0 {
                avg = [avg[0] / cnt, avg[1] / cnt, avg[2] / cnt];
                if cfg.tool == PaintTool::Smear && smear_color.is_none() {
                    *smear_color = Some(avg);
                }
            }
        }

        let brush_col = if cfg.tool == PaintTool::Blur {
            avg
        } else if cfg.tool == PaintTool::Smear {
            smear_color.unwrap_or(cfg.color)
        } else {
            cfg.color
        };

        for (i, v) in mesh.vertices.iter().enumerate() {
            let dvec = v.position() - dc;
            let d = dvec.length() / r;
            if d >= 1.0 {
                continue;
            }
            let unmasked = 1.0 - mask.get(i).copied().unwrap_or(0.0);
            if unmasked <= 1e-4 {
                continue;
            }
            let a = cfg.alpha.eval(dvec.x / r, dvec.y / r, seed.wrapping_add(i as u32));
            vcolors[i] = blend_rgb(vcolors[i], brush_col, a * strength * unmasked, cfg.blend);
        }
    }
    None
}

/// Computes barycentric coordinates `(u, v, w)` for point `p` inside triangle `(a, b, c)`.
pub fn barycentric(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (f32, f32, f32) {
    let v0 = b - a;
    let v1 = c - a;
    let v2 = p - a;
    let d00 = v0.dot(v0);
    let d01 = v0.dot(v1);
    let d11 = v1.dot(v1);
    let d20 = v2.dot(v0);
    let d21 = v2.dot(v1);
    let denom = d00 * d11 - d01 * d01;
    if denom.abs() < 1e-10 {
        return (1.0, 0.0, 0.0);
    }
    let v = ((d11 * d20 - d01 * d21) / denom).clamp(0.0, 1.0);
    let w = ((d00 * d21 - d01 * d20) / denom).clamp(0.0, 1.0);
    let u = (1.0 - v - w).clamp(0.0, 1.0);
    let sum = (u + v + w).max(1e-6);
    (u / sum, v / sum, w / sum)
}

/// Stamps one Texture Paint dab directly at interpolated UV coordinate from BVH triangle hit.
pub fn apply_texture_paint_dab(
    mesh: &Mesh,
    tex: &mut PaintTexture,
    tri_idx: usize,
    hit_local: Vec3,
    pressure: f32,
    cfg: &PaintSettings,
    smear_color: &mut Option<[f32; 3]>,
    seed: u32,
) -> Option<[f32; 3]> {
    let base = tri_idx * 3;
    if base + 2 >= mesh.indices.len() {
        return None;
    }
    let v0 = &mesh.vertices[mesh.indices[base] as usize];
    let v1 = &mesh.vertices[mesh.indices[base + 1] as usize];
    let v2 = &mesh.vertices[mesh.indices[base + 2] as usize];
    let (bu, bv, bw) = barycentric(hit_local, v0.position(), v1.position(), v2.position());
    let tu = v0.uv[0] * bu + v1.uv[0] * bv + v2.uv[0] * bw;
    let tv = v0.uv[1] * bu + v1.uv[1] * bv + v2.uv[1] * bw;

    if cfg.tool == PaintTool::Eyedropper {
        return Some(tex.sample(tu, tv));
    }
    if cfg.tool == PaintTool::Fill {
        tex.fill(cfg.color);
        return None;
    }

    let eff_p = if cfg.use_pressure { pressure.clamp(0.1, 1.0) } else { 1.0 };
    let px_radius = ((cfg.radius * 0.08).clamp(0.008, 0.25) * tex.width as f32).max(2.0);
    let ri = px_radius.ceil() as i32;
    let cx = (tu.rem_euclid(1.0) * (tex.width as f32 - 1.0)).round() as i32;
    let cy = (tv.rem_euclid(1.0) * (tex.height as f32 - 1.0)).round() as i32;
    let strength = cfg.strength.clamp(0.02, 1.0) * eff_p;

    let src_col = if cfg.tool == PaintTool::Smear {
        if smear_color.is_none() {
            *smear_color = Some(tex.sample(tu, tv));
        }
        smear_color.unwrap_or(cfg.color)
    } else if cfg.tool == PaintTool::Blur {
        // 3x3 box average sample around brush center
        let mut s = [0.0f32; 3];
        let mut cnt = 0.0f32;
        for dy in -2..=2 {
            for dx in -2..=2 {
                let sx = (cx + dx).clamp(0, tex.width as i32 - 1) as u32;
                let sy = (cy + dy).clamp(0, tex.height as i32 - 1) as u32;
                let i = ((sy * tex.width + sx) * 4) as usize;
                s[0] += tex.pixels[i] as f32 / 255.0;
                s[1] += tex.pixels[i + 1] as f32 / 255.0;
                s[2] += tex.pixels[i + 2] as f32 / 255.0;
                cnt += 1.0;
            }
        }
        [s[0] / cnt, s[1] / cnt, s[2] / cnt]
    } else {
        cfg.color
    };

    for dy in -ri..=ri {
        let py = cy + dy;
        if py < 0 || py >= tex.height as i32 {
            continue;
        }
        for dx in -ri..=ri {
            let px = cx + dx;
            if px < 0 || px >= tex.width as i32 {
                continue;
            }
            let a = cfg.alpha.eval(dx as f32 / px_radius, dy as f32 / px_radius, seed);
            if a <= 1e-4 {
                continue;
            }
            let i = ((py as u32 * tex.width + px as u32) * 4) as usize;
            let dst = [
                tex.pixels[i] as f32 / 255.0,
                tex.pixels[i + 1] as f32 / 255.0,
                tex.pixels[i + 2] as f32 / 255.0,
            ];
            let out = blend_rgb(dst, src_col, a * strength, cfg.blend);
            tex.pixels[i] = (out[0].clamp(0.0, 1.0) * 255.0) as u8;
            tex.pixels[i + 1] = (out[1].clamp(0.0, 1.0) * 255.0) as u8;
            tex.pixels[i + 2] = (out[2].clamp(0.0, 1.0) * 255.0) as u8;
            tex.pixels[i + 3] = 255;
        }
    }
    tex.bump_revision();
    None
}

// --- Procedural Texture Baking (AO, Normal, Cavity) ---

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BakeKind {
    AmbientOcclusion = 0,
    Normal = 1,
    Cavity = 2,
}

impl BakeKind {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Normal,
            2 => Self::Cavity,
            _ => Self::AmbientOcclusion,
        }
    }
}

/// Bakes `Ambient Occlusion`, `Normal Map`, or `Cavity Mask` into a UV-mapped `PaintTexture`.
/// When `high_poly` is `Some`, shoots projection rays from low-poly surface onto the high-poly BVH!
pub fn bake_texture(
    low: &Mesh,
    high_poly: Option<(&Mesh, &Bvh)>,
    size: u32,
    kind: BakeKind,
) -> PaintTexture {
    let w = size.clamp(32, 512);
    let mut tex = match kind {
        BakeKind::Normal => PaintTexture::new_solid(w, w, [0.5, 0.5, 1.0]),
        _ => PaintTexture::new_solid(w, w, [0.82, 0.82, 0.82]),
    };
    let bvh_low = Bvh::build(low);
    let (ray_mesh, ray_bvh) = high_poly.unwrap_or((low, &bvh_low));
    let radius = low.bounds().radius().max(0.2);

    // Precompute deterministic hemisphere directions for AO
    let ao_dirs: Vec<Vec3> = (0..12)
        .map(|i| {
            let fi = i as f32;
            let phi = fi * 2.3999632; // golden angle
            let z = ((fi + 0.5) / 12.0).clamp(0.1, 0.98);
            let r = (1.0 - z * z).max(0.0).sqrt();
            Vec3::new(phi.cos() * r, phi.sin() * r, z)
        })
        .collect();

    // Rasterize each triangle in UV space
    for tri in low.indices.chunks_exact(3) {
        let v0 = &low.vertices[tri[0] as usize];
        let v1 = &low.vertices[tri[1] as usize];
        let v2 = &low.vertices[tri[2] as usize];
        let uv0 = Vec2::new(v0.uv[0] * (w as f32 - 1.0), v0.uv[1] * (w as f32 - 1.0));
        let uv1 = Vec2::new(v1.uv[0] * (w as f32 - 1.0), v1.uv[1] * (w as f32 - 1.0));
        let uv2 = Vec2::new(v2.uv[0] * (w as f32 - 1.0), v2.uv[1] * (w as f32 - 1.0));
        let min_x = uv0.x.min(uv1.x).min(uv2.x).floor().max(0.0) as i32;
        let max_x = uv0.x.max(uv1.x).max(uv2.x).ceil().min(w as f32 - 1.0) as i32;
        let min_y = uv0.y.min(uv1.y).min(uv2.y).floor().max(0.0) as i32;
        let max_y = uv0.y.max(uv1.y).max(uv2.y).ceil().min(w as f32 - 1.0) as i32;

        let p0 = v0.position();
        let p1 = v1.position();
        let p2 = v2.position();
        let n0 = v0.norm();
        let n1 = v1.norm();
        let n2 = v2.norm();
        let face_n = (p1 - p0).cross(p2 - p0).normalized_or(Vec3::Y);

        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let p2d = Vec2::new(px as f32, py as f32);
                let Some((b0, b1, b2)) = barycentric_2d(p2d, uv0, uv1, uv2) else {
                    continue;
                };
                let pos = p0 * b0 + p1 * b1 + p2 * b2;
                let norm = (n0 * b0 + n1 * b1 + n2 * b2).normalized_or(face_n);

                let rgb = match kind {
                    BakeKind::Normal => {
                        let sample_n = if let Some((hmesh, hbvh)) = high_poly {
                            if let Some((hti, _, _)) =
                                hbvh.raycast(hmesh, Ray::new(pos + norm * radius * 0.25, -norm))
                            {
                                let hb = hti * 3;
                                let hp0 = hmesh.vertices[hmesh.indices[hb] as usize].position();
                                let hp1 = hmesh.vertices[hmesh.indices[hb + 1] as usize].position();
                                let hp2 = hmesh.vertices[hmesh.indices[hb + 2] as usize].position();
                                (hp1 - hp0).cross(hp2 - hp0).normalized_or(norm)
                            } else {
                                norm
                            }
                        } else {
                            norm
                        };
                        [
                            sample_n.x * 0.5 + 0.5,
                            sample_n.y * 0.5 + 0.5,
                            sample_n.z * 0.5 + 0.5,
                        ]
                    }
                    BakeKind::AmbientOcclusion => {
                        let ref_v = if norm.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                        let t = norm.cross(ref_v).normalized_or(Vec3::X);
                        let bt = norm.cross(t).normalized_or(Vec3::Z);
                        let origin = pos + norm * (radius * 0.015);
                        let mut occluded = 0.0f32;
                        for &d in &ao_dirs {
                            let wd = (t * d.x + bt * d.y + norm * d.z).normalized();
                            if let Some((_, hit_t, _)) = ray_bvh.raycast(ray_mesh, Ray::new(origin, wd)) {
                                if hit_t < radius * 0.85 {
                                    occluded += 1.0 - (hit_t / (radius * 0.85));
                                }
                            }
                        }
                        let ao = (1.0 - occluded / ao_dirs.len() as f32).clamp(0.12, 1.0);
                        [ao, ao, ao]
                    }
                    BakeKind::Cavity => {
                        // Ridge/crevice approximation from normal divergence vs face normal
                        let cur = (1.0 - norm.dot(face_n).clamp(-1.0, 1.0)) * 2.5;
                        let v = (0.55 + (pos - low.bounds().center()).normalized_or(Vec3::Y).dot(norm) * 0.28 - cur * 0.35)
                            .clamp(0.1, 1.0);
                        [v, v, v]
                    }
                };

                let i = ((py as u32 * w + px as u32) * 4) as usize;
                tex.pixels[i] = (rgb[0].clamp(0.0, 1.0) * 255.0) as u8;
                tex.pixels[i + 1] = (rgb[1].clamp(0.0, 1.0) * 255.0) as u8;
                tex.pixels[i + 2] = (rgb[2].clamp(0.0, 1.0) * 255.0) as u8;
                tex.pixels[i + 3] = 255;
            }
        }
    }
    let _ = PI;
    tex.bump_revision();
    tex
}

fn barycentric_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> Option<(f32, f32, f32)> {
    let denom = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if denom.abs() < 1e-6 {
        return None;
    }
    let l1 = ((b.y - c.y) * (p.x - c.x) + (c.x - b.x) * (p.y - c.y)) / denom;
    let l2 = ((c.y - a.y) * (p.x - c.x) + (a.x - c.x) * (p.y - c.y)) / denom;
    let l3 = 1.0 - l1 - l2;
    if l1 >= -0.02 && l2 >= -0.02 && l3 >= -0.02 {
        Some((l1.max(0.0), l2.max(0.0), l3.max(0.0)))
    } else {
        None
    }
}
