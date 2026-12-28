pub mod camera;
pub mod edit;
pub mod engine;
pub mod format_gltf;
pub mod format_obj;
pub mod gl;
pub mod math;
pub mod mesh;
pub mod scene;

#[cfg(target_os = "android")]
pub mod jni_bridge;
#[cfg(target_os = "android")]
pub mod renderer;

#[cfg(test)]
mod tests {
    use crate::edit;
    use crate::engine::Engine;
    use crate::format_gltf::parse_gltf_or_glb;
    use crate::format_obj::{export_obj, parse_obj};
    use crate::math::{Mat4, Quat, Ray, Vec3};
    use crate::mesh::Mesh;
    use crate::scene::{Scene, ToolMode};

    #[test]
    fn test_matrix_inverse_and_quat() {
        let q = Quat::from_euler_xyz(0.3, -0.7, 1.1);
        let m = Mat4::from_trs(Vec3::new(2.0, -3.0, 5.0), q, Vec3::new(1.5, 2.0, 0.5));
        let inv = m.inverse().expect("invertible");
        let id = m * inv;
        for r in 0..4 {
            for c in 0..4 {
                let expected = if r == c { 1.0 } else { 0.0 };
                assert!((id.m[c * 4 + r] - expected).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn test_all_primitives_valid() {
        let prims = [
            Mesh::cube(2.0),
            Mesh::plane(2.0, 3),
            Mesh::uv_sphere(1.0, 16, 12),
            Mesh::icosphere(1.0, 2),
            Mesh::cylinder(0.8, 2.0, 16),
            Mesh::cone(0.9, 2.0, 16),
            Mesh::torus(1.0, 0.3, 18, 10),
        ];
        for (i, m) in prims.iter().enumerate() {
            assert!(!m.vertices.is_empty(), "prim {i} vertices empty");
            assert!(m.tri_count() >= 2, "prim {i} too few tris");
            assert!(!m.wire_indices.is_empty(), "prim {i} wire indices empty");
            assert!(m.bounds().is_valid(), "prim {i} invalid bounds");
        }
    }

    #[test]
    fn test_obj_roundtrip_and_ngon() {
        let mut scene = Scene::default();
        scene.add_primitive(5); // Torus
        let obj_text = export_obj(&scene.objects);
        let parsed = parse_obj(&obj_text).expect("parse exported OBJ");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].mesh.tri_count(), scene.objects[0].mesh.tri_count());
        assert_eq!(parsed[1].mesh.tri_count(), scene.objects[1].mesh.tri_count());

        // Quad + negative indices + missing normals
        let custom = "o Quad\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf -4 -3 -2 -1\n";
        let q = parse_obj(custom).expect("parse quad OBJ");
        assert_eq!(q[0].mesh.tri_count(), 2);
    }

    #[test]
    fn test_glb_v2_triangle_import() {
        // Minimal valid GLB v2 binary with 1 triangle
        let mut bin = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        for idx in [0u16, 1, 2, 0] {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        let json = r#"{
            "asset": {"version": "2.0"},
            "buffers": [{"byteLength": 44}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 36},
                {"buffer": 0, "byteOffset": 36, "byteLength": 6}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}
            ],
            "materials": [
                {"pbrMetallicRoughness": {"baseColorFactor": [1.0, 0.5, 0.1, 1.0]}}
            ],
            "meshes": [{
                "name": "TestTri",
                "primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]
            }],
            "nodes": [{"mesh": 0, "translation": [2.0, 3.0, 4.0]}],
            "scenes": [{"nodes": [0]}],
            "scene": 0
        }"#;
        let mut json_bytes = json.as_bytes().to_vec();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);

        let objs = parse_gltf_or_glb(&glb).expect("parse GLB");
        assert_eq!(objs.len(), 1);
        assert_eq!(objs[0].name, "TestTri");
        assert_eq!(objs[0].mesh.tri_count(), 1);
        assert!((objs[0].mesh.vertices[0].pos[0] - 2.0).abs() < 1e-4);
        assert!((objs[0].color[0] - 1.0).abs() < 1e-3);
        assert!((objs[0].color[1] - 0.5).abs() < 1e-3);
    }

    #[test]
    fn test_mesh_edits_and_undo() {
        let mut engine = Engine::default();
        let orig_tris = engine.scene.selected().unwrap().mesh.tri_count();
        assert_eq!(orig_tris, 12);

        engine.edit_action(0).expect("subdivide");
        assert_eq!(engine.scene.selected().unwrap().mesh.tri_count(), 48);

        assert!(engine.scene.undo());
        assert_eq!(engine.scene.selected().unwrap().mesh.tri_count(), 12);

        assert!(engine.scene.redo());
        assert_eq!(engine.scene.selected().unwrap().mesh.tri_count(), 48);

        let mesh = engine.scene.selected_mut().unwrap().mesh_mut();
        edit::smooth_vertices(mesh, 0.5, 2);
        edit::mirror_x(mesh);
        edit::twist_y(mesh, 0.4);
        edit::center_origin(mesh);
        assert!(mesh.bounds().center().length() < 1e-3);
    }

    #[test]
    fn test_ray_pick_and_state_json() {
        let mut engine = Engine::default();
        engine.tool = ToolMode::Select;
        let hit = engine.pick_object_ray(Ray::new(Vec3::new(0.0, 0.9, 5.0), Vec3::new(0.0, 0.0, -1.0)));
        assert_eq!(hit, engine.scene.selected_id);

        let miss = engine.pick_object_ray(Ray::new(Vec3::new(10.0, 10.0, 5.0), Vec3::new(0.0, 0.0, -1.0)));
        assert_eq!(miss, None);

        let json = engine.state_json(59.4);
        assert!(json.contains("\"selName\":\"Cube\""));
        assert!(json.contains("\"tris\":12"));
        assert!(json.contains("\"stateVersion\":"));
        assert!(json.contains("\"undoCount\":"));
    }

    #[test]
    fn test_cow_undo_and_trim_and_outline_normals() {
        use std::sync::Arc;
        let mut engine = Engine::default();
        let orig_ptr = Arc::as_ptr(&engine.scene.selected().unwrap().mesh);

        // Moving/material edit + undo shares the exact same Arc<Mesh> allocation
        engine.scene.push_undo();
        engine.scene.selected_mut().unwrap().transform.position.x = 3.0;
        engine.scene.push_undo();
        engine.scene.selected_mut().unwrap().material.base_color = [1.0, 0.2, 0.1];
        assert_eq!(Arc::as_ptr(&engine.scene.selected().unwrap().mesh), orig_ptr);
        assert_eq!(engine.scene.undo_count(), 2);

        // Duplicate shares mesh allocation until mutated
        engine.scene.duplicate_selected();
        assert_eq!(Arc::as_ptr(&engine.scene.selected().unwrap().mesh), orig_ptr);

        // Geometry edit triggers CoW clone on the edited object only
        engine.edit_action(0).expect("subdivide");
        assert_ne!(Arc::as_ptr(&engine.scene.selected().unwrap().mesh), orig_ptr);
        assert_eq!(Arc::as_ptr(&engine.scene.objects[0].mesh), orig_ptr);

        // Trim undo under memory pressure
        engine.scene.trim_undo_keep(2);
        assert!(engine.scene.undo_count() <= 2);

        // Cube corner outline_normals should all point diagonally outward (~0.577 on each axis)
        let cube = Mesh::cube(2.0);
        for v in &cube.vertices {
            let on = Vec3::new(v.outline_normal[0], v.outline_normal[1], v.outline_normal[2]);
            let expected = v.position().normalized();
            assert!((on - expected).length() < 1e-3, "corner normal mismatch: {on:?} vs {expected:?}");
        }
    }
}
