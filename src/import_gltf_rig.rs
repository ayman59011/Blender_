//! v3.2.0: Pure-Rust glTF 2.0 Rigged & Animated `.glb` Importer.
//! Parses `skins` (`joints`, `inverseBindMatrices`), `JOINTS_0`/`WEIGHTS_0`, and
//! `animations` (`translation`, `rotation`, `scale`) directly into `ArmatureData`, `SkinData`,
//! and `Animation` tracks for full round-trip compatibility with Blender Desktop!

use std::collections::HashMap;

use crate::animation::{CH_BONE_LOC, CH_BONE_ROT, CH_POS, CH_ROT, CH_SCALE, Interp};
use crate::armature::{ArmatureData, Bone, SkinData, MAX_BONES};
use crate::engine::Engine;
use crate::math::{Mat4, Quat, Vec3};
use crate::mesh::{Mesh, Vertex};

#[allow(dead_code)]
#[derive(Clone, Debug)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(kvs) => kvs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[J]> {
        match self { J::Arr(a) => Some(a), _ => None }
    }
    fn as_str(&self) -> Option<&str> {
        match self { J::Str(s) => Some(s), _ => None }
    }
    fn as_f64(&self) -> Option<f64> {
        match self { J::Num(n) => Some(*n), _ => None }
    }
    fn as_usize(&self) -> Option<usize> {
        self.as_f64().map(|n| n.max(0.0) as usize)
    }
}

struct JP<'a> { b: &'a [u8], i: usize }
impl<'a> JP<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> { self.ws(); self.b.get(self.i).copied() }
    fn parse(&mut self) -> Result<J, String> {
        match self.peek() {
            Some(b'{') => {
                self.i += 1;
                let mut out = Vec::new();
                if self.peek() == Some(b'}') { self.i += 1; return Ok(J::Obj(out)); }
                loop {
                    let k = match self.parse_str()? { J::Str(s) => s, _ => unreachable!() };
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') { return Err("Expected ':'".to_string()); }
                    self.i += 1;
                    let v = self.parse()?;
                    out.push((k, v));
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b'}') => { self.i += 1; break; }
                        _ => return Err("Expected ',' or '}'".to_string()),
                    }
                }
                Ok(J::Obj(out))
            }
            Some(b'[') => {
                self.i += 1;
                let mut out = Vec::new();
                if self.peek() == Some(b']') { self.i += 1; return Ok(J::Arr(out)); }
                loop {
                    out.push(self.parse()?);
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b']') => { self.i += 1; break; }
                        _ => return Err("Expected ',' or ']'".to_string()),
                    }
                }
                Ok(J::Arr(out))
            }
            Some(b'"') => self.parse_str(),
            Some(b't') => { self.i += 4; Ok(J::Bool(true)) }
            Some(b'f') => { self.i += 5; Ok(J::Bool(false)) }
            Some(b'n') => { self.i += 4; Ok(J::Null) }
            Some(b'-' | b'0'..=b'9') => {
                let s = self.i;
                while self.i < self.b.len()
                    && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.b[s..self.i]).map_err(|_| "bad num")?;
                t.parse::<f64>().map(J::Num).map_err(|_| "bad float".to_string())
            }
            _ => Err("Unexpected JSON token".to_string()),
        }
    }
    fn parse_str(&mut self) -> Result<J, String> {
        self.ws();
        if self.b.get(self.i) != Some(&b'"') { return Err("Expected '\"'".to_string()); }
        self.i += 1;
        let mut s = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => return Ok(J::Str(s)),
                b'\\' => {
                    let e = *self.b.get(self.i).ok_or("bad escape")?;
                    self.i += 1;
                    match e {
                        b'"' | b'\\' | b'/' => s.push(e as char),
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        _ => s.push(' '),
                    }
                }
                _ => s.push(c as char),
            }
        }
        Err("Unterminated string".to_string())
    }
}

fn read_f32_acc(root: &J, bin: &[u8], acc_idx: usize) -> Vec<f32> {
    let Some(acc) = root.get("accessors").and_then(J::as_arr).and_then(|a| a.get(acc_idx)) else {
        return Vec::new();
    };
    let count = acc.get("count").and_then(J::as_usize).unwrap_or(0);
    let comp_n = match acc.get("type").and_then(J::as_str).unwrap_or("SCALAR") {
        "VEC2" => 2, "VEC3" => 3, "VEC4" => 4, "MAT4" => 16, _ => 1,
    };
    let Some(bv_idx) = acc.get("bufferView").and_then(J::as_usize) else { return Vec::new() };
    let Some(bv) = root.get("bufferViews").and_then(J::as_arr).and_then(|a| a.get(bv_idx)) else { return Vec::new() };
    let off = bv.get("byteOffset").and_then(J::as_usize).unwrap_or(0)
        + acc.get("byteOffset").and_then(J::as_usize).unwrap_or(0);
    let total = count * comp_n;
    let mut out = Vec::with_capacity(total);
    for k in 0..total {
        let p = off + k * 4;
        if p + 4 > bin.len() { break; }
        out.push(f32::from_le_bytes([bin[p], bin[p + 1], bin[p + 2], bin[p + 3]]));
    }
    out
}

fn read_u32_acc(root: &J, bin: &[u8], acc_idx: usize) -> Vec<u32> {
    let Some(acc) = root.get("accessors").and_then(J::as_arr).and_then(|a| a.get(acc_idx)) else {
        return Vec::new();
    };
    let count = acc.get("count").and_then(J::as_usize).unwrap_or(0);
    let ct = acc.get("componentType").and_then(J::as_usize).unwrap_or(5125);
    let comp_n = match acc.get("type").and_then(J::as_str).unwrap_or("SCALAR") {
        "VEC4" => 4, _ => 1,
    };
    let Some(bv_idx) = acc.get("bufferView").and_then(J::as_usize) else { return Vec::new() };
    let Some(bv) = root.get("bufferViews").and_then(J::as_arr).and_then(|a| a.get(bv_idx)) else { return Vec::new() };
    let off = bv.get("byteOffset").and_then(J::as_usize).unwrap_or(0)
        + acc.get("byteOffset").and_then(J::as_usize).unwrap_or(0);
    let total = count * comp_n;
    let mut out = Vec::with_capacity(total);
    for k in 0..total {
        match ct {
            5121 => {
                if off + k >= bin.len() { break; }
                out.push(bin[off + k] as u32);
            }
            5123 => {
                let p = off + k * 2;
                if p + 2 > bin.len() { break; }
                out.push(u16::from_le_bytes([bin[p], bin[p + 1]]) as u32);
            }
            _ => {
                let p = off + k * 4;
                if p + 4 > bin.len() { break; }
                out.push(u32::from_le_bytes([bin[p], bin[p + 1], bin[p + 2], bin[p + 3]]));
            }
        }
    }
    out
}

/// Imports a rigged & animated `.glb` binary into `engine`, creating real `ArmatureData`,
/// `SkinData` (wired to GPU LBS), and `Animation` tracks (wired to Timeline & Graph Editor).
pub fn import_rigged_glb(engine: &mut Engine, bytes: &[u8]) -> Result<String, String> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err("Not a valid GLB binary file".to_string());
    }
    let mut pos = 12usize;
    let mut json_bytes: Option<&[u8]> = None;
    let mut bin_bytes: &[u8] = &[];
    while pos + 8 <= bytes.len() {
        let len = u32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        pos += 8;
        if pos + len > bytes.len() { break; }
        if kind == b"JSON" { json_bytes = Some(&bytes[pos..pos + len]); }
        else if kind == b"BIN\0" { bin_bytes = &bytes[pos..pos + len]; }
        pos += len;
    }
    let jraw = json_bytes.ok_or("GLB missing JSON chunk")?;
    let root = JP { b: jraw, i: 0 }.parse()?;
    let nodes = root.get("nodes").and_then(J::as_arr).unwrap_or(&[]);

    // Build parent lookup across all glTF nodes
    let mut parent_of: HashMap<usize, usize> = HashMap::new();
    for (ni, n) in nodes.iter().enumerate() {
        if let Some(chs) = n.get("children").and_then(J::as_arr) {
            for c in chs {
                if let Some(ci) = c.as_usize() {
                    parent_of.insert(ci, ni);
                }
            }
        }
    }

    let mut skin_to_arm_id: HashMap<usize, u32> = HashMap::new();
    let mut node_to_bone: HashMap<usize, (u32, i32)> = HashMap::new();
    let mut imported_bones = 0usize;
    let mut imported_skins = 0usize;
    let mut imported_objs = 0usize;
    let mut imported_keys = 0usize;

    engine.scene.push_undo();

    // 1. Import skins -> ArmatureData
    if let Some(skins) = root.get("skins").and_then(J::as_arr) {
        for (si, sk) in skins.iter().enumerate() {
            let Some(joints) = sk.get("joints").and_then(J::as_arr) else { continue };
            if joints.is_empty() { continue; }
            let ibm_floats = sk
                .get("inverseBindMatrices")
                .and_then(J::as_usize)
                .map(|acc| read_f32_acc(&root, bin_bytes, acc))
                .unwrap_or_default();

            let mut arm = ArmatureData::default();
            let mut node_to_bi: HashMap<usize, usize> = HashMap::new();
            let mut mesh = Mesh::icosphere(0.08, 1);
            mesh.bump_revision();
            let arm_id = engine.scene.add_object_no_undo("ImportedArmature", mesh);

            for (bi, jv) in joints.iter().take(MAX_BONES).enumerate() {
                let nidx = jv.as_usize().unwrap_or(0);
                let name = nodes
                    .get(nidx)
                    .and_then(|n| n.get("name"))
                    .and_then(J::as_str)
                    .unwrap_or("Bone");
                let parent = parent_of
                    .get(&nidx)
                    .and_then(|pn| node_to_bi.get(pn).copied())
                    .map(|p| p as i32)
                    .unwrap_or(-1);
                let rest = if ibm_floats.len() >= (bi + 1) * 16 {
                    let mut m = [0.0f32; 16];
                    m.copy_from_slice(&ibm_floats[bi * 16..(bi + 1) * 16]);
                    Mat4::from_cols_array(m).inverse().unwrap_or(Mat4::IDENTITY)
                } else {
                    Mat4::IDENTITY
                };
                let head = rest.transform_point(Vec3::ZERO);
                let tail = rest.transform_point(Vec3::new(0.0, 0.5, 0.0));
                arm.bones.push(Bone::new(name, parent, head, tail));
                node_to_bi.insert(nidx, bi);
                node_to_bone.insert(nidx, (arm_id, bi as i32));
                imported_bones += 1;
            }
            engine.rig.armatures.insert(arm_id, arm);
            skin_to_arm_id.insert(si, arm_id);
        }
    }

    // 2. Import mesh nodes (+ JOINTS_0 / WEIGHTS_0 skin bindings)
    let mut node_to_obj_id: HashMap<usize, u32> = HashMap::new();
    let meshes = root.get("meshes").and_then(J::as_arr).unwrap_or(&[]);
    for (ni, n) in nodes.iter().enumerate() {
        let Some(mi) = n.get("mesh").and_then(J::as_usize) else { continue };
        let Some(mobj) = meshes.get(mi) else { continue };
        let Some(prim) = mobj.get("primitives").and_then(J::as_arr).and_then(|a| a.first()) else { continue };
        let Some(attrs) = prim.get("attributes") else { continue };
        let Some(pos_acc) = attrs.get("POSITION").and_then(J::as_usize) else { continue };
        let pos_f = read_f32_acc(&root, bin_bytes, pos_acc);
        let vc = pos_f.len() / 3;
        if vc == 0 { continue; }
        let nrm_f = attrs.get("NORMAL").and_then(J::as_usize).map(|a| read_f32_acc(&root, bin_bytes, a)).unwrap_or_default();
        let uv_f = attrs.get("TEXCOORD_0").and_then(J::as_usize).map(|a| read_f32_acc(&root, bin_bytes, a)).unwrap_or_default();
        let idx_u = prim.get("indices").and_then(J::as_usize).map(|a| read_u32_acc(&root, bin_bytes, a)).unwrap_or_else(|| (0..vc as u32).collect());

        let mut verts = Vec::with_capacity(vc);
        for i in 0..vc {
            let p = [pos_f[i * 3], pos_f[i * 3 + 1], pos_f[i * 3 + 2]];
            let nr = if nrm_f.len() >= (i + 1) * 3 { [nrm_f[i * 3], nrm_f[i * 3 + 1], nrm_f[i * 3 + 2]] } else { [0.0, 1.0, 0.0] };
            let uv = if uv_f.len() >= (i + 1) * 2 { [uv_f[i * 2], uv_f[i * 2 + 1]] } else { [0.0, 0.0] };
            verts.push(Vertex { pos: p, normal: nr, uv, outline_normal: nr });
        }
        let mut mesh = Mesh::new(verts, idx_u, true);
        mesh.bump_revision();
        let name = n.get("name").and_then(J::as_str).unwrap_or("ImportedRig");
        let oid = engine.scene.add_object_no_undo(name, mesh);
        if let Some(o) = engine.scene.find_mut(oid) {
            if let Some(tr) = n.get("translation").and_then(J::as_arr) {
                if tr.len() >= 3 {
                    o.transform.position = Vec3::new(
                        tr[0].as_f64().unwrap_or(0.0) as f32,
                        tr[1].as_f64().unwrap_or(0.0) as f32,
                        tr[2].as_f64().unwrap_or(0.0) as f32,
                    );
                }
            }
            if let Some(rt) = n.get("rotation").and_then(J::as_arr) {
                if rt.len() >= 4 {
                    let q = Quat::new(
                        rt[0].as_f64().unwrap_or(0.0) as f32,
                        rt[1].as_f64().unwrap_or(0.0) as f32,
                        rt[2].as_f64().unwrap_or(0.0) as f32,
                        rt[3].as_f64().unwrap_or(1.0) as f32,
                    );
                    o.transform.rotation = q.to_euler_xyz();
                }
            }
            if let Some(sc) = n.get("scale").and_then(J::as_arr) {
                if sc.len() >= 3 {
                    o.transform.scale = Vec3::new(
                        sc[0].as_f64().unwrap_or(1.0) as f32,
                        sc[1].as_f64().unwrap_or(1.0) as f32,
                        sc[2].as_f64().unwrap_or(1.0) as f32,
                    );
                }
            }
        }
        // Attach SkinData when JOINTS_0 + WEIGHTS_0 + skin are present
        if let (Some(sk_i), Some(ja), Some(wa)) = (
            n.get("skin").and_then(J::as_usize),
            attrs.get("JOINTS_0").and_then(J::as_usize),
            attrs.get("WEIGHTS_0").and_then(J::as_usize),
        ) {
            if let Some(&arm_id) = skin_to_arm_id.get(&sk_i) {
                let ju = read_u32_acc(&root, bin_bytes, ja);
                let wf = read_f32_acc(&root, bin_bytes, wa);
                let mut skin = SkinData::empty(arm_id, vc);
                for i in 0..vc {
                    if ju.len() >= (i + 1) * 4 && wf.len() >= (i + 1) * 4 {
                        skin.idx[i] = [ju[i * 4] as u8, ju[i * 4 + 1] as u8, ju[i * 4 + 2] as u8, ju[i * 4 + 3] as u8];
                        skin.w[i] = [wf[i * 4], wf[i * 4 + 1], wf[i * 4 + 2], wf[i * 4 + 3]];
                    }
                }
                skin.normalize();
                engine.rig.skins.insert(oid, skin);
                imported_skins += 1;
            }
        }
        node_to_obj_id.insert(ni, oid);
        engine.scene.select_only(oid);
        imported_objs += 1;
    }

    // 3. Import animation channels & samplers -> Timeline tracks
    let fps = engine.rig.anim.fps.max(1) as f32;
    if let Some(anims) = root.get("animations").and_then(J::as_arr) {
        for anim in anims {
            let samplers = anim.get("samplers").and_then(J::as_arr).unwrap_or(&[]);
            let channels = anim.get("channels").and_then(J::as_arr).unwrap_or(&[]);
            for ch in channels {
                let Some(samp_i) = ch.get("sampler").and_then(J::as_usize) else { continue };
                let Some(samp) = samplers.get(samp_i) else { continue };
                let Some(tgt) = ch.get("target") else { continue };
                let Some(node_i) = tgt.get("node").and_then(J::as_usize) else { continue };
                let path = tgt.get("path").and_then(J::as_str).unwrap_or("");
                let times = samp.get("input").and_then(J::as_usize).map(|a| read_f32_acc(&root, bin_bytes, a)).unwrap_or_default();
                let vals = samp.get("output").and_then(J::as_usize).map(|a| read_f32_acc(&root, bin_bytes, a)).unwrap_or_default();
                if times.is_empty() || vals.is_empty() { continue; }

                let (oid, bone) = if let Some(&pair) = node_to_bone.get(&node_i) {
                    pair
                } else if let Some(&o) = node_to_obj_id.get(&node_i) {
                    (o, -1)
                } else {
                    continue;
                };

                for (k, &sec) in times.iter().enumerate() {
                    let fr = (sec * fps).max(0.0);
                    match path {
                        "translation" if vals.len() >= (k + 1) * 3 => {
                            let base = if bone >= 0 { CH_BONE_LOC } else { CH_POS };
                            for c in 0..3 {
                                engine.rig.anim.track_mut(oid, base + c, bone).set_key(fr, vals[k * 3 + c as usize], Interp::Linear);
                                imported_keys += 1;
                            }
                        }
                        "rotation" if vals.len() >= (k + 1) * 4 => {
                            let q = Quat::new(vals[k * 4], vals[k * 4 + 1], vals[k * 4 + 2], vals[k * 4 + 3]);
                            let e = q.to_euler_xyz();
                            let base = if bone >= 0 { CH_BONE_ROT } else { CH_ROT };
                            for (c, v) in [e.x, e.y, e.z].into_iter().enumerate() {
                                engine.rig.anim.track_mut(oid, base + c as u16, bone).set_key(fr, v, Interp::Linear);
                                imported_keys += 1;
                            }
                        }
                        "scale" if bone < 0 && vals.len() >= (k + 1) * 3 => {
                            for c in 0..3 {
                                engine.rig.anim.track_mut(oid, CH_SCALE + c, -1).set_key(fr, vals[k * 3 + c as usize], Interp::Linear);
                                imported_keys += 1;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    let msg = format!(
        "Imported Rigged GLB: {imported_objs} mesh, {imported_skins} skin, {imported_bones} bones, {imported_keys} keys"
    );
    engine.status_message = msg.clone();
    engine.bump_overlay();
    engine.mark_dirty();
    Ok(msg)
}
