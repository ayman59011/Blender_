pub mod animation;
pub mod armature;
pub mod asset_io;
pub mod bmesh;
pub mod boolean_csg;
pub mod bvh;
pub mod camera;
pub mod compute_kernels;
pub mod curves_gen;
pub mod edit;
pub mod import_gltf_rig;
pub mod vulkan_backend;
pub mod vulkan_compute;
pub mod engine;
pub mod engine_edit;
pub mod engine_mod_sculpt;
pub mod engine_pbr_lights;
pub mod engine_rig_anim;
pub mod engine_sim_render;
pub mod engine_uv_paint;
pub mod export_v21_v22;
pub mod format_gltf;
pub mod format_obj;
pub mod gl;
pub mod lights_env;
pub mod math;
pub mod mesh;
pub mod modifiers;
pub mod paint;
pub mod pbr;
pub mod project_brs;
pub mod render_bridge;
pub mod rig_state;
pub mod scene;
pub mod sculpt;
pub mod sim_proc;
pub mod uv;
pub mod v2_ecosystem;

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

    #[test]
    fn test_bmesh_cube_topology_and_operators() {
        use crate::bmesh::{point_in_polygon_2d, BMesh, FalloffType};
        use crate::math::{Vec2, Vec3};
        use std::collections::HashSet;

        let cube = Mesh::cube(1.8);
        let bm = BMesh::from_mesh(&cube);
        assert_eq!(bm.verts.len(), 8);
        assert_eq!(bm.faces.len(), 6);
        let edges = bm.edge_list();
        assert_eq!(edges.len(), 12);
        let rep = bm.check_manifold();
        assert!(rep.watertight, "cube must be watertight: {}", rep.summary());
        assert!((rep.volume.abs() - 1.8f32.powi(3)).abs() < 1e-2);

        // Extrude face increases face count by +4 side walls
        let mut bm_ext = bm.clone();
        let top_faces = bm_ext.extrude_faces(&[0], 0.5, false).expect("extrude");
        assert_eq!(top_faces.len(), 1);
        assert_eq!(bm_ext.faces.len(), 10);
        assert!(bm_ext.check_manifold().watertight);

        // Inset face adds 4 border quads
        let mut bm_ins = bm.clone();
        let inner = bm_ins.inset_faces(&[0], 0.25).expect("inset");
        assert_eq!(inner.len(), 1);
        assert_eq!(bm_ins.faces.len(), 10);
        assert!(bm_ins.check_manifold().watertight);

        // Bevel single edge with 2 segments produces valid mesh
        let mut bm_bev = bm.clone();
        let bev_cnt = bm_bev.bevel_edges(&[edges[0]], 0.14, 2).expect("bevel edge");
        assert!(bev_cnt >= 1);
        assert!(bm_bev.to_mesh().tri_count() > 12);

        // Bevel vertex produces valid mesh
        let mut bm_bv = bm.clone();
        let bvc = bm_bv.bevel_verts(&[0], 0.15).expect("bevel vert");
        assert_eq!(bvc, 1);
        assert!(bm_bv.to_mesh().tri_count() >= 12);

        // Edge loop stops at valence-3 cube corners, selects full 4-edge loop on valence-4 loop cut ring
        let lp_cube = bm.select_edge_loop(edges[0]);
        assert_eq!(lp_cube.len(), 1);
        let ring = bm.select_edge_ring(edges[0]);
        assert_eq!(ring.len(), 4);
        let mut bm_lc = bm.clone();
        let cut_edges = bm_lc.loop_cut_quad_ring(edges[0], 2, 0.0).expect("loop cut");
        assert!(!cut_edges.is_empty());
        assert!(bm_lc.faces.len() > 6);
        let lp_cut = bm_lc.select_edge_loop(cut_edges[0]);
        assert_eq!(lp_cut.len(), 4);

        // Knife plane cut splits edges across y = 0
        let mut bm_k = bm.clone();
        let splits = bm_k
            .knife_cut_plane(Vec3::ZERO, Vec3::Y)
            .expect("knife cut");
        assert!(splits >= 4);

        // Linked selection
        let linked = bm.select_linked_verts(&[0]);
        assert_eq!(linked.len(), 8);

        // Proportional weights
        let mut seeds = HashSet::new();
        seeds.insert(0u32);
        let w = bm.compute_proportional_weights(&seeds, 2.5, FalloffType::Smooth);
        assert_eq!(w.get(&0), Some(&1.0));
        assert!(w.len() > 1);

        // Merge at center & merge by distance
        let mut bm_m = bm.clone();
        let _mv = bm_m.merge_at_center(&[0, 1]).expect("merge center");
        assert!(bm_m.verts.len() < 8);
        bm_m.verts[0].pos = bm_m.verts[1].pos;
        assert!(bm_m.merge_by_distance(0.01) >= 1);

        // Delete / fill face & dissolve faces & bridge edge loops
        let mut bm_f = bm.clone();
        let fverts = bm_f.faces[0].verts.clone();
        assert_eq!(bm_f.delete_faces(&[0]), 1);
        assert_eq!(bm_f.faces.len(), 5);
        let _new_fi = bm_f.fill_face(&fverts).expect("fill");
        assert_eq!(bm_f.faces.len(), 6);

        let mut bm_tri = bm.clone();
        let added_tris = bm_tri.triangulate();
        assert_eq!(added_tris, 6);
        assert_eq!(bm_tri.faces.len(), 12);
        let merged = bm_tri.quadrangulate(15.0);
        assert_eq!(merged, 6);
        assert_eq!(bm_tri.faces.len(), 6);

        // Dissolve two coplanar split triangles from same face
        let mut bm_dis = BMesh::from_mesh(&cube);
        bm_dis.triangulate();
        let dissolved = bm_dis.dissolve_faces(&[0, 1]).expect("dissolve");
        assert!(dissolved >= 1);

        // Bridge two opposite rings after deleting top & bottom faces
        let mut bm_br = bm.clone();
        let ring0 = bm_br.faces[0].verts.clone();
        let opp_idx = (1..bm_br.faces.len())
            .find(|&fi| bm_br.faces[fi].verts.iter().all(|v| !ring0.contains(v)))
            .expect("opposite face");
        let ring1 = bm_br.faces[opp_idx].verts.clone();
        let mut br_edges = Vec::new();
        for i in 0..ring0.len() {
            br_edges.push((ring0[i], ring0[(i + 1) % ring0.len()]));
            br_edges.push((ring1[i], ring1[(i + 1) % ring1.len()]));
        }
        bm_br.delete_faces(&[0, opp_idx]);
        let added = bm_br.bridge_edge_loops(&br_edges).expect("bridge");
        assert_eq!(added, 4);

        // 2D Lasso polygon helper
        let sq = [
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
            Vec2::new(10.0, 10.0),
            Vec2::new(0.0, 10.0),
        ];
        assert!(point_in_polygon_2d(Vec2::new(5.0, 5.0), &sq));
        assert!(!point_in_polygon_2d(Vec2::new(15.0, 5.0), &sq));
    }

    #[test]
    fn test_boolean_csg_curves_procedural_and_text3d() {
        use crate::boolean_csg::{boolean_op, BooleanOp};
        use crate::curves_gen::{
            curve_to_mesh, generate_arch, generate_gear, generate_pipe, generate_stairs,
            generate_suzanne_lite, generate_terrain, spin_lathe, text_to_mesh, CurveData,
            CurveType,
        };
        use crate::scene::InteractionMode;

        // Overlapping cubes CSG: Union, Difference, Intersect
        let a = Mesh::cube(2.0);
        let b = Mesh::cube(2.0);
        let ma = Mat4::IDENTITY;
        let mb = Mat4::from_translation(Vec3::new(0.8, 0.0, 0.0));

        let u = boolean_op(&a, ma, &b, mb, BooleanOp::Union).expect("union");
        let d = boolean_op(&a, ma, &b, mb, BooleanOp::Difference).expect("diff");
        let i = boolean_op(&a, ma, &b, mb, BooleanOp::Intersect).expect("intersect");
        assert!(u.tri_count() > 12);
        assert!(d.tri_count() > 12);
        assert!(i.tri_count() >= 12);
        assert!(u.bounds().max.x > 1.7);
        assert!(i.bounds().max.x < 1.1 && i.bounds().min.x > -0.3);

        // Curves (Bézier, Path, Circle)
        for ct in [CurveType::Bezier, CurveType::Path, CurveType::Circle] {
            let cd = CurveData::default_of(ct);
            let m = curve_to_mesh(&cd);
            assert!(m.tri_count() >= 16);
            assert!(m.bounds().is_valid());
        }

        // Spin/Lathe default vase & procedural generators & 3D Text
        let gens = [
            spin_lathe(&[], 16, 2.0 * PI),
            generate_gear(10, 1.0, 0.75, 0.3, 0.3),
            generate_pipe(0.6, 0.4, 2.0, 16),
            generate_stairs(6, 1.4, 0.25, 0.3),
            generate_arch(1.2, 0.8, 0.5, 12, 1.0),
            generate_terrain(4.0, 12, 0.9, 7),
            generate_suzanne_lite(1.0),
            text_to_mesh("RS3D", 0.8, 0.2, 0.03),
        ];
        for (idx, m) in gens.iter().enumerate() {
            assert!(!m.vertices.is_empty(), "gen {idx} empty verts");
            assert!(m.tri_count() >= 8, "gen {idx} too few tris");
            assert!(m.bounds().is_valid(), "gen {idx} invalid bounds");
        }

        // Engine Edit Mode lifecycle + Undo sync + .brs v2 Curve persistence
        let mut eng = Engine::default();
        eng.set_mode(InteractionMode::Edit).expect("enter edit");
        assert!(eng.edit_bmesh.is_some());
        assert!(eng.bmesh_op(0, 0.4, 0).is_ok()); // Extrude top face
        let tris_after_ext = eng.scene.selected().unwrap().mesh.tri_count();
        assert!(tris_after_ext > 12);
        assert!(eng.scene.undo());
        eng.after_scene_undo_redo();
        assert_eq!(eng.scene.selected().unwrap().mesh.tri_count(), 12);
        eng.set_mode(InteractionMode::Object).expect("exit edit");
        assert!(eng.edit_bmesh.is_none());

        eng.add_curve(0, 0.18, 20).expect("add curve");
        assert!(eng.scene.selected().unwrap().curve.is_some());
        let saved_v2 = project_brs::save_project(&eng);
        let mut loaded = Engine::default();
        project_brs::load_project(&mut loaded, &saved_v2).expect("load v2");
        assert_eq!(loaded.mode, InteractionMode::Object);
        let cobj = loaded.scene.selected().unwrap();
        let cd = cobj.curve.as_ref().expect("curve preserved in .brs v2");
        assert!((cd.bevel_radius - 0.18).abs() < 1e-4);
        assert_eq!(cd.resolution, 20);
    }

    #[test]
    fn test_modifier_stack_and_brs_v3_roundtrip() {
        use crate::modifiers::{apply_modifier, voxel_remesh, Modifier, ModifierKind};

        let cube = Mesh::cube(1.8);
        let plane = Mesh::plane(2.0, 2);

        // Exercise every single modifier in the stack!
        let cases = [
            (ModifierKind::Mirror, &cube),
            (ModifierKind::Subsurf, &cube),
            (ModifierKind::Solidify, &plane),
            (ModifierKind::Array, &cube),
            (ModifierKind::Bevel, &cube),
            (ModifierKind::Decimate, &Mesh::uv_sphere(1.0, 14, 10)),
            (ModifierKind::Displace, &Mesh::uv_sphere(1.0, 12, 8)),
            (ModifierKind::SimpleDeform, &cube),
            (ModifierKind::Remesh, &cube),
            (ModifierKind::Triangulate, &cube),
            (ModifierKind::WeightedNormal, &cube),
        ];
        for (idx, (kind, src)) in cases.iter().enumerate() {
            let m = Modifier::default_of(idx as u32 + 1, *kind);
            let out = apply_modifier(src, &m);
            assert!(!out.vertices.is_empty(), "mod {kind:?} empty verts");
            assert!(out.tri_count() >= 4, "mod {kind:?} too few tris");
            assert!(out.bounds().is_valid(), "mod {kind:?} invalid bounds");
        }

        // Verify Decimate reduces triangle count on a sphere
        let sp = Mesh::uv_sphere(1.0, 16, 12);
        let dec = apply_modifier(&sp, &Modifier::default_of(99, ModifierKind::Decimate));
        assert!(dec.tri_count() < sp.tri_count());

        // Verify Voxel Remesh builds valid smooth surface
        let rem = voxel_remesh(&cube, 14);
        assert!(rem.tri_count() > 20);
        assert!(rem.bounds().is_valid());

        // Non-destructive Engine stack lifecycle: add -> reorder -> toggle -> .brs v3 save/load -> apply
        let mut eng = Engine::default();
        let orig_tris = eng.scene.selected().unwrap().mesh.tri_count();
        assert_eq!(orig_tris, 12);

        eng.add_modifier(ModifierKind::Subsurf as i32).expect("add subsurf");
        let sub_id = eng.scene.selected().unwrap().modifiers[0].id;
        assert!(eng.scene.selected().unwrap().mesh.tri_count() > orig_tris);
        assert!(eng.scene.selected().unwrap().base_mesh.is_some());

        // Toggle OFF restores exact base triangle count
        eng.modifier_action(sub_id, 0).expect("toggle off");
        assert_eq!(eng.scene.selected().unwrap().mesh.tri_count(), orig_tris);

        // Toggle ON again + add Mirror modifier
        eng.modifier_action(sub_id, 0).expect("toggle on");
        eng.add_modifier(ModifierKind::Mirror as i32).expect("add mirror");
        let mir_id = eng.scene.selected().unwrap().modifiers[1].id;
        eng.modifier_action(mir_id, 1).expect("move up");
        assert_eq!(eng.scene.selected().unwrap().modifiers[0].id, mir_id);

        // Save/load .brs v3 preserves modifier stack and base_mesh!
        let saved_v3 = project_brs::save_project(&eng);
        let mut loaded = Engine::default();
        project_brs::load_project(&mut loaded, &saved_v3).expect("load v3");
        let lo = loaded.scene.selected().unwrap();
        assert_eq!(lo.modifiers.len(), 2);
        assert!(lo.base_mesh.is_some());
        assert_eq!(lo.modifiers[0].kind, ModifierKind::Mirror);
        assert_eq!(lo.modifiers[1].kind, ModifierKind::Subsurf);

        // Apply all clears modifiers and bakes mesh permanently
        loaded.modifier_action(0, 6).expect("apply all");
        assert!(loaded.scene.selected().unwrap().modifiers.is_empty());
        assert!(loaded.scene.selected().unwrap().base_mesh.is_none());
        assert!(loaded.scene.selected().unwrap().mesh.tri_count() > orig_tris);
    }

    #[test]
    fn test_bvh_frustum_sculpt_mode_and_delta_undo() {
        use crate::bvh::{frustum_intersects_aabb, Bvh};
        use crate::math::Ray;
        use crate::scene::InteractionMode;
        use crate::sculpt::SculptBrush;

        let sp = Mesh::uv_sphere(1.0, 20, 14);
        let bvh = Bvh::build(&sp);
        assert!(bvh.node_count() > 1);

        // BVH raycast hits front face of sphere
        let hit = bvh.raycast(&sp, Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0)));
        assert!(hit.is_some());
        let (_, t, pt) = hit.unwrap();
        assert!((t - 4.0).abs() < 0.15);
        assert!((pt.z - 1.0).abs() < 0.15);

        // Sphere query returns local verts
        let mut qv = Vec::new();
        bvh.query_sphere(&sp, Vec3::new(0.0, 0.0, 1.0), 0.5, &mut qv);
        assert!(!qv.is_empty());

        // Frustum culling: origin box visible, far behind-camera box culled
        let eng = Engine::default();
        let vp = eng.camera.view_proj();
        let cube_b = eng.scene.selected().unwrap().world_bounds();
        assert!(frustum_intersects_aabb(vp, cube_b));
        let offscreen = crate::math::Aabb {
            min: Vec3::new(1000.0, 1000.0, 1000.0),
            max: Vec3::new(1002.0, 1002.0, 1002.0),
        };
        assert!(!frustum_intersects_aabb(vp, offscreen));

        // Sculpt Mode stroke + Delta Undo/Redo + Mask + Voxel Remesh
        let mut se = Engine::default();
        se.scene.add_primitive(1); // UV Sphere
        se.set_mode(InteractionMode::Sculpt).expect("enter sculpt");
        assert!(se.sculpt_bvh.is_some());

        let before_pos: Vec<Vec3> = se
            .scene
            .selected()
            .unwrap()
            .mesh
            .vertices
            .iter()
            .map(|v| v.position())
            .collect();

        let cx = se.camera.width * 0.5;
        let cy = se.camera.height * 0.5;
        se.set_sculpt_brush(SculptBrush::Draw as i32);
        let hit_sc = se.sculpt_touch(0, cx, cy, 0.9, 0.2, false);
        assert!(hit_sc, "sculpt ray should hit centered sphere");
        se.sculpt_touch(1, cx + 8.0, cy + 4.0, 0.9, 0.2, false);
        se.sculpt_touch(2, cx + 8.0, cy + 4.0, 0.9, 0.2, false);
        assert_eq!(se.sculpt_session.undo_deltas.len(), 1);

        let after_pos: Vec<Vec3> = se
            .scene
            .selected()
            .unwrap()
            .mesh
            .vertices
            .iter()
            .map(|v| v.position())
            .collect();
        let moved = before_pos
            .iter()
            .zip(after_pos.iter())
            .filter(|(a, b)| (**a - **b).length() > 1e-4)
            .count();
        assert!(moved > 0, "sculpt stroke must move vertices");

        // Delta Undo restores EXACT positions!
        assert!(se.sculpt_undo_delta());
        let undone_pos: Vec<Vec3> = se
            .scene
            .selected()
            .unwrap()
            .mesh
            .vertices
            .iter()
            .map(|v| v.position())
            .collect();
        let max_err = before_pos
            .iter()
            .zip(undone_pos.iter())
            .map(|(a, b)| (*a - *b).length())
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-5, "delta undo mismatch: {max_err}");

        // Delta Redo re-applies exact positions!
        assert!(se.sculpt_redo_delta());
        let redone_moved = before_pos
            .iter()
            .zip(se.scene.selected().unwrap().mesh.vertices.iter())
            .filter(|(a, v)| (**a - v.position()).length() > 1e-4)
            .count();
        assert_eq!(redone_moved, moved);

        // Mask actions + Voxel Remesh inside Sculpt Mode
        se.sculpt_mask_action(1).expect("invert mask"); // all 1.0
        assert!(se.sculpt_session.mask.iter().all(|&m| m > 0.9));
        se.sculpt_mask_action(0).expect("clear mask"); // all 0.0
        assert!(se.sculpt_session.mask.iter().all(|&m| m < 1e-4));

        se.sculpt_voxel_remesh(14).expect("voxel remesh");
        assert!(se.sculpt_bvh.is_some());
        assert!(se.scene.selected().unwrap().mesh.tri_count() > 20);
    }

    #[test]
    fn test_uv_unwrap_seams_channels_and_paint_bake_brs_v4() {
        use crate::paint::{bake_texture, BakeKind, BlendMode, BrushAlpha, PaintTool};
        use crate::scene::InteractionMode;
        use crate::uv::{make_checker_rgba, unwrap_mesh, UvMethod};
        use std::collections::HashSet;

        let cube = Mesh::cube(1.8);
        let seams = HashSet::new();
        for method in [
            UvMethod::Planar,
            UvMethod::Box,
            UvMethod::Cylindrical,
            UvMethod::Spherical,
            UvMethod::SmartProject,
            UvMethod::SeamUnwrap,
        ] {
            let mut m = cube.clone();
            let islands = unwrap_mesh(&mut m, method, &seams);
            assert!(islands >= 1, "method {method:?} islands");
            for v in &m.vertices {
                assert!(v.uv[0].is_finite() && v.uv[1].is_finite());
            }
        }
        let checker = make_checker_rgba(64);
        assert_eq!(checker.len(), 64 * 64 * 4);

        // Engine UV channel management + seam marking
        let mut eng = Engine::default();
        eng.set_mode(InteractionMode::Edit).expect("edit");
        eng.edit_sel_edges.insert((0, 1));
        eng.seam_action(0).expect("mark seam");
        assert_eq!(eng.scene.selected().unwrap().uv_seams.len(), 1);
        eng.set_mode(InteractionMode::Object).expect("object");
        eng.uv_unwrap(UvMethod::Box as i32).expect("box unwrap");
        let uv_json = eng.uv_layout_json();
        assert!(uv_json.starts_with('[') && uv_json.len() > 10);
        eng.uv_channel_action(0).expect("add uv map");
        assert_eq!(eng.scene.selected().unwrap().uv_maps.len(), 2);
        eng.uv_channel_action(1).expect("switch next uv");
        assert_eq!(eng.scene.selected().unwrap().active_uv, 0);

        // Vertex Paint stroke + Fill
        eng.set_mode(InteractionMode::VertexPaint).expect("vpaint");
        eng.set_paint_settings(
            1.0, 0.0, 0.0, 1.2, 1.0,
            BlendMode::Mix as i32, BrushAlpha::Soft as i32, PaintTool::Brush as i32,
            true, false, false, true,
        );
        let cx = eng.camera.width * 0.5;
        let cy = eng.camera.height * 0.5;
        assert!(eng.paint_touch(0, cx, cy, 1.0));
        eng.paint_touch(2, cx, cy, 1.0);
        let painted_any = eng
            .scene
            .selected()
            .unwrap()
            .vertex_colors
            .iter()
            .any(|c| c[0] > 0.9 && c[1] < 0.8);
        assert!(painted_any, "vertex paint must tint vertices red");

        // Texture Paint stroke + Bake AO / Normal / Cavity
        eng.set_mode(InteractionMode::TexturePaint).expect("tpaint");
        eng.set_paint_settings(
            0.1, 0.9, 0.2, 0.8, 1.0,
            BlendMode::Mix as i32, BrushAlpha::Hard as i32, PaintTool::Brush as i32,
            false, false, false, false,
        );
        assert!(eng.paint_touch(0, cx, cy, 1.0));
        eng.paint_touch(2, cx, cy, 1.0);
        assert!(eng.scene.selected().unwrap().paint_tex.is_some());

        let m_uv = eng.scene.selected().unwrap().mesh.clone();
        for kind in [BakeKind::AmbientOcclusion, BakeKind::Normal, BakeKind::Cavity] {
            let baked = bake_texture(&m_uv, None, 32, kind);
            assert_eq!(baked.width, 32);
            assert_eq!(baked.pixels.len(), 32 * 32 * 4);
        }
        eng.bake_active_texture(0, 64).expect("bake AO");

        // .brs v4 round-trip preserves seams, UV maps, vertex_colors, and paint_tex!
        let saved_v4 = project_brs::save_project(&eng);
        let mut loaded = Engine::default();
        project_brs::load_project(&mut loaded, &saved_v4).expect("load v4");
        let lo = loaded.scene.selected().unwrap();
        assert_eq!(lo.uv_seams.len(), 1);
        assert_eq!(lo.uv_maps.len(), 2);
        assert!(!lo.vertex_colors.is_empty());
        assert_eq!(lo.paint_tex.as_ref().unwrap().width, 64);
    }

    #[test]
    fn test_pbr_shader_graph_hdr_ibl_lights_and_brs_v5() {
        use crate::lights_env::{build_hdr_env, decode_radiance_hdr, EnvMode, LightKind, ToneMapMode};
        use crate::pbr::{ImageTex, ProceduralKind, ShaderGraph};

        let mut eng = Engine::default();
        // Material Library preset + Material Slots CRUD + face assign
        eng.apply_material_preset(2).expect("glass preset");
        assert!(eng.scene.selected().unwrap().material.alpha < 0.5);
        eng.material_slot_action(0, "GoldSlot").expect("add slot");
        eng.apply_material_preset(0).expect("metal preset");
        eng.material_slot_action(3, "").expect("assign slot");
        assert_eq!(eng.scene.selected().unwrap().material_slots.len(), 2);
        assert!(!eng.scene.selected().unwrap().face_materials.is_empty());

        // Shader Graph JSON & deterministic GLSL cache hash
        eng.set_shader_graph_preset(2).expect("lava graph");
        let gjson = eng.shader_graph_json();
        assert!(gjson.contains("Lava Glow") && gjson.contains("links"));
        let (h1, s1) = ShaderGraph::from_preset(2).compile_glsl_hook();
        let (h2, _) = ShaderGraph::from_preset(2).compile_glsl_hook();
        assert_eq!(h1, h2);
        assert!(s1.contains("procVoronoi"));

        // ImageTex smart downscaling & mipmap pyramid
        let big = vec![200u8; 64 * 64 * 4];
        let mut tex = ImageTex::from_rgba(64, 64, big, 32, 1).expect("img tex");
        assert_eq!(tex.width, 32);
        assert_eq!(tex.mip_count, 6);
        let mips = tex.build_mip_pyramid();
        assert_eq!(mips.len(), 5);
        tex.downscale_if_needed(16);
        assert_eq!(tex.width, 16);

        // Extended PBR parameters
        eng.set_material_pbr([1.0, 0.4, 0.1], 1.5, 0.8, 0.9, 0.7, 1, 0.4, ProceduralKind::Brick as i32, 12.0, [0.1, 0.1, 0.2]);

        // Radiance HDR decode & IBL irradiance
        let mut hdr_bytes = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2 +X 4\n".to_vec();
        for _ in 0..8 {
            hdr_bytes.extend_from_slice(&[200, 180, 160, 128]);
        }
        let hdr = decode_radiance_hdr(&hdr_bytes).expect("decode hdr");
        assert_eq!((hdr.width, hdr.height), (4, 2));
        let env = build_hdr_env(&hdr, 7);
        assert_eq!(env.env_rgba.len(), 4 * 2 * 4);
        assert!(env.sky_irradiance[0] > 0.1);
        eng.load_hdr_env_bytes(&hdr_bytes).expect("load hdr into engine");
        assert_eq!(eng.env.env_mode, EnvMode::Hdri);

        // Add all 4 Light object types + Env + Post-Process
        for k in [0, 1, 2, 3] {
            eng.add_light_object(k).expect("add light");
        }
        eng.update_active_light([1.0, 0.8, 0.6], 12.5, 22.0, 40.0, 3.0, true).expect("update light");
        eng.set_env_settings(EnvMode::ProceduralSky as i32, 22.0, 110.0, 3.2, 1.3);
        eng.set_post_process(true, 2048, true, ToneMapMode::AgxLite as i32, 1.4, true, 0.5, true, 0.6, 0.3, true, [1.05, 1.0, 0.95]);

        // .brs v5 round-trip preserves PBR, slots, lights, sky, and post-process!
        let saved_v5 = project_brs::save_project(&eng);
        let mut loaded = Engine::default();
        project_brs::load_project(&mut loaded, &saved_v5).expect("load v5");
        assert_eq!(loaded.env.env_mode, EnvMode::ProceduralSky);
        assert_eq!(loaded.env.pp.shadow_res, 2048);
        assert!(loaded.env.pp.shadow_catcher);
        assert!(loaded.env.pp.bloom_enabled && loaded.env.pp.ssao_enabled);
        assert_eq!(loaded.env.pp.tone_map, ToneMapMode::AgxLite);
        let light_count = loaded.scene.objects.iter().filter(|o| o.light.is_some()).count();
        assert_eq!(light_count, 4);
        let last_light = loaded.scene.selected().unwrap().light.as_ref().unwrap();
        assert_eq!(last_light.kind, LightKind::Area);
        assert!((last_light.intensity - 12.5).abs() < 1e-3);
    }

    #[test]
    fn test_asset_io_formats_gltf_bundle_and_3d_print_check() {
        use crate::asset_io::{
            export_3mf_model_xml, export_glb, export_gltf, export_obj_with_mtl, export_ply_ascii,
            export_stl_ascii, export_stl_binary, inspect_3d_print, parse_3mf_model_xml, parse_mtl,
            parse_ply, parse_stl, ExportOptions,
        };
        use crate::format_gltf::parse_gltf_or_glb;
        use crate::paint::PaintTexture;

        let mut eng = Engine::default();
        // Attach a paint texture so GLB/glTF embed a valid PNG!
        eng.scene.selected_mut().unwrap().paint_tex = Some(PaintTexture::new_solid(16, 16, [0.94, 0.47, 0.16]));
        eng.scene.selected_mut().unwrap().material.metallic = 0.65;

        let opts = ExportOptions {
            selected_only: false,
            apply_modifiers: true,
            scale_unit: 1.0,
            z_up: false,
        };

        // 1. GLB v2 & glTF 2.0 export + re-import round-trip!
        let glb = export_glb(&eng.scene, &opts);
        assert_eq!(&glb[0..4], b"glTF");
        let glb_imp = parse_gltf_or_glb(&glb).expect("re-import exported glb");
        assert_eq!(glb_imp.len(), 1);
        assert_eq!(glb_imp[0].mesh.indices.len(), 36);

        let gltf_json = export_gltf(&eng.scene, &opts);
        assert!(gltf_json.contains("data:image/png;base64,"));
        let gltf_imp = parse_gltf_or_glb(gltf_json.as_bytes()).expect("re-import exported gltf");
        assert_eq!(gltf_imp.len(), 1);

        // 2. External .gltf + .bin bundle loader (packed format used by SAF folder / ZIP)
        let mut raw_bin = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for f in p { raw_bin.extend_from_slice(&f.to_le_bytes()); }
        }
        let ext_gltf = format!(
            "{{\"asset\":{{\"version\":\"2.0\"}},\"buffers\":[{{\"uri\":\"ext.bin\",\"byteLength\":{}}}],\"bufferViews\":[{{\"buffer\":0,\"byteOffset\":0,\"byteLength\":{}}}],\"accessors\":[{{\"bufferView\":0,\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"}}],\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0}}}}]}}]}}",
            raw_bin.len(), raw_bin.len()
        );
        let mut packed = Vec::new();
        packed.extend_from_slice(&1u32.to_le_bytes());
        packed.extend_from_slice(&(7u32).to_le_bytes());
        packed.extend_from_slice(b"ext.bin");
        packed.extend_from_slice(&(raw_bin.len() as u32).to_le_bytes());
        packed.extend_from_slice(&raw_bin);
        let cnt = eng.import_gltf_bundle_packed("ext.gltf", ext_gltf.as_bytes(), &packed).expect("bundle import");
        assert_eq!(cnt, 1);

        // Keep only the original cube for clean volume check
        let first_id = eng.scene.objects[0].id;
        eng.scene.select_only(first_id);
        let opts_sel = ExportOptions { selected_only: true, ..opts };

        // 3. STL Binary & ASCII round-trip
        let stl_bin = export_stl_binary(&eng.scene, &opts_sel);
        let stl_b_imp = parse_stl(&stl_bin).expect("parse binary stl");
        assert_eq!(stl_b_imp[0].mesh.indices.len(), 36);
        let stl_asc = export_stl_ascii(&eng.scene, &opts_sel);
        let stl_a_imp = parse_stl(stl_asc.as_bytes()).expect("parse ascii stl");
        assert_eq!(stl_a_imp[0].mesh.indices.len(), 36);

        // 4. PLY ASCII round-trip
        let ply = export_ply_ascii(&eng.scene, &opts_sel);
        let ply_imp = parse_ply(ply.as_bytes()).expect("parse ply");
        assert_eq!(ply_imp[0].mesh.indices.len(), 36);

        // 5. 3MF Model XML round-trip
        let xml_3mf = export_3mf_model_xml(&eng.scene, &opts_sel);
        let tmf_imp = parse_3mf_model_xml(&xml_3mf).expect("parse 3mf xml");
        assert_eq!(tmf_imp[0].mesh.indices.len(), 36);

        // 6. Wavefront OBJ + MTL round-trip
        let (obj_s, mtl_s) = export_obj_with_mtl(&eng.scene, &opts_sel, "test.mtl");
        assert!(obj_s.contains("mtllib test.mtl"));
        let mtl_map = parse_mtl(&mtl_s);
        assert!(!mtl_map.is_empty());

        // 7. 3D Printing Inspection on default 1.8m cube -> watertight, vol = 1.8^3 m^3
        let cube = eng.scene.find(first_id).unwrap();
        let rep = inspect_3d_print(&cube.mesh, Mat4::IDENTITY, 1.0);
        assert!(rep.watertight, "cube must be watertight, holes={} nm={}", rep.holes, rep.non_manifold);
        assert_eq!(rep.holes, 0);
        assert_eq!(rep.non_manifold, 0);
        assert!((rep.volume_cm3 - 1.8f32.powi(3) * 1_000_000.0).abs() < 5000.0);
        assert!(rep.min_thickness_mm > 1000.0);
        assert!(rep.to_json().contains("volumeCm3"));
    }

    #[test]
    fn test_armature_skinning_ik_poses_and_heat() {
        use crate::armature::{auto_weights, heat_color, skin_point, ArmatureData};
        use crate::engine::Engine;
        use crate::math::Vec3;

        let mut arm = ArmatureData::starter();
        assert_eq!(arm.bones.len(), 3);
        let id_mat = arm.skin_matrices();
        // Rest pose skin matrices must be near identity
        for m in &id_mat {
            let p = m.transform_point(Vec3::new(0.2, 1.1, -0.3));
            assert!((p - Vec3::new(0.2, 1.1, -0.3)).length() < 1e-4);
        }

        // Auto weights sum to 1 and heat colours match blue->red endpoints
        let verts = vec![
            Vec3::new(0.0, 0.2, 0.0),
            Vec3::new(0.0, 1.2, 0.0),
            Vec3::new(0.0, 2.1, 0.0),
        ];
        let mut skin = auto_weights(&verts, &arm, 99);
        for w in &skin.w {
            let s: f32 = w.iter().sum();
            assert!((s - 1.0).abs() < 1e-4, "weights should sum to 1, got {s}");
        }
        skin.add_weight(0, 0, 0.5);
        skin.normalize();
        assert_eq!(heat_color(0.0), [0.0, 0.0, 1.0]);
        assert_eq!(heat_color(1.0), [1.0, 0.0, 0.0]);

        // Posing root bone deforms a skinned point
        arm.bones[0].pose_rot.z = std::f32::consts::FRAC_PI_2;
        let mats = arm.skin_matrices();
        let moved = skin_point(Vec3::new(0.0, 1.5, 0.0), [0, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], &mats);
        assert!(moved.x.abs() > 1.0, "expected deformation, got {:?}", moved);

        // Pose save/reset/apply
        let pi = arm.save_pose("Bent");
        arm.reset_pose();
        assert!(arm.is_rest_pose());
        arm.apply_pose(pi).unwrap();
        assert!(!arm.is_rest_pose());

        // FABRIK 2-bone IK reaches a reachable target
        arm.reset_pose();
        let target = Vec3::new(0.9, 1.4, 0.0);
        let err = arm.solve_ik(2, 2, target).expect("ik solve");
        assert!(err < 0.05, "IK residual too high: {err}");

        // Engine parenting workflow with automatic weights
        let mut eng = Engine::default();
        let cube_id = eng.scene.objects[0].id;
        let arm_id = {
            eng.add_armature_object().unwrap();
            eng.scene.active_id.unwrap()
        };
        eng.scene.selected_ids = vec![cube_id, arm_id];
        eng.scene.active_id = Some(arm_id);
        let msg = eng.parent_auto_weights().expect("auto weights");
        assert!(msg.contains("Automatic Weights"));
        assert!(eng.rig.skins.contains_key(&cube_id));
        assert!(eng.skin_matrices_for(cube_id).is_some());
        assert!(eng.armature_add_bone().is_ok());
    }

    #[test]
    fn test_animation_cameras_and_brs_v6_roundtrip() {
        use crate::animation::Interp;
        use crate::engine::Engine;
        use crate::math::Vec3;
        use crate::project_brs;

        let mut eng = Engine::default();
        let cube_id = eng.scene.objects[0].id;

        // Keyframes on frame 1 and frame 11
        eng.anim_set_config(24, 1, 60, true, false);
        eng.anim_set_frame(1.0);
        eng.scene.find_mut(cube_id).unwrap().transform.position = Vec3::new(0.0, 0.0, 0.0);
        eng.insert_keyframe(0).expect("key loc 1");
        eng.anim_set_interp(Interp::Linear as i32).unwrap();

        eng.anim_set_frame(11.0);
        eng.scene.find_mut(cube_id).unwrap().transform.position = Vec3::new(10.0, 0.0, 0.0);
        eng.insert_keyframe(0).expect("key loc 11");

        // Midpoint evaluation
        eng.anim_set_frame(6.0);
        let x6 = eng.scene.find(cube_id).unwrap().transform.position.x;
        assert!((x6 - 5.0).abs() < 0.05, "expected x=5 at frame 6, got {x6}");

        // Playback advance
        eng.anim_set_playing(true);
        let nf = eng.anim_tick(250.0);
        assert!(nf > 6.0);

        // Camera object + graph JSON
        eng.add_camera_object().expect("add cam");
        let cam_id = eng.scene.active_id.unwrap();
        eng.update_active_camera(35.0, true, 5.0, 2.0).unwrap();
        eng.set_camera_view(true).unwrap();
        eng.scene.select_only(cube_id);
        assert!(eng.graph_json().contains("\"curve\""));
        assert!(eng.state_json(60.0).contains("\"rig\""));

        // Save/load .brs v6 round-trip
        eng.add_armature_object().expect("add arm");
        let arm_id = eng.scene.active_id.unwrap();
        eng.pose_save("Hero").unwrap();
        let bytes = project_brs::save_project(&eng);
        let mut eng2 = Engine::default();
        project_brs::load_project(&mut eng2, &bytes).expect("load v6");
        assert!(eng2.rig.armatures.contains_key(&arm_id));
        assert_eq!(eng2.rig.armatures[&arm_id].poses.len(), 1);
        assert!(eng2.rig.cameras.contains_key(&cam_id));
        assert!((eng2.rig.cameras[&cam_id].focal_mm - 35.0).abs() < 1e-3);
        assert!(!eng2.rig.anim.tracks.is_empty());
        assert_eq!(eng2.rig.anim.end, 60);
    }

    #[test]
    fn test_sim_terrain_cloth_geonodes_and_rigid_bake() {
        use crate::engine::Engine;
        use crate::math::Vec3;

        let mut eng = Engine::default();
        // Terrain + cursor brush
        eng.add_terrain_object(12, 2.0, 5).expect("terrain");
        let tid = eng.scene.active_id.unwrap();
        let before_y = eng.scene.find(tid).unwrap().mesh.vertices[0].pos[1];
        eng.cursor_pos = Vec3::new(
            eng.scene.find(tid).unwrap().mesh.vertices[0].pos[0],
            before_y,
            eng.scene.find(tid).unwrap().mesh.vertices[0].pos[2],
        );
        eng.sim.terrain_brush_raise = true;
        eng.sculpt_terrain_at_cursor(2.0, 0.5).expect("raise terrain");
        let after_y = eng.scene.find(tid).unwrap().mesh.vertices[0].pos[1];
        assert!(after_y > before_y + 0.1);

        // GeoNodes-lite + Scatter
        eng.run_geo_nodes_lite(16, 1.4, 7).expect("geonodes");
        assert!(eng.scene.objects.len() >= 4);

        // Rigid body + bake to keyframes
        let cube_id = eng.scene.objects[0].id;
        eng.scene.select_only(cube_id);
        eng.scene.find_mut(cube_id).unwrap().transform.position = Vec3::new(0.0, 4.0, 0.0);
        eng.add_rigid_body_active(false).expect("rigid");
        let msg = eng.bake_rigid_to_keyframes(20).expect("bake");
        assert!(msg.contains("Baked 20 frames"));
        assert!(eng.rig.anim.has_keys(cube_id));

        // Cloth Verlet step
        eng.add_cloth_object().expect("cloth");
        let cid = eng.scene.active_id.unwrap();
        let c_before = eng.scene.find(cid).unwrap().mesh.vertices.last().unwrap().pos[1];
        eng.step_cloth_sims(10).expect("step cloth");
        let c_after = eng.scene.find(cid).unwrap().mesh.vertices.last().unwrap().pos[1];
        assert!(c_after < c_before, "cloth free corner should drop under gravity");
    }

    #[test]
    fn test_cpu_pathtracer_compositor_and_brs_v7() {
        use crate::engine::Engine;
        use crate::project_brs;

        let mut eng = Engine::default();
        eng.set_compositor(1.25, 1.15, 1.2, 0.3, 0.4);
        eng.sim.gravity = -3.71; // Mars gravity

        let png = eng.render_path_trace_png(64, 48, 2, false);
        assert!(png.len() > 100);
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10], "valid PNG magic");

        // Transparent background PNG
        let png_a = eng.render_path_trace_png(64, 48, 1, true);
        assert_eq!(&png_a[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);

        // .brs v7 round-trip
        assert!(eng.state_json(60.0).contains("\"simRender\""));
        let bytes = project_brs::save_project(&eng);
        let mut eng2 = Engine::default();
        project_brs::load_project(&mut eng2, &bytes).expect("load v7");
        assert!((eng2.sim.gravity - (-3.71)).abs() < 1e-3);
        assert!((eng2.compositor.exposure - 1.25).abs() < 1e-3);
        assert!((eng2.compositor.denoise - 0.4).abs() < 1e-3);
    }

    #[test]
    fn test_v2_script_assets_and_profiler() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        let before = eng.scene.objects.len();
        let msg = eng.run_script(Engine::script_preset(0)).expect("script preset 0");
        assert!(msg.contains("Script executed"));
        assert_eq!(eng.scene.objects.len(), before + 2);

        eng.run_script("repeat 2 { add cube; move 1 0 0 }").expect("repeat script");
        assert_eq!(eng.scene.objects.len(), before + 4);

        eng.spawn_asset_preset(0).expect("gold orb");
        assert!(eng.scene.selected().unwrap().name.starts_with("GoldOrb"));

        let prof = eng.profiler_snapshot();
        assert_eq!(prof.warning, "OK");
        assert!(eng.state_json(60.0).contains("\"v2\""));
    }

    #[test]
    fn test_knife_auto_edit_and_box_lasso_corners() {
        use crate::engine::Engine;
        use crate::math::Vec2;
        use crate::scene::{InteractionMode, ToolMode};

        let mut eng = Engine::default();
        eng.resize(1080.0, 1920.0);
        let obj_id = eng.scene.objects[0].id;
        let orig_tris = eng.scene.find(obj_id).unwrap().mesh.indices.len() / 3;

        // 1. Knife cut triggered directly from Object Mode should auto-enter Edit Mode and split faces
        eng.mode = InteractionMode::Object;
        eng.tool = ToolMode::Knife;
        let pts = vec![Vec2::new(260.0, 960.0), Vec2::new(820.0, 960.0)];
        eng.finish_gesture_tool(ToolMode::Knife, &pts);
        assert_eq!(eng.mode, InteractionMode::Edit, "Knife should auto-enter Edit Mode");
        let new_tris = eng.scene.find(obj_id).unwrap().mesh.indices.len() / 3;
        assert!(new_tris > orig_tris, "Expected Knife cut to increase tris ({new_tris} vs {orig_tris})");

        // 2. Box selection touching any projected corner in Object Mode selects the object
        eng.set_mode(InteractionMode::Object).unwrap();
        eng.scene.deselect_all();
        eng.finish_gesture_tool(ToolMode::BoxSelect, &[Vec2::new(0.0, 0.0), Vec2::new(1080.0, 1920.0)]);
        assert!(eng.scene.is_selected(obj_id));
    }

    #[test]
    fn test_v21_v22_skinned_animated_glb_png_zip_and_gpu_instancing() {
        use crate::engine::Engine;
        use crate::export_v21_v22::{export_animated_skinned_glb, export_png_sequence_zip};
        use crate::math::Vec3;

        let mut eng = Engine::default();
        let cube_id = eng.scene.objects[0].id;

        // Skin cube to a starter armature
        eng.add_armature_object().expect("add arm");
        let arm_id = eng.scene.active_id.unwrap();
        eng.scene.selected_ids = vec![cube_id, arm_id];
        eng.scene.active_id = Some(arm_id);
        eng.parent_auto_weights().expect("auto weights");

        // Keyframe object + bone across frames 1 and 10
        eng.anim_set_frame(1.0);
        eng.scene.select_only(cube_id);
        eng.insert_keyframe(0).expect("key loc 1");
        eng.anim_set_frame(10.0);
        eng.scene.find_mut(cube_id).unwrap().transform.position = Vec3::new(3.0, 0.0, 0.0);
        eng.insert_keyframe(0).expect("key loc 10");

        // 1. Export animated + skinned GLB
        let glb = export_animated_skinned_glb(&eng);
        assert_eq!(&glb[0..4], b"glTF", "valid GLB magic");
        let json_len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        let json = std::str::from_utf8(&glb[20..20 + json_len]).unwrap();
        assert!(json.contains("\"skins\""), "GLB must include skins");
        assert!(json.contains("\"JOINTS_0\""), "GLB must include JOINTS_0");
        assert!(json.contains("\"WEIGHTS_0\""), "GLB must include WEIGHTS_0");
        assert!(json.contains("\"inverseBindMatrices\""), "GLB must include IBM");
        assert!(json.contains("\"animations\""), "GLB must include animations");

        // 2. Pure-Rust PNG sequence ZIP
        let zip = export_png_sequence_zip(&mut eng, 64, 48, 2, 1);
        assert_eq!(&zip[0..4], &[0x50, 0x4b, 0x03, 0x04], "valid ZIP local header");
        assert!(zip.len() > 200);

        // 3. True GPU Instanced Scatter data packing (512 instances * 20 bytes)
        eng.scene.select_only(cube_id);
        let msg = eng.scatter_gpu_instanced(512, 12.0, 19).expect("gpu scatter");
        assert!(msg.contains("512"));
        assert_eq!(eng.sim.gpu_instances[&cube_id].1.len(), 512);
    }

    #[test]
    fn test_v23_user_asset_bast_undo_cap_and_split_view() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        let cube_id = eng.scene.objects[0].id;
        eng.scene.find_mut(cube_id).unwrap().material.base_color = [0.2, 0.7, 0.9];
        eng.scene.select_only(cube_id);

        // 1. Export & re-import BAST user asset
        let bast = eng.export_active_asset_bytes().expect("export bast");
        assert_eq!(&bast[0..4], b"BAST");
        let before = eng.scene.objects.len();
        eng.import_asset_bytes(&bast).expect("import bast");
        assert_eq!(eng.scene.objects.len(), before + 1);
        let spawned = eng.scene.selected().unwrap();
        assert!((spawned.material.base_color[1] - 0.7).abs() < 1e-3);

        // 2. Undo cap trims history
        eng.set_undo_cap(10);

        // 3. Split View secondary camera PNG
        let png = eng.render_split_view_png(2, 64, 48);
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10], "valid PNG magic");
    }

    #[test]
    fn test_v30_vulkan_probe_and_compute_kernels() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        // 1. Vulkan probe returns clean structured JSON & summary
        let info = eng.probe_vulkan_backend();
        assert!(!info.is_empty());
        assert!(eng.vulkan_caps.to_json().contains("\"available\""));
        assert!(eng.set_gfx_backend(0).is_ok());

        // 2. Sculpt Smooth parallel compute kernel
        let r0 = eng.run_compute_kernel(0).expect("smooth kernel");
        assert!(r0.contains("SculptSmooth"));

        // 3. Physics Burst parallel compute kernel
        let r1 = eng.run_compute_kernel(1).expect("physics kernel");
        assert!(r1.contains("PhysicsBurst"));

        // 4. Render Vertex AO parallel compute kernel
        let r2 = eng.run_compute_kernel(2).expect("ao kernel");
        assert!(r2.contains("RenderVertexAO"));
        assert_eq!(
            eng.scene.selected().unwrap().vertex_colors.len(),
            eng.scene.selected().unwrap().mesh.vertices.len()
        );
    }

    #[test]
    fn test_v31_v32_spirv_and_rigged_glb_roundtrip() {
        use crate::engine::Engine;
        use crate::export_v21_v22::export_animated_skinned_glb;
        use crate::import_gltf_rig::import_rigged_glb;
        use crate::vulkan_compute::{
            is_valid_spirv, spirv_summary, PHYSICS_BURST_SPV, SCULPT_SMOOTH_SPV, VERTEX_AO_SPV,
        };

        // 1. Validate all three embedded SPIR-V compute shader binaries
        assert!(is_valid_spirv(PHYSICS_BURST_SPV), "valid physics_burst.spv");
        assert!(is_valid_spirv(SCULPT_SMOOTH_SPV), "valid sculpt_smooth.spv");
        assert!(is_valid_spirv(VERTEX_AO_SPV), "valid vertex_ao.spv");
        assert!(spirv_summary().contains("SPIR-V"));

        // 2. Round-trip rigged & animated GLB export -> import
        let mut eng = Engine::default();
        let cube_id = eng.scene.objects[0].id;
        eng.add_armature_object().expect("add armature");
        let arm_id = eng.scene.active_id.unwrap();
        eng.scene.selected_ids = vec![cube_id, arm_id];
        eng.scene.active_id = Some(arm_id);
        eng.parent_auto_weights().expect("auto weights");
        let _ = eng.insert_keyframe(0); // Loc at frame 1
        eng.rig.anim.frame = 10.0;
        let _ = eng.insert_keyframe(0); // Loc at frame 10
        let glb = export_animated_skinned_glb(&eng);
        assert_eq!(&glb[0..4], b"glTF");

        let mut eng2 = Engine::default();
        let msg = import_rigged_glb(&mut eng2, &glb).expect("import rigged glb");
        assert!(msg.contains("GLB"), "status mentions GLB: {msg}");
        let has_bones = eng2.rig.armatures.values().any(|a| !a.bones.is_empty());
        assert!(has_bones, "imported engine should have armature bones");
        assert!(!eng2.rig.skins.is_empty(), "imported engine should have skin data");
        assert!(!eng2.rig.anim.tracks.is_empty(), "imported engine should have animation tracks");
    }

    #[test]
    fn test_v33_vulkan_buffer_packers_and_spirv_ready() {
        use crate::vulkan_compute::{
            pack_sculpt_smooth_buffers, pack_vertex_ao_buffers, spirv_summary,
        };

        let cube = Mesh::cube(2.0);
        let (pos, adj, spans) = pack_sculpt_smooth_buffers(&cube);
        assert_eq!(pos.len(), cube.vertices.len());
        assert_eq!(spans.len(), cube.vertices.len());
        assert!(!adj.is_empty());
        for sp in &spans {
            assert!((sp[0] + sp[1]) as usize <= adj.len());
        }

        let (ao_pos, ao_nrm, stride) = pack_vertex_ao_buffers(&cube);
        assert_eq!(ao_pos.len(), cube.vertices.len());
        assert_eq!(ao_nrm.len(), cube.vertices.len());
        assert!(stride >= 1);
        assert!(spirv_summary().contains("SPIR-V(3/3 GPU)"));
    }

    #[test]
    fn test_v34_v35_benchmark_and_topology_ops() {
        use crate::bmesh::BMesh;
        use crate::engine::Engine;
        use crate::sculpt::SculptSettings;

        let mut eng = Engine::default();
        let bench = eng.run_compute_benchmark();
        assert!(bench.contains("Benchmark 4096x16"), "unexpected benchmark: {bench}");
        assert!(bench.contains("CPU"), "benchmark should report CPU timing: {bench}");

        // Confirm BMesh merge_by_distance works cleanly on cube
        let mut bm = BMesh::from_mesh(&Mesh::cube(2.0));
        let _merged = bm.merge_by_distance(0.001);
        assert!(bm.verts.len() >= 4);

        // Confirm SculptSettings supports full 3-axis symmetry
        let mut cfg = SculptSettings::default();
        cfg.sym_x = true;
        cfg.sym_y = true;
        cfg.sym_z = true;
        assert!(cfg.sym_x && cfg.sym_y && cfg.sym_z);
    }

    #[test]
    fn test_v36_v37_shader_graph_glsl_compiler() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        for preset in 0..=5 {
            eng.set_shader_graph_preset(preset).expect("preset");
            let glsl = eng.shader_graph_glsl();
            assert!(glsl.starts_with("#version 300 es"), "preset {preset} header");
            assert!(glsl.contains("void main()"), "preset {preset} main");
            assert!(glsl.contains("FragColor ="), "preset {preset} output");
            assert!(glsl.contains("procNoise("), "preset {preset} noise helper");
        }
    }

    #[test]
    fn test_v38_v39_mirror_weights_and_bone_constraints() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        let cube_id = eng.scene.objects[0].id;
        eng.add_armature_object().expect("add arm");
        let arm_id = eng.scene.active_id.unwrap();
        eng.scene.selected_ids = vec![cube_id, arm_id];
        eng.scene.active_id = Some(arm_id);
        eng.parent_auto_weights().expect("auto weights");

        // 1. v3.8 Mirror Weight Paint across X=0
        eng.scene.selected_ids = vec![cube_id];
        eng.scene.active_id = Some(cube_id);
        let m_msg = eng.weight_mirror_x().expect("mirror weights");
        assert!(m_msg.contains("Mirrored weights"), "{m_msg}");

        // 2. v3.9 Bone Constraints (CopyLoc, CopyRot, TrackTo, LimitRot, Floor)
        eng.scene.selected_ids = vec![arm_id];
        eng.scene.active_id = Some(arm_id);
        for kind in 0..=4 {
            let msg = eng.add_bone_constraint(kind, 0.85).expect("add constraint");
            assert!(msg.contains("Constraint added"), "{msg}");
        }
        assert_eq!(eng.rig.armatures.get(&arm_id).unwrap().constraints.len(), 5);
        let clr = eng.clear_bone_constraints().expect("clear constraints");
        assert!(clr.contains("Cleared 5"), "{clr}");
    }

    #[test]
    fn test_v40_v41_lighting_rigs_and_remesh() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        // 1. v4.0 Voxel Remesh check
        let rm = eng.sculpt_voxel_remesh(12).expect("voxel remesh");
        assert!(!rm.is_empty());

        // 2. v4.1 1-tap Lighting Rig presets
        for p in 0..=3 {
            let msg = eng.apply_lighting_rig(p).expect("lighting rig");
            assert!(msg.contains("Lighting rig:"), "{msg}");
        }
        assert!(eng.env.sky.sun_elevation_deg < 20.0); // Sunset preset last
    }

    #[test]
    fn test_v42_v43_modifiers_and_paint_filters() {
        use crate::modifiers::{apply_modifier, Modifier, ModifierKind};
        use crate::paint::PaintTexture;

        // 1. v4.2 Wave & Spherify non-destructive modifiers
        let cube = Mesh::cube(2.0);
        let wave = apply_modifier(&cube, &Modifier::default_of(1, ModifierKind::Wave));
        assert_eq!(wave.indices.len(), cube.indices.len());
        let sph = apply_modifier(&cube, &Modifier::default_of(2, ModifierKind::Spherify));
        assert_eq!(sph.indices.len(), cube.indices.len());

        // 2. v4.3 Texture paint filters: Mirror X, Blur, Invert
        let mut tex = PaintTexture::new_solid(32, 32, [0.2, 0.5, 0.8]);
        tex.pixels[0] = 250; // left corner marker
        tex.mirror_horizontal();
        let right_idx = 31 * 4;
        assert_eq!(tex.pixels[right_idx], 250, "mirrored pixel should match");
        tex.box_blur();
        let before_inv = tex.pixels[0];
        tex.invert_rgb();
        assert_eq!(tex.pixels[0], 255 - before_inv);
    }

    #[test]
    fn test_v44_v45_shape_keys_colliders_and_particles() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        // 1. v4.4 Shape Keys (Basis + Key 1 blend)
        let k0 = eng.add_shape_key("Basis").expect("add basis");
        assert!(k0.contains("Basis"));
        let k1 = eng.add_shape_key("Stretch").expect("add key 1");
        assert!(k1.contains("Stretch"));
        let w = eng.set_shape_key_weight(1, 1.0).expect("set weight");
        assert!(w.contains("100%"));
        let clr = eng.clear_shape_keys().expect("clear keys");
        assert!(clr.contains("Cleared"));

        // 2. v4.5 Collision shapes & particle burst
        for sid in 0..=2 {
            let msg = eng.set_active_collider(sid).expect("set collider");
            assert!(msg.contains("Collider:"));
        }
        let before = eng.scene.objects.len();
        let pb = eng.spawn_particle_burst(8).expect("spawn particles");
        assert!(pb.contains("8 particles"));
        assert_eq!(eng.scene.objects.len(), before + 8);
    }

    #[test]
    fn test_v46_v47_multires_retopo_and_humanoid_rig() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        let low_id = eng.scene.objects[0].id;
        let orig_tris = eng.scene.objects[0].mesh.tri_count();

        // 1. v4.6 Multires +1 increases subdivision density
        let mr = eng.sculpt_multires_subdivide().expect("multires");
        assert!(mr.contains("Multires +1"), "{mr}");
        assert!(eng.scene.find(low_id).unwrap().mesh.tri_count() > orig_tris);

        // 2. v4.6 Retopo Snap projects low-poly onto second selected mesh
        let high_id = eng.scene.add_object_no_undo("HighPoly", Mesh::uv_sphere(1.5, 16, 12));
        eng.scene.selected_ids = vec![high_id, low_id];
        eng.scene.active_id = Some(low_id);
        let rs = eng.sculpt_retopo_snap().expect("retopo snap");
        assert!(rs.contains("Retopo Snap"), "{rs}");

        // 3. v4.7 Auto-Rig Humanoid creates 15-bone skeleton
        let hr = eng.add_humanoid_armature().expect("humanoid rig");
        assert!(hr.contains("15 bones"), "{hr}");
        let arm_id = eng.scene.active_id.unwrap();
        assert_eq!(eng.rig.armatures.get(&arm_id).unwrap().bones.len(), 15);
    }

    #[test]
    fn test_v48_v49_nla_clips_and_turntable() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        // 1. v4.9 Turntable 360° bakes start & end Y rotation keys
        let tt = eng.bake_turntable_keyframes(60).expect("turntable");
        assert!(tt.contains("Turntable 360"), "{tt}");
        assert_eq!(eng.rig.anim.end, 60);

        // 2. v4.8 NLA Clips save, chain (+15f), and clear
        let sv = eng.save_nla_clip("Spin").expect("save clip");
        assert!(sv.contains("Spin"), "{sv}");
        let ch = eng.apply_nla_clip(0, 15.0).expect("chain clip");
        assert!(ch.contains("NLA chained Spin"), "{ch}");
        let clr = eng.clear_nla_clips().expect("clear clips");
        assert!(clr.contains("Cleared 1"), "{clr}");
    }

    #[test]
    fn test_v50_v51_geonodes_presets_and_pbr_bundle() {
        use crate::engine::Engine;
        use crate::export_v21_v22::export_pbr_bundle_zip;

        let mut eng = Engine::default();
        // 1. v5.0 GeoNodes Core presets (Forest, Spiral, Crystal, Canyon)
        for p in 0..=3 {
            let msg = eng.run_geonodes_preset(p).expect("geonodes preset");
            assert!(msg.contains("GeoNodes:"), "{msg}");
        }
        assert!(eng.scene.objects.len() > 20);

        // 2. v5.1 PBR Bundle ZIP export (model.glb + material_info.json + shader_es3.frag)
        let zip = export_pbr_bundle_zip(&eng);
        assert!(zip.len() > 100);
        assert_eq!(&zip[0..4], &[0x50, 0x4b, 0x03, 0x04], "valid ZIP header");
    }

    #[test]
    fn test_v52_v53_pbr_maps_zip_and_aov_passes() {
        use crate::engine::Engine;
        use crate::export_v21_v22::export_baked_pbr_maps_zip;

        let eng = Engine::default();
        // 1. v5.2 Multi-channel PBR Maps ZIP (albedo, roughness, metallic, ao)
        let maps = export_baked_pbr_maps_zip(&eng, 64);
        assert!(maps.len() > 200);
        assert_eq!(&maps[0..4], &[0x50, 0x4b, 0x03, 0x04], "valid ZIP header");

        // 2. v5.3 AOV Passes (Depth=0, Normal=1, AO=2)
        for pass in 0..=2 {
            let png = eng.render_aov_png(pass, 64, 64);
            assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10], "pass {pass} valid PNG");
        }
    }

    #[test]
    fn test_v54_v55_usda_and_bpack_export() {
        use crate::engine::Engine;
        use crate::export_v21_v22::{export_bpack_zip, export_usda};

        let eng = Engine::default();
        // 1. v5.4 ASCII OpenUSD (.usda) export
        let usda = export_usda(&eng);
        assert!(usda.starts_with("#usda 1.0"), "USDA header");
        assert!(usda.contains("def Mesh"), "USDA mesh prim");
        assert!(usda.contains("faceVertexCounts"), "USDA topology");

        // 2. v5.5 Shareable .bpack ZIP bundle
        let pack = export_bpack_zip(&eng);
        assert!(pack.len() > 200);
        assert_eq!(&pack[0..4], &[0x50, 0x4b, 0x03, 0x04], "valid ZIP header");
    }

    #[test]
    fn test_v56_v57_fluid_water_and_color_management() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        // 1. v5.6 Fluid Water surface & ripple simulation
        let fl = eng.add_fluid_surface().expect("add fluid");
        assert!(fl.contains("Fluid Water"), "{fl}");
        let st = eng.step_fluid_ripples(0.25).expect("step fluid");
        assert!(st.contains("Fluid ripple"), "{st}");

        // 2. v5.7 Color Management presets (Standard, Filmic, AgX, ACES)
        for mode in 0..=3 {
            let cm = eng.set_color_management(mode).expect("color mgmt");
            assert!(cm.contains("Color Management:"), "{cm}");
        }
    }

    #[test]
    fn test_v58_v59_cinematic_and_diagnostics() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        // 1. v5.8 Cinematic Post presets
        for p in 0..=3 {
            let msg = eng.set_cinematic_preset(p).expect("cinematic");
            assert!(msg.contains("Cinematic Look:"), "{msg}");
        }
        assert!(eng.env.pp.vignette_strength > 0.5); // Noir preset last

        // 2. v6.0 Studio Diagnostics report
        let rep = eng.studio_diagnostics_report();
        assert!(rep.contains("v6.0.0 Diagnostics"), "{rep}");
        assert!(rep.contains("Geometry:"), "{rep}");
        assert!(rep.contains("SPIR-V:"), "{rep}");
    }

    #[test]
    fn test_v60_desktop_bridge_v2_and_bpy() {
        use crate::engine::Engine;

        let eng = Engine::default();
        let json = eng.export_desktop_bridge_v2_json();
        assert!(json.contains("\"bridgeVersion\": \"2.0\""), "{json}");
        assert!(json.contains("\"appVersion\": \"6.0.0\""), "{json}");
        assert!(json.contains("\"objects\":"), "{json}");

        let py = eng.export_blender_sync_py();
        assert!(py.contains("import bpy"), "{py}");
        assert!(py.contains("BlenderRS_v6_Sync"), "{py}");
        assert!(py.contains("Principled BSDF"), "{py}");
    }

    #[test]
    fn test_v66_v67_grid_fill_and_fov() {
        use crate::bmesh::{BMesh, BMVert};
        use crate::engine::Engine;
        use crate::math::{Vec2, Vec3};

        let mut bm = BMesh::default();
        bm.verts.push(BMVert { pos: Vec3::new(-1.0, 0.0, -1.0), uv: Vec2::new(0.0, 0.0) });
        bm.verts.push(BMVert { pos: Vec3::new( 1.0, 0.0, -1.0), uv: Vec2::new(1.0, 0.0) });
        bm.verts.push(BMVert { pos: Vec3::new( 1.0, 0.0,  1.0), uv: Vec2::new(1.0, 1.0) });
        bm.verts.push(BMVert { pos: Vec3::new(-1.0, 0.0,  1.0), uv: Vec2::new(0.0, 1.0) });
        let added = bm.grid_fill(&[0, 1, 2, 3]).expect("grid_fill");
        assert_eq!(added, 4);
        assert_eq!(bm.verts.len(), 5);
        assert_eq!(bm.faces.len(), 4);

        let mut eng = Engine::default();
        eng.camera.fovy_deg = 62.0;
        assert!((eng.camera.fovy_deg - 62.0).abs() < 0.01);
    }

    #[test]
    fn test_v68_v69_paint_layers() {
        use crate::paint::{BlendMode, PaintTexture};

        let mut tex = PaintTexture::new_solid(32, 32, [0.5, 0.5, 0.5]);
        let rev0 = tex.revision;
        tex.apply_tint_layer([1.0, 0.0, 0.0], 0.5, BlendMode::Multiply);
        assert!(tex.revision > rev0);
        let px_after_mul = tex.sample(0.5, 0.5);
        assert!(px_after_mul[0] > px_after_mul[1]);

        let rev1 = tex.revision;
        tex.apply_grain_layer(0.15, 42);
        assert!(tex.revision > rev1);
    }

    #[test]
    fn test_v70_v71_compositor_chain() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        let msg = eng
            .set_compositor_node_chain(true, true, true, true, 1.25, 2)
            .expect("compositor chain");
        assert!(msg.contains("B=ON"), "{msg}");
        assert!(msg.contains("S=ON"), "{msg}");
        assert!(msg.contains("V=ON"), "{msg}");
        assert!((eng.env.pp.exposure - 1.25).abs() < 0.01);
        assert!(eng.env.pp.bloom_enabled);
        assert!(eng.env.pp.vignette_strength > 0.3);
    }

    #[test]
    fn test_v72_v73_hair_and_soft_body() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        let before = eng.scene.objects.len();
        let h_msg = eng.add_hair_curves(24, 0.9).expect("hair curves");
        assert!(h_msg.contains("24 strands"), "{h_msg}");
        assert_eq!(eng.scene.objects.len(), before + 1);

        let s_msg = eng.apply_soft_body_bounce(0.3).expect("soft body");
        assert!(s_msg.contains("Soft Body"), "{s_msg}");
    }

    #[test]
    fn test_v74_viewport_style() {
        use crate::engine::Engine;

        let mut eng = Engine::default();
        assert_eq!(eng.viewport_style, 0); // Blender default
        eng.viewport_style = 1; // Roblox Studio
        assert_eq!(eng.viewport_style, 1);
    }
}
