//! Native `.brs` project file format (pure Rust, zero external crates).
//! Header (16 bytes):
//!   0..4   b"BRS1" magic
//!   4..6   u16 version (1)
//!   6..8   u16 flags (bit 0 = LZ77 compressed)
//!   8..12  u32 uncompressed payload length
//!   12..16 u32 FNV-1a 32-bit checksum of uncompressed payload

use crate::camera::UpAxis;
use crate::engine::{Engine, LightPreset, SnapSettings};
use crate::math::{Vec2, Vec3};
use crate::mesh::{Mesh, Vertex};
use crate::scene::{
    AxisConstraint, Collection, Material, SceneObject, ShadingMode, ToolMode, Transform,
    TransformSpace, COLLECTION_PALETTE,
};
use std::collections::HashMap;
use std::sync::Arc;

const MAGIC: &[u8; 4] = b"BRS1";
const FORMAT_VERSION: u16 = 7;
const FLAG_COMPRESSED: u16 = 1;
const MAX_UNCOMPRESSED_BYTES: usize = 128 * 1024 * 1024;
const MAX_LZ_DIST: usize = 32767;
const MIN_LZ_MATCH: usize = 4;
const MAX_LZ_MATCH: usize = 131;

pub fn fnv1a_32(data: &[u8]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for &b in data {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Fast zero-dependency LZ77 compressor.
/// Token 0..=127 => literal run of (token + 1) bytes.
/// Token 128..=255 => match of ((token & 0x7F) + 4) bytes followed by u16 LE distance.
pub fn lz_compress(src: &[u8]) -> Vec<u8> {
    if src.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(src.len() / 2 + 16);
    let mut table = vec![u32::MAX; 4096];
    let mut lit_start = 0usize;
    let mut i = 0usize;

    let hash4 = |p: usize| -> usize {
        let v = u32::from_le_bytes([src[p], src[p + 1], src[p + 2], src[p + 3]]);
        ((v.wrapping_mul(2654435761)) >> 20) as usize & 0x0FFF
    };

    let flush_literals = |out: &mut Vec<u8>, start: usize, end: usize| {
        let mut p = start;
        while p < end {
            let chunk = (end - p).min(128);
            out.push((chunk - 1) as u8);
            out.extend_from_slice(&src[p..p + chunk]);
            p += chunk;
        }
    };

    while i + MIN_LZ_MATCH <= src.len() {
        let h = hash4(i);
        let cand = table[h];
        table[h] = i as u32;

        if cand != u32::MAX {
            let cp = cand as usize;
            let dist = i - cp;
            if dist > 0 && dist <= MAX_LZ_DIST && src[cp..cp + 4] == src[i..i + 4] {
                let mut mlen = 4usize;
                let limit = (src.len() - i).min(MAX_LZ_MATCH);
                while mlen < limit && src[cp + mlen] == src[i + mlen] {
                    mlen += 1;
                }
                flush_literals(&mut out, lit_start, i);
                out.push(0x80 | ((mlen - MIN_LZ_MATCH) as u8));
                out.extend_from_slice(&(dist as u16).to_le_bytes());

                // Insert skipped positions into hash table for better ratio on repeating floats
                let next_i = i + mlen;
                let mut k = i + 1;
                while k < next_i && k + MIN_LZ_MATCH <= src.len() && k - i < 8 {
                    table[hash4(k)] = k as u32;
                    k += 1;
                }
                i = next_i;
                lit_start = i;
                continue;
            }
        }
        i += 1;
    }

    flush_literals(&mut out, lit_start, src.len());
    out
}

pub fn lz_decompress(src: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    if expected_len > MAX_UNCOMPRESSED_BYTES {
        return Err("BRS payload exceeds maximum supported size (128 MB)".to_string());
    }
    let mut out = Vec::with_capacity(expected_len);
    let mut i = 0usize;
    while i < src.len() {
        let token = src[i];
        i += 1;
        if token < 128 {
            let count = token as usize + 1;
            if i + count > src.len() || out.len() + count > expected_len {
                return Err("Corrupt BRS literal block".to_string());
            }
            out.extend_from_slice(&src[i..i + count]);
            i += count;
        } else {
            let mlen = (token & 0x7F) as usize + MIN_LZ_MATCH;
            if i + 2 > src.len() {
                return Err("Truncated BRS match distance".to_string());
            }
            let dist = u16::from_le_bytes([src[i], src[i + 1]]) as usize;
            i += 2;
            if dist == 0 || dist > out.len() || out.len() + mlen > expected_len {
                return Err("Corrupt BRS match back-reference".to_string());
            }
            for _ in 0..mlen {
                let b = out[out.len() - dist];
                out.push(b);
            }
        }
    }
    if out.len() != expected_len {
        return Err(format!(
            "BRS decompressed size mismatch: got {} expected {expected_len}",
            out.len()
        ));
    }
    Ok(out)
}

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self { buf: Vec::with_capacity(4096) }
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }
    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn vec3(&mut self, v: Vec3) {
        self.f32(v.x);
        self.f32(v.y);
        self.f32(v.z);
    }
    fn str(&mut self, s: &str) {
        let b = s.as_bytes();
        self.u32(b.len() as u32);
        self.buf.extend_from_slice(b);
    }
}

fn write_pbr_fields(w: &mut Writer, m: &Material) {
    w.f32(m.emission[0]);
    w.f32(m.emission[1]);
    w.f32(m.emission[2]);
    w.f32(m.emission_strength);
    w.f32(m.ao_strength);
    w.f32(m.normal_strength);
    w.f32(m.alpha);
    w.u8(m.alpha_mode as u8);
    w.f32(m.alpha_cutoff);
    w.u8(m.proc_kind as u8);
    w.f32(m.proc_scale);
    w.f32(m.proc_color2[0]);
    w.f32(m.proc_color2[1]);
    w.f32(m.proc_color2[2]);
}

fn read_pbr_fields(r: &mut Reader<'_>, m: &mut Material) -> Result<(), String> {
    m.emission = [r.f32()?, r.f32()?, r.f32()?];
    m.emission_strength = r.f32()?.clamp(0.0, 5.0);
    m.ao_strength = r.f32()?.clamp(0.0, 1.0);
    m.normal_strength = r.f32()?.clamp(0.0, 2.0);
    m.alpha = r.f32()?.clamp(0.05, 1.0);
    m.alpha_mode = crate::pbr::AlphaMode::from_i32(r.u8()? as i32);
    m.alpha_cutoff = r.f32()?.clamp(0.01, 0.99);
    m.proc_kind = crate::pbr::ProceduralKind::from_i32(r.u8()? as i32);
    m.proc_scale = r.f32()?.clamp(1.0, 48.0);
    m.proc_color2 = [r.f32()?, r.f32()?, r.f32()?];
    Ok(())
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "BRS read overflow".to_string())?;
        if end > self.data.len() {
            return Err("Unexpected end of BRS project file".to_string());
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn bool(&mut self) -> Result<bool, String> {
        Ok(self.u8()? != 0)
    }
    fn u32(&mut self) -> Result<u32, String> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn i32(&mut self) -> Result<i32, String> {
        let s = self.take(4)?;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn f32(&mut self) -> Result<f32, String> {
        let s = self.take(4)?;
        Ok(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn vec3(&mut self) -> Result<Vec3, String> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }
    fn str(&mut self) -> Result<String, String> {
        let len = self.u32()? as usize;
        if len > 1024 * 1024 {
            return Err("BRS string too long".to_string());
        }
        let s = self.take(len)?;
        String::from_utf8(s.to_vec()).map_err(|_| "Invalid UTF-8 string in BRS file".to_string())
    }
}

/// Serializes the full engine state (settings, camera, collections, deduplicated Arc<Mesh> table, hierarchy, selection).
pub fn save_project(engine: &Engine) -> Vec<u8> {
    let mut w = Writer::new();

    // 1. Engine & viewport settings
    w.u8(engine.camera.up_axis as u8);
    w.u8(engine.shading as u8);
    w.u8(engine.tool as u8);
    w.u8(engine.axis as u8);
    w.u8(engine.light_preset as u8);
    w.bool(engine.show_grid);
    w.u8(engine.transform_space as u8);
    w.bool(engine.snap.enabled);
    w.f32(engine.snap.move_step);
    w.f32(engine.snap.rot_deg);
    w.f32(engine.snap.scale_step);
    w.vec3(engine.cursor_pos);

    // 2. Camera state
    w.vec3(engine.camera.target);
    w.f32(engine.camera.yaw);
    w.f32(engine.camera.pitch);
    w.f32(engine.camera.distance);
    w.f32(engine.camera.fovy_deg);
    w.bool(engine.camera.ortho);

    // 3. Collections
    w.u32(engine.scene.next_collection_id);
    w.u32(engine.scene.collections.len() as u32);
    for c in &engine.scene.collections {
        w.u32(c.id);
        w.str(&c.name);
        w.bool(c.visible);
        w.bool(c.locked);
        w.f32(c.color[0]);
        w.f32(c.color[1]);
        w.f32(c.color[2]);
    }

    // 4. Deduplicated Mesh table (preserves instanced Arc<Mesh> sharing!)
    let mut ptr_to_idx: HashMap<usize, u32> = HashMap::new();
    let mut unique_meshes: Vec<&Arc<Mesh>> = Vec::new();
    let mut obj_mesh_indices: Vec<u32> = Vec::with_capacity(engine.scene.objects.len());
    let mut obj_base_indices: Vec<i32> = Vec::with_capacity(engine.scene.objects.len());

    fn intern_mesh<'a>(
        m: &'a Arc<Mesh>,
        ptr_to_idx: &mut HashMap<usize, u32>,
        unique_meshes: &mut Vec<&'a Arc<Mesh>>,
    ) -> u32 {
        let key = Arc::as_ptr(m) as usize;
        *ptr_to_idx.entry(key).or_insert_with(|| {
            let id = unique_meshes.len() as u32;
            unique_meshes.push(m);
            id
        })
    }

    for obj in &engine.scene.objects {
        obj_mesh_indices.push(intern_mesh(&obj.mesh, &mut ptr_to_idx, &mut unique_meshes));
        obj_base_indices.push(match obj.base_mesh.as_ref() {
            Some(bm) => intern_mesh(bm, &mut ptr_to_idx, &mut unique_meshes) as i32,
            None => -1,
        });
    }

    w.u32(unique_meshes.len() as u32);
    for m in unique_meshes {
        w.bool(m.smooth_shaded);
        w.u32(m.vertices.len() as u32);
        for v in &m.vertices {
            w.f32(v.pos[0]);
            w.f32(v.pos[1]);
            w.f32(v.pos[2]);
            w.f32(v.normal[0]);
            w.f32(v.normal[1]);
            w.f32(v.normal[2]);
            w.f32(v.uv[0]);
            w.f32(v.uv[1]);
        }
        w.u32(m.indices.len() as u32);
        for &ix in &m.indices {
            w.u32(ix);
        }
    }

    // 5. Objects
    w.u32(engine.scene.next_id);
    w.u32(engine.scene.objects.len() as u32);
    for ((obj, &mesh_idx), &base_idx) in engine
        .scene
        .objects
        .iter()
        .zip(obj_mesh_indices.iter())
        .zip(obj_base_indices.iter())
    {
        w.u32(obj.id);
        w.str(&obj.name);
        w.u32(mesh_idx);
        w.vec3(obj.transform.position);
        w.vec3(obj.transform.rotation);
        w.vec3(obj.transform.scale);
        w.f32(obj.material.base_color[0]);
        w.f32(obj.material.base_color[1]);
        w.f32(obj.material.base_color[2]);
        w.f32(obj.material.metallic);
        w.f32(obj.material.roughness);
        w.bool(obj.visible);
        w.bool(obj.locked);
        w.i32(obj.parent_id.map(|p| p as i32).unwrap_or(-1));
        w.u32(obj.collection_id);
        if let Some(ref c) = obj.curve {
            w.bool(true);
            w.u8(c.curve_type as u8);
            w.bool(c.closed);
            w.f32(c.bevel_radius);
            w.u32(c.bevel_segments as u32);
            w.u32(c.resolution as u32);
            w.u32(c.points.len() as u32);
            for &p in &c.points {
                w.vec3(p);
            }
        } else {
            w.bool(false);
        }
        // v3: base_mesh + non-destructive modifier stack
        w.i32(base_idx);
        w.u32(obj.modifiers.len() as u32);
        for m in &obj.modifiers {
            w.u32(m.id);
            w.u8(m.kind as u8);
            w.bool(m.enabled);
            w.f32(m.param1);
            w.f32(m.param2);
            w.i32(m.count);
            w.i32(m.sub_mode);
            w.u8(m.flags);
        }
        // v4: UV seams, UV channels, vertex colors, and paint texture
        w.u32(obj.uv_seams.len() as u32);
        for &(a, b) in &obj.uv_seams {
            w.u32(a);
            w.u32(b);
        }
        w.u32(obj.active_uv as u32);
        w.u32(obj.uv_maps.len() as u32);
        for ch in &obj.uv_maps {
            w.str(&ch.name);
            w.u32(ch.uvs.len() as u32);
            for uv in &ch.uvs {
                w.f32(uv[0]);
                w.f32(uv[1]);
            }
        }
        w.u32(obj.vertex_colors.len() as u32);
        for vc in &obj.vertex_colors {
            w.f32(vc[0]);
            w.f32(vc[1]);
            w.f32(vc[2]);
        }
        if let Some(ref tex) = obj.paint_tex {
            w.bool(true);
            w.u32(tex.width);
            w.u32(tex.height);
            w.u32(tex.pixels.len() as u32);
            w.buf.extend_from_slice(&tex.pixels);
        } else {
            w.bool(false);
        }
        // v5: extended PBR material, slots, face assignments, shader preset, light
        write_pbr_fields(&mut w, &obj.material);
        w.u8(obj.shader_preset);
        w.u32(obj.active_mat_slot as u32);
        w.u32(obj.material_slots.len() as u32);
        for slot in &obj.material_slots {
            w.str(&slot.name);
            w.f32(slot.mat.base_color[0]);
            w.f32(slot.mat.base_color[1]);
            w.f32(slot.mat.base_color[2]);
            w.f32(slot.mat.metallic);
            w.f32(slot.mat.roughness);
            write_pbr_fields(&mut w, &slot.mat);
            w.u8(slot.shader_preset);
        }
        w.u32(obj.face_materials.len() as u32);
        for &fm in &obj.face_materials {
            w.u16(fm);
        }
        if let Some(ref l) = obj.light {
            w.bool(true);
            w.u8(l.kind as u8);
            w.f32(l.color[0]);
            w.f32(l.color[1]);
            w.f32(l.color[2]);
            w.f32(l.intensity);
            w.f32(l.range);
            w.f32(l.spot_angle_deg);
            w.f32(l.area_size);
            w.bool(l.cast_shadows);
        } else {
            w.bool(false);
        }
    }

    // 6. Selection
    w.i32(engine.scene.active_id.map(|a| a as i32).unwrap_or(-1));
    w.u32(engine.scene.selected_ids.len() as u32);
    for &id in &engine.scene.selected_ids {
        w.u32(id);
    }

    // 7. v5 Scene Environment & Post-Processing
    w.u8(engine.env.env_mode as u8);
    w.f32(engine.env.sky.sun_elevation_deg);
    w.f32(engine.env.sky.sun_azimuth_deg);
    w.f32(engine.env.sky.turbidity);
    w.f32(engine.env.sky.exposure);
    let pp = &engine.env.pp;
    w.bool(pp.shadow_enabled);
    w.u32(pp.shadow_res);
    w.bool(pp.shadow_catcher);
    w.u8(pp.tone_map as u8);
    w.f32(pp.exposure);
    w.bool(pp.bloom_enabled);
    w.f32(pp.bloom_strength);
    w.bool(pp.ssao_enabled);
    w.f32(pp.ssao_strength);
    w.f32(pp.vignette_strength);
    w.bool(pp.fxaa_enabled);
    w.f32(pp.color_balance[0]);
    w.f32(pp.color_balance[1]);
    w.f32(pp.color_balance[2]);

    // 8. v6 Rigging (Armatures, Skins, Cameras) & Animation
    let rig_bytes = engine.rig.to_bytes();
    w.u32(rig_bytes.len() as u32);
    w.buf.extend_from_slice(&rig_bytes);

    // 9. v7 Compositor & Simulation Settings
    w.f32(engine.sim.gravity);
    w.f32(engine.compositor.exposure);
    w.f32(engine.compositor.contrast);
    w.f32(engine.compositor.saturation);
    w.f32(engine.compositor.bloom);
    w.f32(engine.compositor.denoise);

    let raw = w.buf;
    let checksum = fnv1a_32(&raw);
    let compressed = lz_compress(&raw);
    let (flags, body) = if compressed.len() < raw.len() {
        (FLAG_COMPRESSED, compressed)
    } else {
        (0u16, raw.clone())
    };

    let mut file = Vec::with_capacity(16 + body.len());
    file.extend_from_slice(MAGIC);
    file.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    file.extend_from_slice(&flags.to_le_bytes());
    file.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    file.extend_from_slice(&checksum.to_le_bytes());
    file.extend_from_slice(&body);
    file
}

pub fn load_project(engine: &mut Engine, bytes: &[u8]) -> Result<String, String> {
    if bytes.len() < 16 {
        return Err("File is too small to be a valid .brs project".to_string());
    }
    if &bytes[0..4] != MAGIC {
        return Err("Invalid .brs file header".to_string());
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if !(1..=FORMAT_VERSION).contains(&version) {
        return Err(format!("Unsupported .brs version: {version}"));
    }
    let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
    let raw_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let expected_crc = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);

    let body = &bytes[16..];
    let payload = if (flags & FLAG_COMPRESSED) != 0 {
        lz_decompress(body, raw_len)?
    } else {
        if body.len() != raw_len {
            return Err("BRS raw payload length mismatch".to_string());
        }
        body.to_vec()
    };

    if fnv1a_32(&payload) != expected_crc {
        return Err("BRS project checksum failed (file may be corrupted)".to_string());
    }

    let mut r = Reader::new(&payload);

    // 1. Settings
    let up_axis = UpAxis::from_i32(r.u8()? as i32);
    let shading = ShadingMode::from_i32(r.u8()? as i32);
    let tool = ToolMode::from_i32(r.u8()? as i32);
    let axis = AxisConstraint::from_i32(r.u8()? as i32);
    let light_preset = LightPreset::from_i32(r.u8()? as i32);
    let show_grid = r.bool()?;
    let transform_space = TransformSpace::from_i32(r.u8()? as i32);
    let snap = SnapSettings {
        enabled: r.bool()?,
        move_step: r.f32()?.clamp(0.01, 100.0),
        rot_deg: r.f32()?.clamp(1.0, 180.0),
        scale_step: r.f32()?.clamp(0.01, 10.0),
    };
    let cursor_pos = r.vec3()?;

    // 2. Camera
    let cam_target = r.vec3()?;
    let cam_yaw = r.f32()?;
    let cam_pitch = r.f32()?;
    let cam_dist = r.f32()?.clamp(0.4, 150.0);
    let cam_fovy = r.f32()?.clamp(10.0, 120.0);
    let cam_ortho = r.bool()?;

    // 3. Collections
    let mut next_col_id = r.u32()?.max(2);
    let col_count = r.u32()? as usize;
    if col_count > 10_000 {
        return Err("BRS contains too many collections".to_string());
    }
    let mut collections = Vec::with_capacity(col_count.max(1));
    for _ in 0..col_count {
        let id = r.u32()?;
        let name = r.str()?;
        let visible = r.bool()?;
        let locked = r.bool()?;
        let color = [r.f32()?, r.f32()?, r.f32()?];
        collections.push(Collection {
            id,
            name,
            visible,
            locked,
            color,
        });
        next_col_id = next_col_id.max(id.saturating_add(1));
    }
    if collections.is_empty() {
        collections.push(Collection {
            id: 1,
            name: "Collection".to_string(),
            visible: true,
            locked: false,
            color: COLLECTION_PALETTE[0],
        });
    }

    // 4. Mesh table
    let mesh_count = r.u32()? as usize;
    if mesh_count > 50_000 {
        return Err("BRS contains too many meshes".to_string());
    }
    let mut meshes: Vec<Arc<Mesh>> = Vec::with_capacity(mesh_count);
    for _ in 0..mesh_count {
        let smooth = r.bool()?;
        let v_count = r.u32()? as usize;
        if v_count > 2_000_000 {
            return Err("BRS mesh vertex count exceeds limit".to_string());
        }
        let mut verts = Vec::with_capacity(v_count);
        for _ in 0..v_count {
            let p = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let n = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let uv = Vec2::new(r.f32()?, r.f32()?);
            verts.push(Vertex::new(p, n, uv));
        }
        let i_count = r.u32()? as usize;
        if i_count > 6_000_000 {
            return Err("BRS mesh index count exceeds limit".to_string());
        }
        let mut indices = Vec::with_capacity(i_count);
        for _ in 0..i_count {
            let ix = r.u32()?;
            if (ix as usize) >= v_count {
                return Err("BRS mesh index out of range".to_string());
            }
            indices.push(ix);
        }
        meshes.push(Arc::new(Mesh::new(verts, indices, smooth)));
    }

    // 5. Objects
    let mut next_id = r.u32()?.max(1);
    let obj_count = r.u32()? as usize;
    if obj_count > 100_000 {
        return Err("BRS contains too many objects".to_string());
    }
    let mut objects = Vec::with_capacity(obj_count);
    let default_col_id = collections[0].id;
    for _ in 0..obj_count {
        let id = r.u32()?;
        let name = r.str()?;
        let mesh_idx = r.u32()? as usize;
        let mesh = meshes
            .get(mesh_idx)
            .cloned()
            .ok_or_else(|| "BRS object references missing mesh".to_string())?;
        let position = r.vec3()?;
        let rotation = r.vec3()?;
        let scale = r.vec3()?;
        let base_color = [r.f32()?, r.f32()?, r.f32()?];
        let metallic = r.f32()?;
        let roughness = r.f32()?;
        let visible = r.bool()?;
        let locked = r.bool()?;
        let parent_raw = r.i32()?;
        let col_raw = r.u32()?;
        let col_id = if collections.iter().any(|c| c.id == col_raw) {
            col_raw
        } else {
            default_col_id
        };
        let curve = if version >= 2 && r.bool()? {
            let ct = crate::curves_gen::CurveType::from_i32(r.u8()? as i32);
            let closed = r.bool()?;
            let bevel_radius = r.f32()?.clamp(0.02, 2.0);
            let bevel_segments = (r.u32()? as usize).clamp(4, 32);
            let resolution = (r.u32()? as usize).clamp(6, 96);
            let p_count = r.u32()? as usize;
            if p_count > 1024 {
                return Err("BRS curve has too many control points".to_string());
            }
            let mut points = Vec::with_capacity(p_count);
            for _ in 0..p_count {
                points.push(r.vec3()?);
            }
            Some(crate::curves_gen::CurveData {
                curve_type: ct,
                points,
                closed,
                bevel_radius,
                bevel_segments,
                resolution,
            })
        } else {
            None
        };
        let (base_mesh, modifiers) = if version >= 3 {
            let base_raw = r.i32()?;
            let bm = if base_raw >= 0 {
                meshes.get(base_raw as usize).cloned()
            } else {
                None
            };
            let m_count = r.u32()? as usize;
            if m_count > 128 {
                return Err("BRS object has too many modifiers".to_string());
            }
            let mut mods = Vec::with_capacity(m_count);
            for _ in 0..m_count {
                let mid = r.u32()?;
                let kind = crate::modifiers::ModifierKind::from_i32(r.u8()? as i32);
                let enabled = r.bool()?;
                let param1 = r.f32()?;
                let param2 = r.f32()?;
                let count = r.i32()?;
                let sub_mode = r.i32()?;
                let flags = r.u8()?;
                mods.push(crate::modifiers::Modifier {
                    id: mid,
                    kind,
                    enabled,
                    param1,
                    param2,
                    count,
                    sub_mode,
                    flags,
                });
            }
            (bm, mods)
        } else {
            (None, Vec::new())
        };
        let (uv_seams, active_uv, uv_maps, vertex_colors, paint_tex) = if version >= 4 {
            let s_cnt = r.u32()? as usize;
            if s_cnt > 500_000 {
                return Err("BRS UV seam count exceeds limit".to_string());
            }
            let mut seams = std::collections::HashSet::with_capacity(s_cnt);
            for _ in 0..s_cnt {
                seams.insert((r.u32()?, r.u32()?));
            }
            let active_uv = r.u32()? as usize;
            let ch_cnt = r.u32()? as usize;
            if ch_cnt > 32 {
                return Err("BRS UV channel count exceeds limit".to_string());
            }
            let mut maps = Vec::with_capacity(ch_cnt);
            for _ in 0..ch_cnt {
                let cname = r.str()?;
                let u_cnt = r.u32()? as usize;
                if u_cnt > 2_000_000 {
                    return Err("BRS UV count exceeds limit".to_string());
                }
                let mut uvs = Vec::with_capacity(u_cnt);
                for _ in 0..u_cnt {
                    uvs.push([r.f32()?, r.f32()?]);
                }
                maps.push(crate::uv::UvChannel { name: cname, uvs });
            }
            let vc_cnt = r.u32()? as usize;
            if vc_cnt > 2_000_000 {
                return Err("BRS vertex color count exceeds limit".to_string());
            }
            let mut vcs = Vec::with_capacity(vc_cnt);
            for _ in 0..vc_cnt {
                vcs.push([r.f32()?, r.f32()?, r.f32()?]);
            }
            let tex = if r.bool()? {
                let tw = r.u32()?;
                let th = r.u32()?;
                let plen = r.u32()? as usize;
                if tw > 1024 || th > 1024 || plen != (tw as usize) * (th as usize) * 4 {
                    return Err("Invalid BRS paint texture dimensions".to_string());
                }
                let pixels = r.take(plen)?.to_vec();
                Some(crate::paint::PaintTexture {
                    width: tw,
                    height: th,
                    pixels,
                    revision: 1,
                })
            } else {
                None
            };
            (seams, active_uv.min(maps.len().saturating_sub(1)), maps, vcs, tex)
        } else {
            (std::collections::HashSet::new(), 0, Vec::new(), Vec::new(), None)
        };
        let mut mat = Material {
            base_color,
            metallic: metallic.clamp(0.0, 1.0),
            roughness: roughness.clamp(0.05, 1.0),
            ..Material::default()
        };
        let (shader_preset, active_mat_slot, material_slots, face_materials, light) = if version >= 5 {
            read_pbr_fields(&mut r, &mut mat)?;
            let sp = r.u8()?;
            let active_slot = r.u32()? as usize;
            let slot_cnt = r.u32()? as usize;
            if slot_cnt > 64 {
                return Err("BRS material slot count exceeds limit".to_string());
            }
            let mut slots = Vec::with_capacity(slot_cnt);
            for _ in 0..slot_cnt {
                let sname = r.str()?;
                let mut sm = Material {
                    base_color: [r.f32()?, r.f32()?, r.f32()?],
                    metallic: r.f32()?.clamp(0.0, 1.0),
                    roughness: r.f32()?.clamp(0.05, 1.0),
                    ..Material::default()
                };
                read_pbr_fields(&mut r, &mut sm)?;
                let ssp = r.u8()?;
                slots.push(crate::pbr::MaterialSlot {
                    name: sname,
                    mat: sm,
                    shader_preset: ssp,
                });
            }
            let fm_cnt = r.u32()? as usize;
            if fm_cnt > 2_000_000 {
                return Err("BRS face material count exceeds limit".to_string());
            }
            let mut fms = Vec::with_capacity(fm_cnt);
            for _ in 0..fm_cnt {
                fms.push(r.u16()?);
            }
            let light = if r.bool()? {
                let kind = crate::lights_env::LightKind::from_i32(r.u8()? as i32);
                let color = [r.f32()?, r.f32()?, r.f32()?];
                let intensity = r.f32()?.clamp(0.0, 60.0);
                let range = r.f32()?.clamp(1.0, 100.0);
                let spot_angle_deg = r.f32()?.clamp(5.0, 88.0);
                let area_size = r.f32()?.clamp(0.2, 12.0);
                let cast_shadows = r.bool()?;
                Some(crate::lights_env::LightData {
                    kind,
                    color,
                    intensity,
                    range,
                    spot_angle_deg,
                    area_size,
                    cast_shadows,
                })
            } else {
                None
            };
            (sp, active_slot.min(slots.len().saturating_sub(1)), slots, fms, light)
        } else {
            (0u8, 0usize, Vec::new(), Vec::new(), None)
        };
        objects.push(SceneObject {
            id,
            name,
            mesh,
            base_mesh,
            modifiers,
            transform: Transform {
                position,
                rotation,
                scale,
            },
            material: mat,
            visible,
            locked,
            parent_id: if parent_raw >= 0 {
                Some(parent_raw as u32)
            } else {
                None
            },
            collection_id: col_id,
            curve,
            uv_seams,
            uv_maps,
            active_uv,
            vertex_colors,
            paint_tex,
            material_slots,
            active_mat_slot,
            face_materials,
            pbr_tex: None,
            normal_tex: None,
            shader_preset,
            light,
        });
        next_id = next_id.max(id.saturating_add(1));
    }

    // Validate parent references
    let all_ids: std::collections::HashSet<u32> = objects.iter().map(|o| o.id).collect();
    for o in &mut objects {
        if let Some(pid) = o.parent_id {
            if pid == o.id || !all_ids.contains(&pid) {
                o.parent_id = None;
            }
        }
    }

    // 6. Selection
    let active_raw = r.i32()?;
    let sel_count = r.u32()? as usize;
    if sel_count > obj_count + 1 {
        return Err("BRS selection count invalid".to_string());
    }
    let mut selected_ids = Vec::with_capacity(sel_count);
    for _ in 0..sel_count {
        let id = r.u32()?;
        if all_ids.contains(&id) && !selected_ids.contains(&id) {
            selected_ids.push(id);
        }
    }
    let active_id = if active_raw >= 0 && all_ids.contains(&(active_raw as u32)) {
        let aid = active_raw as u32;
        if !selected_ids.contains(&aid) {
            selected_ids.push(aid);
        }
        Some(aid)
    } else {
        selected_ids.last().copied()
    };

    // 7. v5 Scene Environment & Post-Processing
    let loaded_env = if version >= 5 {
        let mut e = crate::lights_env::EnvState::default();
        e.env_mode = crate::lights_env::EnvMode::from_i32(r.u8()? as i32);
        e.sky.sun_elevation_deg = r.f32()?.clamp(-10.0, 89.0);
        e.sky.sun_azimuth_deg = r.f32()?.rem_euclid(360.0);
        e.sky.turbidity = r.f32()?.clamp(1.0, 10.0);
        e.sky.exposure = r.f32()?.clamp(0.2, 4.0);
        e.pp.shadow_enabled = r.bool()?;
        e.pp.shadow_res = r.u32()?.clamp(512, 2048);
        e.pp.shadow_catcher = r.bool()?;
        e.pp.tone_map = crate::lights_env::ToneMapMode::from_i32(r.u8()? as i32);
        e.pp.exposure = r.f32()?.clamp(0.2, 4.0);
        e.pp.bloom_enabled = r.bool()?;
        e.pp.bloom_strength = r.f32()?.clamp(0.0, 1.5);
        e.pp.ssao_enabled = r.bool()?;
        e.pp.ssao_strength = r.f32()?.clamp(0.0, 1.5);
        e.pp.vignette_strength = r.f32()?.clamp(0.0, 1.0);
        e.pp.fxaa_enabled = r.bool()?;
        e.pp.color_balance = [r.f32()?, r.f32()?, r.f32()?];
        e
    } else {
        crate::lights_env::EnvState::default()
    };

    // 8. v6 Rigging & Animation
    let loaded_rig = if version >= 6 {
        let len = r.u32()? as usize;
        let bytes = r.take(len)?;
        crate::rig_state::RigState::from_bytes(bytes)?
    } else {
        crate::rig_state::RigState::default()
    };

    // 9. v7 Compositor & Simulation Settings
    let (loaded_gravity, loaded_comp) = if version >= 7 {
        let grav = r.f32()?.clamp(-40.0, 10.0);
        let comp = crate::render_bridge::CompositorSettings {
            exposure: r.f32()?.clamp(0.2, 4.0),
            contrast: r.f32()?.clamp(0.5, 2.0),
            saturation: r.f32()?.clamp(0.0, 2.0),
            bloom: r.f32()?.clamp(0.0, 1.5),
            denoise: r.f32()?.clamp(0.0, 1.0),
        };
        (grav, comp)
    } else {
        (-9.81, crate::render_bridge::CompositorSettings::default())
    };

    // Commit loaded state atomically
    engine.scene.objects = objects;
    engine.scene.collections = collections;
    engine.scene.selected_ids = selected_ids;
    engine.scene.active_id = active_id;
    engine.scene.next_id = next_id;
    engine.scene.next_collection_id = next_col_id;
    engine.scene.clear_history();

    engine.camera.up_axis = up_axis;
    engine.camera.target = cam_target;
    engine.camera.yaw = cam_yaw;
    engine.camera.pitch = cam_pitch;
    engine.camera.distance = cam_dist;
    engine.camera.fovy_deg = cam_fovy;
    engine.camera.ortho = cam_ortho;

    engine.shading = shading;
    engine.tool = tool;
    engine.axis = axis;
    engine.light_preset = light_preset;
    engine.show_grid = show_grid;
    engine.transform_space = transform_space;
    engine.snap = snap;
    engine.cursor_pos = cursor_pos;
    engine.env = loaded_env;
    engine.rig = loaded_rig;
    engine.sim.gravity = loaded_gravity;
    engine.compositor = loaded_comp;
    engine.rig_gc();
    engine.apply_animation();
    if let Some(sel) = engine.scene.selected() {
        engine.shader_graph = crate::pbr::ShaderGraph::from_preset(sel.shader_preset);
    }
    let max_mod = engine
        .scene
        .objects
        .iter()
        .flat_map(|o| o.modifiers.iter().map(|m| m.id))
        .max()
        .unwrap_or(0);
    engine.next_mod_id = engine.next_mod_id.max(max_mod.saturating_add(1));
    engine.exit_edit_mode_silent();
    engine.measure_points.clear();
    engine.drag_live_label.clear();

    let count = engine.scene.objects.len();
    engine.status_message = format!("Loaded project ({count} objects)");
    engine.bump_overlay();
    engine.mark_dirty();
    Ok(engine.status_message.clone())
}
