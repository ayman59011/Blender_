use crate::math::{Mat4, Vec2, Vec3};
use crate::mesh::{Mesh, Vertex};
use crate::scene::SceneObject;
use std::collections::HashMap;
use std::fmt::Write as _;

pub struct ImportedObject {
    pub name: String,
    pub mesh: Mesh,
    pub color: [f32; 3],
}

/// Parses Wavefront OBJ text (supports multi-object `o`/`g`, negative indices, n-gons, missing normals/UVs).
pub fn parse_obj(input: &str) -> Result<Vec<ImportedObject>, String> {
    let mut positions: Vec<Vec3> = Vec::new();
    let mut normals: Vec<Vec3> = Vec::new();
    let mut uvs: Vec<Vec2> = Vec::new();

    struct Builder {
        name: String,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
        cache: HashMap<(i32, i32, i32), u32>,
        has_normals: bool,
    }

    impl Builder {
        fn new(name: String) -> Self {
            Self {
                name,
                vertices: Vec::new(),
                indices: Vec::new(),
                cache: HashMap::new(),
                has_normals: true,
            }
        }
        fn finish(self) -> Option<ImportedObject> {
            if self.indices.len() < 3 {
                return None;
            }
            let mut mesh = Mesh::new(self.vertices, self.indices, self.has_normals);
            if !self.has_normals {
                mesh.compute_flat_normals();
            } else {
                mesh.rebuild_wire_indices();
            }
            Some(ImportedObject {
                name: self.name,
                mesh,
                color: [0.76, 0.76, 0.78],
            })
        }
    }

    let mut objects: Vec<ImportedObject> = Vec::new();
    let mut current = Builder::new("Imported_OBJ".to_string());

    let resolve_idx = |raw: &str, len: usize| -> Option<i32> {
        if raw.is_empty() {
            return None;
        }
        let v: i32 = raw.parse().ok()?;
        let resolved = if v > 0 {
            v - 1
        } else if v < 0 {
            len as i32 + v
        } else {
            return None;
        };
        if resolved >= 0 && (resolved as usize) < len {
            Some(resolved)
        } else {
            None
        }
    };

    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else {
            continue;
        };
        match tag {
            "v" => {
                let x = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let y = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let z = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                positions.push(Vec3::new(x, y, z));
            }
            "vn" => {
                let x = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let y = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0);
                let z = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                normals.push(Vec3::new(x, y, z).normalized_or(Vec3::Y));
            }
            "vt" => {
                let u = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let v = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                uvs.push(Vec2::new(u, v));
            }
            "o" | "g" => {
                let name = parts.collect::<Vec<_>>().join(" ");
                let next_name = if name.is_empty() {
                    format!("Object_{}", objects.len() + 1)
                } else {
                    name
                };
                if !current.indices.is_empty() {
                    if let Some(obj) = std::mem::replace(&mut current, Builder::new(next_name)).finish() {
                        objects.push(obj);
                    }
                } else {
                    current.name = next_name;
                }
            }
            "f" => {
                let mut face_verts: Vec<u32> = Vec::new();
                for token in parts {
                    let mut segs = token.split('/');
                    let Some(p_idx) = segs.next().and_then(|s| resolve_idx(s, positions.len())) else {
                        continue;
                    };
                    let uv_idx = segs
                        .next()
                        .and_then(|s| resolve_idx(s, uvs.len()))
                        .unwrap_or(-1);
                    let n_idx = segs
                        .next()
                        .and_then(|s| resolve_idx(s, normals.len()))
                        .unwrap_or(-1);
                    if n_idx < 0 {
                        current.has_normals = false;
                    }
                    let key = (p_idx, uv_idx, n_idx);
                    let v_id = *current.cache.entry(key).or_insert_with(|| {
                        let p = positions[p_idx as usize];
                        let uv = if uv_idx >= 0 {
                            uvs[uv_idx as usize]
                        } else {
                            Vec2::ZERO
                        };
                        let n = if n_idx >= 0 {
                            normals[n_idx as usize]
                        } else {
                            Vec3::Y
                        };
                        let id = current.vertices.len() as u32;
                        current.vertices.push(Vertex::new(p, n, uv));
                        id
                    });
                    face_verts.push(v_id);
                }
                if face_verts.len() >= 3 {
                    // Fan triangulation for quads & n-gons
                    for i in 1..(face_verts.len() - 1) {
                        current.indices.push(face_verts[0]);
                        current.indices.push(face_verts[i]);
                        current.indices.push(face_verts[i + 1]);
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(obj) = current.finish() {
        objects.push(obj);
    }

    if objects.is_empty() {
        return Err("No triangle faces found in OBJ file".to_string());
    }
    Ok(objects)
}

use crate::scene::Scene;

/// Exports effectively visible scene objects with full parent-child world transforms applied.
pub fn export_obj_scene(scene: &Scene) -> String {
    let mut out = String::from("# Exported from Blender Mobile RS (Rust 3D Engine)\n");
    let mut v_offset: usize = 1;

    for obj in &scene.objects {
        if !scene.is_object_effectively_visible(obj) {
            continue;
        }
        append_obj_mesh(&mut out, obj, scene.world_matrix(obj.id), &mut v_offset);
    }

    out
}

/// Exports visible scene objects to Wavefront OBJ format with local transforms applied.
pub fn export_obj(objects: &[SceneObject]) -> String {
    let mut out = String::from("# Exported from Blender Mobile RS (Rust 3D Engine)\n");
    let mut v_offset: usize = 1;

    for obj in objects {
        if !obj.visible {
            continue;
        }
        append_obj_mesh(&mut out, obj, obj.transform.to_mat4(), &mut v_offset);
    }

    out
}

fn append_obj_mesh(out: &mut String, obj: &SceneObject, model: Mat4, v_offset: &mut usize) {
    let clean_name: String = obj
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let _ = writeln!(out, "\no {}", clean_name);

    let nmat = model.normal_mat3();

    for v in &obj.mesh.vertices {
        let p = model.transform_point(v.position());
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", p.x, p.y, p.z);
    }
    for v in &obj.mesh.vertices {
        let _ = writeln!(out, "vt {:.6} {:.6}", v.uv[0], v.uv[1]);
    }
    for v in &obj.mesh.vertices {
        let n = v.norm();
        let wn = Vec3::new(
            nmat[0] * n.x + nmat[3] * n.y + nmat[6] * n.z,
            nmat[1] * n.x + nmat[4] * n.y + nmat[7] * n.z,
            nmat[2] * n.x + nmat[5] * n.y + nmat[8] * n.z,
        )
        .normalized_or(Vec3::Y);
        let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", wn.x, wn.y, wn.z);
    }
    for tri in obj.mesh.indices.chunks_exact(3) {
        let a = tri[0] as usize + *v_offset;
        let b = tri[1] as usize + *v_offset;
        let c = tri[2] as usize + *v_offset;
        let _ = writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
    }
    *v_offset += obj.mesh.vertices.len();
}
