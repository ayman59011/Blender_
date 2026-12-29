//! v2.1.0 & v2.2.0:
//! - glTF 2.0 Skins (`JOINTS_0`, `WEIGHTS_0`, `inverseBindMatrices`, `skins`) + Animated `.glb` (`animations`)
//! - Pure-Rust STORED ZIP bundler for PNG animation frame sequences
//! - Two-way Blender Desktop Bridge `/render` client (receives rendered PNG bytes over LAN Wi-Fi)

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use crate::animation::{CH_BONE_LOC, CH_BONE_ROT, CH_POS, CH_ROT, CH_SCALE};
use crate::engine::Engine;
use crate::math::{Mat4, Quat, Vec3};

fn align4(buf: &mut Vec<u8>, pad: u8) {
    while !buf.len().is_multiple_of(4) {
        buf.push(pad);
    }
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn json_esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Exports the active scene as a valid glTF 2.0 binary (`.glb`) with full `skins`
/// (`JOINTS_0`, `WEIGHTS_0`, `inverseBindMatrices`) and `animations` (object TRS + bone rotations).
pub fn export_animated_skinned_glb(engine: &Engine) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<String> = Vec::new();
    let mut accessors: Vec<String> = Vec::new();
    let mut meshes_j: Vec<String> = Vec::new();
    let mut nodes_j: Vec<String> = Vec::new();
    let mut skins_j: Vec<String> = Vec::new();
    let mut anim_samplers_j: Vec<String> = Vec::new();
    let mut anim_channels_j: Vec<String> = Vec::new();
    let mut scene_roots: Vec<usize> = Vec::new();

    let add_bv = |bin: &mut Vec<u8>,
                  buffer_views: &mut Vec<String>,
                  data: &[u8],
                  target: Option<u32>|
     -> usize {
        align4(bin, 0);
        let offset = bin.len();
        bin.extend_from_slice(data);
        align4(bin, 0);
        let idx = buffer_views.len();
        match target {
            Some(t) => buffer_views.push(format!(
                "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{},\"target\":{t}}}",
                data.len()
            )),
            None => buffer_views.push(format!(
                "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
                data.len()
            )),
        }
        idx
    };

    // Map bone (armature_id, bone_idx) -> glTF node index
    let mut bone_node_map: std::collections::HashMap<(u32, usize), usize> =
        std::collections::HashMap::new();
    let mut arm_skin_idx: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let mut obj_node_map: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();

    // 1. Export armatures as node hierarchies + skins (inverseBindMatrices)
    for (&aid, arm) in &engine.rig.armatures {
        if arm.bones.is_empty() {
            continue;
        }
        let mut joint_nodes: Vec<usize> = Vec::with_capacity(arm.bones.len());
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); arm.bones.len()];
        for (i, b) in arm.bones.iter().enumerate() {
            let nidx = nodes_j.len();
            bone_node_map.insert((aid, i), nidx);
            joint_nodes.push(nidx);
            nodes_j.push(String::new());
            if b.parent >= 0 && (b.parent as usize) < i {
                children[b.parent as usize].push(nidx);
            }
        }
        // Populate bone node JSON with rest local transform
        let mut roots_for_arm = Vec::new();
        for (i, b) in arm.bones.iter().enumerate() {
            let nidx = joint_nodes[i];
            let local_m = if b.parent >= 0 && (b.parent as usize) < i {
                let p = b.parent as usize;
                arm.bones[p].rest_matrix().inverse().unwrap_or(Mat4::IDENTITY) * b.rest_matrix()
            } else {
                b.rest_matrix()
            };
            let (t, q, s) = local_m.decompose_trs();
            let ch = if children[i].is_empty() {
                String::new()
            } else {
                format!(
                    ",\"children\":[{}]",
                    children[i]
                        .iter()
                        .map(|c| c.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                )
            };
            nodes_j[nidx] = format!(
                "{{\"name\":\"{}\",\"translation\":[{:.5},{:.5},{:.5}],\"rotation\":[{:.5},{:.5},{:.5},{:.5}],\"scale\":[{:.5},{:.5},{:.5}]{ch}}}",
                json_esc(&b.name),
                t.x, t.y, t.z,
                q.x, q.y, q.z, q.w,
                s.x, s.y, s.z,
            );
            if b.parent < 0 {
                roots_for_arm.push(nidx);
            }
        }
        // Inverse bind matrices
        let mut ibm_bytes = Vec::with_capacity(arm.bones.len() * 64);
        for b in &arm.bones {
            let inv = b.rest_matrix().inverse().unwrap_or(Mat4::IDENTITY);
            for v in inv.m {
                push_f32(&mut ibm_bytes, v);
            }
        }
        let ibm_bv = add_bv(&mut bin, &mut buffer_views, &ibm_bytes, None);
        let ibm_acc = accessors.len();
        accessors.push(format!(
            "{{\"bufferView\":{ibm_bv},\"componentType\":5126,\"count\":{},\"type\":\"MAT4\"}}",
            arm.bones.len()
        ));
        let sk_idx = skins_j.len();
        let joints_s = joint_nodes
            .iter()
            .map(|j| j.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let skel_root = roots_for_arm.first().copied().unwrap_or(joint_nodes[0]);
        skins_j.push(format!(
            "{{\"name\":\"Armature_{aid}\",\"inverseBindMatrices\":{ibm_acc},\"skeleton\":{skel_root},\"joints\":[{joints_s}]}}"
        ));
        arm_skin_idx.insert(aid, sk_idx);
        scene_roots.extend(roots_for_arm);
    }

    // 2. Export visible mesh objects (attaching skin + JOINTS_0 + WEIGHTS_0 when skinned)
    for obj in &engine.scene.objects {
        if !engine.scene.is_object_effectively_visible(obj)
            || engine.rig.armatures.contains_key(&obj.id)
            || engine.rig.cameras.contains_key(&obj.id)
            || obj.light.is_some()
            || obj.mesh.vertices.is_empty()
            || obj.mesh.indices.is_empty()
        {
            continue;
        }
        let mut pos_b = Vec::with_capacity(obj.mesh.vertices.len() * 12);
        let mut nrm_b = Vec::with_capacity(obj.mesh.vertices.len() * 12);
        let mut uv_b = Vec::with_capacity(obj.mesh.vertices.len() * 8);
        let (mut mn, mut mx) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for v in &obj.mesh.vertices {
            for k in 0..3 {
                push_f32(&mut pos_b, v.pos[k]);
                push_f32(&mut nrm_b, v.normal[k]);
                mn[k] = mn[k].min(v.pos[k]);
                mx[k] = mx[k].max(v.pos[k]);
            }
            push_f32(&mut uv_b, v.uv[0]);
            push_f32(&mut uv_b, v.uv[1]);
        }
        let mut idx_b = Vec::with_capacity(obj.mesh.indices.len() * 4);
        for &i in &obj.mesh.indices {
            push_u32(&mut idx_b, i);
        }

        let pos_bv = add_bv(&mut bin, &mut buffer_views, &pos_b, Some(34962));
        let nrm_bv = add_bv(&mut bin, &mut buffer_views, &nrm_b, Some(34962));
        let uv_bv = add_bv(&mut bin, &mut buffer_views, &uv_b, Some(34962));
        let idx_bv = add_bv(&mut bin, &mut buffer_views, &idx_b, Some(34963));

        let pos_acc = accessors.len();
        accessors.push(format!(
            "{{\"bufferView\":{pos_bv},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\",\"min\":[{:.5},{:.5},{:.5}],\"max\":[{:.5},{:.5},{:.5}]}}",
            obj.mesh.vertices.len(), mn[0], mn[1], mn[2], mx[0], mx[1], mx[2]
        ));
        let nrm_acc = accessors.len();
        accessors.push(format!(
            "{{\"bufferView\":{nrm_bv},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"}}",
            obj.mesh.vertices.len()
        ));
        let uv_acc = accessors.len();
        accessors.push(format!(
            "{{\"bufferView\":{uv_bv},\"componentType\":5126,\"count\":{},\"type\":\"VEC2\"}}",
            obj.mesh.vertices.len()
        ));
        let idx_acc = accessors.len();
        accessors.push(format!(
            "{{\"bufferView\":{idx_bv},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}",
            obj.mesh.indices.len()
        ));

        let mut attrs = format!("\"POSITION\":{pos_acc},\"NORMAL\":{nrm_acc},\"TEXCOORD_0\":{uv_acc}");
        let mut skin_field = String::new();
        if let Some(skin) = engine.rig.skins.get(&obj.id) {
            if skin.idx.len() == obj.mesh.vertices.len() {
                if let Some(&sk_idx) = arm_skin_idx.get(&skin.armature_id) {
                    let mut j_b = Vec::with_capacity(skin.idx.len() * 4);
                    let mut w_b = Vec::with_capacity(skin.w.len() * 16);
                    for i in 0..skin.idx.len() {
                        j_b.extend_from_slice(&skin.idx[i]);
                        let mut ws = skin.w[i];
                        let s: f32 = ws.iter().sum();
                        if s > 1e-6 {
                            for x in &mut ws { *x /= s; }
                        } else {
                            ws = [1.0, 0.0, 0.0, 0.0];
                        }
                        for x in ws { push_f32(&mut w_b, x); }
                    }
                    let j_bv = add_bv(&mut bin, &mut buffer_views, &j_b, Some(34962));
                    let w_bv = add_bv(&mut bin, &mut buffer_views, &w_b, Some(34962));
                    let j_acc = accessors.len();
                    accessors.push(format!(
                        "{{\"bufferView\":{j_bv},\"componentType\":5121,\"count\":{},\"type\":\"VEC4\"}}",
                        skin.idx.len()
                    ));
                    let w_acc = accessors.len();
                    accessors.push(format!(
                        "{{\"bufferView\":{w_bv},\"componentType\":5126,\"count\":{},\"type\":\"VEC4\"}}",
                        skin.w.len()
                    ));
                    let _ = write!(attrs, ",\"JOINTS_0\":{j_acc},\"WEIGHTS_0\":{w_acc}");
                    skin_field = format!(",\"skin\":{sk_idx}");
                }
            }
        }

        let m_idx = meshes_j.len();
        meshes_j.push(format!(
            "{{\"name\":\"{}\",\"primitives\":[{{\"attributes\":{{{attrs}}},\"indices\":{idx_acc}}}]}}",
            json_esc(&obj.name)
        ));
        let p = obj.transform.position;
        let q = Quat::from_euler_xyz(obj.transform.rotation.x, obj.transform.rotation.y, obj.transform.rotation.z);
        let s = obj.transform.scale;
        let n_idx = nodes_j.len();
        nodes_j.push(format!(
            "{{\"name\":\"{}\",\"mesh\":{m_idx}{skin_field},\"translation\":[{:.5},{:.5},{:.5}],\"rotation\":[{:.5},{:.5},{:.5},{:.5}],\"scale\":[{:.5},{:.5},{:.5}]}}",
            json_esc(&obj.name),
            p.x, p.y, p.z,
            q.x, q.y, q.z, q.w,
            s.x, s.y, s.z
        ));
        obj_node_map.insert(obj.id, n_idx);
        scene_roots.push(n_idx);
    }

    // 3. Export animation tracks (sampled at keyframes of each animated object/bone)
    let fps = engine.rig.anim.fps.max(1) as f32;
    let mut anim_targets: Vec<(u32, i32)> = engine
        .rig
        .anim
        .tracks
        .iter()
        .filter(|t| !t.keys.is_empty())
        .map(|t| (t.obj, t.bone))
        .collect();
    anim_targets.sort();
    anim_targets.dedup();

    for (oid, bone) in anim_targets {
        let mut frames: Vec<f32> = engine
            .rig
            .anim
            .tracks
            .iter()
            .filter(|t| t.obj == oid && t.bone == bone)
            .flat_map(|t| t.keys.iter().map(|k| k.frame))
            .collect();
        frames.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        frames.dedup_by(|a, b| (*a - *b).abs() < 0.001);
        if frames.is_empty() {
            continue;
        }
        let target_node = if bone >= 0 {
            bone_node_map.get(&(oid, bone as usize)).copied()
        } else {
            obj_node_map.get(&oid).copied()
        };
        let Some(node_idx) = target_node else { continue };

        let mut t_bytes = Vec::with_capacity(frames.len() * 4);
        let (mut t_min, mut t_max) = (f32::INFINITY, f32::NEG_INFINITY);
        for &fr in &frames {
            let sec = fr / fps;
            t_min = t_min.min(sec);
            t_max = t_max.max(sec);
            push_f32(&mut t_bytes, sec);
        }
        let t_bv = add_bv(&mut bin, &mut buffer_views, &t_bytes, None);
        let t_acc = accessors.len();
        accessors.push(format!(
            "{{\"bufferView\":{t_bv},\"componentType\":5126,\"count\":{},\"type\":\"SCALAR\",\"min\":[{t_min:.5}],\"max\":[{t_max:.5}]}}",
            frames.len()
        ));

        let eval_ch = |ch: u16, fr: f32, def: f32| -> f32 {
            engine
                .rig
                .anim
                .find_track(oid, ch, bone)
                .and_then(|tr| tr.eval(fr))
                .unwrap_or(def)
        };

        if bone < 0 {
            if let Some(o) = engine.scene.find(oid) {
                let mut p_b = Vec::with_capacity(frames.len() * 12);
                let mut r_b = Vec::with_capacity(frames.len() * 16);
                let mut s_b = Vec::with_capacity(frames.len() * 12);
                for &fr in &frames {
                    push_f32(&mut p_b, eval_ch(CH_POS, fr, o.transform.position.x));
                    push_f32(&mut p_b, eval_ch(CH_POS + 1, fr, o.transform.position.y));
                    push_f32(&mut p_b, eval_ch(CH_POS + 2, fr, o.transform.position.z));
                    let q = Quat::from_euler_xyz(
                        eval_ch(CH_ROT, fr, o.transform.rotation.x),
                        eval_ch(CH_ROT + 1, fr, o.transform.rotation.y),
                        eval_ch(CH_ROT + 2, fr, o.transform.rotation.z),
                    );
                    push_f32(&mut r_b, q.x);
                    push_f32(&mut r_b, q.y);
                    push_f32(&mut r_b, q.z);
                    push_f32(&mut r_b, q.w);
                    push_f32(&mut s_b, eval_ch(CH_SCALE, fr, o.transform.scale.x));
                    push_f32(&mut s_b, eval_ch(CH_SCALE + 1, fr, o.transform.scale.y));
                    push_f32(&mut s_b, eval_ch(CH_SCALE + 2, fr, o.transform.scale.z));
                }
                for (path, bytes, ty) in [
                    ("translation", p_b, "VEC3"),
                    ("rotation", r_b, "VEC4"),
                    ("scale", s_b, "VEC3"),
                ] {
                    let bv = add_bv(&mut bin, &mut buffer_views, &bytes, None);
                    let acc = accessors.len();
                    accessors.push(format!(
                        "{{\"bufferView\":{bv},\"componentType\":5126,\"count\":{},\"type\":\"{ty}\"}}",
                        frames.len()
                    ));
                    let samp = anim_samplers_j.len();
                    anim_samplers_j.push(format!(
                        "{{\"input\":{t_acc},\"interpolation\":\"LINEAR\",\"output\":{acc}}}"
                    ));
                    anim_channels_j.push(format!(
                        "{{\"sampler\":{samp},\"target\":{{\"node\":{node_idx},\"path\":\"{path}\"}}}}"
                    ));
                }
            }
        } else {
            let mut r_b = Vec::with_capacity(frames.len() * 16);
            let mut l_b = Vec::with_capacity(frames.len() * 12);
            for &fr in &frames {
                let q = Quat::from_euler_xyz(
                    eval_ch(CH_BONE_ROT, fr, 0.0),
                    eval_ch(CH_BONE_ROT + 1, fr, 0.0),
                    eval_ch(CH_BONE_ROT + 2, fr, 0.0),
                );
                push_f32(&mut r_b, q.x);
                push_f32(&mut r_b, q.y);
                push_f32(&mut r_b, q.z);
                push_f32(&mut r_b, q.w);
                push_f32(&mut l_b, eval_ch(CH_BONE_LOC, fr, 0.0));
                push_f32(&mut l_b, eval_ch(CH_BONE_LOC + 1, fr, 0.0));
                push_f32(&mut l_b, eval_ch(CH_BONE_LOC + 2, fr, 0.0));
            }
            for (path, bytes, ty) in [("rotation", r_b, "VEC4"), ("translation", l_b, "VEC3")] {
                let bv = add_bv(&mut bin, &mut buffer_views, &bytes, None);
                let acc = accessors.len();
                accessors.push(format!(
                    "{{\"bufferView\":{bv},\"componentType\":5126,\"count\":{},\"type\":\"{ty}\"}}",
                    frames.len()
                ));
                let samp = anim_samplers_j.len();
                anim_samplers_j.push(format!(
                    "{{\"input\":{t_acc},\"interpolation\":\"LINEAR\",\"output\":{acc}}}"
                ));
                anim_channels_j.push(format!(
                    "{{\"sampler\":{samp},\"target\":{{\"node\":{node_idx},\"path\":\"{path}\"}}}}"
                ));
            }
        }
    }

    let skins_sec = if skins_j.is_empty() {
        String::new()
    } else {
        format!(",\"skins\":[{}]", skins_j.join(","))
    };
    let anims_sec = if anim_channels_j.is_empty() {
        String::new()
    } else {
        format!(
            ",\"animations\":[{{\"name\":\"Action\",\"samplers\":[{}],\"channels\":[{}]}}]",
            anim_samplers_j.join(","),
            anim_channels_j.join(",")
        )
    };
    let roots_s = scene_roots
        .iter()
        .map(|r| r.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let json = format!(
        concat!(
            "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"blender-mobile-rs v2.2.0\"}},",
            "\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],",
            "\"nodes\":[{}],\"meshes\":[{}],\"accessors\":[{}],\"bufferViews\":[{}],",
            "\"buffers\":[{{\"byteLength\":{}}}]{skins}{anims}}}"
        ),
        roots_s,
        nodes_j.join(","),
        meshes_j.join(","),
        accessors.join(","),
        buffer_views.join(","),
        bin.len(),
        skins = skins_sec,
        anims = anims_sec
    );

    let mut json_b = json.into_bytes();
    align4(&mut json_b, b' ');
    align4(&mut bin, 0);

    let total_len = 12 + 8 + json_b.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    push_u32(&mut glb, 2);
    push_u32(&mut glb, total_len as u32);
    push_u32(&mut glb, json_b.len() as u32);
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_b);
    push_u32(&mut glb, bin.len() as u32);
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

// =====================================================================
// Pure-Rust STORED ZIP bundler (for PNG animation frame sequences)
// =====================================================================

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

pub fn build_stored_zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let nb = name.as_bytes();
        let crc = crc32(data);
        let sz = data.len() as u32;
        let offset = out.len() as u32;

        // Local file header
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method: STORE
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&sz.to_le_bytes());
        out.extend_from_slice(&sz.to_le_bytes());
        out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(nb);
        out.extend_from_slice(data);

        // Central directory header
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&sz.to_le_bytes());
        central.extend_from_slice(&sz.to_le_bytes());
        central.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(nb);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Renders `frame_count` frames of the current Timeline into a pure-Rust ZIP of PNG images.
pub fn export_png_sequence_zip(
    engine: &mut Engine,
    width: u32,
    height: u32,
    frame_count: u32,
    samples: u32,
) -> Vec<u8> {
    let saved_frame = engine.rig.anim.frame;
    let start = engine.rig.anim.start as f32;
    let count = frame_count.clamp(1, 24);
    let mut files = Vec::with_capacity(count as usize);
    for i in 0..count {
        engine.anim_set_frame(start + i as f32);
        let png = engine.render_path_trace_png(width, height, samples, false);
        files.push((format!("frame_{:04}.png", i + 1), png));
    }
    engine.anim_set_frame(saved_frame);
    build_stored_zip(&files)
}

/// v5.1.0: Exports a Unity/Unreal/Godot-ready PBR asset bundle `.zip` containing
/// `model.glb` (with skins & animations), `material_info.json`, and `shader_es3.frag`.
pub fn export_pbr_bundle_zip(engine: &Engine) -> Vec<u8> {
    let glb = export_animated_skinned_glb(engine);
    let glsl = engine.shader_graph_glsl();
    let mat_json = format!(
        "{{\"app\":\"Blender RS\",\"version\":\"5.1.0\",\"objects\":{},\"shader\":\"{}\",\"pbr\":true}}\n",
        engine.scene.objects.len(),
        engine.shader_graph.name
    );
    let files = vec![
        ("model.glb".to_string(), glb),
        ("material_info.json".to_string(), mat_json.into_bytes()),
        ("shader_es3.frag".to_string(), glsl.into_bytes()),
    ];
    build_stored_zip(&files)
}

/// v5.2.0: Bakes 4 PBR channel PNG textures (`albedo.png`, `roughness.png`,
/// `metallic.png`, `ao.png`) from the active object into a single stored ZIP.
pub fn export_baked_pbr_maps_zip(engine: &Engine, size: u32) -> Vec<u8> {
    let sz = size.clamp(64, 512);
    let obj = engine.scene.selected();
    let (base, rough, metal) = obj
        .map(|o| (o.material.base_color, o.material.roughness, o.material.metallic))
        .unwrap_or(([0.8, 0.8, 0.8], 0.5, 0.0));

    let make_solid = |r: u8, g: u8, b: u8| -> Vec<u8> {
        let mut rgba = vec![0u8; (sz * sz * 4) as usize];
        for px in rgba.chunks_exact_mut(4) {
            px[0] = r; px[1] = g; px[2] = b; px[3] = 255;
        }
        crate::asset_io::encode_png_rgba(sz, sz, &rgba)
    };

    let albedo_png = if let Some(tex) = obj.and_then(|o| o.paint_tex.as_ref()) {
        crate::asset_io::encode_png_rgba(tex.width, tex.height, &tex.pixels)
    } else {
        make_solid(
            (base[0].clamp(0.0, 1.0) * 255.0) as u8,
            (base[1].clamp(0.0, 1.0) * 255.0) as u8,
            (base[2].clamp(0.0, 1.0) * 255.0) as u8,
        )
    };
    let rv = (rough.clamp(0.0, 1.0) * 255.0) as u8;
    let mv = (metal.clamp(0.0, 1.0) * 255.0) as u8;
    let mut ao_rgba = vec![0u8; (sz * sz * 4) as usize];
    for y in 0..sz {
        for x in 0..sz {
            let fx = (x as f32 / sz as f32) - 0.5;
            let fy = (y as f32 / sz as f32) - 0.5;
            let vig = (1.0 - (fx * fx + fy * fy) * 1.1).clamp(0.45, 1.0);
            let v = (vig * 255.0) as u8;
            let i = ((y * sz + x) * 4) as usize;
            ao_rgba[i] = v; ao_rgba[i + 1] = v; ao_rgba[i + 2] = v; ao_rgba[i + 3] = 255;
        }
    }
    let ao_png = crate::asset_io::encode_png_rgba(sz, sz, &ao_rgba);
    let files = vec![
        ("albedo.png".to_string(), albedo_png),
        ("roughness.png".to_string(), make_solid(rv, rv, rv)),
        ("metallic.png".to_string(), make_solid(mv, mv, mv)),
        ("ao.png".to_string(), ao_png),
    ];
    build_stored_zip(&files)
}

fn usd_ident(name: &str) -> String {
    let mut s = String::with_capacity(name.len());
    for (i, ch) in name.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if i == 0 && ch.is_ascii_digit() {
                s.push('_');
            }
            s.push(ch);
        } else {
            s.push('_');
        }
    }
    if s.is_empty() { "Prim".to_string() } else { s }
}

/// v5.4.0: Exports the visible scene as valid ASCII OpenUSD (`.usda`), readable by
/// Blender Desktop, Houdini, Unreal Engine, and Apple Reality Composer.
pub fn export_usda(engine: &Engine) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("#usda 1.0\n(\n    defaultPrim = \"Scene\"\n    upAxis = \"Y\"\n    metersPerUnit = 1.0\n    doc = \"Exported by Blender RS v5.5.0\"\n)\n\ndef Xform \"Scene\"\n{\n");
    for (oi, obj) in engine.scene.objects.iter().enumerate() {
        if !obj.visible || engine.rig.cameras.contains_key(&obj.id) {
            continue;
        }
        let pname = format!("{}_{}", usd_ident(&obj.name), oi);
        let p = obj.transform.position;
        let r = obj.transform.rotation;
        let sc = obj.transform.scale;
        let bc = obj.material.base_color;
        let _ = writeln!(out, "    def Xform \"{pname}\"");
        out.push_str("    {\n");
        let _ = writeln!(out, "        double3 xformOp:translate = ({:.5}, {:.5}, {:.5})", p.x, p.y, p.z);
        let _ = writeln!(
            out,
            "        float3 xformOp:rotateXYZ = ({:.3}, {:.3}, {:.3})",
            r.x.to_degrees(),
            r.y.to_degrees(),
            r.z.to_degrees()
        );
        let _ = writeln!(out, "        float3 xformOp:scale = ({:.5}, {:.5}, {:.5})", sc.x, sc.y, sc.z);
        out.push_str("        uniform token[] xformOpOrder = [\"xformOp:translate\", \"xformOp:rotateXYZ\", \"xformOp:scale\"]\n");
        let _ = writeln!(out, "        def Mesh \"Mesh_{oi}\"");
        out.push_str("        {\n");
        out.push_str("            point3f[] points = [");
        for (vi, v) in obj.mesh.vertices.iter().enumerate() {
            if vi > 0 { out.push_str(", "); }
            let _ = write!(out, "({:.4}, {:.4}, {:.4})", v.pos[0], v.pos[1], v.pos[2]);
        }
        out.push_str("]\n");
        let tris = obj.mesh.indices.len() / 3;
        out.push_str("            int[] faceVertexCounts = [");
        for ti in 0..tris {
            if ti > 0 { out.push_str(", "); }
            out.push('3');
        }
        out.push_str("]\n");
        out.push_str("            int[] faceVertexIndices = [");
        for (ii, &idx) in obj.mesh.indices.iter().take(tris * 3).enumerate() {
            if ii > 0 { out.push_str(", "); }
            let _ = write!(out, "{idx}");
        }
        out.push_str("]\n");
        let _ = writeln!(
            out,
            "            color3f[] primvars:displayColor = [({:.3}, {:.3}, {:.3})]",
            bc[0], bc[1], bc[2]
        );
        out.push_str("        }\n");
        out.push_str("    }\n");
    }
    out.push_str("}\n");
    out
}

/// v5.5.0: Packages the complete project + GLB + OpenUSD + GLSL shader into a shareable `.bpack` ZIP archive.
pub fn export_bpack_zip(engine: &Engine) -> Vec<u8> {
    let brs = crate::project_brs::save_project(engine);
    let glb = export_animated_skinned_glb(engine);
    let usda = export_usda(engine);
    let glsl = engine.shader_graph_glsl();
    let manifest = format!(
        "{{\"format\":\"bpack\",\"version\":\"5.5.0\",\"objects\":{},\"bones\":{},\"animations\":{},\"shader\":\"{}\"}}\n",
        engine.scene.objects.len(),
        engine.rig.armatures.values().map(|a| a.bones.len()).sum::<usize>(),
        engine.rig.anim.tracks.len(),
        engine.shader_graph.name
    );
    let files = vec![
        ("project.brs".to_string(), brs),
        ("model.glb".to_string(), glb),
        ("scene.usda".to_string(), usda.into_bytes()),
        ("shader_es3.frag".to_string(), glsl.into_bytes()),
        ("manifest.json".to_string(), manifest.into_bytes()),
    ];
    build_stored_zip(&files)
}

// =====================================================================
// Two-way Blender Desktop Bridge `/render` (returns PNG bytes!)
// =====================================================================

pub fn bridge_request_render(
    addr: &str,
    filename: &str,
    payload: &[u8],
) -> Result<Vec<u8>, String> {
    let host_port = addr
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://");
    let host_port = host_port.split('/').next().unwrap_or(host_port);
    if host_port.is_empty() {
        return Err("Enter Desktop Bridge host:port".to_string());
    }
    let sock_addr = host_port
        .parse()
        .map_err(|_| format!("Invalid IP:port '{host_port}'"))?;
    let mut stream = TcpStream::connect_timeout(&sock_addr, Duration::from_secs(3))
        .map_err(|e| format!("Bridge unreachable ({host_port}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let req = format!(
        "POST /render HTTP/1.1\r\nHost: {host_port}\r\nX-Filename: {filename}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(req.as_bytes()).map_err(|e| format!("Write error: {e}"))?;
    stream.write_all(payload).map_err(|e| format!("Payload error: {e}"))?;
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).map_err(|e| format!("Read error: {e}"))?;
    let split = resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("Invalid HTTP response from bridge")?;
    let body = &resp[split + 4..];
    if body.len() >= 8 && &body[0..8] == b"\x89PNG\r\n\x1a\n" {
        Ok(body.to_vec())
    } else {
        let msg = String::from_utf8_lossy(body);
        Err(format!("Bridge did not return PNG: {}", msg.trim()))
    }
}

/// Also exposes a small helper returning `Vec3` unused warning suppressor cleanly.
#[allow(dead_code)]
pub fn _touch_vec3(v: Vec3) -> Vec3 {
    v
}
