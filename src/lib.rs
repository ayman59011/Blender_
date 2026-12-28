pub mod camera;
pub mod edit;
pub mod engine;
pub mod format_gltf;
pub mod format_obj;
pub mod gl;
pub mod math;
pub mod mesh;
pub mod project_brs;
pub mod scene;

#[cfg(target_os = "android")]
pub mod jni_bridge;
#[cfg(target_os = "android")]
pub mod renderer;

#[cfg(test)]
mod tests {
    use crate::camera::{OrbitCamera, UpAxis};
    use crate::edit;
    use crate::engine::Engine;
    use crate::format_gltf::parse_gltf_or_glb;
    use crate::format_obj::{export_obj, export_obj_scene, parse_obj};
    use crate::math::{Mat4, Quat, Ray, Vec3, PI};
    use crate::mesh::Mesh;
    use crate::project_brs;
    use crate::scene::{Scene, ToolMode, TransformSpace};
    use std::sync::Arc;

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
    fn test_decompose_trs_positive_and_negative_scale() {
        let orig_t = Vec3::new(3.5, -1.2, 4.8);
        let orig_q = Quat::from_euler_xyz(0.4, -0.9, 0.25);
        let orig_s = Vec3::new(1.5, 2.2, 0.7);
        let m = Mat4::from_trs(orig_t, orig_q, orig_s);
        let (t, q, s) = m.decompose_trs();
        assert!((t - orig_t).length() < 1e-4);
        assert!((s - orig_s).length() < 1e-4);
        let recon = Mat4::from_trs(t, q, s);
        for i in 0..16 {
            assert!((recon.m[i] - m.m[i]).abs() < 1e-4);
        }

        // Mirrored (negative determinant) transform
        let neg_m = Mat4::from_trs(Vec3::new(-1.0, 2.0, 0.0), orig_q, Vec3::new(-2.0, 1.0, 3.0));
        assert!(neg_m.determinant3() < 0.0);
        let (nt, nq, ns) = neg_m.decompose_trs();
        let neg_recon = Mat4::from_trs(nt, nq, ns);
        for i in 0..16 {
            assert!((neg_recon.m[i] - neg_m.m[i]).abs() < 1e-4);
        }
    }

    #[test]
    fn test_camera_yup_and_zup_presets_and_top_pan() {
        let mut cam = OrbitCamera::default();
        cam.up_axis = UpAxis::ZUp;
        cam.target = Vec3::ZERO;
        cam.distance = 5.0;

        cam.set_preset(0); // Front: -Y looking +Y in Z-Up
        assert!(cam.eye().y < -4.0);
        assert!(cam.forward().y > 0.9);

        cam.set_preset(2); // Top: +Z looking -Z in Z-Up
        assert!(cam.eye().z > 4.0);
        assert!(cam.right().length() > 0.99);
        assert!(cam.up().length() > 0.99);

        cam.up_axis = UpAxis::YUp;
        cam.set_preset(2); // Top: +Y looking -Y in Y-Up
        assert!(cam.eye().y > 4.0);
        assert!(cam.right().length() > 0.99);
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

        let scene_obj = export_obj_scene(&scene);
        assert!(scene_obj.contains("o Cube"));
        assert!(scene_obj.contains("o Torus"));

        let custom = "o Quad\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf -4 -3 -2 -1\n";
        let q = parse_obj(custom).expect("parse quad OBJ");
        assert_eq!(q[0].mesh.tri_count(), 2);
    }

    #[test]
    fn test_glb_v2_triangle_import() {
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
        while !json_bytes.len().is_multiple_of(4) {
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
        assert_eq!(hit, engine.scene.active_id);

        let miss = engine.pick_object_ray(Ray::new(Vec3::new(10.0, 10.0, 5.0), Vec3::new(0.0, 0.0, -1.0)));
        assert_eq!(miss, None);

        let json = engine.state_json(59.4);
        assert!(json.contains("\"selName\":\"Cube\""));
        assert!(json.contains("\"tris\":12"));
        assert!(json.contains("\"stateVersion\":"));
        assert!(json.contains("\"collections\":["));
        assert!(json.contains("\"upAxis\":0"));
    }

    #[test]
    fn test_cow_undo_and_trim_and_outline_normals() {
        let mut engine = Engine::default();
        let orig_ptr = Arc::as_ptr(&engine.scene.selected().unwrap().mesh);

        engine.scene.push_undo();
        engine.scene.selected_mut().unwrap().transform.position.x = 3.0;
        engine.scene.push_undo();
        engine.scene.selected_mut().unwrap().material.base_color = [1.0, 0.2, 0.1];
        assert_eq!(Arc::as_ptr(&engine.scene.selected().unwrap().mesh), orig_ptr);
        assert_eq!(engine.scene.undo_count(), 2);

        // Linked instance shares mesh allocation until mutated or unlinked
        engine.scene.duplicate_selected(true, UpAxis::YUp);
        assert_eq!(Arc::as_ptr(&engine.scene.selected().unwrap().mesh), orig_ptr);

        // Geometry edit triggers CoW clone on the edited object only
        engine.edit_action(0).expect("subdivide");
        assert_ne!(Arc::as_ptr(&engine.scene.selected().unwrap().mesh), orig_ptr);
        assert_eq!(Arc::as_ptr(&engine.scene.objects[0].mesh), orig_ptr);

        engine.scene.trim_undo_keep(2);
        assert!(engine.scene.undo_count() <= 2);

        let cube = Mesh::cube(2.0);
        for v in &cube.vertices {
            let on = Vec3::new(v.outline_normal[0], v.outline_normal[1], v.outline_normal[2]);
            let expected = v.position().normalized();
            assert!((on - expected).length() < 1e-3, "corner normal mismatch: {on:?} vs {expected:?}");
        }
    }

    #[test]
    fn test_hierarchy_keep_transform_cycles_and_delete_reparent() {
        let mut scene = Scene::default();
        let parent_id = scene.objects[0].id;
        scene.find_mut(parent_id).unwrap().transform.position = Vec3::new(5.0, 0.0, 0.0);
        scene.find_mut(parent_id).unwrap().transform.rotation = Vec3::new(0.0, PI * 0.5, 0.0);

        let child_id = scene.add_primitive(1);
        scene.find_mut(child_id).unwrap().transform.position = Vec3::new(1.0, 2.0, 3.0);
        let child_world_before = scene.world_matrix(child_id);

        // Parent child to parent preserving world transform
        scene.set_parent(child_id, Some(parent_id), true).expect("parent ok");
        let child_world_after = scene.world_matrix(child_id);
        for i in 0..16 {
            assert!((child_world_before.m[i] - child_world_after.m[i]).abs() < 1e-3);
        }

        // Reject cycles
        assert!(scene.set_parent(parent_id, Some(child_id), true).is_err());
        assert!(scene.set_parent(parent_id, Some(parent_id), true).is_err());

        // Delete parent reparents child preserving world matrix
        scene.select_only(parent_id);
        assert_eq!(scene.delete_selected(), 1);
        assert_eq!(scene.find(child_id).unwrap().parent_id, None);
        let child_world_orphan = scene.world_matrix(child_id);
        for i in 0..16 {
            assert!((child_world_before.m[i] - child_world_orphan.m[i]).abs() < 1e-3);
        }
    }

    #[test]
    fn test_collections_lock_vis_and_multiselect_roots() {
        let mut scene = Scene::default();
        let a = scene.objects[0].id;
        let b = scene.add_primitive(0);
        let col2 = scene.add_collection("Props");
        assert_ne!(col2, 1);

        scene.select_only(b);
        scene.move_selected_to_collection(col2).expect("move");
        assert_eq!(scene.find(b).unwrap().collection_id, col2);

        // Collection visibility & lock cascade
        scene.find_collection_mut(col2).unwrap().visible = false;
        assert!(!scene.is_object_effectively_visible(scene.find(b).unwrap()));
        scene.find_collection_mut(col2).unwrap().locked = true;
        assert!(scene.is_object_effectively_locked(scene.find(b).unwrap()));

        // Delete custom collection moves objects back to default Collection 1
        assert!(scene.delete_collection(1).is_err());
        scene.delete_collection(col2).expect("delete col2");
        assert_eq!(scene.find(b).unwrap().collection_id, 1);

        // selected_root_ids prevents double transform when parent + child both selected
        scene.set_parent(b, Some(a), true).expect("parent");
        scene.select_all();
        assert_eq!(scene.selected_ids.len(), 2);
        let roots = scene.selected_root_ids();
        assert_eq!(roots, vec![a]);

        // Invert selection
        scene.select_only(a);
        scene.invert_selection();
        assert_eq!(scene.selected_ids, vec![b]);
    }

    #[test]
    fn test_cursor_origins_apply_transforms_clipboard_and_measure() {
        let mut engine = Engine::default();
        let cube_id = engine.scene.active_id.unwrap();
        let orig_world_bounds = engine.scene.object_world_bounds(engine.scene.find(cube_id).unwrap());

        // Origin to 3D Cursor keeps world geometry stationary!
        engine.cursor_pos = Vec3::new(2.0, 0.0, 0.0);
        engine.cursor_action(4).expect("origin to cursor");
        let after_bounds = engine.scene.object_world_bounds(engine.scene.find(cube_id).unwrap());
        assert!((after_bounds.min - orig_world_bounds.min).length() < 1e-3);
        assert!((after_bounds.max - orig_world_bounds.max).length() < 1e-3);
        assert!((engine.scene.find(cube_id).unwrap().transform.position.x - 2.0).abs() < 1e-3);

        // Origin to Floor moves origin to min.y (0.0) while preserving world bounds
        engine.cursor_action(5).expect("origin to floor");
        let floor_bounds = engine.scene.object_world_bounds(engine.scene.find(cube_id).unwrap());
        assert!((floor_bounds.min - orig_world_bounds.min).length() < 1e-3);
        assert!((engine.scene.find(cube_id).unwrap().transform.position.y).abs() < 1e-3);

        // Apply negative scale flips winding & resets scale to (1,1,1)
        engine.scene.selected_mut().unwrap().transform.scale = Vec3::new(-2.0, 1.0, 1.0);
        let before_idx1 = engine.scene.selected().unwrap().mesh.indices[1];
        engine.apply_transforms(false, false, true).expect("apply scale");
        assert_eq!(engine.scene.selected().unwrap().transform.scale, Vec3::ONE);
        assert_ne!(engine.scene.selected().unwrap().mesh.indices[1], before_idx1);

        // Clipboard Copy/Paste & Unlink
        engine.clipboard_action(0).expect("copy");
        engine.clipboard_action(1).expect("paste");
        assert_eq!(engine.scene.objects.len(), 2);
        assert!(Arc::ptr_eq(&engine.scene.objects[0].mesh, &engine.scene.objects[1].mesh));
        engine.clipboard_action(4).expect("unlink");
        assert!(!Arc::ptr_eq(&engine.scene.objects[0].mesh, &engine.scene.objects[1].mesh));

        // 3-point Measure right angle (90.0 deg)
        engine.measure_points = vec![
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
        ];
        let (total, _, _, angle) = engine.measure_summary();
        assert!((total - 3.0).abs() < 1e-4);
        assert!((angle.unwrap() - 90.0).abs() < 1e-2);
    }

    #[test]
    fn test_brs_project_roundtrip_compression_and_corruption_guard() {
        let mut eng = Engine::default();
        eng.camera.up_axis = UpAxis::ZUp;
        eng.camera.ortho = true;
        eng.camera.distance = 9.5;
        eng.transform_space = TransformSpace::Local;
        eng.snap.enabled = true;
        eng.snap.move_step = 0.25;
        eng.snap.rot_deg = 45.0;
        eng.cursor_pos = Vec3::new(1.0, 2.0, 3.0);

        let a = eng.scene.objects[0].id;
        let col2 = eng.scene.add_collection("Arch");
        eng.scene.duplicate_selected(true, UpAxis::ZUp); // instanced share
        let b = eng.scene.active_id.unwrap();
        eng.scene.move_selected_to_collection(col2).expect("move");
        eng.scene.set_parent(b, Some(a), true).expect("parent");
        assert!(Arc::ptr_eq(&eng.scene.find(a).unwrap().mesh, &eng.scene.find(b).unwrap().mesh));

        let saved = project_brs::save_project(&eng);
        assert_eq!(&saved[0..4], b"BRS1");

        // Load into fresh engine
        let mut loaded = Engine::default();
        project_brs::load_project(&mut loaded, &saved).expect("load .brs");
        assert_eq!(loaded.camera.up_axis, UpAxis::ZUp);
        assert!(loaded.camera.ortho);
        assert!((loaded.camera.distance - 9.5).abs() < 1e-4);
        assert_eq!(loaded.transform_space, TransformSpace::Local);
        assert!(loaded.snap.enabled);
        assert!((loaded.snap.move_step - 0.25).abs() < 1e-4);
        assert!((loaded.cursor_pos - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-4);
        assert_eq!(loaded.scene.collections.len(), 2);
        assert_eq!(loaded.scene.objects.len(), 2);

        let la = loaded.scene.find(a).unwrap();
        let lb = loaded.scene.find(b).unwrap();
        assert_eq!(lb.parent_id, Some(a));
        assert_eq!(lb.collection_id, col2);
        // Verify deduplicated Arc<Mesh> instancing survived save/load!
        assert!(Arc::ptr_eq(&la.mesh, &lb.mesh));

        // Corrupt checksum rejected cleanly
        let mut bad = saved.clone();
        bad[14] ^= 0xFF;
        assert!(project_brs::load_project(&mut loaded, &bad).is_err());

        // Bad magic rejected cleanly
        let mut bad_magic = saved;
        bad_magic[0] = b'X';
        assert!(project_brs::load_project(&mut loaded, &bad_magic).is_err());
    }
}
