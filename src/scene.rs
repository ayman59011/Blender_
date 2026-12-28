use crate::camera::UpAxis;
use crate::math::{Aabb, Mat4, Quat, Vec3, PI};
use crate::mesh::Mesh;
use std::collections::HashMap;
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

use crate::lights_env::LightData;
use crate::pbr::{AlphaMode, ImageTex, MaterialSlot, ProceduralKind};

#[derive(Copy, Clone, Debug)]
pub struct Material {
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    // v1.0 PBR channels & procedural pattern
    pub emission: [f32; 3],
    pub emission_strength: f32,
    pub ao_strength: f32,
    pub normal_strength: f32,
    pub alpha: f32,
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub proc_kind: ProceduralKind,
    pub proc_scale: f32,
    pub proc_color2: [f32; 3],
}

impl Default for Material {
    fn default() -> Self {
        Self {
            base_color: [0.78, 0.78, 0.80],
            metallic: 0.1,
            roughness: 0.45,
            emission: [0.0, 0.0, 0.0],
            emission_strength: 0.0,
            ao_strength: 1.0,
            normal_strength: 0.0,
            alpha: 1.0,
            alpha_mode: AlphaMode::Opaque,
            alpha_cutoff: 0.5,
            proc_kind: ProceduralKind::None,
            proc_scale: 6.0,
            proc_color2: [0.22, 0.24, 0.28],
        }
    }
}

#[derive(Clone, Debug)]
pub struct Collection {
    pub id: u32,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub color: [f32; 3],
}

pub const COLLECTION_PALETTE: [[f32; 3]; 6] = [
    [0.95, 0.56, 0.14], // Orange
    [0.30, 0.62, 0.96], // Blue
    [0.30, 0.80, 0.55], // Green
    [0.90, 0.34, 0.38], // Red
    [0.70, 0.46, 0.96], // Purple
    [0.92, 0.78, 0.24], // Gold
];

use crate::curves_gen::CurveData;
use crate::modifiers::Modifier;
use crate::paint::PaintTexture;
use crate::uv::UvChannel;
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub struct SceneObject {
    pub id: u32,
    pub name: String,
    /// Evaluated (renderable) mesh.
    pub mesh: Arc<Mesh>,
    /// Original base mesh when one or more non-destructive modifiers are attached.
    pub base_mesh: Option<Arc<Mesh>>,
    pub modifiers: Vec<Modifier>,
    pub transform: Transform,
    pub material: Material,
    pub visible: bool,
    pub locked: bool,
    pub parent_id: Option<u32>,
    pub collection_id: u32,
    pub curve: Option<CurveData>,
    // v0.8 UV & Seams
    pub uv_seams: HashSet<(u32, u32)>,
    pub uv_maps: Vec<UvChannel>,
    pub active_uv: usize,
    // v0.9 Vertex Paint & Texture Paint
    pub vertex_colors: Vec<[f32; 3]>,
    pub paint_tex: Option<PaintTexture>,
    // v1.0 PBR Material Slots, Shader Graph & Imported Textures
    pub material_slots: Vec<MaterialSlot>,
    pub active_mat_slot: usize,
    pub face_materials: Vec<u16>,
    pub pbr_tex: Option<ImageTex>,
    pub normal_tex: Option<ImageTex>,
    pub shader_preset: u8,
    // v1.1 Light objects in Outliner
    pub light: Option<LightData>,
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

    /// Returns the source mesh used for modifier stack evaluation.
    pub fn source_mesh(&self) -> &Arc<Mesh> {
        self.base_mesh.as_ref().unwrap_or(&self.mesh)
    }

    /// Re-evaluates the non-destructive modifier stack into `self.mesh` while keeping `base_mesh` intact.
    pub fn reevaluate_modifiers(&mut self) {
        if self.modifiers.is_empty() {
            if let Some(bm) = self.base_mesh.take() {
                let mut m = (*bm).clone();
                m.revision = self.mesh.revision.wrapping_add(1).max(1);
                self.mesh = Arc::new(m);
            }
            return;
        }
        if self.base_mesh.is_none() {
            self.base_mesh = Some(Arc::clone(&self.mesh));
        }
        let base = self.base_mesh.as_ref().unwrap();
        let mut evaluated = crate::modifiers::evaluate_stack(base, &self.modifiers);
        evaluated.revision = self.mesh.revision.wrapping_add(1).max(1);
        self.mesh = Arc::new(evaluated);
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum InteractionMode {
    Object = 0,
    Edit = 1,
    Sculpt = 2,
    VertexPaint = 3,
    TexturePaint = 4,
}

impl InteractionMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Edit,
            2 => Self::Sculpt,
            3 => Self::VertexPaint,
            4 => Self::TexturePaint,
            _ => Self::Object,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShadingMode {
    Wireframe = 0,
    Solid = 1,
    Material = 2,
    XRay = 3,
    MatCapClay = 4,
    MatCapChrome = 5,
}

impl ShadingMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Wireframe,
            1 => Self::Solid,
            2 => Self::Material,
            3 => Self::XRay,
            4 => Self::MatCapClay,
            5 => Self::MatCapChrome,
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
    Cursor = 4,
    Measure = 5,
    BoxSelect = 6,
    LassoSelect = 7,
    Knife = 8,
}

impl ToolMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Select,
            1 => Self::Move,
            2 => Self::Rotate,
            3 => Self::Scale,
            4 => Self::Cursor,
            5 => Self::Measure,
            6 => Self::BoxSelect,
            7 => Self::LassoSelect,
            8 => Self::Knife,
            _ => Self::Select,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TransformSpace {
    World = 0,
    Local = 1,
}

impl TransformSpace {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Local,
            _ => Self::World,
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
    pub collections: Vec<Collection>,
    pub selected_ids: Vec<u32>,
    pub active_id: Option<u32>,
    pub next_id: u32,
    pub next_collection_id: u32,
}

pub struct Scene {
    pub objects: Vec<SceneObject>,
    pub collections: Vec<Collection>,
    pub selected_ids: Vec<u32>,
    pub active_id: Option<u32>,
    pub next_id: u32,
    pub next_collection_id: u32,
    undo_stack: Vec<SceneSnapshot>,
    redo_stack: Vec<SceneSnapshot>,
}

const MAX_UNDO: usize = 32;
const MAX_HIERARCHY_DEPTH: usize = 64;

impl Default for Scene {
    fn default() -> Self {
        let mut s = Self {
            objects: Vec::new(),
            collections: vec![Collection {
                id: 1,
                name: "Collection".to_string(),
                visible: true,
                locked: false,
                color: COLLECTION_PALETTE[0],
            }],
            selected_ids: Vec::new(),
            active_id: None,
            next_id: 1,
            next_collection_id: 2,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        // Classic Blender startup scene: Cube sitting on the floor grid!
        let cube_id = s.add_object_no_undo("Cube", Mesh::cube(1.8));
        if let Some(obj) = s.find_mut(cube_id) {
            obj.transform.position = Vec3::new(0.0, 0.9, 0.0);
            obj.material.base_color = [0.80, 0.80, 0.82];
        }
        s.select_only(cube_id);
        s
    }
}

impl Scene {
    pub fn snapshot(&self) -> SceneSnapshot {
        SceneSnapshot {
            objects: self.objects.clone(),
            collections: self.collections.clone(),
            selected_ids: self.selected_ids.clone(),
            active_id: self.active_id,
            next_id: self.next_id,
            next_collection_id: self.next_collection_id,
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

    pub fn clear_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.snapshot());
            self.objects = prev.objects;
            self.collections = prev.collections;
            self.selected_ids = prev.selected_ids;
            self.active_id = prev.active_id;
            self.next_id = prev.next_id;
            self.next_collection_id = prev.next_collection_id;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.snapshot());
            self.objects = next.objects;
            self.collections = next.collections;
            self.selected_ids = next.selected_ids;
            self.active_id = next.active_id;
            self.next_id = next.next_id;
            self.next_collection_id = next.next_collection_id;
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

    // --- Collections ---

    pub fn find_collection(&self, id: u32) -> Option<&Collection> {
        self.collections.iter().find(|c| c.id == id)
    }

    pub fn find_collection_mut(&mut self, id: u32) -> Option<&mut Collection> {
        self.collections.iter_mut().find(|c| c.id == id)
    }

    pub fn is_object_effectively_visible(&self, obj: &SceneObject) -> bool {
        obj.visible
            && self
                .find_collection(obj.collection_id)
                .is_none_or(|c| c.visible)
    }

    pub fn is_object_effectively_locked(&self, obj: &SceneObject) -> bool {
        obj.locked
            || self
                .find_collection(obj.collection_id)
                .is_some_and(|c| c.locked)
    }

    pub fn add_collection(&mut self, name: &str) -> u32 {
        self.push_undo();
        let id = self.next_collection_id;
        self.next_collection_id += 1;
        let trimmed = name.trim();
        let col_name = if trimmed.is_empty() {
            format!("Collection.{:02}", self.collections.len())
        } else {
            trimmed.to_string()
        };
        let color = COLLECTION_PALETTE[(self.collections.len()) % COLLECTION_PALETTE.len()];
        self.collections.push(Collection {
            id,
            name: col_name,
            visible: true,
            locked: false,
            color,
        });
        id
    }

    pub fn rename_collection(&mut self, id: u32, name: &str) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Collection name cannot be empty".to_string());
        }
        if self.find_collection(id).is_none() {
            return Err("Collection not found".to_string());
        }
        self.push_undo();
        if let Some(c) = self.find_collection_mut(id) {
            c.name = trimmed.to_string();
        }
        Ok(())
    }

    pub fn delete_collection(&mut self, id: u32) -> Result<(), String> {
        if id == 1 {
            return Err("Cannot delete the default Collection".to_string());
        }
        if self.find_collection(id).is_none() {
            return Err("Collection not found".to_string());
        }
        self.push_undo();
        for o in &mut self.objects {
            if o.collection_id == id {
                o.collection_id = 1;
            }
        }
        self.collections.retain(|c| c.id != id);
        Ok(())
    }

    pub fn move_selected_to_collection(&mut self, col_id: u32) -> Result<usize, String> {
        if self.find_collection(col_id).is_none() {
            return Err("Target collection not found".to_string());
        }
        if self.selected_ids.is_empty() {
            return Err("No objects selected".to_string());
        }
        self.push_undo();
        let sel = self.selected_ids.clone();
        let mut moved = 0usize;
        for o in &mut self.objects {
            if sel.contains(&o.id) {
                o.collection_id = col_id;
                moved += 1;
            }
        }
        Ok(moved)
    }

    pub fn cycle_collection_color(&mut self, col_id: u32) {
        if let Some(c) = self.find_collection_mut(col_id) {
            let cur_idx = COLLECTION_PALETTE
                .iter()
                .position(|p| (p[0] - c.color[0]).abs() < 0.02 && (p[1] - c.color[1]).abs() < 0.02)
                .unwrap_or(0);
            c.color = COLLECTION_PALETTE[(cur_idx + 1) % COLLECTION_PALETTE.len()];
        }
    }

    // --- Hierarchy & World Matrices ---

    pub fn is_ancestor(&self, possible_ancestor: u32, node_id: u32) -> bool {
        let mut cur = self.find(node_id).and_then(|o| o.parent_id);
        let mut steps = 0;
        while let Some(pid) = cur {
            if pid == possible_ancestor {
                return true;
            }
            steps += 1;
            if steps >= MAX_HIERARCHY_DEPTH {
                break;
            }
            cur = self.find(pid).and_then(|o| o.parent_id);
        }
        false
    }

    pub fn hierarchy_depth(&self, id: u32) -> usize {
        let mut depth = 0usize;
        let mut cur = self.find(id).and_then(|o| o.parent_id);
        while let Some(pid) = cur {
            depth += 1;
            if depth >= MAX_HIERARCHY_DEPTH {
                break;
            }
            cur = self.find(pid).and_then(|o| o.parent_id);
        }
        depth
    }

    pub fn parent_world_matrix(&self, id: u32) -> Mat4 {
        let mut chain = Vec::new();
        let mut cur = self.find(id).and_then(|o| o.parent_id);
        while let Some(pid) = cur {
            if chain.contains(&pid) || chain.len() >= MAX_HIERARCHY_DEPTH {
                break;
            }
            let Some(pobj) = self.find(pid) else {
                break;
            };
            chain.push(pid);
            cur = pobj.parent_id;
        }
        let mut mat = Mat4::IDENTITY;
        for pid in chain.into_iter().rev() {
            if let Some(pobj) = self.find(pid) {
                mat = mat * pobj.transform.to_mat4();
            }
        }
        mat
    }

    pub fn world_matrix(&self, id: u32) -> Mat4 {
        let Some(obj) = self.find(id) else {
            return Mat4::IDENTITY;
        };
        self.parent_world_matrix(id) * obj.transform.to_mat4()
    }

    pub fn object_world_bounds(&self, obj: &SceneObject) -> Aabb {
        obj.mesh.world_bounds(self.world_matrix(obj.id))
    }

    pub fn set_parent(
        &mut self,
        child_id: u32,
        new_parent: Option<u32>,
        keep_transform: bool,
    ) -> Result<(), String> {
        if new_parent == Some(child_id) {
            return Err("Cannot parent an object to itself".to_string());
        }
        if let Some(pid) = new_parent {
            if self.find(pid).is_none() {
                return Err("Parent object not found".to_string());
            }
            if self.is_ancestor(child_id, pid) {
                return Err("Cannot create cyclic parent relationship".to_string());
            }
        }
        let child = self.find(child_id).ok_or("Child object not found")?;
        if self.is_object_effectively_locked(child) {
            return Err("Object is locked".to_string());
        }
        let old_world = if keep_transform {
            Some(self.world_matrix(child_id))
        } else {
            None
        };
        if let Some(obj) = self.find_mut(child_id) {
            obj.parent_id = new_parent;
        }
        if let Some(ow) = old_world {
            let p_inv = self
                .parent_world_matrix(child_id)
                .inverse()
                .unwrap_or(Mat4::IDENTITY);
            let local_m = p_inv * ow;
            let (pos, q, scale) = local_m.decompose_trs();
            if let Some(obj) = self.find_mut(child_id) {
                obj.transform = Transform {
                    position: pos,
                    rotation: q.to_euler_xyz(),
                    scale,
                };
            }
        }
        Ok(())
    }

    pub fn parent_selected_to_active(&mut self) -> Result<usize, String> {
        let Some(active) = self.active_id else {
            return Err("No active parent selected".to_string());
        };
        let children: Vec<u32> = self
            .selected_ids
            .iter()
            .copied()
            .filter(|&id| id != active)
            .collect();
        if children.is_empty() {
            return Err("Select at least 2 objects (child + active parent)".to_string());
        }
        self.push_undo();
        let mut count = 0usize;
        for cid in children {
            if self.set_parent(cid, Some(active), true).is_ok() {
                count += 1;
            }
        }
        if count == 0 {
            self.undo();
            return Err("Could not parent selected objects".to_string());
        }
        Ok(count)
    }

    pub fn clear_parent_selected(&mut self) -> Result<usize, String> {
        let targets: Vec<u32> = self
            .selected_ids
            .iter()
            .copied()
            .filter(|&id| {
                self.find(id)
                    .is_some_and(|o| o.parent_id.is_some() && !self.is_object_effectively_locked(o))
            })
            .collect();
        if targets.is_empty() {
            return Err("No unlocked parented objects selected".to_string());
        }
        self.push_undo();
        for id in &targets {
            let _ = self.set_parent(*id, None, true);
        }
        Ok(targets.len())
    }

    // --- Multi-Selection ---

    #[inline]
    pub fn is_selected(&self, id: u32) -> bool {
        self.selected_ids.contains(&id)
    }

    pub fn select_only(&mut self, id: u32) {
        if self.find(id).is_some() {
            self.selected_ids.clear();
            self.selected_ids.push(id);
            self.active_id = Some(id);
        }
    }

    /// Blender Shift+Click selection toggle: add+activate, promote to active, or remove.
    pub fn toggle_select(&mut self, id: u32) {
        if self.find(id).is_none() {
            return;
        }
        if !self.selected_ids.contains(&id) {
            self.selected_ids.push(id);
            self.active_id = Some(id);
        } else if self.active_id != Some(id) {
            self.active_id = Some(id);
        } else {
            self.selected_ids.retain(|&x| x != id);
            self.active_id = self.selected_ids.last().copied();
        }
    }

    pub fn select_all(&mut self) {
        self.selected_ids = self
            .objects
            .iter()
            .filter(|o| self.is_object_effectively_visible(o) && !self.is_object_effectively_locked(o))
            .map(|o| o.id)
            .collect();
        if self.active_id.is_none_or(|a| !self.selected_ids.contains(&a)) {
            self.active_id = self.selected_ids.last().copied();
        }
    }

    pub fn deselect_all(&mut self) {
        self.selected_ids.clear();
        self.active_id = None;
    }

    pub fn invert_selection(&mut self) {
        let prev = self.selected_ids.clone();
        self.selected_ids = self
            .objects
            .iter()
            .filter(|o| {
                self.is_object_effectively_visible(o)
                    && !self.is_object_effectively_locked(o)
                    && !prev.contains(&o.id)
            })
            .map(|o| o.id)
            .collect();
        self.active_id = self.selected_ids.last().copied();
    }

    /// Unlocked selected IDs with no selected ancestor (prevents double-transforming hierarchies).
    pub fn selected_root_ids(&self) -> Vec<u32> {
        self.selected_ids
            .iter()
            .copied()
            .filter(|&id| {
                let Some(obj) = self.find(id) else {
                    return false;
                };
                if self.is_object_effectively_locked(obj) {
                    return false;
                }
                !self
                    .selected_ids
                    .iter()
                    .any(|&other| other != id && self.is_ancestor(other, id))
            })
            .collect()
    }

    pub fn selected_bounds(&self) -> Aabb {
        let mut aabb = Aabb::EMPTY;
        for &id in &self.selected_ids {
            if let Some(o) = self.find(id) {
                if self.is_object_effectively_visible(o) {
                    let ob = self.object_world_bounds(o);
                    if ob.is_valid() {
                        aabb.include(ob.min);
                        aabb.include(ob.max);
                    }
                }
            }
        }
        aabb
    }

    pub fn instance_count(&self, obj: &SceneObject) -> usize {
        self.objects
            .iter()
            .filter(|o| Arc::ptr_eq(&o.mesh, &obj.mesh))
            .count()
    }

    // --- Object CRUD ---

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
            base_mesh: None,
            modifiers: Vec::new(),
            transform: Transform::default(),
            material: Material::default(),
            visible: true,
            locked: false,
            parent_id: None,
            collection_id: 1,
            curve: None,
            uv_seams: HashSet::new(),
            uv_maps: Vec::new(),
            active_uv: 0,
            vertex_colors: Vec::new(),
            paint_tex: None,
            material_slots: Vec::new(),
            active_mat_slot: 0,
            face_materials: Vec::new(),
            pbr_tex: None,
            normal_tex: None,
            shader_preset: 0,
            light: None,
        };
        self.objects.push(obj);
        id
    }

    pub fn add_primitive(&mut self, kind: i32) -> u32 {
        self.add_primitive_at(kind, UpAxis::YUp, None)
    }

    pub fn add_primitive_at(
        &mut self,
        kind: i32,
        up_axis: UpAxis,
        spawn_at: Option<Vec3>,
    ) -> u32 {
        self.push_undo();
        let (name, mesh, h_off, color, rotate_for_zup) = match kind {
            0 => ("Cube", Mesh::cube(1.8), 0.9, [0.80, 0.80, 0.82], false),
            1 => ("UVSphere", Mesh::uv_sphere(1.0, 28, 18), 1.0, [0.76, 0.80, 0.86], true),
            2 => ("Icosphere", Mesh::icosphere(1.0, 2), 1.0, [0.82, 0.78, 0.74], false),
            3 => ("Cylinder", Mesh::cylinder(0.8, 2.0, 28), 1.0, [0.74, 0.82, 0.78], true),
            4 => ("Cone", Mesh::cone(0.9, 2.0, 28), 1.0, [0.86, 0.76, 0.72], true),
            5 => ("Torus", Mesh::torus(1.0, 0.35, 32, 16), 0.35, [0.88, 0.70, 0.45], true),
            6 => ("Plane", Mesh::plane(3.0, 4), 0.0, [0.72, 0.74, 0.76], true),
            _ => ("Cube", Mesh::cube(1.8), 0.9, [0.80, 0.80, 0.82], false),
        };
        let pos = if let Some(p) = spawn_at {
            p
        } else {
            let offset_x = if self.objects.is_empty() {
                0.0
            } else {
                ((self.objects.len() % 5) as f32 - 2.0) * 1.15
            };
            match up_axis {
                UpAxis::YUp => Vec3::new(offset_x, h_off, 0.0),
                UpAxis::ZUp => Vec3::new(offset_x, 0.0, h_off),
            }
        };
        let id = self.add_object_no_undo(name, mesh);
        if let Some(obj) = self.find_mut(id) {
            obj.transform.position = pos;
            if up_axis == UpAxis::ZUp && rotate_for_zup {
                obj.transform.rotation.x = PI * 0.5;
            }
            obj.material.base_color = color;
        }
        self.select_only(id);
        id
    }

    pub fn rename_object(&mut self, id: u32, new_name: &str) -> Result<(), String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err("Object name cannot be empty".to_string());
        }
        if self.find(id).is_none() {
            return Err("Object not found".to_string());
        }
        self.push_undo();
        if let Some(o) = self.find_mut(id) {
            o.name = trimmed.to_string();
        }
        Ok(())
    }

    pub fn find(&self, id: u32) -> Option<&SceneObject> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn find_mut(&mut self, id: u32) -> Option<&mut SceneObject> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    pub fn selected(&self) -> Option<&SceneObject> {
        self.active_id.and_then(|id| self.find(id))
    }

    pub fn selected_mut(&mut self) -> Option<&mut SceneObject> {
        let id = self.active_id?;
        self.find_mut(id)
    }

    pub fn delete_selected(&mut self) -> usize {
        let targets: Vec<u32> = self
            .selected_ids
            .iter()
            .copied()
            .filter(|&id| {
                self.find(id)
                    .is_some_and(|o| !self.is_object_effectively_locked(o))
            })
            .collect();
        if targets.is_empty() {
            return 0;
        }
        self.push_undo();

        // Reparent any surviving children to the deleted parent's parent while preserving world transform.
        for &del_id in &targets {
            let new_parent = self.find(del_id).and_then(|o| o.parent_id).filter(|p| !targets.contains(p));
            let children: Vec<u32> = self
                .objects
                .iter()
                .filter(|o| o.parent_id == Some(del_id) && !targets.contains(&o.id))
                .map(|o| o.id)
                .collect();
            for cid in children {
                let ow = self.world_matrix(cid);
                if let Some(cobj) = self.find_mut(cid) {
                    cobj.parent_id = new_parent;
                }
                let p_inv = self
                    .parent_world_matrix(cid)
                    .inverse()
                    .unwrap_or(Mat4::IDENTITY);
                let (pos, q, scale) = (p_inv * ow).decompose_trs();
                if let Some(cobj) = self.find_mut(cid) {
                    cobj.transform = Transform {
                        position: pos,
                        rotation: q.to_euler_xyz(),
                        scale,
                    };
                }
            }
        }

        self.objects.retain(|o| !targets.contains(&o.id));
        self.selected_ids.retain(|id| !targets.contains(id));
        if self.active_id.is_some_and(|a| targets.contains(&a)) {
            self.active_id = self.objects.last().map(|o| o.id);
            if let Some(aid) = self.active_id {
                if !self.selected_ids.contains(&aid) {
                    self.selected_ids.push(aid);
                }
            }
        }
        targets.len()
    }

    pub fn duplicate_selected(&mut self, linked_instance: bool, up_axis: UpAxis) -> Vec<u32> {
        let srcs: Vec<SceneObject> = self
            .selected_ids
            .iter()
            .filter_map(|&id| self.find(id).cloned())
            .collect();
        if srcs.is_empty() {
            return Vec::new();
        }
        self.push_undo();

        let offset = match up_axis {
            UpAxis::YUp => Vec3::new(0.6, 0.0, 0.6),
            UpAxis::ZUp => Vec3::new(0.6, 0.6, 0.0),
        };
        let mut id_map: HashMap<u32, u32> = HashMap::new();
        let mut new_ids = Vec::with_capacity(srcs.len());

        for src in &srcs {
            let new_id = self.next_id;
            self.next_id += 1;
            id_map.insert(src.id, new_id);
            new_ids.push(new_id);
        }

        for src in srcs {
            let new_id = id_map[&src.id];
            let mesh = if linked_instance {
                Arc::clone(&src.mesh)
            } else {
                let mut cloned = (*src.mesh).clone();
                cloned.bump_revision();
                Arc::new(cloned)
            };
            let mapped_parent = src.parent_id.and_then(|p| id_map.get(&p).copied());
            let mut transform = src.transform;
            // Offset only roots of the duplicated selection so child local offsets remain intact.
            if mapped_parent.is_none() {
                transform.position += offset;
            }
            let suffix = if linked_instance { "inst" } else { "copy" };
            self.objects.push(SceneObject {
                id: new_id,
                name: format!("{}.{suffix}", src.name),
                mesh,
                base_mesh: src.base_mesh.as_ref().map(|bm| {
                    if linked_instance {
                        Arc::clone(bm)
                    } else {
                        let mut c = (**bm).clone();
                        c.bump_revision();
                        Arc::new(c)
                    }
                }),
                modifiers: src.modifiers.clone(),
                transform,
                material: src.material,
                visible: src.visible,
                locked: false,
                parent_id: mapped_parent,
                collection_id: src.collection_id,
                curve: src.curve.clone(),
                uv_seams: src.uv_seams.clone(),
                uv_maps: src.uv_maps.clone(),
                active_uv: src.active_uv,
                vertex_colors: src.vertex_colors.clone(),
                paint_tex: src.paint_tex.clone(),
                material_slots: src.material_slots.clone(),
                active_mat_slot: src.active_mat_slot,
                face_materials: src.face_materials.clone(),
                pbr_tex: src.pbr_tex.clone(),
                normal_tex: src.normal_tex.clone(),
                shader_preset: src.shader_preset,
                light: src.light.clone(),
            });
        }

        let prev_active = self.active_id;
        self.selected_ids = new_ids.clone();
        self.active_id = prev_active
            .and_then(|a| id_map.get(&a).copied())
            .or_else(|| new_ids.last().copied());
        new_ids
    }

    pub fn total_verts(&self) -> usize {
        self.objects
            .iter()
            .filter(|o| self.is_object_effectively_visible(o))
            .map(|o| o.mesh.vertices.len())
            .sum()
    }

    pub fn total_tris(&self) -> usize {
        self.objects
            .iter()
            .filter(|o| self.is_object_effectively_visible(o))
            .map(|o| o.mesh.tri_count())
            .sum()
    }

    pub fn scene_bounds(&self) -> Aabb {
        let mut aabb = Aabb::EMPTY;
        for o in &self.objects {
            if !self.is_object_effectively_visible(o) {
                continue;
            }
            let ob = self.object_world_bounds(o);
            if ob.is_valid() {
                aabb.include(ob.min);
                aabb.include(ob.max);
            }
        }
        aabb
    }
}
