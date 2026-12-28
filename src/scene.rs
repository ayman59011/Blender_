use crate::math::{Aabb, Mat4, Quat, Vec3};
use crate::mesh::Mesh;
use std::sync::Arc;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Transform {
    pub position: Vec3,
    /// Euler angles in radians (XYZ).
    pub rotation: Vec3,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Vec3::ZERO,
            scale: Vec3::ONE,
        }
    }
}

impl Transform {
    pub fn to_mat4(self) -> Mat4 {
        let q = Quat::from_euler_xyz(self.rotation.x, self.rotation.y, self.rotation.z);
        Mat4::from_trs(self.position, q, self.scale)
    }
}

#[derive(Copy, Clone, Debug)]
pub struct Material {
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            base_color: [0.78, 0.78, 0.80],
            metallic: 0.1,
            roughness: 0.45,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SceneObject {
    pub id: u32,
    pub name: String,
    pub mesh: Arc<Mesh>,
    pub transform: Transform,
    pub material: Material,
    pub visible: bool,
}

impl SceneObject {
    pub fn world_bounds(&self) -> Aabb {
        self.mesh.world_bounds(self.transform.to_mat4())
    }

    /// Copy-on-Write mutable access to mesh geometry so untouched Undo snapshots share memory.
    #[inline]
    pub fn mesh_mut(&mut self) -> &mut Mesh {
        Arc::make_mut(&mut self.mesh)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShadingMode {
    Wireframe = 0,
    Solid = 1,
    Material = 2,
    XRay = 3,
}

impl ShadingMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Wireframe,
            1 => Self::Solid,
            2 => Self::Material,
            3 => Self::XRay,
            _ => Self::Solid,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ToolMode {
    Select = 0,
    Move = 1,
    Rotate = 2,
    Scale = 3,
}

impl ToolMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Select,
            1 => Self::Move,
            2 => Self::Rotate,
            3 => Self::Scale,
            _ => Self::Select,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AxisConstraint {
    All = 0,
    X = 1,
    Y = 2,
    Z = 3,
}

impl AxisConstraint {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::X,
            2 => Self::Y,
            3 => Self::Z,
            _ => Self::All,
        }
    }

    pub fn unit_dir(self) -> Option<Vec3> {
        match self {
            Self::X => Some(Vec3::X),
            Self::Y => Some(Vec3::Y),
            Self::Z => Some(Vec3::Z),
            Self::All => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SceneSnapshot {
    pub objects: Vec<SceneObject>,
    pub selected_id: Option<u32>,
    pub next_id: u32,
}

pub struct Scene {
    pub objects: Vec<SceneObject>,
    pub selected_id: Option<u32>,
    pub next_id: u32,
    undo_stack: Vec<SceneSnapshot>,
    redo_stack: Vec<SceneSnapshot>,
}

const MAX_UNDO: usize = 32;

impl Default for Scene {
    fn default() -> Self {
        let mut s = Self {
            objects: Vec::new(),
            selected_id: None,
            next_id: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        // Classic Blender startup scene: Cube centered at Y=1.0 sitting on floor grid!
        let cube_id = s.add_object_no_undo("Cube", Mesh::cube(1.8));
        if let Some(obj) = s.find_mut(cube_id) {
            obj.transform.position = Vec3::new(0.0, 0.9, 0.0);
            obj.material.base_color = [0.80, 0.80, 0.82];
        }
        s.selected_id = Some(cube_id);
        s
    }
}

impl Scene {
    pub fn snapshot(&self) -> SceneSnapshot {
        SceneSnapshot {
            objects: self.objects.clone(),
            selected_id: self.selected_id,
            next_id: self.next_id,
        }
    }

    pub fn push_undo(&mut self) {
        let snap = self.snapshot();
        if self.undo_stack.len() >= MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.snapshot());
            self.objects = prev.objects;
            self.selected_id = prev.selected_id;
            self.next_id = prev.next_id;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.snapshot());
            self.objects = next.objects;
            self.selected_id = next.selected_id;
            self.next_id = next.next_id;
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_count(&self) -> usize {
        self.undo_stack.len()
    }

    /// Trims oldest Undo snapshots under Android memory pressure.
    pub fn trim_undo_keep(&mut self, max_keep: usize) {
        if self.undo_stack.len() > max_keep {
            let drop_n = self.undo_stack.len() - max_keep;
            self.undo_stack.drain(0..drop_n);
        }
        if self.redo_stack.len() > max_keep {
            let drop_n = self.redo_stack.len() - max_keep;
            self.redo_stack.drain(0..drop_n);
        }
    }

    pub fn add_object_no_undo(&mut self, base_name: &str, mesh: Mesh) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let existing_count = self
            .objects
            .iter()
            .filter(|o| o.name == base_name || o.name.starts_with(&format!("{base_name}.")))
            .count();
        let name = if existing_count == 0 {
            base_name.to_string()
        } else {
            format!("{base_name}.{:03}", existing_count)
        };
        let obj = SceneObject {
            id,
            name,
            mesh: Arc::new(mesh),
            transform: Transform::default(),
            material: Material::default(),
            visible: true,
        };
        self.objects.push(obj);
        id
    }

    pub fn add_primitive(&mut self, kind: i32) -> u32 {
        self.push_undo();
        let (name, mesh, y_off, color) = match kind {
            0 => ("Cube", Mesh::cube(1.8), 0.9, [0.80, 0.80, 0.82]),
            1 => ("UVSphere", Mesh::uv_sphere(1.0, 28, 18), 1.0, [0.76, 0.80, 0.86]),
            2 => ("Icosphere", Mesh::icosphere(1.0, 2), 1.0, [0.82, 0.78, 0.74]),
            3 => ("Cylinder", Mesh::cylinder(0.8, 2.0, 28), 1.0, [0.74, 0.82, 0.78]),
            4 => ("Cone", Mesh::cone(0.9, 2.0, 28), 1.0, [0.86, 0.76, 0.72]),
            5 => ("Torus", Mesh::torus(1.0, 0.35, 32, 16), 0.35, [0.88, 0.70, 0.45]),
            6 => ("Plane", Mesh::plane(3.0, 4), 0.0, [0.72, 0.74, 0.76]),
            _ => ("Cube", Mesh::cube(1.8), 0.9, [0.80, 0.80, 0.82]),
        };
        // Slight offset if scene already has objects so new primitives are easy to spot
        let offset_x = if self.objects.is_empty() {
            0.0
        } else {
            ((self.objects.len() % 5) as f32 - 2.0) * 1.15
        };
        let id = self.add_object_no_undo(name, mesh);
        if let Some(obj) = self.find_mut(id) {
            obj.transform.position = Vec3::new(offset_x, y_off, 0.0);
            obj.material.base_color = color;
        }
        self.selected_id = Some(id);
        id
    }

    pub fn find(&self, id: u32) -> Option<&SceneObject> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn find_mut(&mut self, id: u32) -> Option<&mut SceneObject> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    pub fn selected(&self) -> Option<&SceneObject> {
        self.selected_id.and_then(|id| self.find(id))
    }

    pub fn selected_mut(&mut self) -> Option<&mut SceneObject> {
        let id = self.selected_id?;
        self.find_mut(id)
    }

    pub fn delete_selected(&mut self) -> bool {
        let Some(id) = self.selected_id else {
            return false;
        };
        self.push_undo();
        self.objects.retain(|o| o.id != id);
        self.selected_id = self.objects.last().map(|o| o.id);
        true
    }

    pub fn duplicate_selected(&mut self) -> Option<u32> {
        let src = self.selected()?.clone();
        self.push_undo();
        let id = self.next_id;
        self.next_id += 1;
        let mut copy = src;
        copy.id = id;
        copy.name = format!("{}.copy", copy.name);
        copy.transform.position += Vec3::new(0.6, 0.0, 0.6);
        self.objects.push(copy);
        self.selected_id = Some(id);
        Some(id)
    }

    pub fn total_verts(&self) -> usize {
        self.objects.iter().filter(|o| o.visible).map(|o| o.mesh.vertices.len()).sum()
    }

    pub fn total_tris(&self) -> usize {
        self.objects.iter().filter(|o| o.visible).map(|o| o.mesh.tri_count()).sum()
    }

    pub fn scene_bounds(&self) -> Aabb {
        let mut aabb = Aabb::EMPTY;
        for o in &self.objects {
            if !o.visible {
                continue;
            }
            let ob = o.world_bounds();
            if ob.is_valid() {
                aabb.include(ob.min);
                aabb.include(ob.max);
            }
        }
        aabb
    }
}
