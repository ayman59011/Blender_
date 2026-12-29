//! Phase 15 (v1.6): CPU Path Tracer (multi-threaded `std::thread`), Compositor,
//! High-res PNG export helpers, and Blender Desktop Bridge LAN client (pure `std::net`).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use crate::asset_io::encode_png_rgba;
use crate::bvh::Bvh;
use crate::math::{Mat4, Ray, Vec3};
use crate::mesh::Mesh;

#[derive(Clone, Debug)]
pub struct CompositorSettings {
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub bloom: f32,
    pub denoise: f32,
}

impl Default for CompositorSettings {
    fn default() -> Self {
        Self {
            exposure: 1.0,
            contrast: 1.08,
            saturation: 1.08,
            bloom: 0.25,
            denoise: 0.25,
        }
    }
}

pub struct PtObject {
    pub mesh: Mesh,
    pub bvh: Bvh,
    pub model: Mat4,
    pub inv_model: Mat4,
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub emission: [f32; 3],
}

#[derive(Clone)]
pub struct PtCamera {
    pub eye: Vec3,
    pub fwd: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub tan_half_fov: f32,
    pub aspect: f32,
    pub transparent_bg: bool,
}

struct Hit {
    t: f32,
    pos: Vec3,
    nrm: Vec3,
    color: [f32; 3],
    metallic: f32,
    roughness: f32,
    emission: [f32; 3],
}

fn rng_f32(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn random_hemi(n: Vec3, state: &mut u32) -> Vec3 {
    let u = rng_f32(state);
    let v = rng_f32(state);
    let z = u;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let phi = std::f32::consts::TAU * v;
    let helper = if n.y.abs() < 0.99 { Vec3::Y } else { Vec3::X };
    let t = helper.cross(n).normalized_or(Vec3::X);
    let b = n.cross(t);
    (t * (r * phi.cos()) + b * (r * phi.sin()) + n * z).normalized_or(n)
}

fn trace_scene(objs: &[PtObject], ray: Ray) -> Option<Hit> {
    let mut best_t = f32::INFINITY;
    let mut best: Option<Hit> = None;

    for obj in objs {
        let local_o = obj.inv_model.transform_point(ray.origin);
        let local_d = obj.inv_model.transform_vector(ray.dir);
        let dlen = local_d.length();
        if dlen < 1e-8 {
            continue;
        }
        let lray = Ray::new(local_o, local_d / dlen);
        if let Some((ti, lt, _)) = obj.bvh.raycast(&obj.mesh, lray) {
            let wt = lt / dlen;
            if wt > 1e-3 && wt < best_t {
                best_t = wt;
                let i0 = obj.mesh.indices[ti * 3] as usize;
                let i1 = obj.mesh.indices[ti * 3 + 1] as usize;
                let i2 = obj.mesh.indices[ti * 3 + 2] as usize;
                let v0 = Vec3::new(obj.mesh.vertices[i0].pos[0], obj.mesh.vertices[i0].pos[1], obj.mesh.vertices[i0].pos[2]);
                let v1 = Vec3::new(obj.mesh.vertices[i1].pos[0], obj.mesh.vertices[i1].pos[1], obj.mesh.vertices[i1].pos[2]);
                let v2 = Vec3::new(obj.mesh.vertices[i2].pos[0], obj.mesh.vertices[i2].pos[1], obj.mesh.vertices[i2].pos[2]);
                let ln = (v1 - v0).cross(v2 - v0).normalized_or(Vec3::Y);
                let mut wn = obj.model.transform_vector(ln).normalized_or(Vec3::Y);
                if wn.dot(ray.dir) > 0.0 {
                    wn = -wn;
                }
                best = Some(Hit {
                    t: wt,
                    pos: ray.at(wt),
                    nrm: wn,
                    color: obj.color,
                    metallic: obj.metallic,
                    roughness: obj.roughness,
                    emission: obj.emission,
                });
            }
        }
    }

    // Infinite floor plane at y = 0 for grounded GI bounces
    if ray.dir.y.abs() > 1e-5 {
        let tf = -ray.origin.y / ray.dir.y;
        if tf > 1e-3 && tf < best_t {
            let hp = ray.at(tf);
            if hp.x.abs() < 40.0 && hp.z.abs() < 40.0 {
                let checker = (((hp.x.floor() as i32) + (hp.z.floor() as i32)) & 1) == 0;
                let c = if checker { [0.24, 0.25, 0.28] } else { [0.16, 0.17, 0.19] };
                best = Some(Hit {
                    t: tf,
                    pos: hp,
                    nrm: Vec3::Y,
                    color: c,
                    metallic: 0.0,
                    roughness: 0.85,
                    emission: [0.0; 3],
                });
            }
        }
    }
    let _ = best.as_ref().map(|h| h.t);
    best
}

fn sky_color(dir: Vec3, sun_dir: Vec3) -> [f32; 3] {
    let t = (dir.y * 0.5 + 0.5).clamp(0.0, 1.0);
    let sun = dir.dot(sun_dir).max(0.0).powf(64.0) * 6.0;
    [
        0.18 + 0.34 * t + sun,
        0.22 + 0.42 * t + sun * 0.92,
        0.30 + 0.56 * t + sun * 0.80,
    ]
}

fn radiance(objs: &[PtObject], mut ray: Ray, sun_dir: Vec3, state: &mut u32, bounces: usize) -> ([f32; 3], f32) {
    let mut thru = [1.0f32; 3];
    let mut acc = [0.0f32; 3];
    let mut alpha = 0.0f32;
    for depth in 0..=bounces {
        let Some(hit) = trace_scene(objs, ray) else {
            let sky = sky_color(ray.dir, sun_dir);
            if depth > 0 {
                for k in 0..3 {
                    acc[k] += thru[k] * sky[k];
                }
            } else {
                acc = sky;
            }
            break;
        };
        if depth == 0 {
            alpha = 1.0;
        }
        for k in 0..3 {
            acc[k] += thru[k] * hit.emission[k];
        }
        // Direct sun shadow ray
        let sray = Ray::new(hit.pos + hit.nrm * 1e-3, sun_dir);
        let ndl = hit.nrm.dot(sun_dir).max(0.0);
        if ndl > 0.0 && trace_scene(objs, sray).is_none() {
            for k in 0..3 {
                acc[k] += thru[k] * hit.color[k] * ndl * 1.45;
            }
        }
        let next_dir = if rng_f32(state) < hit.metallic {
            let refl = ray.dir - hit.nrm * (2.0 * ray.dir.dot(hit.nrm));
            let jitter = random_hemi(hit.nrm, state) * (hit.roughness * 0.55);
            (refl + jitter).normalized_or(hit.nrm)
        } else {
            random_hemi(hit.nrm, state)
        };
        for k in 0..3 {
            thru[k] *= hit.color[k] * 0.92;
        }
        ray = Ray::new(hit.pos + hit.nrm * 1e-3, next_dir);
    }
    (acc, alpha)
}

/// Renders a linear HDR image buffer on CPU using `std::thread` row stripes.
pub fn render_path_trace(
    objs: &[PtObject],
    cam: &PtCamera,
    w: u32,
    h: u32,
    samples: u32,
    sun_dir: Vec3,
) -> (Vec<[f32; 3]>, Vec<f32>) {
    let w = w.clamp(64, 1024);
    let h = h.clamp(64, 1024);
    let spp = samples.clamp(1, 32);
    let sun = sun_dir.normalized_or(Vec3::new(0.55, 0.82, 0.45).normalized());
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
    let rows_per = (h as usize).div_ceil(threads);

    let mut hdr = vec![[0.0f32; 3]; (w * h) as usize];
    let mut alpha = vec![1.0f32; (w * h) as usize];

    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for t in 0..threads {
            let y0 = t * rows_per;
            let y1 = (y0 + rows_per).min(h as usize);
            if y0 >= y1 {
                continue;
            }
            handles.push(scope.spawn(move || {
                let mut rows_hdr = vec![[0.0f32; 3]; (y1 - y0) * w as usize];
                let mut rows_a = vec![1.0f32; (y1 - y0) * w as usize];
                for y in y0..y1 {
                    for x in 0..w as usize {
                        let mut rng = ((y as u32) * 73_856_093) ^ ((x as u32) * 19_349_663) ^ 0xA5A5_1234;
                        let mut sum = [0.0f32; 3];
                        let mut asum = 0.0f32;
                        for _ in 0..spp {
                            let jx = rng_f32(&mut rng);
                            let jy = rng_f32(&mut rng);
                            let ndc_x = ((x as f32 + jx) / w as f32) * 2.0 - 1.0;
                            let ndc_y = 1.0 - ((y as f32 + jy) / h as f32) * 2.0;
                            let dir = (cam.fwd
                                + cam.right * (ndc_x * cam.tan_half_fov * cam.aspect)
                                + cam.up * (ndc_y * cam.tan_half_fov))
                                .normalized();
                            let (col, a) = radiance(objs, Ray::new(cam.eye, dir), sun, &mut rng, 2);
                            for k in 0..3 {
                                sum[k] += col[k];
                            }
                            asum += a;
                        }
                        let inv = 1.0 / spp as f32;
                        let idx = (y - y0) * w as usize + x;
                        rows_hdr[idx] = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
                        rows_a[idx] = if cam.transparent_bg { (asum * inv).clamp(0.0, 1.0) } else { 1.0 };
                    }
                }
                (y0, rows_hdr, rows_a)
            }));
        }
        for hnd in handles {
            if let Ok((y0, rh, ra)) = hnd.join() {
                let start = y0 * w as usize;
                hdr[start..start + rh.len()].copy_from_slice(&rh);
                alpha[start..start + ra.len()].copy_from_slice(&ra);
            }
        }
    });
    (hdr, alpha)
}

/// Applies lightweight Compositor (denoise, bloom, exposure, contrast, saturation, tone map)
/// and encodes the result as an RGBA PNG byte buffer.
pub fn composite_to_png(
    hdr: &[[f32; 3]],
    alpha: &[f32],
    w: u32,
    h: u32,
    cfg: &CompositorSettings,
) -> Vec<u8> {
    let wi = w as usize;
    let hi = h as usize;
    let mut buf = hdr.to_vec();

    // 1. Edge-preserving bilateral-lite denoise + gentle unsharp clarity
    if cfg.denoise > 0.02 {
        let amt = cfg.denoise.clamp(0.0, 1.0);
        let src = buf.clone();
        for y in 1..hi.saturating_sub(1) {
            for x in 1..wi.saturating_sub(1) {
                let center = src[y * wi + x];
                let mut acc = [0.0f32; 3];
                let mut wsum = 0.0f32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let c = src[(y as i32 + dy) as usize * wi + (x as i32 + dx) as usize];
                        let dr = c[0] - center[0];
                        let dg = c[1] - center[1];
                        let db = c[2] - center[2];
                        let dist2 = dr * dr + dg * dg + db * db;
                        let w_sp = if dx == 0 && dy == 0 { 1.5 } else { 1.0 };
                        let w_col = (-dist2 * 6.0).exp();
                        let w = w_sp * w_col;
                        acc[0] += c[0] * w;
                        acc[1] += c[1] * w;
                        acc[2] += c[2] * w;
                        wsum += w;
                    }
                }
                if wsum > 1e-6 {
                    let p = &mut buf[y * wi + x];
                    for k in 0..3 {
                        let denoised = acc[k] / wsum;
                        let blended = center[k] * (1.0 - amt * 0.85) + denoised * (amt * 0.85);
                        // Unsharp clarity boost preserves crisp object edges
                        let detail = center[k] - denoised;
                        p[k] = (blended + detail * (0.28 * amt)).max(0.0);
                    }
                }
            }
        }
    }

    // 2. Simple bloom on highlights (> 1.0)
    if cfg.bloom > 0.02 {
        let b_str = cfg.bloom.clamp(0.0, 1.5);
        let mut glow = vec![[0.0f32; 3]; wi * hi];
        for (g, c) in glow.iter_mut().zip(buf.iter()) {
            let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            if lum > 1.0 {
                let f = (lum - 1.0).min(3.0) / lum;
                *g = [c[0] * f, c[1] * f, c[2] * f];
            }
        }
        for y in 1..hi.saturating_sub(1) {
            for x in 1..wi.saturating_sub(1) {
                let mut s = [0.0f32; 3];
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let c = glow[(y as i32 + dy) as usize * wi + (x as i32 + dx) as usize];
                        for k in 0..3 {
                            s[k] += c[k];
                        }
                    }
                }
                let p = &mut buf[y * wi + x];
                for k in 0..3 {
                    p[k] += (s[k] / 9.0) * b_str;
                }
            }
        }
    }

    // 3. Exposure, contrast, saturation, ACES-lite tone map, gamma 2.2
    let mut rgba = Vec::with_capacity(wi * hi * 4);
    let exp = cfg.exposure.clamp(0.2, 4.0);
    let con = cfg.contrast.clamp(0.5, 2.0);
    let sat = cfg.saturation.clamp(0.0, 2.0);
    for (i, c) in buf.iter().enumerate() {
        let mut r = c[0] * exp;
        let mut g = c[1] * exp;
        let mut b = c[2] * exp;
        // ACES-lite filmic curve
        r = r / (r + 1.0);
        g = g / (g + 1.0);
        b = b / (b + 1.0);
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        r = ((lum + (r - lum) * sat - 0.5) * con + 0.5).clamp(0.0, 1.0).powf(1.0 / 2.2);
        g = ((lum + (g - lum) * sat - 0.5) * con + 0.5).clamp(0.0, 1.0).powf(1.0 / 2.2);
        b = ((lum + (b - lum) * sat - 0.5) * con + 0.5).clamp(0.0, 1.0).powf(1.0 / 2.2);
        let a = alpha.get(i).copied().unwrap_or(1.0).clamp(0.0, 1.0);
        rgba.push((r * 255.0) as u8);
        rgba.push((g * 255.0) as u8);
        rgba.push((b * 255.0) as u8);
        rgba.push((a * 255.0) as u8);
    }
    encode_png_rgba(w, h, &rgba)
}

/// v5.3.0: Renders technical AOV passes from the BVH scene:
/// `0 = Depth`, `1 = World Normal`, `2 = AO / Facing Mask`.
pub fn render_aov_png(objs: &[PtObject], cam: &PtCamera, w: u32, h: u32, pass: i32) -> Vec<u8> {
    let w = w.clamp(64, 1024);
    let h = h.clamp(64, 1024);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let ndc_x = ((x as f32 + 0.5) / w as f32) * 2.0 - 1.0;
            let ndc_y = 1.0 - ((y as f32 + 0.5) / h as f32) * 2.0;
            let dir = (cam.fwd
                + cam.right * (ndc_x * cam.tan_half_fov * cam.aspect)
                + cam.up * (ndc_y * cam.tan_half_fov))
                .normalized();
            let ray = Ray::new(cam.eye, dir);
            let idx = ((y * w + x) * 4) as usize;
            if let Some(hit) = trace_scene(objs, ray) {
                match pass {
                    0 => {
                        // Linear normalized Depth (closer = brighter)
                        let d = (1.0 - (hit.t / 24.0)).clamp(0.0, 1.0);
                        let v = (d * 255.0) as u8;
                        rgba[idx] = v;
                        rgba[idx + 1] = v;
                        rgba[idx + 2] = v;
                    }
                    1 => {
                        // World-space Normal RGB
                        let n = hit.nrm.normalized_or(Vec3::Y);
                        rgba[idx] = ((n.x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
                        rgba[idx + 1] = ((n.y * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
                        rgba[idx + 2] = ((n.z * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
                    }
                    _ => {
                        // Fast facing + grazing AO mask
                        let facing = hit.nrm.dot(-dir).clamp(0.0, 1.0);
                        let sky_bias = (hit.nrm.y * 0.5 + 0.5).clamp(0.0, 1.0);
                        let ao = (0.35 + 0.45 * facing + 0.20 * sky_bias).clamp(0.0, 1.0);
                        let v = (ao * 255.0) as u8;
                        rgba[idx] = v;
                        rgba[idx + 1] = v;
                        rgba[idx + 2] = v;
                    }
                }
                rgba[idx + 3] = 255;
            } else {
                // Clean dark background for missed rays
                rgba[idx] = 16;
                rgba[idx + 1] = 18;
                rgba[idx + 2] = 22;
                rgba[idx + 3] = 255;
            }
        }
    }
    encode_png_rgba(w, h, &rgba)
}

/// Sends a `.glb`/`.brs` payload to the optional Blender Desktop Bridge over LAN Wi-Fi
/// (`http://host:port/sync`) using pure `std::net::TcpStream` (no HTTP crate).
pub fn bridge_send_scene(addr: &str, path: &str, filename: &str, payload: &[u8]) -> Result<String, String> {
    let host_port = addr.trim().trim_start_matches("http://").trim_start_matches("https://");
    let host_port = host_port.split('/').next().unwrap_or(host_port);
    if host_port.is_empty() {
        return Err("Enter Desktop Bridge host:port (e.g. 192.168.1.50:8765)".to_string());
    }
    let sock_addr = host_port
        .parse()
        .map_err(|_| format!("Invalid IP:port '{host_port}'"))?;
    let mut stream = TcpStream::connect_timeout(&sock_addr, Duration::from_secs(3))
        .map_err(|e| format!("Bridge unreachable ({host_port}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_port}\r\nX-Filename: {filename}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(req.as_bytes()).map_err(|e| format!("Bridge write error: {e}"))?;
    stream.write_all(payload).map_err(|e| format!("Bridge payload error: {e}"))?;
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    let first = resp.lines().next().unwrap_or("No response");
    Ok(format!("Bridge {host_port}: {first}"))
}
