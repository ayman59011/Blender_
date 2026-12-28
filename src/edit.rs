use crate::math::{Vec2, Vec3};
use crate::mesh::{Mesh, Vertex};
use std::collections::HashMap;

/// Subdivides every triangle into 4 triangles using edge midpoints.
/// Caps growth to protect mobile memory.
pub fn subdivide(mesh: &mut Mesh) -> Result<(), String> {
    if mesh.tri_count() > 25_000 {
        return Err("Mesh already high-poly (>25k triangles)".to_string());
    }
    let was_smooth = mesh.smooth_shaded;
    if was_smooth {
        mesh.weld_positions(1e-4);
    }

    let mut verts = mesh.vertices.clone();
    let mut mid_cache: HashMap<(u32, u32), u32> = HashMap::new();
    let mut new_indices = Vec::with_capacity(mesh.indices.len() * 4);

    let mut midpoint = |a: u32, b: u32| -> u32 {
        let key = if a < b { (a, b) } else { (b, a) };
        if let Some(&id) = mid_cache.get(&key) {
            return id;
        }
        let va = verts[a as usize];
        let vb = verts[b as usize];
        let p = (va.position() + vb.position()) * 0.5;
        let n = (va.norm() + vb.norm()).normalized_or(Vec3::Y);
        let uv = Vec2::new(
            (va.uv[0] + vb.uv[0]) * 0.5,
            (va.uv[1] + vb.uv[1]) * 0.5,
        );
        let id = verts.len() as u32;
        verts.push(Vertex::new(p, n, uv));
        mid_cache.insert(key, id);
        id
    };

    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        let ab = midpoint(a, b);
        let bc = midpoint(b, c);
        let ca = midpoint(c, a);
        new_indices.extend_from_slice(&[a, ab, ca, b, bc, ab, c, ca, bc, ab, bc, ca]);
    }

    mesh.vertices = verts;
    mesh.indices = new_indices;
    if was_smooth {
        mesh.compute_smooth_normals();
    } else {
        mesh.compute_flat_normals();
    }
    mesh.rebuild_wire_indices();
    mesh.bump_revision();
    Ok(())
}

/// Applies Laplacian smoothing (welding coincident vertices first so cubes round smoothly!).
pub fn smooth_vertices(mesh: &mut Mesh, factor: f32, iterations: usize) {
    let was_smooth = mesh.smooth_shaded;
    mesh.weld_positions(1e-4);
    let n = mesh.vertices.len();
    if n == 0 {
        return;
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for tri in mesh.indices.chunks_exact(3) {
        let ids = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        for i in 0..3 {
            let a = ids[i];
            let b = ids[(i + 1) % 3];
            if !adj[a].contains(&b) {
                adj[a].push(b);
            }
            if !adj[b].contains(&a) {
                adj[b].push(a);
            }
        }
    }

    let f = factor.clamp(0.0, 1.0);
    for _ in 0..iterations.max(1) {
        let prev: Vec<Vec3> = mesh.vertices.iter().map(|v| v.position()).collect();
        for i in 0..n {
            if adj[i].is_empty() {
                continue;
            }
            let mut avg = Vec3::ZERO;
            for &nb in &adj[i] {
                avg += prev[nb];
            }
            avg = avg / (adj[i].len() as f32);
            let next = prev[i].lerp(avg, f);
            mesh.vertices[i].pos = next.to_array();
        }
    }

    if was_smooth {
        mesh.compute_smooth_normals();
    } else {
        mesh.compute_flat_normals();
    }
    mesh.rebuild_wire_indices();
    mesh.bump_revision();
}

/// Mirrors geometry across the local X axis and flips triangle winding so normals stay outward.
pub fn mirror_x(mesh: &mut Mesh) {
    for v in &mut mesh.vertices {
        v.pos[0] = -v.pos[0];
        v.normal[0] = -v.normal[0];
        v.outline_normal[0] = -v.outline_normal[0];
    }
    for tri in mesh.indices.chunks_exact_mut(3) {
        tri.swap(1, 2);
    }
    mesh.rebuild_wire_indices();
    mesh.bump_revision();
}

/// Flips triangle winding and normals inside-out.
pub fn flip_normals(mesh: &mut Mesh) {
    for v in &mut mesh.vertices {
        v.normal[0] = -v.normal[0];
        v.normal[1] = -v.normal[1];
        v.normal[2] = -v.normal[2];
        v.outline_normal[0] = -v.outline_normal[0];
        v.outline_normal[1] = -v.outline_normal[1];
        v.outline_normal[2] = -v.outline_normal[2];
    }
    for tri in mesh.indices.chunks_exact_mut(3) {
        tri.swap(1, 2);
    }
    mesh.rebuild_wire_indices();
    mesh.bump_revision();
}

/// Subtle twist modifier around the local Y axis.
pub fn twist_y(mesh: &mut Mesh, angle_rad: f32) {
    for v in &mut mesh.vertices {
        let y = v.pos[1];
        let a = y * angle_rad;
        let (s, c) = a.sin_cos();
        let x = v.pos[0];
        let z = v.pos[2];
        v.pos[0] = x * c - z * s;
        v.pos[2] = x * s + z * c;
    }
    mesh.recompute_normals();
}

/// Recenters mesh vertices around the origin (0, 0, 0).
pub fn center_origin(mesh: &mut Mesh) -> Vec3 {
    let b = mesh.bounds();
    if !b.is_valid() {
        return Vec3::ZERO;
    }
    let c = b.center();
    shift_mesh_origin(mesh, c);
    c
}

/// Subtracts a local-space offset from every vertex position without changing normals.
pub fn shift_mesh_origin(mesh: &mut Mesh, local_offset: Vec3) {
    for v in &mut mesh.vertices {
        v.pos[0] -= local_offset.x;
        v.pos[1] -= local_offset.y;
        v.pos[2] -= local_offset.z;
    }
    mesh.bump_revision();
}

/// Bakes a transform matrix directly into mesh geometry, flipping winding if determinant < 0.
pub fn apply_transform_to_mesh(mesh: &mut Mesh, mat: crate::math::Mat4) {
    let nmat = mat.normal_mat3();
    for v in &mut mesh.vertices {
        let p = mat.transform_point(v.position());
        v.pos = p.to_array();
        let n = v.norm();
        let nn = Vec3::new(
            nmat[0] * n.x + nmat[3] * n.y + nmat[6] * n.z,
            nmat[1] * n.x + nmat[4] * n.y + nmat[7] * n.z,
            nmat[2] * n.x + nmat[5] * n.y + nmat[8] * n.z,
        )
        .normalized_or(Vec3::Y);
        v.normal = nn.to_array();
    }
    if mat.determinant3() < 0.0 {
        for tri in mesh.indices.chunks_exact_mut(3) {
            tri.swap(1, 2);
        }
    }
    mesh.rebuild_wire_indices();
    mesh.compute_outline_normals();
    mesh.bump_revision();
}
