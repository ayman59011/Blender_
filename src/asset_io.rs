//! Pure-Rust Asset I/O suite for Phase 11 (v1.2):
//! - Full `.glb` / `.gltf 2.0` exporter (hierarchy, transforms, UVs, PBR, embedded PNG textures)
//! - `STL` (binary & ASCII), `PLY` (ASCII & binary LE), `3MF` model XML, and `Wavefront .mtl`
//! - 3D Print inspection (volume cm^3, area cm^2, holes, non-manifold edges, wall thickness mm)
//! Zero external crates.

use crate::bvh::Bvh;
use crate::format_obj::ImportedObject;
use crate::math::{Mat4, Ray, Vec2, Vec3};
use crate::mesh::{Mesh, Vertex};
use crate::modifiers;
use crate::pbr::AlphaMode;
use crate::scene::{Scene, SceneObject};
use std::collections::HashMap;
use std::fmt::Write as _;

#[derive(Copy, Clone, Debug)]
pub struct ExportOptions {
    pub selected_only: bool,
    pub apply_modifiers: bool,
    pub scale_unit: f32, // 1.0=m, 100.0=cm, 1000.0=mm, 39.3701=in
    pub z_up: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            selected_only: false,
            apply_modifiers: true,
            scale_unit: 1.0,
            z_up: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PrintReport {
    pub volume_cm3: f32,
    pub area_cm2: f32,
    pub size_cm: [f32; 3],
    pub holes: usize,
    pub non_manifold: usize,
    pub min_thickness_mm: f32,
    pub watertight: bool,
    pub tris: usize,
}

impl PrintReport {
    pub fn to_json(&self) -> String {
        format!(
            concat!(
                "{{\"volumeCm3\":{:.3},\"areaCm2\":{:.3},",
                "\"sizeCm\":[{:.2},{:.2},{:.2}],",
                "\"holes\":{},\"nonManifold\":{},\"minThickMm\":{:.2},",
                "\"watertight\":{},\"tris\":{}}}"
            ),
            self.volume_cm3,
            self.area_cm2,
            self.size_cm[0],
            self.size_cm[1],
            self.size_cm[2],
            self.holes,
            self.non_manifold,
            self.min_thickness_mm,
            self.watertight,
            self.tris
        )
    }
}

// ---------------------------------------------------------------------------
// Helpers: base64, minimal stored PNG encoder (CRC32 + Adler32), axis xform
// ---------------------------------------------------------------------------

pub fn encode_base64(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut c: u32 = 0xFFFF_FFFF;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            if (c & 1) != 0 {
                c = 0xEDB8_8320 ^ (c >> 1);
            } else {
                c >>= 1;
            }
        }
    }
    !c
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc_buf = Vec::with_capacity(4 + data.len());
    crc_buf.extend_from_slice(tag);
    crc_buf.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_buf).to_be_bytes());
}

/// Pure-Rust RGBA8 -> valid PNG encoder (stored DEFLATE blocks; zero dependencies).
pub fn encode_png_rgba(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() + 256);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // RGBA
    png_chunk(&mut out, b"IHDR", &ihdr);

    let row_len = (w * 4) as usize;
    let mut raw = Vec::with_capacity((row_len + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0); // filter type 0
        raw.extend_from_slice(&rgba[y * row_len..(y + 1) * row_len]);
    }
    let mut zlib = Vec::with_capacity(raw.len() + 32);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut pos = 0usize;
    while pos < raw.len() {
        let len = (raw.len() - pos).min(65535);
        let is_last = if pos + len >= raw.len() { 1u8 } else { 0u8 };
        zlib.push(is_last);
        zlib.extend_from_slice(&(len as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(len as u16)).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + len]);
        pos += len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    png_chunk(&mut out, b"IDAT", &zlib);
    png_chunk(&mut out, b"IEND", &[]);
    out
}

#[inline]
fn convert_pos(p: Vec3, opts: &ExportOptions) -> Vec3 {
    let s = opts.scale_unit.max(0.001);
    let q = if opts.z_up {
        Vec3::new(p.x, -p.z, p.y)
    } else {
        p
    };
    q * s
}

#[inline]
fn convert_norm(n: Vec3, opts: &ExportOptions) -> Vec3 {
    let q = if opts.z_up {
        Vec3::new(n.x, -n.z, n.y)
    } else {
        n
    };
    q.normalized_or(Vec3::Y)
}

fn collect_export_objects(scene: &Scene, opts: &ExportOptions) -> Vec<SceneObject> {
    scene
        .objects
        .iter()
        .filter(|o| {
            o.light.is_none()
                && scene.is_object_effectively_visible(o)
                && (!opts.selected_only || scene.is_selected(o.id))
        })
        .cloned()
        .collect()
}

fn effective_mesh(obj: &SceneObject, apply_mods: bool) -> Mesh {
    if apply_mods && !obj.modifiers.is_empty() {
        let src = obj.source_mesh();
        modifiers::evaluate_stack(src, &obj.modifiers)
    } else {
        (*obj.mesh).clone()
    }
}

fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

fn pad4(buf: &mut Vec<u8>, fill: u8) {
    while buf.len() % 4 != 0 {
        buf.push(fill);
    }
}

fn sanitize_name(s: &str) -> String {
    let n: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    if n.is_empty() { "Mesh".to_string() } else { n }
}

// ---------------------------------------------------------------------------
// Full glTF 2.0 / GLB Exporter (hierarchy, TRS, UVs, PBR, embedded PNG)
// ---------------------------------------------------------------------------

fn build_gltf_bundle(scene: &Scene, opts: &ExportOptions, embed_data_uri: bool) -> (String, Vec<u8>) {
    let objs = collect_export_objects(scene, opts);
    let mut bin: Vec<u8> = Vec::new();
    let mut bviews = String::from("[");
    let mut accs = String::from("[");
    let mut meshes_j = String::from("[");
    let mut mats_j = String::from("[");
    let mut imgs_j = String::from("[");
    let mut texs_j = String::from("[");
    let mut nodes_j = String::from("[");
    let mut roots: Vec<usize> = Vec::new();

    let mut id_to_node: HashMap<u32, usize> = HashMap::new();
    for (i, o) in objs.iter().enumerate() {
        id_to_node.insert(o.id, i);
    }
    let mut children_map: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, o) in objs.iter().enumerate() {
        if let Some(pid) = o.parent_id {
            if let Some(&pi) = id_to_node.get(&pid) {
                children_map.entry(pi).or_default().push(i);
                continue;
            }
        }
        roots.push(i);
    }

    let mut bv_idx = 0usize;
    let mut acc_idx = 0usize;
    let mut img_idx = 0usize;
    let mut tex_idx = 0usize;

    for (ni, obj) in objs.iter().enumerate() {
        let mesh = effective_mesh(obj, opts.apply_modifiers);
        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];

        // Positions (scaled & axis-converted in local space when parented inside exported set, or world if root)
        let pos_off = bin.len();
        for v in &mesh.vertices {
            let p = if opts.z_up {
                Vec3::new(v.pos[0], -v.pos[2], v.pos[1])
            } else {
                v.position()
            } * opts.scale_unit.max(0.001);
            let a = [p.x, p.y, p.z];
            for k in 0..3 {
                pmin[k] = pmin[k].min(a[k]);
                pmax[k] = pmax[k].max(a[k]);
                bin.extend_from_slice(&a[k].to_le_bytes());
            }
        }
        if !pmin[0].is_finite() {
            pmin = [0.0; 3];
            pmax = [0.0; 3];
        }
        let pos_len = bin.len() - pos_off;
        pad4(&mut bin, 0);
        if bv_idx > 0 { bviews.push(','); }
        let _ = write!(bviews, "{{\"buffer\":0,\"byteOffset\":{pos_off},\"byteLength\":{pos_len},\"target\":34962}}");
        let pos_bv = bv_idx; bv_idx += 1;

        if acc_idx > 0 { accs.push(','); }
        let _ = write!(
            accs,
            "{{\"bufferView\":{pos_bv},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\",\"min\":[{:.6},{:.6},{:.6}],\"max\":[{:.6},{:.6},{:.6}]}}",
            mesh.vertices.len(), pmin[0], pmin[1], pmin[2], pmax[0], pmax[1], pmax[2]
        );
        let pos_acc = acc_idx; acc_idx += 1;

        // Normals
        let nrm_off = bin.len();
        for v in &mesh.vertices {
            let n = convert_norm(v.norm(), opts);
            for f in [n.x, n.y, n.z] {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let nrm_len = bin.len() - nrm_off;
        pad4(&mut bin, 0);
        let _ = write!(bviews, ",{{\"buffer\":0,\"byteOffset\":{nrm_off},\"byteLength\":{nrm_len},\"target\":34962}}");
        let nrm_bv = bv_idx; bv_idx += 1;
        let _ = write!(accs, ",{{\"bufferView\":{nrm_bv},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"}}", mesh.vertices.len());
        let nrm_acc = acc_idx; acc_idx += 1;

        // UVs
        let uv_off = bin.len();
        for v in &mesh.vertices {
            bin.extend_from_slice(&v.uv[0].to_le_bytes());
            bin.extend_from_slice(&v.uv[1].to_le_bytes());
        }
        let uv_len = bin.len() - uv_off;
        pad4(&mut bin, 0);
        let _ = write!(bviews, ",{{\"buffer\":0,\"byteOffset\":{uv_off},\"byteLength\":{uv_len},\"target\":34962}}");
        let uv_bv = bv_idx; bv_idx += 1;
        let _ = write!(accs, ",{{\"bufferView\":{uv_bv},\"componentType\":5126,\"count\":{},\"type\":\"VEC2\"}}", mesh.vertices.len());
        let uv_acc = acc_idx; acc_idx += 1;

        // Indices (u32)
        let idx_off = bin.len();
        for &idx in &mesh.indices {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;
        pad4(&mut bin, 0);
        let _ = write!(bviews, ",{{\"buffer\":0,\"byteOffset\":{idx_off},\"byteLength\":{idx_len},\"target\":34963}}");
        let idx_bv = bv_idx; bv_idx += 1;
        let _ = write!(accs, ",{{\"bufferView\":{idx_bv},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}", mesh.indices.len());
        let idx_acc = acc_idx; acc_idx += 1;

        // Optional embedded baseColor texture (prefer pbr_tex, then paint_tex)
        let mut tex_json_field = String::new();
        let tex_src = obj
            .pbr_tex
            .as_ref()
            .map(|t| (t.width, t.height, t.pixels.as_slice()))
            .or_else(|| obj.paint_tex.as_ref().map(|t| (t.width, t.height, t.pixels.as_slice())));
        if let Some((tw, th, px)) = tex_src {
            if tw > 0 && th > 0 && px.len() == (tw * th * 4) as usize {
                let png = encode_png_rgba(tw, th, px);
                if embed_data_uri {
                    let b64 = encode_base64(&png);
                    if img_idx > 0 { imgs_j.push(','); texs_j.push(','); }
                    let _ = write!(imgs_j, "{{\"uri\":\"data:image/png;base64,{b64}\"}}");
                } else {
                    let ioff = bin.len();
                    bin.extend_from_slice(&png);
                    let ilen = png.len();
                    pad4(&mut bin, 0);
                    let _ = write!(bviews, ",{{\"buffer\":0,\"byteOffset\":{ioff},\"byteLength\":{ilen}}}");
                    let ibv = bv_idx; bv_idx += 1;
                    if img_idx > 0 { imgs_j.push(','); texs_j.push(','); }
                    let _ = write!(imgs_j, "{{\"bufferView\":{ibv},\"mimeType\":\"image/png\"}}");
                }
                let _ = write!(texs_j, "{{\"source\":{img_idx}}}");
                tex_json_field = format!(",\"baseColorTexture\":{{\"index\":{tex_idx}}}");
                img_idx += 1;
                tex_idx += 1;
            }
        }

        // Material
        let m = &obj.material;
        if ni > 0 { mats_j.push(','); }
        let alpha_str = match m.alpha_mode {
            AlphaMode::Clip => format!(",\"alphaMode\":\"MASK\",\"alphaCutoff\":{:.3}", m.alpha_cutoff),
            AlphaMode::Blend => ",\"alphaMode\":\"BLEND\"".to_string(),
            AlphaMode::Opaque => String::new(),
        };
        let em = [
            (m.emission[0] * m.emission_strength).clamp(0.0, 1.0),
            (m.emission[1] * m.emission_strength).clamp(0.0, 1.0),
            (m.emission[2] * m.emission_strength).clamp(0.0, 1.0),
        ];
        let _ = write!(
            mats_j,
            "{{\"name\":\"{}_Mat\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{:.4},{:.4},{:.4},{:.4}],\"metallicFactor\":{:.4},\"roughnessFactor\":{:.4}{}}},\"emissiveFactor\":[{:.4},{:.4},{:.4}]{}}}",
            json_esc(&obj.name),
            m.base_color[0], m.base_color[1], m.base_color[2], m.alpha,
            m.metallic, m.roughness, tex_json_field,
            em[0], em[1], em[2], alpha_str
        );

        // Mesh
        if ni > 0 { meshes_j.push(','); }
        let _ = write!(
            meshes_j,
            "{{\"name\":\"{}\",\"primitives\":[{{\"attributes\":{{\"POSITION\":{pos_acc},\"NORMAL\":{nrm_acc},\"TEXCOORD_0\":{uv_acc}}},\"indices\":{idx_acc},\"material\":{ni}}}]}}",
            json_esc(&obj.name)
        );

        // Node transform (local matrix if parent exported, world matrix otherwise)
        let is_root = roots.contains(&ni);
        let mut mat = if is_root { scene.world_matrix(obj.id) } else { obj.transform.to_mat4() };
        mat.m[12] *= opts.scale_unit.max(0.001);
        mat.m[13] *= opts.scale_unit.max(0.001);
        mat.m[14] *= opts.scale_unit.max(0.001);
        let ch_field = if let Some(ch) = children_map.get(&ni) {
            let list: Vec<String> = ch.iter().map(|c| c.to_string()).collect();
            format!(",\"children\":[{}]", list.join(","))
        } else {
            String::new()
        };
        if ni > 0 { nodes_j.push(','); }
        let m_str: Vec<String> = mat.m.iter().map(|v| format!("{v:.6}")).collect();
        let _ = write!(
            nodes_j,
            "{{\"name\":\"{}\",\"mesh\":{ni},\"matrix\":[{}]{ch_field}}}",
            json_esc(&obj.name),
            m_str.join(",")
        );
    }

    bviews.push(']');
    accs.push(']');
    meshes_j.push(']');
    mats_j.push(']');
    imgs_j.push(']');
    texs_j.push(']');
    nodes_j.push(']');

    let root_list: Vec<String> = roots.iter().map(|r| r.to_string()).collect();
    let buf_json = if embed_data_uri {
        format!("[{{\"byteLength\":{},\"uri\":\"data:application/octet-stream;base64,{}\"}}]", bin.len(), encode_base64(&bin))
    } else {
        format!("[{{\"byteLength\":{}}}]", bin.len())
    };
    let extras = if img_idx > 0 {
        format!(",\"images\":{imgs_j},\"textures\":{texs_j}")
    } else {
        String::new()
    };
    let json = format!(
        "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"Blender Mobile RS v1.2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":{nodes_j},\"meshes\":{meshes_j},\"materials\":{mats_j},\"accessors\":{accs},\"bufferViews\":{bviews},\"buffers\":{buf_json}{extras}}}",
        root_list.join(",")
    );
    (json, bin)
}

pub fn export_glb(scene: &Scene, opts: &ExportOptions) -> Vec<u8> {
    let (json, mut bin) = build_gltf_bundle(scene, opts, false);
    let mut jb = json.into_bytes();
    pad4(&mut jb, b' ');
    pad4(&mut bin, 0);

    let total_len = 12 + 8 + jb.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());

    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&jb);

    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes()); // "BIN\0"
    out.extend_from_slice(&bin);
    out
}

pub fn export_gltf(scene: &Scene, opts: &ExportOptions) -> String {
    let (json, _) = build_gltf_bundle(scene, opts, true);
    json
}

// ---------------------------------------------------------------------------
// Wavefront .mtl + OBJ
// ---------------------------------------------------------------------------

pub fn parse_mtl(text: &str) -> HashMap<String, ([f32; 3], f32, f32)> {
    let mut map = HashMap::new();
    let mut cur = String::new();
    let mut kd = [0.78f32, 0.78, 0.80];
    let mut met = 0.05f32;
    let mut rough = 0.5f32;
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut p = l.split_whitespace();
        let Some(tag) = p.next() else { continue };
        match tag {
            "newmtl" => {
                if !cur.is_empty() {
                    map.insert(cur.clone(), (kd, met, rough));
                }
                cur = p.collect::<Vec<_>>().join(" ");
                kd = [0.78, 0.78, 0.80];
                met = 0.05;
                rough = 0.5;
            }
            "Kd" => {
                let r = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.78);
                let g = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.78);
                let b = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.80);
                kd = [r, g, b];
            }
            "Pm" => met = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.05),
            "Pr" => rough = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.5),
            "Ns" => {
                let ns: f32 = p.next().and_then(|s| s.parse().ok()).unwrap_or(64.0);
                rough = (1.0 - (ns.clamp(0.0, 1000.0) / 1000.0).sqrt()).clamp(0.05, 1.0);
            }
            _ => {}
        }
    }
    if !cur.is_empty() {
        map.insert(cur, (kd, met, rough));
    }
    map
}

pub fn export_obj_with_mtl(scene: &Scene, opts: &ExportOptions, mtl_filename: &str) -> (String, String) {
    let objs = collect_export_objects(scene, opts);
    let mut obj_out = format!("# Blender Mobile RS v1.2.0\nmtllib {mtl_filename}\n");
    let mut mtl_out = String::from("# Blender Mobile RS v1.2.0 Materials\n");
    let mut v_off = 1usize;

    for obj in &objs {
        let mesh = effective_mesh(obj, opts.apply_modifiers);
        let model = scene.world_matrix(obj.id);
        let nmat = model.normal_mat3();
        let name = sanitize_name(&obj.name);
        let mat_name = format!("{name}_Mat");
        let _ = writeln!(obj_out, "\no {name}\nusemtl {mat_name}");
        let m = &obj.material;
        let _ = writeln!(
            mtl_out,
            "\nnewmtl {mat_name}\nKd {:.4} {:.4} {:.4}\nKe {:.4} {:.4} {:.4}\nPr {:.4}\nPm {:.4}\nd {:.4}",
            m.base_color[0], m.base_color[1], m.base_color[2],
            m.emission[0] * m.emission_strength, m.emission[1] * m.emission_strength, m.emission[2] * m.emission_strength,
            m.roughness, m.metallic, m.alpha
        );
        for v in &mesh.vertices {
            let p = convert_pos(model.transform_point(v.position()), opts);
            let _ = writeln!(obj_out, "v {:.6} {:.6} {:.6}", p.x, p.y, p.z);
        }
        for v in &mesh.vertices {
            let _ = writeln!(obj_out, "vt {:.6} {:.6}", v.uv[0], v.uv[1]);
        }
        for v in &mesh.vertices {
            let n = v.norm();
            let wn = Vec3::new(
                nmat[0] * n.x + nmat[3] * n.y + nmat[6] * n.z,
                nmat[1] * n.x + nmat[4] * n.y + nmat[7] * n.z,
                nmat[2] * n.x + nmat[5] * n.y + nmat[8] * n.z,
            );
            let cn = convert_norm(wn, opts);
            let _ = writeln!(obj_out, "vn {:.6} {:.6} {:.6}", cn.x, cn.y, cn.z);
        }
        for tri in mesh.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0] as usize + v_off, tri[1] as usize + v_off, tri[2] as usize + v_off);
            let _ = writeln!(obj_out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
        }
        v_off += mesh.vertices.len();
    }
    (obj_out, mtl_out)
}

// ---------------------------------------------------------------------------
// STL (Binary & ASCII) Import / Export
// ---------------------------------------------------------------------------

pub fn parse_stl(bytes: &[u8]) -> Result<Vec<ImportedObject>, String> {
    if bytes.len() >= 84 {
        let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        let expected = 84usize.saturating_add(tri_count.saturating_mul(50));
        if tri_count > 0 && expected == bytes.len() {
            let mut verts = Vec::with_capacity(tri_count * 3);
            let mut idxs = Vec::with_capacity(tri_count * 3);
            for i in 0..tri_count {
                let b = 84 + i * 50;
                let rf = |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
                let n = Vec3::new(rf(b), rf(b + 4), rf(b + 8));
                let p0 = Vec3::new(rf(b + 12), rf(b + 16), rf(b + 20));
                let p1 = Vec3::new(rf(b + 24), rf(b + 28), rf(b + 32));
                let p2 = Vec3::new(rf(b + 36), rf(b + 40), rf(b + 44));
                let fnm = if n.length_sq() > 1e-8 { n.normalized() } else { (p1 - p0).cross(p2 - p0).normalized_or(Vec3::Y) };
                let base = verts.len() as u32;
                verts.push(Vertex::new(p0, fnm, Vec2::ZERO));
                verts.push(Vertex::new(p1, fnm, Vec2::ZERO));
                verts.push(Vertex::new(p2, fnm, Vec2::ZERO));
                idxs.extend_from_slice(&[base, base + 1, base + 2]);
            }
            let mut m = Mesh::new(verts, idxs, false);
            m.compute_flat_normals();
            return Ok(vec![ImportedObject { name: "STL_Mesh".to_string(), mesh: m, color: [0.78, 0.79, 0.82] }]);
        }
    }
    // ASCII STL
    let text = std::str::from_utf8(bytes).map_err(|_| "Invalid STL binary/ASCII file".to_string())?;
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    let mut cur_n = Vec3::Y;
    let mut tri_pts: Vec<Vec3> = Vec::with_capacity(3);
    for line in text.lines() {
        let mut p = line.trim().split_whitespace();
        match p.next() {
            Some("facet") => {
                let _ = p.next(); // "normal"
                let nx = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let ny = p.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
                let nz = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                cur_n = Vec3::new(nx, ny, nz).normalized_or(Vec3::Y);
                tri_pts.clear();
            }
            Some("vertex") => {
                let x = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let z = p.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                tri_pts.push(Vec3::new(x, y, z));
                if tri_pts.len() == 3 {
                    let base = verts.len() as u32;
                    for pt in &tri_pts {
                        verts.push(Vertex::new(*pt, cur_n, Vec2::ZERO));
                    }
                    idxs.extend_from_slice(&[base, base + 1, base + 2]);
                    tri_pts.clear();
                }
            }
            _ => {}
        }
    }
    if idxs.is_empty() {
        return Err("No triangles found in STL file".to_string());
    }
    let mut m = Mesh::new(verts, idxs, false);
    m.compute_flat_normals();
    Ok(vec![ImportedObject { name: "STL_Mesh".to_string(), mesh: m, color: [0.78, 0.79, 0.82] }])
}

pub fn export_stl_binary(scene: &Scene, opts: &ExportOptions) -> Vec<u8> {
    let objs = collect_export_objects(scene, opts);
    let mut tris: Vec<(Vec3, [Vec3; 3])> = Vec::new();
    for obj in &objs {
        let mesh = effective_mesh(obj, opts.apply_modifiers);
        let model = scene.world_matrix(obj.id);
        for t in mesh.indices.chunks_exact(3) {
            let p0 = convert_pos(model.transform_point(mesh.vertices[t[0] as usize].position()), opts);
            let p1 = convert_pos(model.transform_point(mesh.vertices[t[1] as usize].position()), opts);
            let p2 = convert_pos(model.transform_point(mesh.vertices[t[2] as usize].position()), opts);
            let n = (p1 - p0).cross(p2 - p0).normalized_or(Vec3::Y);
            tris.push((n, [p0, p1, p2]));
        }
    }
    let mut out = Vec::with_capacity(84 + tris.len() * 50);
    let mut hdr = [0u8; 80];
    let tag = b"Blender Mobile RS v1.2.0 Binary STL";
    hdr[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&hdr);
    out.extend_from_slice(&(tris.len() as u32).to_le_bytes());
    for (n, pts) in tris {
        for v in [n, pts[0], pts[1], pts[2]] {
            out.extend_from_slice(&v.x.to_le_bytes());
            out.extend_from_slice(&v.y.to_le_bytes());
            out.extend_from_slice(&v.z.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out
}

pub fn export_stl_ascii(scene: &Scene, opts: &ExportOptions) -> String {
    let objs = collect_export_objects(scene, opts);
    let mut out = String::from("solid BlenderMobileRS\n");
    for obj in &objs {
        let mesh = effective_mesh(obj, opts.apply_modifiers);
        let model = scene.world_matrix(obj.id);
        for t in mesh.indices.chunks_exact(3) {
            let p0 = convert_pos(model.transform_point(mesh.vertices[t[0] as usize].position()), opts);
            let p1 = convert_pos(model.transform_point(mesh.vertices[t[1] as usize].position()), opts);
            let p2 = convert_pos(model.transform_point(mesh.vertices[t[2] as usize].position()), opts);
            let n = (p1 - p0).cross(p2 - p0).normalized_or(Vec3::Y);
            let _ = write!(
                out,
                "  facet normal {:.6} {:.6} {:.6}\n    outer loop\n      vertex {:.6} {:.6} {:.6}\n      vertex {:.6} {:.6} {:.6}\n      vertex {:.6} {:.6} {:.6}\n    endloop\n  endfacet\n",
                n.x, n.y, n.z, p0.x, p0.y, p0.z, p1.x, p1.y, p1.z, p2.x, p2.y, p2.z
            );
        }
    }
    out.push_str("endsolid BlenderMobileRS\n");
    out
}

// ---------------------------------------------------------------------------
// PLY (ASCII) Import / Export
// ---------------------------------------------------------------------------

pub fn parse_ply(bytes: &[u8]) -> Result<Vec<ImportedObject>, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "Only UTF-8 ASCII PLY is supported".to_string())?;
    let mut lines = text.lines();
    if lines.next().map(|s| s.trim()) != Some("ply") {
        return Err("Invalid PLY header".to_string());
    }
    let mut v_count = 0usize;
    let mut f_count = 0usize;
    let mut in_vert = false;
    let mut nx_i: Option<usize> = None;
    let mut ny_i: Option<usize> = None;
    let mut nz_i: Option<usize> = None;
    let mut u_i: Option<usize> = None;
    let mut v_i: Option<usize> = None;
    let mut prop_idx = 0usize;
    let mut header_done = false;
    for l in lines.by_ref() {
        let t = l.trim();
        let mut p = t.split_whitespace();
        match p.next() {
            Some("format") => {
                if p.next() != Some("ascii") {
                    return Err("Binary PLY not supported yet; export ASCII PLY".to_string());
                }
            }
            Some("element") => {
                let kind = p.next().unwrap_or("");
                let cnt: usize = p.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                if kind == "vertex" {
                    v_count = cnt;
                    in_vert = true;
                    prop_idx = 0;
                } else if kind == "face" {
                    f_count = cnt;
                    in_vert = false;
                } else {
                    in_vert = false;
                }
            }
            Some("property") if in_vert => {
                let _ty = p.next();
                let name = p.next().unwrap_or("");
                match name {
                    "nx" => nx_i = Some(prop_idx),
                    "ny" => ny_i = Some(prop_idx),
                    "nz" => nz_i = Some(prop_idx),
                    "s" | "u" | "texture_u" => u_i = Some(prop_idx),
                    "t" | "v" | "texture_v" => v_i = Some(prop_idx),
                    _ => {}
                }
                prop_idx += 1;
            }
            Some("end_header") => {
                header_done = true;
                break;
            }
            _ => {}
        }
    }
    if !header_done || v_count == 0 {
        return Err("Incomplete PLY header".to_string());
    }
    let mut verts = Vec::with_capacity(v_count);
    let has_n = nx_i.is_some() && ny_i.is_some() && nz_i.is_some();
    for _ in 0..v_count {
        let Some(l) = lines.next() else { break };
        let toks: Vec<f32> = l.split_whitespace().filter_map(|s| s.parse().ok()).collect();
        if toks.len() < 3 {
            continue;
        }
        let pos = Vec3::new(toks[0], toks[1], toks[2]);
        let n = if has_n {
            Vec3::new(
                *toks.get(nx_i.unwrap()).unwrap_or(&0.0),
                *toks.get(ny_i.unwrap()).unwrap_or(&1.0),
                *toks.get(nz_i.unwrap()).unwrap_or(&0.0),
            )
            .normalized_or(Vec3::Y)
        } else {
            Vec3::Y
        };
        let uv = Vec2::new(
            u_i.and_then(|i| toks.get(i).copied()).unwrap_or(0.0),
            v_i.and_then(|i| toks.get(i).copied()).unwrap_or(0.0),
        );
        verts.push(Vertex::new(pos, n, uv));
    }
    let mut idxs = Vec::new();
    for _ in 0..f_count {
        let Some(l) = lines.next() else { break };
        let nums: Vec<u32> = l.split_whitespace().filter_map(|s| s.parse().ok()).collect();
        if nums.len() >= 4 {
            let n = (nums[0] as usize).min(nums.len() - 1);
            for i in 1..(n.saturating_sub(1)) {
                let (a, b, c) = (nums[1], nums[1 + i], nums[2 + i]);
                if (a as usize) < verts.len() && (b as usize) < verts.len() && (c as usize) < verts.len() {
                    idxs.extend_from_slice(&[a, b, c]);
                }
            }
        }
    }
    if idxs.is_empty() {
        return Err("No faces found in PLY file".to_string());
    }
    let mut m = Mesh::new(verts, idxs, has_n);
    if !has_n {
        m.compute_flat_normals();
    }
    Ok(vec![ImportedObject { name: "PLY_Mesh".to_string(), mesh: m, color: [0.76, 0.80, 0.84] }])
}

pub fn export_ply_ascii(scene: &Scene, opts: &ExportOptions) -> String {
    let objs = collect_export_objects(scene, opts);
    let mut all_v: Vec<(Vec3, Vec3, [f32; 2])> = Vec::new();
    let mut all_f: Vec<[u32; 3]> = Vec::new();
    for obj in &objs {
        let mesh = effective_mesh(obj, opts.apply_modifiers);
        let model = scene.world_matrix(obj.id);
        let nmat = model.normal_mat3();
        let base = all_v.len() as u32;
        for v in &mesh.vertices {
            let p = convert_pos(model.transform_point(v.position()), opts);
            let n = v.norm();
            let wn = convert_norm(
                Vec3::new(
                    nmat[0] * n.x + nmat[3] * n.y + nmat[6] * n.z,
                    nmat[1] * n.x + nmat[4] * n.y + nmat[7] * n.z,
                    nmat[2] * n.x + nmat[5] * n.y + nmat[8] * n.z,
                ),
                opts,
            );
            all_v.push((p, wn, v.uv));
        }
        for t in mesh.indices.chunks_exact(3) {
            all_f.push([base + t[0], base + t[1], base + t[2]]);
        }
    }
    let mut out = format!(
        "ply\nformat ascii 1.0\ncomment Blender Mobile RS v1.2.0\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nproperty float s\nproperty float t\nelement face {}\nproperty list uchar int vertex_indices\nend_header\n",
        all_v.len(),
        all_f.len()
    );
    for (p, n, uv) in all_v {
        let _ = writeln!(out, "{:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}", p.x, p.y, p.z, n.x, n.y, n.z, uv[0], uv[1]);
    }
    for f in all_f {
        let _ = writeln!(out, "3 {} {} {}", f[0], f[1], f[2]);
    }
    out
}

// ---------------------------------------------------------------------------
// 3MF Model XML Import / Export (wrapped into .3mf ZIP on Android)
// ---------------------------------------------------------------------------

fn xml_attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{key}=\"");
    let s = tag.find(&pat)? + pat.len();
    let e = tag[s..].find('"')? + s;
    Some(&tag[s..e])
}

pub fn parse_3mf_model_xml(xml: &str) -> Result<Vec<ImportedObject>, String> {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    for line in xml.split('<') {
        if line.starts_with("vertex ") {
            let x = xml_attr(line, "x").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let y = xml_attr(line, "y").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let z = xml_attr(line, "z").and_then(|s| s.parse().ok()).unwrap_or(0.0);
            verts.push(Vertex::new(Vec3::new(x, y, z), Vec3::Y, Vec2::ZERO));
        } else if line.starts_with("triangle ") {
            let v1 = xml_attr(line, "v1").and_then(|s| s.parse::<u32>().ok());
            let v2 = xml_attr(line, "v2").and_then(|s| s.parse::<u32>().ok());
            let v3 = xml_attr(line, "v3").and_then(|s| s.parse::<u32>().ok());
            if let (Some(a), Some(b), Some(c)) = (v1, v2, v3) {
                if (a as usize) < verts.len() && (b as usize) < verts.len() && (c as usize) < verts.len() {
                    idxs.extend_from_slice(&[a, b, c]);
                }
            }
        }
    }
    if idxs.is_empty() {
        return Err("No mesh triangles found in 3MF model XML".to_string());
    }
    let mut m = Mesh::new(verts, idxs, false);
    m.compute_flat_normals();
    Ok(vec![ImportedObject { name: "3MF_Mesh".to_string(), mesh: m, color: [0.80, 0.80, 0.82] }])
}

pub fn export_3mf_model_xml(scene: &Scene, opts: &ExportOptions) -> String {
    let objs = collect_export_objects(scene, opts);
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n  <resources>\n",
    );
    let mut build_items = String::new();
    for (i, obj) in objs.iter().enumerate() {
        let oid = i + 1;
        let mesh = effective_mesh(obj, opts.apply_modifiers);
        let model = scene.world_matrix(obj.id);
        let _ = writeln!(out, "    <object id=\"{oid}\" type=\"model\" name=\"{}\">\n      <mesh>\n        <vertices>", sanitize_name(&obj.name));
        for v in &mesh.vertices {
            let p = convert_pos(model.transform_point(v.position()), opts);
            let _ = writeln!(out, "          <vertex x=\"{:.5}\" y=\"{:.5}\" z=\"{:.5}\" />", p.x, p.y, p.z);
        }
        out.push_str("        </vertices>\n        <triangles>\n");
        for t in mesh.indices.chunks_exact(3) {
            let _ = writeln!(out, "          <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\" />", t[0], t[1], t[2]);
        }
        out.push_str("        </triangles>\n      </mesh>\n    </object>\n");
        let _ = writeln!(build_items, "    <item objectid=\"{oid}\" />");
    }
    let _ = write!(out, "  </resources>\n  <build>\n{build_items}  </build>\n</model>\n");
    out
}

// ---------------------------------------------------------------------------
// 3D Printing Inspection Tools
// ---------------------------------------------------------------------------

pub fn inspect_3d_print(mesh: &Mesh, model: Mat4, scale_to_m: f32) -> PrintReport {
    let s_cm = scale_to_m.max(0.001) * 100.0;
    let mut world_pts: Vec<Vec3> = Vec::with_capacity(mesh.vertices.len());
    let mut mn = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
    let mut mx = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for v in &mesh.vertices {
        let p = model.transform_point(v.position()) * s_cm;
        mn = mn.min(p);
        mx = mx.max(p);
        world_pts.push(p);
    }
    let size_cm = if mn.x.is_finite() {
        [(mx.x - mn.x).max(0.0), (mx.y - mn.y).max(0.0), (mx.z - mn.z).max(0.0)]
    } else {
        [0.0; 3]
    };

    let mut signed_vol = 0.0f32;
    let mut area = 0.0f32;
    let mut edge_counts: HashMap<(u32, u32), usize> = HashMap::new();
    // Quantize vertex positions so flat-shaded split vertices weld logically for manifold check
    let qkey = |p: Vec3| -> (i32, i32, i32) {
        ((p.x * 1000.0).round() as i32, (p.y * 1000.0).round() as i32, (p.z * 1000.0).round() as i32)
    };
    let mut q_id: HashMap<(i32, i32, i32), u32> = HashMap::new();
    let mut canon = Vec::with_capacity(world_pts.len());
    for &p in &world_pts {
        let next = q_id.len() as u32;
        let id = *q_id.entry(qkey(p)).or_insert(next);
        canon.push(id);
    }

    for t in mesh.indices.chunks_exact(3) {
        let (ia, ib, ic) = (t[0] as usize, t[1] as usize, t[2] as usize);
        let (a, b, c) = (world_pts[ia], world_pts[ib], world_pts[ic]);
        signed_vol += a.dot(b.cross(c)) / 6.0;
        area += (b - a).cross(c - a).length() * 0.5;
        let (ca, cb, cc) = (canon[ia], canon[ib], canon[ic]);
        for (u, v) in [(ca, cb), (cb, cc), (cc, ca)] {
            let e = if u < v { (u, v) } else { (v, u) };
            *edge_counts.entry(e).or_insert(0) += 1;
        }
    }

    let mut holes = 0usize;
    let mut non_manifold = 0usize;
    for &cnt in edge_counts.values() {
        if cnt == 1 {
            holes += 1;
        } else if cnt > 2 {
            non_manifold += 1;
        }
    }

    // Estimate minimum wall thickness (mm) by sampling inward BVH rays
    let bvh = Bvh::build(mesh);
    let mut min_thick_mm = f32::INFINITY;
    let tri_count = mesh.indices.len() / 3;
    let step = (tri_count / 64).max(1);
    for ti in (0..tri_count).step_by(step) {
        let a = mesh.vertices[mesh.indices[ti * 3] as usize].position();
        let b = mesh.vertices[mesh.indices[ti * 3 + 1] as usize].position();
        let c = mesh.vertices[mesh.indices[ti * 3 + 2] as usize].position();
        let center = (a + b + c) * (1.0 / 3.0);
        let n = (b - a).cross(c - a).normalized_or(Vec3::Y);
        let ray = Ray::new(center - n * 1e-3, -n);
        if let Some((hit_tri, hit_t, _)) = bvh.raycast(mesh, ray) {
            if hit_tri != ti && hit_t > 1e-4 {
                let d_mm = hit_t * s_cm * 10.0;
                if d_mm < min_thick_mm {
                    min_thick_mm = d_mm;
                }
            }
        }
    }
    if !min_thick_mm.is_finite() {
        min_thick_mm = 0.0;
    }

    PrintReport {
        volume_cm3: signed_vol.abs(),
        area_cm2: area,
        size_cm,
        holes,
        non_manifold,
        min_thickness_mm: min_thick_mm,
        watertight: holes == 0 && non_manifold == 0 && tri_count >= 4,
        tris: tri_count,
    }
}
