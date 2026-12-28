//! Pure-Rust Lights (Sun/Point/Spot/Area), Procedural Sky & Radiance .hdr IBL loader,
//! and Post-Processing configuration.

use crate::math::Vec3;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LightKind {
    Directional = 0, // Sun
    Point = 1,
    Spot = 2,
    Area = 3, // Area-Lite
}

impl LightKind {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Point,
            2 => Self::Spot,
            3 => Self::Area,
            _ => Self::Directional,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Directional => "Sun",
            Self::Point => "PointLight",
            Self::Spot => "SpotLight",
            Self::Area => "AreaLight",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LightData {
    pub kind: LightKind,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub spot_angle_deg: f32,
    pub area_size: f32,
    pub cast_shadows: bool,
}

impl LightData {
    pub fn new(kind: LightKind) -> Self {
        match kind {
            LightKind::Directional => Self {
                kind,
                color: [1.0, 0.96, 0.90],
                intensity: 1.8,
                range: 40.0,
                spot_angle_deg: 45.0,
                area_size: 1.0,
                cast_shadows: true,
            },
            LightKind::Point => Self {
                kind,
                color: [1.0, 0.90, 0.78],
                intensity: 8.0,
                range: 14.0,
                spot_angle_deg: 60.0,
                area_size: 0.5,
                cast_shadows: false,
            },
            LightKind::Spot => Self {
                kind,
                color: [0.92, 0.95, 1.0],
                intensity: 14.0,
                range: 18.0,
                spot_angle_deg: 36.0,
                area_size: 0.5,
                cast_shadows: true,
            },
            LightKind::Area => Self {
                kind,
                color: [0.90, 0.95, 1.0],
                intensity: 6.0,
                range: 16.0,
                spot_angle_deg: 75.0,
                area_size: 2.2,
                cast_shadows: false,
            },
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EnvMode {
    StudioGradient = 0,
    ProceduralSky = 1,
    Hdri = 2,
    Transparent = 3,
}

impl EnvMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::ProceduralSky,
            2 => Self::Hdri,
            3 => Self::Transparent,
            _ => Self::StudioGradient,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ToneMapMode {
    None = 0,
    Aces = 1,
    AgxLite = 2,
}

impl ToneMapMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Aces,
            2 => Self::AgxLite,
            _ => Self::None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SkySettings {
    pub sun_elevation_deg: f32,
    pub sun_azimuth_deg: f32,
    pub turbidity: f32,
    pub exposure: f32,
}

impl Default for SkySettings {
    fn default() -> Self {
        Self {
            sun_elevation_deg: 34.0,
            sun_azimuth_deg: 42.0,
            turbidity: 2.4,
            exposure: 1.0,
        }
    }
}

impl SkySettings {
    pub fn sun_direction(&self) -> Vec3 {
        let el = self.sun_elevation_deg.clamp(-10.0, 89.0).to_radians();
        let az = self.sun_azimuth_deg.to_radians();
        Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalized()
    }
}

#[derive(Clone, Debug)]
pub struct PostProcessSettings {
    pub shadow_enabled: bool,
    pub shadow_res: u32,
    pub shadow_catcher: bool,
    pub tone_map: ToneMapMode,
    pub exposure: f32,
    pub bloom_enabled: bool,
    pub bloom_strength: f32,
    pub ssao_enabled: bool,
    pub ssao_strength: f32,
    pub vignette_strength: f32,
    pub fxaa_enabled: bool,
    pub color_balance: [f32; 3],
}

impl Default for PostProcessSettings {
    fn default() -> Self {
        Self {
            shadow_enabled: true,
            shadow_res: 1024,
            shadow_catcher: false,
            tone_map: ToneMapMode::Aces,
            exposure: 1.05,
            bloom_enabled: false,
            bloom_strength: 0.35,
            ssao_enabled: false,
            ssao_strength: 0.45,
            vignette_strength: 0.22,
            fxaa_enabled: true,
            color_balance: [1.0, 1.0, 1.0],
        }
    }
}

/// Decoded Radiance `.hdr` image stored as linear f32 RGB.
#[derive(Clone, Debug)]
pub struct HdrImage {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<[f32; 3]>,
}

/// Processed IBL data ready for GLES 3.0 upload (tone-mapped env RGBA8 + hemisphere irradiance).
#[derive(Clone, Debug)]
pub struct HdrEnvData {
    pub width: u32,
    pub height: u32,
    pub env_rgba: Vec<u8>,
    pub sky_irradiance: [f32; 3],
    pub ground_irradiance: [f32; 3],
    pub dominant_dir: Vec3,
    pub revision: u64,
}

#[derive(Clone, Debug)]
pub struct EnvState {
    pub env_mode: EnvMode,
    pub sky: SkySettings,
    pub pp: PostProcessSettings,
    pub hdr_env: Option<HdrEnvData>,
}

impl Default for EnvState {
    fn default() -> Self {
        Self {
            env_mode: EnvMode::StudioGradient,
            sky: SkySettings::default(),
            pp: PostProcessSettings::default(),
            hdr_env: None,
        }
    }
}

/// Pure-Rust Radiance RGBE (`.hdr`) decoder supporting both flat and adaptive RLE scanlines.
pub fn decode_radiance_hdr(bytes: &[u8]) -> Result<HdrImage, String> {
    if bytes.len() < 16 {
        return Err("HDR file is too small".to_string());
    }
    let mut pos = 0usize;
    let mut is_rgbe = false;
    // Parse header lines until empty line
    loop {
        let start = pos;
        while pos < bytes.len() && bytes[pos] != b'\n' {
            pos += 1;
        }
        if pos >= bytes.len() {
            return Err("Unexpected EOF in HDR header".to_string());
        }
        let line = std::str::from_utf8(&bytes[start..pos])
            .unwrap_or("")
            .trim_end_matches('\r');
        pos += 1;
        if line.is_empty() {
            break;
        }
        if line.starts_with("#?RADIANCE") || line.starts_with("#?RGBE") {
            is_rgbe = true;
        }
    }
    if !is_rgbe {
        return Err("Not a valid Radiance RGBE (.hdr) header".to_string());
    }
    // Resolution line, e.g. "-Y 512 +X 1024"
    let rstart = pos;
    while pos < bytes.len() && bytes[pos] != b'\n' {
        pos += 1;
    }
    if pos >= bytes.len() {
        return Err("Missing HDR resolution line".to_string());
    }
    let res_line = std::str::from_utf8(&bytes[rstart..pos])
        .map_err(|_| "Invalid HDR resolution UTF-8")?
        .trim_end_matches('\r');
    pos += 1;
    let parts: Vec<&str> = res_line.split_whitespace().collect();
    if parts.len() != 4 {
        return Err("Unsupported HDR resolution string".to_string());
    }
    let height: u32 = parts[1].parse().map_err(|_| "Invalid HDR height")?;
    let width: u32 = parts[3].parse().map_err(|_| "Invalid HDR width")?;
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err("HDR dimensions out of supported range (max 4096)".to_string());
    }

    let w = width as usize;
    let h = height as usize;
    let mut rgb = vec![[0.0f32; 3]; w * h];
    let mut scanline = vec![[0u8; 4]; w];

    for y in 0..h {
        if pos + 4 > bytes.len() {
            return Err("Truncated HDR scanline".to_string());
        }
        let b0 = bytes[pos];
        let b1 = bytes[pos + 1];
        let b2 = bytes[pos + 2];
        let b3 = bytes[pos + 3];
        let use_new_rle = b0 == 2 && b1 == 2 && (b2 & 0x80) == 0 && w >= 8 && w <= 0x7fff;
        if use_new_rle {
            let sw = ((b2 as usize) << 8) | (b3 as usize);
            if sw != w {
                return Err("HDR RLE scanline width mismatch".to_string());
            }
            pos += 4;
            for ch in 0..4 {
                let mut x = 0usize;
                while x < w {
                    if pos >= bytes.len() {
                        return Err("Truncated HDR RLE data".to_string());
                    }
                    let count = bytes[pos] as usize;
                    pos += 1;
                    if count > 128 {
                        let run = count - 128;
                        if pos >= bytes.len() || x + run > w {
                            return Err("Corrupt HDR RLE run".to_string());
                        }
                        let val = bytes[pos];
                        pos += 1;
                        for _ in 0..run {
                            scanline[x][ch] = val;
                            x += 1;
                        }
                    } else {
                        if count == 0 || pos + count > bytes.len() || x + count > w {
                            return Err("Corrupt HDR RLE literal".to_string());
                        }
                        for _ in 0..count {
                            scanline[x][ch] = bytes[pos];
                            pos += 1;
                            x += 1;
                        }
                    }
                }
            }
        } else {
            // Uncompressed RGBE scanline
            for x in 0..w {
                if pos + 4 > bytes.len() {
                    return Err("Truncated raw HDR scanline".to_string());
                }
                scanline[x] = [bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]];
                pos += 4;
            }
        }

        let row_off = y * w;
        for x in 0..w {
            let p = scanline[x];
            if p[3] == 0 {
                rgb[row_off + x] = [0.0, 0.0, 0.0];
            } else {
                let f = (2.0f32).powi(p[3] as i32 - 136);
                rgb[row_off + x] = [
                    (p[0] as f32 + 0.5) * f,
                    (p[1] as f32 + 0.5) * f,
                    (p[2] as f32 + 0.5) * f,
                ];
            }
        }
    }

    Ok(HdrImage { width, height, rgb })
}

/// Computes hemisphere irradiance + dominant sun direction + compact 8-bit env map for mobile GLES3.
pub fn build_hdr_env(hdr: &HdrImage, revision: u64) -> HdrEnvData {
    let target_w = hdr.width.min(512).max(1);
    let target_h = hdr.height.min(256).max(1);
    let mut env_rgba = vec![0u8; (target_w * target_h * 4) as usize];

    let mut sky_acc = [0.0f32; 3];
    let mut gnd_acc = [0.0f32; 3];
    let mut sky_w = 0.0f32;
    let mut gnd_w = 0.0f32;
    let mut max_lum = 0.0f32;
    let mut dom_dir = Vec3::new(0.5, 0.8, 0.4).normalized();

    for y in 0..target_h {
        let v = (y as f32 + 0.5) / target_h as f32;
        let theta = v * std::f32::consts::PI; // 0 = zenith (+Y)
        let sin_t = theta.sin().max(0.01);
        let cos_t = theta.cos();
        let sy = ((y as u64 * hdr.height as u64) / target_h as u64) as usize;
        for x in 0..target_w {
            let u = (x as f32 + 0.5) / target_w as f32;
            let phi = (u - 0.5) * std::f32::consts::TAU;
            let sx = ((x as u64 * hdr.width as u64) / target_w as u64) as usize;
            let c = hdr.rgb[sy * hdr.width as usize + sx];
            let r = c[0].max(0.0).min(12.0);
            let g = c[1].max(0.0).min(12.0);
            let b = c[2].max(0.0).min(12.0);
            let lum = r * 0.2126 + g * 0.7152 + b * 0.0722;
            if lum > max_lum {
                max_lum = lum;
                dom_dir = Vec3::new(sin_t * phi.sin(), cos_t, sin_t * phi.cos()).normalized();
            }
            if cos_t >= 0.0 {
                sky_acc[0] += r * sin_t;
                sky_acc[1] += g * sin_t;
                sky_acc[2] += b * sin_t;
                sky_w += sin_t;
            } else {
                gnd_acc[0] += r * sin_t;
                gnd_acc[1] += g * sin_t;
                gnd_acc[2] += b * sin_t;
                gnd_w += sin_t;
            }
            // Soft Reinhard compression into RGBA8 for mobile GPU sampling
            let di = ((y * target_w + x) * 4) as usize;
            env_rgba[di] = ((r / (1.0 + r)).sqrt().clamp(0.0, 1.0) * 255.0) as u8;
            env_rgba[di + 1] = ((g / (1.0 + g)).sqrt().clamp(0.0, 1.0) * 255.0) as u8;
            env_rgba[di + 2] = ((b / (1.0 + b)).sqrt().clamp(0.0, 1.0) * 255.0) as u8;
            env_rgba[di + 3] = 255;
        }
    }

    let sky_irradiance = if sky_w > 0.0 {
        [sky_acc[0] / sky_w, sky_acc[1] / sky_w, sky_acc[2] / sky_w]
    } else {
        [0.45, 0.50, 0.60]
    };
    let ground_irradiance = if gnd_w > 0.0 {
        [gnd_acc[0] / gnd_w, gnd_acc[1] / gnd_w, gnd_acc[2] / gnd_w]
    } else {
        [0.18, 0.17, 0.16]
    };

    HdrEnvData {
        width: target_w,
        height: target_h,
        env_rgba,
        sky_irradiance,
        ground_irradiance,
        dominant_dir: dom_dir,
        revision,
    }
}
