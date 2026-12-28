use crate::format_obj::ImportedObject;
use crate::math::{Mat4, Quat, Vec2, Vec3};
use crate::mesh::{Mesh, Vertex};
use std::collections::HashMap;

// --- Compact zero-dependency JSON parser for glTF 2.0 ---

#[allow(dead_code)]
#[derive(Clone, Debug)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(HashMap<String, Json>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.get(key),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }
    fn as_usize(&self) -> Option<usize> {
        self.as_f64().and_then(|n| if n >= 0.0 { Some(n as usize) } else { None })
    }
    fn as_u32(&self) -> Option<u32> {
        self.as_f64().and_then(|n| if n >= 0.0 { Some(n as u32) } else { None })
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    fn parse(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(Json::Str),
            Some(b't') => self.expect_lit(b"true", Json::Bool(true)),
            Some(b'f') => self.expect_lit(b"false", Json::Bool(false)),
            Some(b'n') => self.expect_lit(b"null", Json::Null),
            Some(c) if c == b'-' || c.is_ascii_digit() => self.parse_num(),
            Some(c) => Err(format!("Unexpected byte '{}' at {}", c as char, self.pos)),
            None => Err("Unexpected end of JSON".to_string()),
        }
    }
    fn expect_lit(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("Invalid literal at {}", self.pos))
        }
    }
    fn parse_str(&mut self) -> Result<String, String> {
        self.pos += 1; // skip opening '"'
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    if self.pos >= self.bytes.len() {
                        return Err("Truncated escape sequence".to_string());
                    }
                    let e = self.bytes[self.pos];
                    self.pos += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\x08'),
                        b'f' => out.push('\x0c'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            if self.pos + 4 <= self.bytes.len() {
                                let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                                    .unwrap_or("003f");
                                if let Ok(code) = u32::from_str_radix(hex, 16) {
                                    if let Some(ch) = char::from_u32(code) {
                                        out.push(ch);
                                    }
                                }
                                self.pos += 4;
                            }
                        }
                        other => out.push(other as char),
                    }
                }
                c => {
                    if c < 0x80 {
                        out.push(c as char);
                    } else {
                        let start = self.pos - 1;
                        let mut end = self.pos;
                        while end < self.bytes.len() && (self.bytes[end] & 0xC0) == 0x80 {
                            end += 1;
                        }
                        if let Ok(s) = std::str::from_utf8(&self.bytes[start..end]) {
                            out.push_str(s);
                        }
                        self.pos = end;
                    }
                }
            }
        }
        Err("Unterminated string".to_string())
    }
    fn parse_num(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == b'.' || c == b'e' || c == b'E' || c == b'+' || c == b'-' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "Invalid number UTF-8".to_string())?;
        s.parse::<f64>()
            .map(Json::Num)
            .map_err(|_| format!("Invalid number '{s}'"))
    }
    fn parse_arr(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut arr = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Arr(arr));
        }
        loop {
            arr.push(self.parse()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(arr));
                }
                _ => return Err(format!("Expected ',' or ']' at {}", self.pos)),
            }
        }
    }
    fn parse_obj(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut map = HashMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Obj(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("Expected object key string at {}", self.pos));
            }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("Expected ':' at {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse()?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(map));
                }
                _ => return Err(format!("Expected ',' or '}}' at {}", self.pos)),
            }
        }
    }
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !matches!(b, b' ' | b'\n' | b'\r' | b'\t'))
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let a = val(chunk[0]).ok_or("Invalid base64 char")?;
        let b = val(chunk[1]).ok_or("Invalid base64 char")?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = val(chunk[2]).ok_or("Invalid base64 char")?;
            out.push((b << 4) | (c >> 2));
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = val(chunk[3]).ok_or("Invalid base64 char")?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

#[inline]
fn read_u32_le(data: &[u8], off: usize) -> Option<u32> {
    let s = data.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

#[inline]
fn read_u16_le(data: &[u8], off: usize) -> Option<u16> {
    let s = data.get(off..off + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

#[inline]
fn read_f32_le(data: &[u8], off: usize) -> Option<f32> {
    read_u32_le(data, off).map(f32::from_bits)
}

struct AccessorSlice<'a> {
    data: &'a [u8],
    offset: usize,
    stride: usize,
    count: usize,
    comp_type: u32,
}

fn resolve_accessor<'a>(
    root: &Json,
    buffers: &'a [Vec<u8>],
    acc_idx: usize,
    default_stride: usize,
) -> Option<AccessorSlice<'a>> {
    let acc = root.get("accessors")?.as_arr()?.get(acc_idx)?;
    let bv_idx = acc.get("bufferView")?.as_usize()?;
    let bv = root.get("bufferViews")?.as_arr()?.get(bv_idx)?;
    let buf_idx = bv.get("buffer")?.as_usize()?;
    let data = buffers.get(buf_idx)?;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_usize()).unwrap_or(0);
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_usize()).unwrap_or(0);
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_usize())
        .filter(|&s| s > 0)
        .unwrap_or(default_stride);
    let count = acc.get("count")?.as_usize()?;
    let comp_type = acc.get("componentType")?.as_u32()?;
    Some(AccessorSlice {
        data,
        offset: bv_off + acc_off,
        stride,
        count,
        comp_type,
    })
}

fn read_vec3_accessor(root: &Json, buffers: &[Vec<u8>], acc_idx: usize) -> Option<Vec<Vec3>> {
    let s = resolve_accessor(root, buffers, acc_idx, 12)?;
    if s.comp_type != 5126 {
        return None;
    }
    let mut out = Vec::with_capacity(s.count);
    for i in 0..s.count {
        let base = s.offset + i * s.stride;
        let x = read_f32_le(s.data, base)?;
        let y = read_f32_le(s.data, base + 4)?;
        let z = read_f32_le(s.data, base + 8)?;
        out.push(Vec3::new(x, y, z));
    }
    Some(out)
}

fn read_vec2_accessor(root: &Json, buffers: &[Vec<u8>], acc_idx: usize) -> Option<Vec<Vec2>> {
    let s = resolve_accessor(root, buffers, acc_idx, 8)?;
    if s.comp_type != 5126 {
        return None;
    }
    let mut out = Vec::with_capacity(s.count);
    for i in 0..s.count {
        let base = s.offset + i * s.stride;
        let x = read_f32_le(s.data, base)?;
        let y = read_f32_le(s.data, base + 4)?;
        out.push(Vec2::new(x, y));
    }
    Some(out)
}

fn read_indices_accessor(root: &Json, buffers: &[Vec<u8>], acc_idx: usize) -> Option<Vec<u32>> {
    let acc = root.get("accessors")?.as_arr()?.get(acc_idx)?;
    let comp_type = acc.get("componentType")?.as_u32()?;
    let elem_size = match comp_type {
        5121 => 1, // UNSIGNED_BYTE
        5123 => 2, // UNSIGNED_SHORT
        5125 => 4, // UNSIGNED_INT
        _ => return None,
    };
    let s = resolve_accessor(root, buffers, acc_idx, elem_size)?;
    let mut out = Vec::with_capacity(s.count);
    for i in 0..s.count {
        let base = s.offset + i * s.stride;
        let v = match comp_type {
            5121 => *s.data.get(base)? as u32,
            5123 => read_u16_le(s.data, base)? as u32,
            5125 => read_u32_le(s.data, base)?,
            _ => return None,
        };
        out.push(v);
    }
    Some(out)
}

fn node_local_matrix(node: &Json) -> Mat4 {
    if let Some(arr) = node.get("matrix").and_then(|v| v.as_arr()) {
        if arr.len() == 16 {
            let mut m = [0.0f32; 16];
            for (i, v) in arr.iter().enumerate() {
                m[i] = v.as_f64().unwrap_or(0.0) as f32;
            }
            return Mat4::from_cols_array(m);
        }
    }
    let t = node
        .get("translation")
        .and_then(|v| v.as_arr())
        .filter(|a| a.len() == 3)
        .map(|a| {
            Vec3::new(
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
            )
        })
        .unwrap_or(Vec3::ZERO);
    let r = node
        .get("rotation")
        .and_then(|v| v.as_arr())
        .filter(|a| a.len() == 4)
        .map(|a| {
            Quat::new(
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
                a[3].as_f64().unwrap_or(1.0) as f32,
            )
            .normalized()
        })
        .unwrap_or(Quat::IDENTITY);
    let s = node
        .get("scale")
        .and_then(|v| v.as_arr())
        .filter(|a| a.len() == 3)
        .map(|a| {
            Vec3::new(
                a[0].as_f64().unwrap_or(1.0) as f32,
                a[1].as_f64().unwrap_or(1.0) as f32,
                a[2].as_f64().unwrap_or(1.0) as f32,
            )
        })
        .unwrap_or(Vec3::ONE);
    Mat4::from_trs(t, r, s)
}

/// Detects GLB v2 binary vs JSON glTF and parses into meshes.
pub fn parse_gltf_or_glb(bytes: &[u8]) -> Result<Vec<ImportedObject>, String> {
    parse_gltf_with_resources(bytes, &HashMap::new())
}

/// Parses GLB v2 or JSON glTF with optional external `.bin` / resource lookup map (lowercase basename).
pub fn parse_gltf_with_resources(
    bytes: &[u8],
    external: &HashMap<String, Vec<u8>>,
) -> Result<Vec<ImportedObject>, String> {
    if bytes.len() >= 12 && &bytes[0..4] == b"glTF" {
        parse_glb(bytes)
    } else {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| "glTF file is not valid UTF-8 or GLB v2 binary".to_string())?;
        parse_gltf_json(text, None, external)
    }
}

fn parse_glb(bytes: &[u8]) -> Result<Vec<ImportedObject>, String> {
    let version = read_u32_le(bytes, 4).ok_or("Truncated GLB header")?;
    if version != 2 {
        return Err(format!("Unsupported GLB version {version} (expected 2)"));
    }
    let total_len = read_u32_le(bytes, 8).ok_or("Truncated GLB header")? as usize;
    let end = total_len.min(bytes.len());
    let mut off = 12usize;
    let mut json_chunk: Option<&str> = None;
    let mut bin_chunk: Option<Vec<u8>> = None;

    while off + 8 <= end {
        let chunk_len = read_u32_le(bytes, off).unwrap() as usize;
        let chunk_type = read_u32_le(bytes, off + 4).unwrap();
        off += 8;
        let chunk_end = off.saturating_add(chunk_len).min(end);
        let payload = &bytes[off..chunk_end];
        match chunk_type {
            0x4E4F534A => {
                // "JSON"
                json_chunk = Some(
                    std::str::from_utf8(payload)
                        .map_err(|_| "GLB JSON chunk is not valid UTF-8".to_string())?,
                );
            }
            0x004E4942 => {
                // "BIN\0"
                bin_chunk = Some(payload.to_vec());
            }
            _ => {}
        }
        off = chunk_end;
    }

    let json_text = json_chunk.ok_or("GLB missing JSON chunk")?;
    parse_gltf_json(json_text, bin_chunk, &HashMap::new())
}

fn lookup_external(external: &HashMap<String, Vec<u8>>, uri: &str) -> Option<Vec<u8>> {
    let clean = uri.replace("%20", " ").replace('\\', "/");
    let lower = clean.to_ascii_lowercase();
    if let Some(b) = external.get(&lower) {
        return Some(b.clone());
    }
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    external.get(base).cloned()
}

fn parse_gltf_json(
    json_text: &str,
    embedded_bin: Option<Vec<u8>>,
    external: &HashMap<String, Vec<u8>>,
) -> Result<Vec<ImportedObject>, String> {
    let root = JsonParser::new(json_text).parse()?;
    let mut buffers: Vec<Vec<u8>> = Vec::new();
    let mut used_embedded = false;

    if let Some(buf_defs) = root.get("buffers").and_then(|v| v.as_arr()) {
        for def in buf_defs {
            if let Some(uri) = def.get("uri").and_then(|v| v.as_str()) {
                if let Some(comma) = uri.find("base64,") {
                    buffers.push(decode_base64(&uri[comma + 7..])?);
                } else if let Some(ext) = lookup_external(external, uri) {
                    buffers.push(ext);
                } else {
                    return Err(format!(
                        "External buffer '{uri}' not found; import as .glb, .zip, or SAF folder"
                    ));
                }
            } else if !used_embedded {
                if let Some(bin) = embedded_bin.clone() {
                    buffers.push(bin);
                    used_embedded = true;
                } else {
                    return Err("glTF buffer missing URI and GLB BIN chunk".to_string());
                }
            }
        }
    }

    let meshes_arr = root
        .get("meshes")
        .and_then(|v| v.as_arr())
        .ok_or("glTF contains no meshes")?;
    let materials_arr = root.get("materials").and_then(|v| v.as_arr());

    let mut out: Vec<ImportedObject> = Vec::new();

    let extract_mesh = |mesh_idx: usize, world: Mat4, node_name: Option<&str>, out: &mut Vec<ImportedObject>| {
        let Some(mesh_json) = meshes_arr.get(mesh_idx) else {
            return;
        };
        let Some(prims) = mesh_json.get("primitives").and_then(|v| v.as_arr()) else {
            return;
        };
        let nmat = world.normal_mat3();
        let mesh_name = node_name
            .or_else(|| mesh_json.get("name").and_then(|v| v.as_str()))
            .unwrap_or("GLTF_Mesh");

        for (pi, prim) in prims.iter().enumerate() {
            let mode = prim.get("mode").and_then(|v| v.as_u32()).unwrap_or(4);
            if mode != 4 {
                continue; // Only TRIANGLES
            }
            let Some(attrs) = prim.get("attributes") else {
                continue;
            };
            let Some(pos_idx) = attrs.get("POSITION").and_then(|v| v.as_usize()) else {
                continue;
            };
            let Some(positions) = read_vec3_accessor(&root, &buffers, pos_idx) else {
                continue;
            };
            let normals = attrs
                .get("NORMAL")
                .and_then(|v| v.as_usize())
                .and_then(|i| read_vec3_accessor(&root, &buffers, i));
            let uvs = attrs
                .get("TEXCOORD_0")
                .and_then(|v| v.as_usize())
                .and_then(|i| read_vec2_accessor(&root, &buffers, i));

            let has_normals = normals.as_ref().is_some_and(|n| n.len() == positions.len());
            let mut vertices = Vec::with_capacity(positions.len());
            for (i, p) in positions.iter().enumerate() {
                let wp = world.transform_point(*p);
                let wn = if has_normals {
                    let n = normals.as_ref().unwrap()[i];
                    Vec3::new(
                        nmat[0] * n.x + nmat[3] * n.y + nmat[6] * n.z,
                        nmat[1] * n.x + nmat[4] * n.y + nmat[7] * n.z,
                        nmat[2] * n.x + nmat[5] * n.y + nmat[8] * n.z,
                    )
                    .normalized_or(Vec3::Y)
                } else {
                    Vec3::Y
                };
                let uv = uvs
                    .as_ref()
                    .and_then(|u| u.get(i).copied())
                    .unwrap_or(Vec2::ZERO);
                vertices.push(Vertex::new(wp, wn, uv));
            }

            let indices = if let Some(idx_acc) = prim.get("indices").and_then(|v| v.as_usize()) {
                match read_indices_accessor(&root, &buffers, idx_acc) {
                    Some(ids) => ids,
                    None => continue,
                }
            } else {
                (0..vertices.len() as u32).collect()
            };
            if indices.len() < 3 {
                continue;
            }

            let mut color = [0.76f32, 0.76, 0.78];
            if let Some(mat_idx) = prim.get("material").and_then(|v| v.as_usize()) {
                if let Some(mat) = materials_arr.and_then(|arr| arr.get(mat_idx)) {
                    if let Some(bcf) = mat
                        .get("pbrMetallicRoughness")
                        .and_then(|p| p.get("baseColorFactor"))
                        .and_then(|v| v.as_arr())
                        .filter(|a| a.len() >= 3)
                    {
                        color = [
                            bcf[0].as_f64().unwrap_or(0.76) as f32,
                            bcf[1].as_f64().unwrap_or(0.76) as f32,
                            bcf[2].as_f64().unwrap_or(0.78) as f32,
                        ];
                    }
                }
            }

            let mut mesh = Mesh::new(vertices, indices, has_normals);
            if !has_normals {
                mesh.compute_flat_normals();
            }
            let name = if prims.len() > 1 {
                format!("{mesh_name}_{pi}")
            } else {
                mesh_name.to_string()
            };
            out.push(ImportedObject { name, mesh, color });
        }
    };

    if let Some(nodes) = root.get("nodes").and_then(|v| v.as_arr()) {
        fn visit(
            nodes: &[Json],
            node_idx: usize,
            parent: Mat4,
            extract: &mut impl FnMut(usize, Mat4, Option<&str>),
        ) {
            let Some(node) = nodes.get(node_idx) else {
                return;
            };
            let world = parent * node_local_matrix(node);
            if let Some(mesh_idx) = node.get("mesh").and_then(|v| v.as_usize()) {
                let name = node.get("name").and_then(|v| v.as_str());
                extract(mesh_idx, world, name);
            }
            if let Some(children) = node.get("children").and_then(|v| v.as_arr()) {
                for c in children {
                    if let Some(ci) = c.as_usize() {
                        visit(nodes, ci, world, extract);
                    }
                }
            }
        }

        let roots: Vec<usize> = root
            .get("scene")
            .and_then(|v| v.as_usize())
            .and_then(|si| root.get("scenes")?.as_arr()?.get(si))
            .and_then(|s| s.get("nodes")?.as_arr())
            .map(|arr| arr.iter().filter_map(|v| v.as_usize()).collect())
            .unwrap_or_else(|| (0..nodes.len()).collect());

        for r in roots {
            visit(nodes, r, Mat4::IDENTITY, &mut |mi, world, name| {
                extract_mesh(mi, world, name, &mut out);
            });
        }
    }

    if out.is_empty() {
        for mi in 0..meshes_arr.len() {
            extract_mesh(mi, Mat4::IDENTITY, None, &mut out);
        }
    }

    if out.is_empty() {
        return Err("No valid triangle meshes found in glTF/GLB".to_string());
    }
    Ok(out)
}
