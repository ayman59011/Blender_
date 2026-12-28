//! Pure-Rust BSP-tree CSG Boolean engine (`Union`, `Difference`, `Intersect`).
//! Uses `f64` coordinates internally for robust plane splitting.

use crate::math::{Mat4, Vec2, Vec3};
use crate::mesh::{Mesh, Vertex};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BooleanOp {
    Union = 0,
    Difference = 1,
    Intersect = 2,
}

impl BooleanOp {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Difference,
            2 => Self::Intersect,
            _ => Self::Union,
        }
    }
}

#[derive(Copy, Clone, Debug)]
struct DVec3 {
    x: f64,
    y: f64,
    z: f64,
}

impl DVec3 {
    fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
    fn from_vec3(v: Vec3) -> Self {
        Self::new(v.x as f64, v.y as f64, v.z as f64)
    }
    fn to_vec3(self) -> Vec3 {
        Vec3::new(self.x as f32, self.y as f32, self.z as f32)
    }
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    fn mul(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    fn length(self) -> f64 {
        self.dot(self).sqrt()
    }
    fn normalized(self) -> Self {
        let l = self.length();
        if l > 1e-12 {
            self.mul(1.0 / l)
        } else {
            Self::new(0.0, 1.0, 0.0)
        }
    }
    fn lerp(self, o: Self, t: f64) -> Self {
        self.add(o.sub(self).mul(t))
    }
}

#[derive(Clone, Debug)]
struct CsgVert {
    pos: DVec3,
    uv: Vec2,
}

impl CsgVert {
    fn lerp(&self, o: &Self, t: f64) -> Self {
        Self {
            pos: self.pos.lerp(o.pos, t),
            uv: Vec2::new(
                self.uv.x + (o.uv.x - self.uv.x) * t as f32,
                self.uv.y + (o.uv.y - self.uv.y) * t as f32,
            ),
        }
    }
}

#[derive(Copy, Clone, Debug)]
struct Plane {
    normal: DVec3,
    w: f64,
}

const EPS: f64 = 1e-5;
const COPLANAR: u8 = 0;
const FRONT: u8 = 1;
const BACK: u8 = 2;
const SPANNING: u8 = 3;
const MAX_BSP_DEPTH: usize = 64;
const MAX_POLYS_PER_OP: usize = 4000;

impl Plane {
    fn from_points(a: DVec3, b: DVec3, c: DVec3) -> Option<Self> {
        let n = b.sub(a).cross(c.sub(a));
        if n.length() < 1e-10 {
            return None;
        }
        let normal = n.normalized();
        Some(Self {
            normal,
            w: normal.dot(a),
        })
    }

    fn flip(&mut self) {
        self.normal = self.normal.mul(-1.0);
        self.w = -self.w;
    }

    fn split_polygon(
        &self,
        poly: &Polygon,
        coplanar_front: &mut Vec<Polygon>,
        coplanar_back: &mut Vec<Polygon>,
        front: &mut Vec<Polygon>,
        back: &mut Vec<Polygon>,
    ) {
        let mut poly_type = 0u8;
        let mut types = Vec::with_capacity(poly.verts.len());
        for v in &poly.verts {
            let t = self.normal.dot(v.pos) - self.w;
            let ty = if t < -EPS {
                BACK
            } else if t > EPS {
                FRONT
            } else {
                COPLANAR
            };
            poly_type |= ty;
            types.push(ty);
        }

        match poly_type {
            COPLANAR => {
                if self.normal.dot(poly.plane.normal) > 0.0 {
                    coplanar_front.push(poly.clone());
                } else {
                    coplanar_back.push(poly.clone());
                }
            }
            FRONT => front.push(poly.clone()),
            BACK => back.push(poly.clone()),
            _ => {
                let mut f_verts = Vec::new();
                let mut b_verts = Vec::new();
                let len = poly.verts.len();
                for i in 0..len {
                    let j = (i + 1) % len;
                    let ti = types[i];
                    let tj = types[j];
                    let vi = &poly.verts[i];
                    let vj = &poly.verts[j];
                    if ti != BACK {
                        f_verts.push(vi.clone());
                    }
                    if ti != FRONT {
                        b_verts.push(vi.clone());
                    }
                    if (ti | tj) == SPANNING {
                        let denom = self.normal.dot(vj.pos.sub(vi.pos));
                        if denom.abs() > 1e-12 {
                            let t = ((self.w - self.normal.dot(vi.pos)) / denom).clamp(0.0, 1.0);
                            let mid = vi.lerp(vj, t);
                            f_verts.push(mid.clone());
                            b_verts.push(mid);
                        }
                    }
                }
                if f_verts.len() >= 3 {
                    if let Some(p) = Polygon::new(f_verts, poly.plane) {
                        front.push(p);
                    }
                }
                if b_verts.len() >= 3 {
                    if let Some(p) = Polygon::new(b_verts, poly.plane) {
                        back.push(p);
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Polygon {
    verts: Vec<CsgVert>,
    plane: Plane,
}

impl Polygon {
    fn new(verts: Vec<CsgVert>, fallback_plane: Plane) -> Option<Self> {
        if verts.len() < 3 {
            return None;
        }
        let plane = Plane::from_points(verts[0].pos, verts[1].pos, verts[2].pos)
            .unwrap_or(fallback_plane);
        Some(Self { verts, plane })
    }

    fn flip(&mut self) {
        self.verts.reverse();
        self.plane.flip();
    }
}

#[derive(Default)]
struct BspNode {
    plane: Option<Plane>,
    front: Option<Box<BspNode>>,
    back: Option<Box<BspNode>>,
    polygons: Vec<Polygon>,
}

impl BspNode {
    fn from_polygons(polygons: Vec<Polygon>) -> Self {
        let mut node = Self::default();
        node.build(polygons, 0);
        node
    }

    fn build(&mut self, polygons: Vec<Polygon>, depth: usize) {
        if polygons.is_empty() {
            return;
        }
        if depth >= MAX_BSP_DEPTH {
            self.polygons.extend(polygons);
            return;
        }
        if self.plane.is_none() {
            self.plane = Some(polygons[0].plane);
        }
        let plane = self.plane.unwrap();
        let mut front = Vec::new();
        let mut back = Vec::new();

        for poly in polygons {
            let mut co_f = Vec::new();
            let mut co_b = Vec::new();
            plane.split_polygon(&poly, &mut co_f, &mut co_b, &mut front, &mut back);
            self.polygons.extend(co_f);
            self.polygons.extend(co_b);
        }

        if !front.is_empty() {
            self.front
                .get_or_insert_with(|| Box::new(BspNode::default()))
                .build(front, depth + 1);
        }
        if !back.is_empty() {
            self.back
                .get_or_insert_with(|| Box::new(BspNode::default()))
                .build(back, depth + 1);
        }
    }

    fn invert(&mut self) {
        for p in &mut self.polygons {
            p.flip();
        }
        if let Some(ref mut pl) = self.plane {
            pl.flip();
        }
        if let Some(ref mut f) = self.front {
            f.invert();
        }
        if let Some(ref mut b) = self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn clip_polygons(&self, polygons: Vec<Polygon>) -> Vec<Polygon> {
        let Some(plane) = self.plane else {
            return polygons;
        };
        let mut front = Vec::new();
        let mut back = Vec::new();
        for poly in polygons {
            let mut co_f = Vec::new();
            let mut co_b = Vec::new();
            plane.split_polygon(&poly, &mut co_f, &mut co_b, &mut front, &mut back);
            front.extend(co_f);
            back.extend(co_b);
        }
        if let Some(ref f) = self.front {
            front = f.clip_polygons(front);
        }
        if let Some(ref b) = self.back {
            back = b.clip_polygons(back);
        } else {
            back.clear();
        }
        front.extend(back);
        front
    }

    fn clip_to(&mut self, other: &BspNode) {
        self.polygons = other.clip_polygons(std::mem::take(&mut self.polygons));
        if let Some(ref mut f) = self.front {
            f.clip_to(other);
        }
        if let Some(ref mut b) = self.back {
            b.clip_to(other);
        }
    }

    fn all_polygons(&self, out: &mut Vec<Polygon>) {
        out.extend(self.polygons.iter().cloned());
        if let Some(ref f) = self.front {
            f.all_polygons(out);
        }
        if let Some(ref b) = self.back {
            b.all_polygons(out);
        }
    }
}

fn mesh_to_polygons(mesh: &Mesh, model: Mat4) -> Vec<Polygon> {
    let mut polys = Vec::with_capacity(mesh.tri_count());
    let flip_winding = model.determinant3() < 0.0;
    for tri in mesh.indices.chunks_exact(3) {
        let (i0, i1, i2) = if flip_winding {
            (tri[0] as usize, tri[2] as usize, tri[1] as usize)
        } else {
            (tri[0] as usize, tri[1] as usize, tri[2] as usize)
        };
        let (Some(v0), Some(v1), Some(v2)) = (
            mesh.vertices.get(i0),
            mesh.vertices.get(i1),
            mesh.vertices.get(i2),
        ) else {
            continue;
        };
        let p0 = DVec3::from_vec3(model.transform_point(v0.position()));
        let p1 = DVec3::from_vec3(model.transform_point(v1.position()));
        let p2 = DVec3::from_vec3(model.transform_point(v2.position()));
        let Some(plane) = Plane::from_points(p0, p1, p2) else {
            continue;
        };
        polys.push(Polygon {
            verts: vec![
                CsgVert { pos: p0, uv: Vec2::new(v0.uv[0], v0.uv[1]) },
                CsgVert { pos: p1, uv: Vec2::new(v1.uv[0], v1.uv[1]) },
                CsgVert { pos: p2, uv: Vec2::new(v2.uv[0], v2.uv[1]) },
            ],
            plane,
        });
    }
    polys
}

fn polygons_to_mesh(polys: Vec<Polygon>, inv_model: Mat4, smooth: bool) -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for p in polys {
        if p.verts.len() < 3 {
            continue;
        }
        let n_world = p.plane.normal.to_vec3();
        let n_local = inv_model.transform_vector(n_world).normalized_or(Vec3::Y);
        let base = vertices.len() as u32;
        for v in &p.verts {
            let local_p = inv_model.transform_point(v.pos.to_vec3());
            vertices.push(Vertex::new(local_p, n_local, v.uv));
        }
        for i in 1..(p.verts.len() - 1) {
            indices.push(base);
            indices.push(base + i as u32);
            indices.push(base + i as u32 + 1);
        }
    }

    let mut mesh = Mesh::new(vertices, indices, smooth);
    if smooth {
        mesh.weld_positions(1e-4);
        mesh.compute_smooth_normals();
    } else {
        mesh.compute_flat_normals();
    }
    mesh
}

/// Performs an exact BSP-tree CSG Boolean operation between mesh A and mesh B in world space,
/// returning the resulting mesh expressed in A's local space.
pub fn boolean_op(
    mesh_a: &Mesh,
    mat_a: Mat4,
    mesh_b: &Mesh,
    mat_b: Mat4,
    op: BooleanOp,
) -> Result<Mesh, String> {
    let total_tris = mesh_a.tri_count() + mesh_b.tri_count();
    if total_tris > MAX_POLYS_PER_OP {
        return Err(format!(
            "Boolean poly count too high for mobile ({total_tris} > {MAX_POLYS_PER_OP}). Use simpler meshes."
        ));
    }
    let polys_a = mesh_to_polygons(mesh_a, mat_a);
    let polys_b = mesh_to_polygons(mesh_b, mat_b);
    if polys_a.is_empty() || polys_b.is_empty() {
        return Err("Boolean input mesh is empty".to_string());
    }

    let mut a = BspNode::from_polygons(polys_a);
    let mut b = BspNode::from_polygons(polys_b);

    match op {
        BooleanOp::Union => {
            a.clip_to(&b);
            b.clip_to(&a);
            b.invert();
            b.clip_to(&a);
            b.invert();
            let mut b_polys = Vec::new();
            b.all_polygons(&mut b_polys);
            a.build(b_polys, 0);
        }
        BooleanOp::Difference => {
            a.invert();
            a.clip_to(&b);
            b.clip_to(&a);
            b.invert();
            b.clip_to(&a);
            b.invert();
            let mut b_polys = Vec::new();
            b.all_polygons(&mut b_polys);
            a.build(b_polys, 0);
            a.invert();
        }
        BooleanOp::Intersect => {
            a.invert();
            b.clip_to(&a);
            b.invert();
            a.clip_to(&b);
            b.clip_to(&a);
            let mut b_polys = Vec::new();
            b.all_polygons(&mut b_polys);
            a.build(b_polys, 0);
            a.invert();
        }
    }

    let mut result = Vec::new();
    a.all_polygons(&mut result);
    if result.is_empty() {
        return Err("Boolean operation produced an empty mesh (objects may not overlap)".to_string());
    }

    let inv_a = mat_a.inverse().unwrap_or(Mat4::IDENTITY);
    Ok(polygons_to_mesh(result, inv_a, mesh_a.smooth_shaded))
}
