use crate::camera::{OrbitCamera, UpAxis};
use crate::edit;
use crate::format_gltf;
use crate::format_obj;
use crate::math::{Mat4, Quat, Ray, Vec2, Vec3, Vec4, EPS};
use crate::mesh::Mesh;
use crate::project_brs;
use crate::scene::{
    AxisConstraint, Material, Scene, SceneObject, ShadingMode, ToolMode, Transform, TransformSpace,
};
use std::sync::Arc;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LightPreset {
    Studio = 0,
    Warm = 1,
    Cool = 2,
}

impl LightPreset {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Warm,
            2 => Self::Cool,
            _ => Self::Studio,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GizmoHandle {
    None = 0,
    AxisX = 1,
    AxisY = 2,
    AxisZ = 3,
    PlaneXY = 4,
    PlaneXZ = 5,
    PlaneYZ = 6,
    FreeCenter = 7,
    Trackball = 8,
}

impl GizmoHandle {
    pub fn from_axis(axis: AxisConstraint) -> Self {
        match axis {
            AxisConstraint::X => Self::AxisX,
            AxisConstraint::Y => Self::AxisY,
            AxisConstraint::Z => Self::AxisZ,
            AxisConstraint::All => Self::FreeCenter,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SnapSettings {
    pub enabled: bool,
    pub move_step: f32,
    pub rot_deg: f32,
    pub scale_step: f32,
}

impl Default for SnapSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            move_step: 0.5,
            rot_deg: 15.0,
            scale_step: 0.1,
        }
    }
}

use crate::bmesh::{BMesh, FalloffType, SelectElement};
use crate::bvh::Bvh;
use crate::lights_env::{EnvState, LightData};
use crate::modifiers::Modifier;
use crate::paint::{PaintSettings, PaintTexture};
use crate::pbr::{ImageTex, MaterialSlot, ShaderGraph};
use crate::scene::InteractionMode;
use crate::sculpt::{SculptSession, SculptSettings};
use crate::uv::UvChannel;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
struct ClipboardItem {
    name: String,
    mesh: Arc<Mesh>,
    base_mesh: Option<Arc<Mesh>>,
    modifiers: Vec<Modifier>,
    transform: Transform,
    material: Material,
    collection_id: u32,
    curve: Option<crate::curves_gen::CurveData>,
    uv_seams: HashSet<(u32, u32)>,
    uv_maps: Vec<UvChannel>,
    active_uv: usize,
    vertex_colors: Vec<[f32; 3]>,
    paint_tex: Option<PaintTexture>,
    material_slots: Vec<MaterialSlot>,
    active_mat_slot: usize,
    face_materials: Vec<u16>,
    pbr_tex: Option<ImageTex>,
    normal_tex: Option<ImageTex>,
    shader_preset: u8,
    light: Option<LightData>,
}

#[derive(Clone, Debug)]
pub(crate) struct DragSnapshot {
    id: u32,
    initial_local: Transform,
    initial_world: Mat4,
    parent_world_inv: Mat4,
}

#[derive(Clone, Debug)]
pub(crate) struct EditDragState {
    pub initial_verts: Vec<Vec3>,
    pub weights: HashMap<u32, f32>,
    pub pivot_local: Vec3,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum DragMode {
    None,
    Orbit,
    Transform { handle: GizmoHandle },
    EditTransform { handle: GizmoHandle },
    Gesture { tool: ToolMode },
}

pub struct Engine {
    pub scene: Scene,
    pub camera: OrbitCamera,
    pub mode: InteractionMode,
    pub shading: ShadingMode,
    pub tool: ToolMode,
    pub axis: AxisConstraint,
    pub light_preset: LightPreset,
    pub show_grid: bool,
    /// v7.4.0: `0 = Blender` (infinite dark horizon grid), `1 = Roblox Studio` (bright sky + baseplate grid).
    pub viewport_style: i32,
    pub show_uv_checker: bool,
    pub transform_space: TransformSpace,
    pub multi_select_mode: bool,
    pub snap: SnapSettings,
    pub cursor_pos: Vec3,
    pub measure_points: Vec<Vec3>,
    pub drag_live_label: String,
    pub status_message: String,
    pub state_version: u64,
    pub overlay_version: u64,

    // Edit Mode (`BMesh`) state (Phase 3 v0.4)
    pub edit_element: SelectElement,
    pub edit_bmesh: Option<BMesh>,
    pub edit_object_id: Option<u32>,
    pub edit_sel_verts: HashSet<u32>,
    pub edit_sel_edges: HashSet<(u32, u32)>,
    pub edit_sel_faces: HashSet<usize>,
    pub edit_active_edge: Option<(u32, u32)>,
    pub edit_active_face: Option<usize>,
    pub prop_edit_enabled: bool,
    pub prop_edit_radius: f32,
    pub prop_edit_falloff: FalloffType,
    pub edit_gesture_pts: Vec<Vec2>,
    pub(crate) edit_drag: Option<EditDragState>,
    pub(crate) edit_undo_stack: Vec<BMesh>,

    // Modifier Stack & Sculpt Mode (`BVH`) state (Phase 5 v0.6 & Phase 6 v0.7)
    pub(crate) next_mod_id: u32,
    pub sculpt_cfg: SculptSettings,
    pub sculpt_session: SculptSession,
    pub(crate) sculpt_bvh: Option<Bvh>,

    // UV & Paint state (Phase 7 v0.8 & Phase 8 v0.9)
    pub paint_cfg: PaintSettings,
    pub(crate) paint_bvh: Option<Bvh>,
    pub(crate) paint_smear_color: Option<[f32; 3]>,
    pub(crate) paint_seed: u32,

    // PBR Shader Graph, Env IBL & Post-Process state (Phase 9 v1.0 & Phase 10 v1.1)
    pub shader_graph: ShaderGraph,
    pub env: EnvState,
    pub(crate) tex_rev_counter: u64,

    // Rigging, Skinning, Cameras & Animation state (Phase 12 v1.3 & Phase 13 v1.4)
    pub rig: crate::rig_state::RigState,

    // Simulation, Procedural & Compositor state (Phase 14 v1.5 & Phase 15 v1.6)
    pub sim: crate::sim_proc::SimState,
    pub compositor: crate::render_bridge::CompositorSettings,

    // v3.0.0 Vulkan capability probe & Compute Backend selection
    pub gfx_backend: crate::v2_ecosystem::GfxBackend,
    pub vulkan_caps: crate::vulkan_backend::VulkanCaps,

    clipboard: Vec<ClipboardItem>,
    pub(crate) drag_mode: DragMode,
    pub(crate) down_pos: Vec2,
    pub(crate) last_pos: Vec2,
    pub(crate) drag_total_px: Vec2,
    pub(crate) moved_during_touch: bool,
    pub(crate) drag_undo_pushed: bool,
    pub(crate) drag_snapshots: Vec<DragSnapshot>,
    pub(crate) drag_pivot_world: Vec3,
    pub(crate) drag_basis: [Vec3; 3],
    pub(crate) drag_plane_start: Option<Vec3>,
    last_two_dist: f32,
    last_two_mid: Vec2,
    two_finger_active: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            scene: Scene::default(),
            camera: OrbitCamera::default(),
            mode: InteractionMode::Object,
            shading: ShadingMode::Solid,
            tool: ToolMode::Move,
            axis: AxisConstraint::All,
            light_preset: LightPreset::Studio,
            show_grid: true,
            viewport_style: 0,
            show_uv_checker: false,
            transform_space: TransformSpace::World,
            multi_select_mode: false,
            snap: SnapSettings::default(),
            cursor_pos: Vec3::ZERO,
            measure_points: Vec::new(),
            drag_live_label: String::new(),
            status_message: "Ready".to_string(),
            state_version: 1,
            overlay_version: 1,
            edit_element: SelectElement::Face,
            edit_bmesh: None,
            edit_object_id: None,
            edit_sel_verts: HashSet::new(),
            edit_sel_edges: HashSet::new(),
            edit_sel_faces: HashSet::new(),
            edit_active_edge: None,
            edit_active_face: None,
            prop_edit_enabled: false,
            prop_edit_radius: 1.25,
            prop_edit_falloff: FalloffType::Smooth,
            edit_gesture_pts: Vec::new(),
            edit_drag: None,
            edit_undo_stack: Vec::new(),
            next_mod_id: 1,
            sculpt_cfg: SculptSettings::default(),
            sculpt_session: SculptSession::default(),
            sculpt_bvh: None,
            paint_cfg: PaintSettings::default(),
            paint_bvh: None,
            paint_smear_color: None,
            paint_seed: 1,
            shader_graph: ShaderGraph::from_preset(0),
            env: EnvState::default(),
            tex_rev_counter: 1,
            rig: crate::rig_state::RigState::default(),
            sim: crate::sim_proc::SimState::new(),
            compositor: crate::render_bridge::CompositorSettings::default(),
            gfx_backend: crate::v2_ecosystem::GfxBackend::OpenGlEs3,
            vulkan_caps: crate::vulkan_backend::VulkanCaps::default(),
            clipboard: Vec::new(),
            drag_mode: DragMode::None,
            down_pos: Vec2::ZERO,
            last_pos: Vec2::ZERO,
            drag_total_px: Vec2::ZERO,
            moved_during_touch: false,
            drag_undo_pushed: false,
            drag_snapshots: Vec::new(),
            drag_pivot_world: Vec3::ZERO,
            drag_basis: [Vec3::X, Vec3::Y, Vec3::Z],
            drag_plane_start: None,
            last_two_dist: 0.0,
            last_two_mid: Vec2::ZERO,
            two_finger_active: false,
        }
    }
}

impl Engine {
    #[inline]
    pub fn mark_dirty(&mut self) {
        self.state_version = self.state_version.wrapping_add(1);
    }

    #[inline]
    pub fn bump_overlay(&mut self) {
        self.overlay_version = self.overlay_version.wrapping_add(1);
    }

    pub fn resize(&mut self, w: f32, h: f32) {
        self.camera.width = w.max(1.0);
        self.camera.height = h.max(1.0);
    }

    pub fn set_up_axis(&mut self, up: UpAxis) {
        if self.camera.up_axis == up {
            return;
        }
        self.camera.up_axis = up;
        // Adjust default cube/ground reference naturally when switching Y-Up <-> Z-Up
        let bounds = self.scene.scene_bounds();
        if bounds.is_valid() {
            self.camera.target = bounds.center();
        } else {
            self.camera.target = match up {
                UpAxis::YUp => Vec3::new(0.0, 0.9, 0.0),
                UpAxis::ZUp => Vec3::new(0.0, 0.0, 0.9),
            };
        }
        self.status_message = match up {
            UpAxis::YUp => "Axis: Y-Up (glTF)".to_string(),
            UpAxis::ZUp => "Axis: Z-Up (Blender)".to_string(),
        };
        self.bump_overlay();
        self.mark_dirty();
    }

    pub fn active_world_pos(&self) -> Option<Vec3> {
        if self.mode == InteractionMode::Edit {
            if let Some(p) = self.edit_selection_world_center() {
                return Some(p);
            }
        }
        let obj = self.scene.selected()?;
        let wm = self.scene.world_matrix(obj.id);
        Some(Vec3::new(wm.m[12], wm.m[13], wm.m[14]))
    }

    pub fn gizmo_basis(&self) -> [Vec3; 3] {
        if self.transform_space == TransformSpace::Local {
            if let Some(obj) = self.scene.selected() {
                let wm = self.scene.world_matrix(obj.id);
                let (_, q, _) = wm.decompose_trs();
                let rm = q.to_mat4();
                let bx = Vec3::new(rm.m[0], rm.m[1], rm.m[2]).normalized_or(Vec3::X);
                let by = Vec3::new(rm.m[4], rm.m[5], rm.m[6]).normalized_or(Vec3::Y);
                let bz = Vec3::new(rm.m[8], rm.m[9], rm.m[10]).normalized_or(Vec3::Z);
                return [bx, by, bz];
            }
        }
        [Vec3::X, Vec3::Y, Vec3::Z]
    }

    pub fn gizmo_length(&self) -> f32 {
        (self.camera.distance * 0.22).clamp(0.65, 5.0)
    }

    pub fn active_drag_handle(&self) -> GizmoHandle {
        match self.drag_mode {
            DragMode::Transform { handle } => handle,
            _ => {
                if self.axis != AxisConstraint::All {
                    GizmoHandle::from_axis(self.axis)
                } else {
                    GizmoHandle::None
                }
            }
        }
    }

    pub(crate) fn plane_spec(handle: GizmoHandle, basis: [Vec3; 3]) -> Option<(Vec3, Vec3, Vec3)> {
        // Returns (plane_normal, u_axis, v_axis)
        match handle {
            GizmoHandle::PlaneXY => Some((basis[2], basis[0], basis[1])),
            GizmoHandle::PlaneXZ => Some((basis[1], basis[0], basis[2])),
            GizmoHandle::PlaneYZ => Some((basis[0], basis[1], basis[2])),
            _ => None,
        }
    }

    pub(crate) fn axis_vec(handle: GizmoHandle, basis: [Vec3; 3]) -> Option<Vec3> {
        match handle {
            GizmoHandle::AxisX => Some(basis[0]),
            GizmoHandle::AxisY => Some(basis[1]),
            GizmoHandle::AxisZ => Some(basis[2]),
            _ => None,
        }
    }

    fn hit_test_gizmo(&self, sx: f32, sy: f32) -> GizmoHandle {
        if !matches!(self.tool, ToolMode::Move | ToolMode::Rotate | ToolMode::Scale) {
            return GizmoHandle::None;
        }
        let Some(obj) = self.scene.selected() else {
            return GizmoHandle::None;
        };
        if self.scene.is_object_effectively_locked(obj) {
            return GizmoHandle::None;
        }
        let Some(origin) = self.active_world_pos() else {
            return GizmoHandle::None;
        };
        let Some(ray) = self.camera.screen_ray(sx, sy) else {
            return GizmoHandle::None;
        };
        let basis = self.gizmo_basis();
        let len = self.gizmo_length();

        // Check center handle first for Move & Scale
        if matches!(self.tool, ToolMode::Move | ToolMode::Scale) {
            let (_, _, center_dist) = ray.closest_to_segment(origin, origin);
            if center_dist < len * 0.17 {
                return GizmoHandle::FreeCenter;
            }
        }

        match self.tool {
            ToolMode::Move => {
                // Plane squares (XY, XZ, YZ)
                let planes = [
                    GizmoHandle::PlaneXY,
                    GizmoHandle::PlaneXZ,
                    GizmoHandle::PlaneYZ,
                ];
                let mut best_plane: Option<(GizmoHandle, f32)> = None;
                for ph in planes {
                    let (n, u_ax, v_ax) = Self::plane_spec(ph, basis).unwrap();
                    if let Some(t) = ray.intersect_plane(origin, n) {
                        let d = ray.at(t) - origin;
                        let u = d.dot(u_ax) / len;
                        let v = d.dot(v_ax) / len;
                        if (0.20..=0.48).contains(&u)
                            && (0.20..=0.48).contains(&v)
                            && best_plane.is_none_or(|b| t < b.1)
                        {
                            best_plane = Some((ph, t));
                        }
                    }
                }
                if let Some((ph, _)) = best_plane {
                    return ph;
                }

                // Axis shafts
                let axes = [
                    (GizmoHandle::AxisX, basis[0]),
                    (GizmoHandle::AxisY, basis[1]),
                    (GizmoHandle::AxisZ, basis[2]),
                ];
                let threshold = (len * 0.20).max(0.16);
                let mut best: Option<(GizmoHandle, f32)> = None;
                for (h, dir) in axes {
                    let (_, seg_u, dist) = ray.closest_to_segment(origin, origin + dir * len);
                    if seg_u > 0.14 && dist < threshold && best.is_none_or(|b| dist < b.1) {
                        best = Some((h, dist));
                    }
                }
                best.map(|b| b.0).unwrap_or(GizmoHandle::None)
            }
            ToolMode::Rotate => {
                let axes = [
                    (GizmoHandle::AxisX, basis[0]),
                    (GizmoHandle::AxisY, basis[1]),
                    (GizmoHandle::AxisZ, basis[2]),
                ];
                let mut best: Option<(GizmoHandle, f32)> = None;
                for (h, normal) in axes {
                    if let Some(t) = ray.intersect_plane(origin, normal) {
                        let r = (ray.at(t) - origin).length() / len;
                        if (r - 1.0).abs() < 0.18 && best.is_none_or(|b| t < b.1) {
                            best = Some((h, t));
                        }
                    }
                }
                if let Some((h, _)) = best {
                    return h;
                }
                // Outer camera-facing trackball ring
                if let Some(t) = ray.intersect_plane(origin, self.camera.forward()) {
                    let r = (ray.at(t) - origin).length() / len;
                    if (r - 1.14).abs() < 0.16 {
                        return GizmoHandle::Trackball;
                    }
                }
                GizmoHandle::None
            }
            ToolMode::Scale => {
                let axes = [
                    (GizmoHandle::AxisX, basis[0]),
                    (GizmoHandle::AxisY, basis[1]),
                    (GizmoHandle::AxisZ, basis[2]),
                ];
                let threshold = (len * 0.22).max(0.18);
                let mut best: Option<(GizmoHandle, f32)> = None;
                for (h, dir) in axes {
                    let (_, seg_u, dist) = ray.closest_to_segment(origin, origin + dir * len);
                    if seg_u > 0.16 && dist < threshold && best.is_none_or(|b| dist < b.1) {
                        best = Some((h, dist));
                    }
                }
                best.map(|b| b.0).unwrap_or(GizmoHandle::None)
            }
            _ => GizmoHandle::None,
        }
    }

    pub fn raycast_scene(&self, ray: Ray, include_locked: bool) -> Option<(u32, f32, Vec3)> {
        let mut closest: Option<(u32, f32, Vec3)> = None;
        for obj in &self.scene.objects {
            if !self.scene.is_object_effectively_visible(obj) {
                continue;
            }
            if !include_locked && self.scene.is_object_effectively_locked(obj) {
                continue;
            }
            let model = self.scene.world_matrix(obj.id);
            let bounds = obj.mesh.world_bounds(model);
            let Some(box_t) = bounds.intersect_ray(ray) else {
                continue;
            };
            if closest.is_some_and(|c| box_t >= c.1) {
                continue;
            }
            let Some(inv) = model.inverse() else {
                continue;
            };
            let local_origin = inv.transform_point(ray.origin);
            let local_dir = inv.transform_vector(ray.dir);
            let dir_scale = local_dir.length();
            if dir_scale < 1e-6 {
                continue;
            }
            let local_ray = Ray::new(local_origin, local_dir);
            let hit_obj: Option<f32> = if self.sculpt_session.object_id == Some(obj.id) {
                self.sculpt_bvh
                    .as_ref()
                    .and_then(|bvh| bvh.raycast(&obj.mesh, local_ray))
                    .map(|(_, lt, _)| lt / dir_scale)
            } else {
                let mut best: Option<f32> = None;
                for tri in obj.mesh.indices.chunks_exact(3) {
                    let v0 = obj.mesh.vertices[tri[0] as usize].position();
                    let v1 = obj.mesh.vertices[tri[1] as usize].position();
                    let v2 = obj.mesh.vertices[tri[2] as usize].position();
                    if let Some(lt) = local_ray.intersect_triangle(v0, v1, v2) {
                        let wt = lt / dir_scale;
                        if best.is_none_or(|b| wt < b) {
                            best = Some(wt);
                        }
                    }
                }
                best
            };
            if let Some(t) = hit_obj {
                if closest.is_none_or(|c| t < c.1) {
                    closest = Some((obj.id, t, ray.at(t)));
                }
            }
        }
        closest
    }

    pub fn raycast_surface_or_floor(&self, sx: f32, sy: f32) -> Option<Vec3> {
        let ray = self.camera.screen_ray(sx, sy)?;
        if let Some((_, _, pt)) = self.raycast_scene(ray, true) {
            return Some(pt);
        }
        if let Some(t) = ray.intersect_plane(Vec3::ZERO, self.camera.world_up()) {
            return Some(ray.at(t));
        }
        let fwd = self.camera.forward();
        ray.intersect_plane(self.camera.target, fwd)
            .map(|t| ray.at(t))
    }

    pub fn pick_object(&self, sx: f32, sy: f32) -> Option<u32> {
        let ray = self.camera.screen_ray(sx, sy)?;
        self.pick_object_ray(ray)
    }

    pub fn pick_object_ray(&self, ray: Ray) -> Option<u32> {
        self.raycast_scene(ray, false).map(|hit| hit.0)
    }

    fn begin_transform_drag(&mut self, handle: GizmoHandle, sx: f32, sy: f32) {
        let root_ids = self.scene.selected_root_ids();
        if root_ids.is_empty() {
            self.drag_mode = DragMode::Orbit;
            return;
        }
        let pivot = self.active_world_pos().unwrap_or(Vec3::ZERO);
        let basis = self.gizmo_basis();
        let snapshots: Vec<DragSnapshot> = root_ids
            .into_iter()
            .filter_map(|id| {
                let obj = self.scene.find(id)?;
                let iw = self.scene.world_matrix(id);
                let pinv = self
                    .scene
                    .parent_world_matrix(id)
                    .inverse()
                    .unwrap_or(Mat4::IDENTITY);
                Some(DragSnapshot {
                    id,
                    initial_local: obj.transform,
                    initial_world: iw,
                    parent_world_inv: pinv,
                })
            })
            .collect();

        let plane_start = self.camera.screen_ray(sx, sy).and_then(|ray| match self.tool {
            ToolMode::Move => {
                let (n, _, _) = Self::plane_spec(handle, basis)?;
                ray.intersect_plane(pivot, n).map(|t| ray.at(t))
            }
            ToolMode::Rotate => {
                let n = Self::axis_vec(handle, basis)?;
                ray.intersect_plane(pivot, n).map(|t| ray.at(t))
            }
            _ => None,
        });

        self.drag_mode = DragMode::Transform { handle };
        self.drag_snapshots = snapshots;
        self.drag_pivot_world = pivot;
        self.drag_basis = basis;
        self.drag_plane_start = plane_start;
        self.drag_total_px = Vec2::ZERO;
        self.drag_live_label.clear();
    }

    pub fn touch_down(&mut self, x: f32, y: f32) {
        self.down_pos = Vec2::new(x, y);
        self.last_pos = Vec2::new(x, y);
        self.drag_total_px = Vec2::ZERO;
        self.moved_during_touch = false;
        self.two_finger_active = false;
        self.drag_undo_pushed = false;
        self.drag_live_label.clear();

        if matches!(self.tool, ToolMode::Cursor | ToolMode::Measure) {
            self.drag_mode = DragMode::Orbit;
            return;
        }

        if matches!(self.tool, ToolMode::BoxSelect | ToolMode::LassoSelect | ToolMode::Knife) {
            self.edit_gesture_pts.clear();
            self.edit_gesture_pts.push(Vec2::new(x, y));
            self.drag_mode = DragMode::Gesture { tool: self.tool };
            return;
        }

        let handle = self.hit_test_gizmo(x, y);
        if handle != GizmoHandle::None {
            if self.mode == InteractionMode::Edit {
                self.begin_edit_transform_drag(handle, x, y);
            } else {
                self.begin_transform_drag(handle, x, y);
            }
            return;
        }

        // With an explicit axis lock active, dragging on any selected unlocked object transforms along it.
        if self.mode == InteractionMode::Object
            && matches!(self.tool, ToolMode::Move | ToolMode::Rotate | ToolMode::Scale)
            && self.axis != AxisConstraint::All
        {
            if let Some(picked) = self.pick_object(x, y) {
                if self.scene.is_selected(picked) {
                    self.begin_transform_drag(GizmoHandle::from_axis(self.axis), x, y);
                    return;
                }
            }
        }

        self.drag_mode = DragMode::Orbit;
    }

    pub fn touch_move(&mut self, x: f32, y: f32) {
        let cur = Vec2::new(x, y);
        let dx = cur.x - self.last_pos.x;
        let dy = cur.y - self.last_pos.y;
        self.last_pos = cur;

        if self.two_finger_active {
            return;
        }
        if cur.distance(self.down_pos) > 10.0 {
            self.moved_during_touch = true;
        }
        self.drag_total_px = Vec2::new(
            self.drag_total_px.x + dx,
            self.drag_total_px.y + dy,
        );

        match self.drag_mode {
            DragMode::Orbit => {
                self.camera.orbit(dx, dy);
            }
            DragMode::Transform { handle } => {
                if !self.drag_undo_pushed && self.moved_during_touch {
                    self.scene.push_undo();
                    self.drag_undo_pushed = true;
                }
                self.apply_drag_transform(handle, x, y);
                self.mark_dirty();
            }
            DragMode::EditTransform { handle } => {
                if !self.drag_undo_pushed && self.moved_during_touch {
                    self.scene.push_undo();
                    self.drag_undo_pushed = true;
                }
                self.apply_edit_drag_transform(handle, x, y);
                self.mark_dirty();
            }
            DragMode::Gesture { tool } => {
                if tool == ToolMode::LassoSelect {
                    if self.edit_gesture_pts.last().is_none_or(|p| p.distance(cur) > 8.0)
                        && self.edit_gesture_pts.len() < 256
                    {
                        self.edit_gesture_pts.push(cur);
                    }
                } else if self.edit_gesture_pts.len() == 1 {
                    self.edit_gesture_pts.push(cur);
                } else if let Some(last) = self.edit_gesture_pts.last_mut() {
                    *last = cur;
                }
            }
            DragMode::None => {}
        }
    }

    pub fn touch_up(&mut self, x: f32, y: f32) {
        let drag_mode = self.drag_mode;
        if let DragMode::Gesture { tool } = drag_mode {
            let pts = std::mem::take(&mut self.edit_gesture_pts);
            self.drag_mode = DragMode::None;
            self.two_finger_active = false;
            if self.moved_during_touch && pts.len() >= 2 {
                self.finish_gesture_tool(tool, &pts);
            } else if self.mode == InteractionMode::Edit {
                self.edit_pick_at(x, y);
            }
            return;
        }

        let was_transform = matches!(drag_mode, DragMode::Transform { .. } | DragMode::EditTransform { .. });
        if !self.moved_during_touch && !self.two_finger_active {
            match self.tool {
                ToolMode::Cursor => {
                    if let Some(pt) = self.raycast_surface_or_floor(x, y) {
                        self.cursor_pos = self.maybe_snap_vec3(pt);
                        self.status_message = format!(
                            "Cursor: ({:.2}, {:.2}, {:.2})",
                            self.cursor_pos.x, self.cursor_pos.y, self.cursor_pos.z
                        );
                        self.bump_overlay();
                        self.mark_dirty();
                    }
                }
                ToolMode::Measure => {
                    if let Some(pt) = self.raycast_surface_or_floor(x, y) {
                        if self.measure_points.len() >= 3 {
                            self.measure_points.clear();
                        }
                        self.measure_points.push(pt);
                        let (dist, _, _, angle) = self.measure_summary();
                        self.status_message = match (self.measure_points.len(), angle) {
                            (1, _) => "Measure: Point A set".to_string(),
                            (2, _) => format!("Dist: {dist:.3}"),
                            (_, Some(a)) => format!("Dist: {dist:.3}  ∠{a:.1}°"),
                            _ => format!("Dist: {dist:.3}"),
                        };
                        self.bump_overlay();
                        self.mark_dirty();
                    }
                }
                _ => {
                    if self.mode == InteractionMode::Edit {
                        self.edit_pick_at(x, y);
                    } else if let Some(hit_id) = self.pick_object(x, y) {
                        if self.multi_select_mode {
                            self.scene.toggle_select(hit_id);
                        } else {
                            self.scene.select_only(hit_id);
                        }
                        if let Some(name) = self.scene.selected().map(|o| o.name.clone()) {
                            let n = self.scene.selected_ids.len();
                            self.status_message = if n > 1 {
                                format!("{name} ({n} selected)")
                            } else {
                                format!("Selected: {name}")
                            };
                        } else {
                            self.status_message = "Deselected".to_string();
                        }
                        self.mark_dirty();
                    } else if self.tool == ToolMode::Select && !self.multi_select_mode {
                        self.scene.deselect_all();
                        self.status_message = "Deselected".to_string();
                        self.mark_dirty();
                    }
                }
            }
        } else if was_transform {
            self.autokey_commit();
            self.mark_dirty();
        }
        self.drag_mode = DragMode::None;
        self.drag_snapshots.clear();
        self.edit_drag = None;
        self.drag_plane_start = None;
        self.drag_live_label.clear();
        self.two_finger_active = false;
    }

    pub fn place_cursor_at_screen(&mut self, sx: f32, sy: f32) {
        if let Some(pt) = self.raycast_surface_or_floor(sx, sy) {
            self.cursor_pos = self.maybe_snap_vec3(pt);
            self.status_message = format!(
                "Cursor: ({:.2}, {:.2}, {:.2})",
                self.cursor_pos.x, self.cursor_pos.y, self.cursor_pos.z
            );
            self.bump_overlay();
            self.mark_dirty();
        }
    }

    pub fn touch_two_finger(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, start: bool) {
        let p1 = Vec2::new(x1, y1);
        let p2 = Vec2::new(x2, y2);
        let dist = p1.distance(p2).max(1.0);
        let mid = Vec2::new((x1 + x2) * 0.5, (y1 + y2) * 0.5);

        if start || !self.two_finger_active {
            self.two_finger_active = true;
            self.drag_mode = DragMode::None;
            self.drag_snapshots.clear();
            self.drag_live_label.clear();
            self.moved_during_touch = true;
            self.last_two_dist = dist;
            self.last_two_mid = mid;
            return;
        }
        let zoom_factor = dist / self.last_two_dist.max(1.0);
        self.camera.zoom(zoom_factor);
        self.camera
            .pan(mid.x - self.last_two_mid.x, mid.y - self.last_two_mid.y);
        self.last_two_dist = dist;
        self.last_two_mid = mid;
    }

    pub fn touch_two_finger_end(&mut self) {
        self.two_finger_active = false;
    }

    pub(crate) fn maybe_snap(&self, val: f32, step: f32) -> f32 {
        if self.snap.enabled && step > EPS {
            (val / step).round() * step
        } else {
            val
        }
    }

    pub(crate) fn maybe_snap_vec3(&self, v: Vec3) -> Vec3 {
        if !self.snap.enabled {
            v
        } else {
            let s = self.snap.move_step;
            Vec3::new(
                self.maybe_snap(v.x, s),
                self.maybe_snap(v.y, s),
                self.maybe_snap(v.z, s),
            )
        }
    }

    pub(crate) fn project_total_delta_along(&self, axis_dir: Vec3) -> f32 {
        let vp = self.camera.view_proj();
        let o = self.drag_pivot_world;
        let p0 = vp.mul_vec4(Vec4::new(o.x, o.y, o.z, 1.0)).perspective_div();
        let p1 = vp
            .mul_vec4(Vec4::new(o.x + axis_dir.x, o.y + axis_dir.y, o.z + axis_dir.z, 1.0))
            .perspective_div();
        let screen_axis = Vec2::new(p1.x - p0.x, -(p1.y - p0.y));
        let len = screen_axis.length();
        if len > 1e-4 {
            let d2 = screen_axis * (1.0 / len);
            d2.x * self.drag_total_px.x + d2.y * self.drag_total_px.y
        } else {
            self.drag_total_px.x - self.drag_total_px.y
        }
    }

    pub(crate) fn handle_label(handle: GizmoHandle) -> &'static str {
        match handle {
            GizmoHandle::AxisX => "X",
            GizmoHandle::AxisY => "Y",
            GizmoHandle::AxisZ => "Z",
            GizmoHandle::PlaneXY => "XY",
            GizmoHandle::PlaneXZ => "XZ",
            GizmoHandle::PlaneYZ => "YZ",
            GizmoHandle::Trackball => "Track",
            _ => "All",
        }
    }

    fn apply_drag_transform(&mut self, handle: GizmoHandle, cur_x: f32, cur_y: f32) {
        if self.drag_snapshots.is_empty() {
            return;
        }
        let world_per_px = (2.0
            * self.camera.distance
            * (self.camera.fovy_deg.to_radians() * 0.5).tan())
            / self.camera.height.max(1.0);
        let pivot = self.drag_pivot_world;
        let basis = self.drag_basis;

        match self.tool {
            ToolMode::Move => {
                let delta_w = if let Some(d) = Self::axis_vec(handle, basis) {
                    let raw = self.project_total_delta_along(d) * world_per_px;
                    let snapped = self.maybe_snap(raw, self.snap.move_step);
                    self.drag_live_label = format!("Move {}: {:+.2}", Self::handle_label(handle), snapped);
                    d * snapped
                } else if let Some((normal, u_ax, v_ax)) = Self::plane_spec(handle, basis) {
                    let mut dw = Vec3::ZERO;
                    if let (Some(start), Some(ray)) = (self.drag_plane_start, self.camera.screen_ray(cur_x, cur_y)) {
                        if let Some(t) = ray.intersect_plane(pivot, normal) {
                            let raw_d = ray.at(t) - start;
                            let du = self.maybe_snap(raw_d.dot(u_ax), self.snap.move_step);
                            let dv = self.maybe_snap(raw_d.dot(v_ax), self.snap.move_step);
                            dw = u_ax * du + v_ax * dv;
                            self.drag_live_label = format!(
                                "Move {}: {:+.2}, {:+.2}",
                                Self::handle_label(handle),
                                du,
                                dv
                            );
                        }
                    }
                    dw
                } else {
                    let raw = self.camera.right() * (self.drag_total_px.x * world_per_px)
                        - self.camera.up() * (self.drag_total_px.y * world_per_px);
                    let dw = self.maybe_snap_vec3(raw);
                    self.drag_live_label = format!("Move: {:+.2}, {:+.2}, {:+.2}", dw.x, dw.y, dw.z);
                    dw
                };

                for s in &self.drag_snapshots {
                    let init_wp = Vec3::new(
                        s.initial_world.m[12],
                        s.initial_world.m[13],
                        s.initial_world.m[14],
                    );
                    let new_local_pos = s.parent_world_inv.transform_point(init_wp + delta_w);
                    if let Some(obj) = self.scene.find_mut(s.id) {
                        obj.transform.position = new_local_pos;
                    }
                }
            }
            ToolMode::Rotate => {
                let (rot_q, label) = if let Some(axis_dir) = Self::axis_vec(handle, basis) {
                    let mut raw_rad = (self.drag_total_px.x - self.drag_total_px.y) * 0.012;
                    if let (Some(start_pt), Some(ray)) = (self.drag_plane_start, self.camera.screen_ray(cur_x, cur_y)) {
                        if let Some(t) = ray.intersect_plane(pivot, axis_dir) {
                            let v0 = start_pt - pivot;
                            let v1 = ray.at(t) - pivot;
                            if v0.length() > 1e-4 && v1.length() > 1e-4 {
                                let u0 = v0.normalized();
                                let u1 = v1.normalized();
                                let sin_a = u0.cross(u1).dot(axis_dir);
                                let cos_a = u0.dot(u1).clamp(-1.0, 1.0);
                                raw_rad = sin_a.atan2(cos_a);
                            }
                        }
                    }
                    let deg = self.maybe_snap(raw_rad.to_degrees(), self.snap.rot_deg);
                    let rad = deg.to_radians();
                    (
                        Quat::from_axis_angle(axis_dir, rad),
                        format!("Rot {}: {:+.1}°", Self::handle_label(handle), deg),
                    )
                } else {
                    let yaw_deg = self.maybe_snap(self.drag_total_px.x * 0.65, self.snap.rot_deg);
                    let pitch_deg = self.maybe_snap(self.drag_total_px.y * 0.65, self.snap.rot_deg);
                    let qy = Quat::from_axis_angle(self.camera.up(), yaw_deg.to_radians());
                    let qx = Quat::from_axis_angle(self.camera.right(), pitch_deg.to_radians());
                    (
                        (qy * qx).normalized(),
                        format!("Rot Track: {:+.0}° / {:+.0}°", yaw_deg, pitch_deg),
                    )
                };

                let rot_mat = Mat4::from_translation(pivot)
                    * rot_q.to_mat4()
                    * Mat4::from_translation(-pivot);

                for s in &self.drag_snapshots {
                    let new_local = s.parent_world_inv * (rot_mat * s.initial_world);
                    let (pos, q, scale) = new_local.decompose_trs();
                    if let Some(obj) = self.scene.find_mut(s.id) {
                        obj.transform = Transform {
                            position: pos,
                            rotation: q.to_euler_xyz(),
                            scale,
                        };
                    }
                }
                self.drag_live_label = label;
            }
            ToolMode::Scale => {
                let raw_delta = if let Some(d) = Self::axis_vec(handle, basis) {
                    self.project_total_delta_along(d)
                } else {
                    self.drag_total_px.x - self.drag_total_px.y
                };
                let raw_factor = (1.0 + raw_delta * 0.008).clamp(0.05, 20.0);
                let factor = self.maybe_snap(raw_factor, self.snap.scale_step).clamp(0.05, 20.0);
                self.drag_live_label = format!("Scale {}: {:.2}x", Self::handle_label(handle), factor);

                for s in &self.drag_snapshots {
                    let mut sc = s.initial_local.scale;
                    match handle {
                        GizmoHandle::AxisX => sc.x = (sc.x * factor).clamp(0.05, 50.0),
                        GizmoHandle::AxisY => sc.y = (sc.y * factor).clamp(0.05, 50.0),
                        GizmoHandle::AxisZ => sc.z = (sc.z * factor).clamp(0.05, 50.0),
                        _ => {
                            sc = Vec3::new(
                                (sc.x * factor).clamp(0.05, 50.0),
                                (sc.y * factor).clamp(0.05, 50.0),
                                (sc.z * factor).clamp(0.05, 50.0),
                            );
                        }
                    }
                    if let Some(obj) = self.scene.find_mut(s.id) {
                        obj.transform.scale = sc;
                    }
                }
            }
            _ => {}
        }
    }

    pub fn set_transform_numeric(&mut self, pos: Vec3, rot_deg: Vec3, scale: Vec3) -> Result<(), String> {
        let obj = self.scene.selected().ok_or("No object selected")?;
        if self.scene.is_object_effectively_locked(obj) {
            return Err("Object is locked".to_string());
        }
        self.scene.push_undo();
        if let Some(obj) = self.scene.selected_mut() {
            obj.transform.position = pos;
            obj.transform.rotation = Vec3::new(
                rot_deg.x.to_radians(),
                rot_deg.y.to_radians(),
                rot_deg.z.to_radians(),
            );
            obj.transform.scale = Vec3::new(
                if scale.x.abs() < 0.01 { 0.01 } else { scale.x },
                if scale.y.abs() < 0.01 { 0.01 } else { scale.y },
                if scale.z.abs() < 0.01 { 0.01 } else { scale.z },
            );
        }
        self.status_message = "Transform updated".to_string();
        self.mark_dirty();
        Ok(())
    }

    /// Bakes selected object's location/rotation/scale directly into mesh vertices and resets them to identity.
    pub fn apply_transforms(&mut self, apply_loc: bool, apply_rot: bool, apply_scale: bool) -> Result<String, String> {
        let targets = self.scene.selected_root_ids();
        if targets.is_empty() {
            return Err("No unlocked object selected".to_string());
        }
        self.scene.push_undo();
        for id in targets {
            let Some(obj) = self.scene.find_mut(id) else {
                continue;
            };
            let t = if apply_loc { obj.transform.position } else { Vec3::ZERO };
            let r = if apply_rot {
                Quat::from_euler_xyz(
                    obj.transform.rotation.x,
                    obj.transform.rotation.y,
                    obj.transform.rotation.z,
                )
            } else {
                Quat::IDENTITY
            };
            let s = if apply_scale { obj.transform.scale } else { Vec3::ONE };
            let bake = Mat4::from_trs(t, r, s);
            edit::apply_transform_to_mesh(obj.mesh_mut(), bake);
            if apply_loc {
                obj.transform.position = Vec3::ZERO;
            }
            if apply_rot {
                obj.transform.rotation = Vec3::ZERO;
            }
            if apply_scale {
                obj.transform.scale = Vec3::ONE;
            }
        }
        self.status_message = "Applied transforms".to_string();
        self.mark_dirty();
        Ok(self.status_message.clone())
    }

    pub fn cursor_action(&mut self, action: i32) -> Result<String, String> {
        let msg = match action {
            0 => {
                // Cursor to Origin
                self.cursor_pos = Vec3::ZERO;
                "Cursor -> World Origin".to_string()
            }
            1 => {
                // Cursor to Selected
                let b = self.scene.selected_bounds();
                if b.is_valid() {
                    self.cursor_pos = b.center();
                    "Cursor -> Selection".to_string()
                } else {
                    return Err("No visible object selected".to_string());
                }
            }
            2 => {
                // Selected to Cursor (preserving relative offsets between selected roots)
                let roots = self.scene.selected_root_ids();
                if roots.is_empty() {
                    return Err("No unlocked object selected".to_string());
                }
                let center = self.scene.selected_bounds().center();
                let delta_w = self.cursor_pos - center;
                self.scene.push_undo();
                for id in roots {
                    let wm = self.scene.world_matrix(id);
                    let init_wp = Vec3::new(wm.m[12], wm.m[13], wm.m[14]);
                    let p_inv = self
                        .scene
                        .parent_world_matrix(id)
                        .inverse()
                        .unwrap_or(Mat4::IDENTITY);
                    let new_local = p_inv.transform_point(init_wp + delta_w);
                    if let Some(obj) = self.scene.find_mut(id) {
                        obj.transform.position = new_local;
                    }
                }
                "Selection -> Cursor".to_string()
            }
            3 => {
                // Origin to Geometry (keeps world geometry stationary!)
                let obj = self.scene.selected().ok_or("No object selected")?;
                if self.scene.is_object_effectively_locked(obj) {
                    return Err("Object is locked".to_string());
                }
                let local_c = obj.mesh.bounds().center();
                self.reposition_origin_active(local_c)?;
                "Origin -> Geometry".to_string()
            }
            4 => {
                // Origin to 3D Cursor (keeps world geometry stationary!)
                let obj = self.scene.selected().ok_or("No object selected")?;
                if self.scene.is_object_effectively_locked(obj) {
                    return Err("Object is locked".to_string());
                }
                let wm = self.scene.world_matrix(obj.id);
                let local_c = wm
                    .inverse()
                    .unwrap_or(Mat4::IDENTITY)
                    .transform_point(self.cursor_pos);
                self.reposition_origin_active(local_c)?;
                "Origin -> 3D Cursor".to_string()
            }
            5 => {
                // Origin to Floor (bottom along active UpAxis)
                let obj = self.scene.selected().ok_or("No object selected")?;
                if self.scene.is_object_effectively_locked(obj) {
                    return Err("Object is locked".to_string());
                }
                let b = obj.mesh.bounds();
                if !b.is_valid() {
                    return Err("Empty mesh".to_string());
                }
                let c = b.center();
                let local_floor = match self.camera.up_axis {
                    UpAxis::YUp => Vec3::new(c.x, b.min.y, c.z),
                    UpAxis::ZUp => Vec3::new(c.x, c.y, b.min.z),
                };
                self.reposition_origin_active(local_floor)?;
                "Origin -> Floor".to_string()
            }
            _ => return Err("Unknown cursor action".to_string()),
        };
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    fn reposition_origin_active(&mut self, local_offset: Vec3) -> Result<(), String> {
        let id = self.scene.active_id.ok_or("No object selected")?;
        let old_world = self.scene.world_matrix(id);
        let p_inv = self
            .scene
            .parent_world_matrix(id)
            .inverse()
            .unwrap_or(Mat4::IDENTITY);
        let new_world_origin = old_world.transform_point(local_offset);
        let new_local_pos = p_inv.transform_point(new_world_origin);

        self.scene.push_undo();
        if let Some(obj) = self.scene.find_mut(id) {
            edit::shift_mesh_origin(obj.mesh_mut(), local_offset);
            obj.transform.position = new_local_pos;
        }
        Ok(())
    }

    pub fn clipboard_action(&mut self, action: i32) -> Result<String, String> {
        let msg = match action {
            0 => {
                // Copy selected objects
                let items: Vec<ClipboardItem> = self
                    .scene
                    .selected_ids
                    .iter()
                    .filter_map(|&id| {
                        let o = self.scene.find(id)?;
                        Some(ClipboardItem {
                            name: o.name.clone(),
                            mesh: Arc::clone(&o.mesh),
                            base_mesh: o.base_mesh.clone(),
                            modifiers: o.modifiers.clone(),
                            transform: o.transform,
                            material: o.material,
                            collection_id: o.collection_id,
                            curve: o.curve.clone(),
                            uv_seams: o.uv_seams.clone(),
                            uv_maps: o.uv_maps.clone(),
                            active_uv: o.active_uv,
                            vertex_colors: o.vertex_colors.clone(),
                            paint_tex: o.paint_tex.clone(),
                            material_slots: o.material_slots.clone(),
                            active_mat_slot: o.active_mat_slot,
                            face_materials: o.face_materials.clone(),
                            pbr_tex: o.pbr_tex.clone(),
                            normal_tex: o.normal_tex.clone(),
                            shader_preset: o.shader_preset,
                            light: o.light.clone(),
                        })
                    })
                    .collect();
                if items.is_empty() {
                    return Err("Nothing selected to copy".to_string());
                }
                let count = items.len();
                self.clipboard = items;
                format!("Copied {count} object(s)")
            }
            1 => {
                // Paste from clipboard (offset slightly)
                if self.clipboard.is_empty() {
                    return Err("Clipboard is empty".to_string());
                }
                self.scene.push_undo();
                let offset = match self.camera.up_axis {
                    UpAxis::YUp => Vec3::new(0.6, 0.0, 0.6),
                    UpAxis::ZUp => Vec3::new(0.6, 0.6, 0.0),
                };
                let mut pasted = Vec::new();
                for item in self.clipboard.clone() {
                    let id = self.scene.next_id;
                    self.scene.next_id += 1;
                    let mut tr = item.transform;
                    tr.position += offset;
                    let col_id = if self.scene.find_collection(item.collection_id).is_some() {
                        item.collection_id
                    } else {
                        1
                    };
                    self.scene.objects.push(SceneObject {
                        id,
                        name: format!("{}.paste", item.name),
                        mesh: item.mesh,
                        base_mesh: item.base_mesh,
                        modifiers: item.modifiers,
                        transform: tr,
                        material: item.material,
                        visible: true,
                        locked: false,
                        parent_id: None,
                        collection_id: col_id,
                        curve: item.curve,
                        uv_seams: item.uv_seams,
                        uv_maps: item.uv_maps,
                        active_uv: item.active_uv,
                        vertex_colors: item.vertex_colors,
                        paint_tex: item.paint_tex,
                        material_slots: item.material_slots,
                        active_mat_slot: item.active_mat_slot,
                        face_materials: item.face_materials,
                        pbr_tex: item.pbr_tex,
                        normal_tex: item.normal_tex,
                        shader_preset: item.shader_preset,
                        light: item.light,
                    });
                    pasted.push(id);
                }
                self.scene.selected_ids = pasted.clone();
                self.scene.active_id = pasted.last().copied();
                format!("Pasted {} object(s)", pasted.len())
            }
            2 => {
                let ids = self.scene.duplicate_selected(false, self.camera.up_axis);
                format!("Duplicated {} object(s)", ids.len())
            }
            3 => {
                let ids = self.scene.duplicate_selected(true, self.camera.up_axis);
                format!("Instanced {} object(s)", ids.len())
            }
            4 => {
                // Make single-user mesh (unlink shared Arc<Mesh>)
                let obj = self.scene.selected().ok_or("No object selected")?;
                if self.scene.instance_count(obj) <= 1 {
                    return Ok("Mesh is already unique".to_string());
                }
                self.scene.push_undo();
                if let Some(o) = self.scene.selected_mut() {
                    let mut cloned = (*o.mesh).clone();
                    cloned.bump_revision();
                    o.mesh = Arc::new(cloned);
                }
                "Made mesh single-user".to_string()
            }
            _ => return Err("Unknown clipboard action".to_string()),
        };
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    pub fn measure_action(&mut self, action: i32) -> Result<String, String> {
        let msg = match action {
            0 => {
                self.measure_points.clear();
                "Cleared measurement".to_string()
            }
            1 => {
                self.measure_points.clear();
                for &id in self.scene.selected_ids.iter().take(3) {
                    let wm = self.scene.world_matrix(id);
                    self.measure_points.push(Vec3::new(wm.m[12], wm.m[13], wm.m[14]));
                }
                if self.measure_points.len() < 2 {
                    return Err("Select 2 or 3 objects to measure".to_string());
                }
                let (dist, _, _, angle) = self.measure_summary();
                if let Some(a) = angle {
                    format!("Dist: {dist:.3}  ∠{a:.1}°")
                } else {
                    format!("Dist: {dist:.3}")
                }
            }
            _ => return Err("Unknown measure action".to_string()),
        };
        self.status_message = msg.clone();
        self.bump_overlay();
        self.mark_dirty();
        Ok(msg)
    }

    /// Returns (total_or_ab_dist, dx_or_bc, dy_or_total, angle_abc_deg_if_3_pts).
    pub fn measure_summary(&self) -> (f32, f32, f32, Option<f32>) {
        match self.measure_points.len() {
            2 => {
                let a = self.measure_points[0];
                let b = self.measure_points[1];
                let d = (b - a).length();
                (d, (b.x - a.x).abs(), (b.y - a.y).abs(), None)
            }
            3 => {
                let a = self.measure_points[0];
                let b = self.measure_points[1];
                let c = self.measure_points[2];
                let ba = a - b;
                let bc = c - b;
                let ab = ba.length();
                let cb = bc.length();
                let total = ab + cb;
                let angle = if ab > EPS && cb > EPS {
                    let cos_a = ba.normalized().dot(bc.normalized()).clamp(-1.0, 1.0);
                    Some(cos_a.acos().to_degrees())
                } else {
                    None
                };
                (total, ab, cb, angle)
            }
            _ => (0.0, 0.0, 0.0, None),
        }
    }

    pub fn frame_selected_or_all(&mut self) {
        let sb = self.scene.selected_bounds();
        if sb.is_valid() {
            self.camera.frame_bounds(sb);
        } else {
            self.camera.frame_bounds(self.scene.scene_bounds());
        }
    }

    pub fn import_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<usize, String> {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".brs") || (bytes.len() >= 4 && &bytes[0..4] == b"BRS1") {
            project_brs::load_project(self, bytes)?;
            return Ok(self.scene.objects.len());
        }
        if lower.ends_with(".mtl") {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| "MTL file is not valid UTF-8 text".to_string())?;
            let mats = crate::asset_io::parse_mtl(text);
            if mats.is_empty() {
                return Err("No materials found in .mtl file".to_string());
            }
            self.scene.push_undo();
            let mut applied = 0usize;
            let first = mats.values().next().copied();
            for obj in &mut self.scene.objects {
                let key = format!("{}_Mat", obj.name);
                if let Some(&(kd, met, rough)) = mats.get(&key).or_else(|| mats.get(&obj.name)) {
                    obj.material.base_color = kd;
                    obj.material.metallic = met.clamp(0.0, 1.0);
                    obj.material.roughness = rough.clamp(0.05, 1.0);
                    applied += 1;
                }
            }
            if applied == 0 {
                if let (Some(sel), Some((kd, met, rough))) = (self.scene.selected_mut(), first) {
                    sel.material.base_color = kd;
                    sel.material.metallic = met.clamp(0.0, 1.0);
                    sel.material.roughness = rough.clamp(0.05, 1.0);
                    applied = 1;
                }
            }
            self.status_message = format!("Applied {applied} material(s) from {name}");
            self.mark_dirty();
            return Ok(applied);
        }
        let imported = if lower.ends_with(".obj") {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| "OBJ file is not valid UTF-8 text".to_string())?;
            format_obj::parse_obj(text)?
        } else if lower.ends_with(".stl") {
            crate::asset_io::parse_stl(bytes)?
        } else if lower.ends_with(".ply") {
            crate::asset_io::parse_ply(bytes)?
        } else if lower.ends_with(".3mf") || lower.ends_with(".model") {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| "3MF model XML is not valid UTF-8 (import ZIP .3mf via file picker)".to_string())?;
            crate::asset_io::parse_3mf_model_xml(text)?
        } else if lower.ends_with(".glb")
            || lower.ends_with(".gltf")
            || (bytes.len() >= 4 && &bytes[0..4] == b"glTF")
        {
            format_gltf::parse_gltf_or_glb(bytes)?
        } else {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| "Unsupported binary format (use .brs, .obj, .mtl, .glb, .gltf, .stl, .ply, .3mf)".to_string())?;
            let tr = text.trim_start();
            if tr.starts_with('{') {
                format_gltf::parse_gltf_or_glb(bytes)?
            } else if tr.starts_with("ply") {
                crate::asset_io::parse_ply(bytes)?
            } else if tr.starts_with("solid") {
                crate::asset_io::parse_stl(bytes)?
            } else if tr.starts_with("<?xml") || tr.starts_with("<model") {
                crate::asset_io::parse_3mf_model_xml(text)?
            } else {
                format_obj::parse_obj(text)?
            }
        };

        self.commit_imported_objects(imported, name)
    }

    /// Unpacks a bundle byte buffer `[u32 count][u32 nlen][name][u32 dlen][data]...`
    /// and imports a multi-file `.gltf` + `.bin` bundle (from Android SAF folder or `.zip`).
    pub fn import_gltf_bundle_packed(&mut self, main_name: &str, main_bytes: &[u8], packed: &[u8]) -> Result<usize, String> {
        let mut ext: HashMap<String, Vec<u8>> = HashMap::new();
        if packed.len() >= 4 {
            let count = u32::from_le_bytes([packed[0], packed[1], packed[2], packed[3]]) as usize;
            let mut pos = 4usize;
            for _ in 0..count {
                if pos + 4 > packed.len() { break; }
                let nlen = u32::from_le_bytes([packed[pos], packed[pos + 1], packed[pos + 2], packed[pos + 3]]) as usize;
                pos += 4;
                if pos + nlen + 4 > packed.len() { break; }
                let fname = String::from_utf8_lossy(&packed[pos..pos + nlen]).to_ascii_lowercase().replace('\\', "/");
                pos += nlen;
                let dlen = u32::from_le_bytes([packed[pos], packed[pos + 1], packed[pos + 2], packed[pos + 3]]) as usize;
                pos += 4;
                if pos + dlen > packed.len() { break; }
                let data = packed[pos..pos + dlen].to_vec();
                pos += dlen;
                if let Some(base) = fname.rsplit('/').next() {
                    ext.insert(base.to_string(), data.clone());
                }
                ext.insert(fname, data);
            }
        }
        let imported = format_gltf::parse_gltf_with_resources(main_bytes, &ext)?;
        self.commit_imported_objects(imported, main_name)
    }

    fn commit_imported_objects(
        &mut self,
        imported: Vec<format_obj::ImportedObject>,
        name: &str,
    ) -> Result<usize, String> {
        self.scene.push_undo();
        let count = imported.len();
        let mut last_id = None;
        for item in imported {
            let id = self.scene.add_object_no_undo(&item.name, item.mesh);
            if let Some(obj) = self.scene.find_mut(id) {
                obj.material.base_color = item.color;
            }
            last_id = Some(id);
        }
        if let Some(id) = last_id {
            self.scene.select_only(id);
        }
        self.camera.frame_bounds(self.scene.scene_bounds());
        self.status_message = format!("Imported {count} object(s) from {name}");
        self.bump_overlay();
        self.mark_dirty();
        Ok(count)
    }

    pub fn export_asset_bytes(&self, format: i32, opts: crate::asset_io::ExportOptions) -> Vec<u8> {
        match format {
            0 => crate::asset_io::export_glb(&self.scene, &opts),
            1 => crate::asset_io::export_gltf(&self.scene, &opts).into_bytes(),
            2 => {
                let (obj, _) = crate::asset_io::export_obj_with_mtl(&self.scene, &opts, "scene.mtl");
                obj.into_bytes()
            }
            3 => {
                let (_, mtl) = crate::asset_io::export_obj_with_mtl(&self.scene, &opts, "scene.mtl");
                mtl.into_bytes()
            }
            4 => crate::asset_io::export_stl_binary(&self.scene, &opts),
            5 => crate::asset_io::export_stl_ascii(&self.scene, &opts).into_bytes(),
            6 => crate::asset_io::export_ply_ascii(&self.scene, &opts).into_bytes(),
            7 => crate::asset_io::export_3mf_model_xml(&self.scene, &opts).into_bytes(),
            _ => crate::asset_io::export_glb(&self.scene, &opts),
        }
    }

    pub fn inspect_active_for_print(&self, scale_to_m: f32) -> Result<String, String> {
        let obj = self.scene.selected().ok_or("No active object selected")?;
        let wm = self.scene.world_matrix(obj.id);
        let rep = crate::asset_io::inspect_3d_print(&obj.mesh, wm, scale_to_m);
        Ok(rep.to_json())
    }

    pub fn export_obj_string(&self) -> String {
        format_obj::export_obj_scene(&self.scene)
    }

    /// Runs a mesh/object edit action on the currently active object.
    pub fn edit_action(&mut self, action: i32) -> Result<String, String> {
        if self.scene.active_id.is_none() && !matches!(action, 5 | 6) {
            return Err("No object selected".to_string());
        }
        if !matches!(action, 4 | 5 | 6) {
            if let Some(o) = self.scene.selected() {
                if self.scene.is_object_effectively_locked(o) {
                    return Err("Object is locked".to_string());
                }
            }
        }
        let res = match action {
            0 => {
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::subdivide(obj.mesh_mut())?;
                Ok(format!("Subdivided ({} tris)", obj.mesh.tri_count()))
            }
            1 => {
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::smooth_vertices(obj.mesh_mut(), 0.55, 2);
                Ok("Applied Laplacian Smooth".to_string())
            }
            2 => {
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::mirror_x(obj.mesh_mut());
                Ok("Mirrored on X".to_string())
            }
            3 => {
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                obj.mesh_mut().recompute_normals();
                Ok("Normals recalculated".to_string())
            }
            4 => {
                self.scene.duplicate_selected(false, self.camera.up_axis);
                Ok("Duplicated object".to_string())
            }
            5 => {
                self.camera.frame_bounds(self.scene.scene_bounds());
                Ok("Framed scene".to_string())
            }
            6 => {
                let n = self.scene.delete_selected();
                Ok(format!("Deleted {n} object(s)"))
            }
            7 => {
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                let next = !obj.mesh.smooth_shaded;
                obj.mesh_mut().set_shading(next);
                Ok(if next { "Shade Smooth" } else { "Shade Flat" }.to_string())
            }
            8 => {
                self.scene.push_undo();
                let up = self.camera.up_axis;
                let obj = self.scene.selected_mut().unwrap();
                obj.transform = Transform::default();
                match up {
                    UpAxis::YUp => obj.transform.position.y = 0.9,
                    UpAxis::ZUp => obj.transform.position.z = 0.9,
                }
                Ok("Reset transform".to_string())
            }
            9 => {
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::twist_y(obj.mesh_mut(), 0.55);
                Ok("Applied Twist Y".to_string())
            }
            10 => {
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::flip_normals(obj.mesh_mut());
                Ok("Flipped normals".to_string())
            }
            11 => {
                self.scene.push_undo();
                let obj = self.scene.selected_mut().unwrap();
                edit::center_origin(obj.mesh_mut());
                Ok("Centered origin".to_string())
            }
            _ => Err("Unknown edit action".to_string()),
        };
        if res.is_ok() {
            self.bump_overlay();
            self.mark_dirty();
        }
        res
    }

    pub fn json_escape(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {}
                c => out.push(c),
            }
        }
        out
    }

    pub fn state_json(&self, fps: f32) -> String {
        let sel = self.scene.selected();
        let (sel_id, sel_name, pos, rot, scale, color, met, rough, smooth, inst_cnt, locked, parent_id) =
            if let Some(o) = sel {
                (
                    o.id as i32,
                    Self::json_escape(&o.name),
                    o.transform.position,
                    o.transform.rotation,
                    o.transform.scale,
                    o.material.base_color,
                    o.material.metallic,
                    o.material.roughness,
                    o.mesh.smooth_shaded,
                    self.scene.instance_count(o),
                    self.scene.is_object_effectively_locked(o),
                    o.parent_id.map(|p| p as i32).unwrap_or(-1),
                )
            } else {
                (
                    -1,
                    String::new(),
                    Vec3::ZERO,
                    Vec3::ZERO,
                    Vec3::ONE,
                    [0.8, 0.8, 0.8],
                    0.0,
                    0.5,
                    false,
                    0,
                    false,
                    -1,
                )
            };

        let mut cols = String::from("[");
        for (i, c) in self.scene.collections.iter().enumerate() {
            if i > 0 {
                cols.push(',');
            }
            cols.push_str(&format!(
                "{{\"id\":{},\"name\":\"{}\",\"vis\":{},\"lock\":{},\"col\":[{:.3},{:.3},{:.3}]}}",
                c.id,
                Self::json_escape(&c.name),
                c.visible,
                c.locked,
                c.color[0],
                c.color[1],
                c.color[2]
            ));
        }
        cols.push(']');

        let mut objs = String::from("[");
        for (i, o) in self.scene.objects.iter().enumerate() {
            if i > 0 {
                objs.push(',');
            }
            objs.push_str(&format!(
                concat!(
                    "{{\"id\":{},\"name\":\"{}\",\"vis\":{},\"lock\":{},\"parentId\":{},\"colId\":{},",
                    "\"depth\":{},\"verts\":{},\"tris\":{},\"inst\":{},\"sel\":{},\"col\":[{:.3},{:.3},{:.3}]}}"
                ),
                o.id,
                Self::json_escape(&o.name),
                o.visible,
                o.locked,
                o.parent_id.map(|p| p as i32).unwrap_or(-1),
                o.collection_id,
                self.scene.hierarchy_depth(o.id),
                o.mesh.vertices.len(),
                o.mesh.tri_count(),
                self.scene.instance_count(o),
                self.scene.is_selected(o.id),
                o.material.base_color[0],
                o.material.base_color[1],
                o.material.base_color[2]
            ));
        }
        objs.push(']');

        let mut sel_arr = String::from("[");
        for (i, &id) in self.scene.selected_ids.iter().enumerate() {
            if i > 0 {
                sel_arr.push(',');
            }
            sel_arr.push_str(&id.to_string());
        }
        sel_arr.push(']');

        let (m_dist, m_a, m_b, m_angle) = self.measure_summary();
        let (dx, dy, dz) = if self.measure_points.len() == 2 {
            let d = self.measure_points[1] - self.measure_points[0];
            (d.x.abs(), d.y.abs(), d.z.abs())
        } else {
            (m_a, m_b, 0.0)
        };
        let angle_json = match m_angle {
            Some(a) => format!("{a:.1}"),
            None => "null".to_string(),
        };

        let (has_curve, c_type, c_bevel, c_res, c_closed) = if let Some(c) = sel.and_then(|o| o.curve.as_ref()) {
            (true, c.curve_type as i32, c.bevel_radius, c.resolution as i32, c.closed)
        } else {
            (false, 0, 0.14, 24, false)
        };
        let edit_stats = self.edit_stats_string();

        let mut mods_json = String::from("[");
        if let Some(o) = sel {
            for (i, m) in o.modifiers.iter().enumerate() {
                if i > 0 {
                    mods_json.push(',');
                }
                mods_json.push_str(&format!(
                    concat!(
                        "{{\"id\":{},\"kind\":{},\"name\":\"{}\",\"enabled\":{},",
                        "\"p1\":{:.3},\"p2\":{:.3},\"cnt\":{},\"sub\":{},\"flags\":{},\"sum\":\"{}\"}}"
                    ),
                    m.id,
                    m.kind as i32,
                    m.kind.name(),
                    m.enabled,
                    m.param1,
                    m.param2,
                    m.count,
                    m.sub_mode,
                    m.flags,
                    Self::json_escape(&m.summary())
                ));
            }
        }
        mods_json.push(']');

        let mask_cnt = self.sculpt_session.mask.iter().filter(|&&v| v > 0.05).count();
        let sc = &self.sculpt_cfg;
        let sculpt_json = format!(
            concat!(
                "{{\"brush\":{},\"radius\":{:.2},\"strength\":{:.2},\"invert\":{},",
                "\"symX\":{},\"symY\":{},\"symZ\":{},\"radial\":{},\"dyntopo\":{},",
                "\"pressure\":{},\"palm\":{},\"remeshRes\":{},\"undo\":{},\"redo\":{},",
                "\"maskCnt\":{},\"faceSet\":{}}}"
            ),
            sc.brush as i32,
            sc.radius,
            sc.strength,
            sc.invert,
            sc.sym_x,
            sc.sym_y,
            sc.sym_z,
            sc.radial_sym,
            sc.dyntopo,
            sc.use_pressure,
            sc.palm_reject,
            sc.remesh_res,
            self.sculpt_session.undo_deltas.len(),
            self.sculpt_session.redo_deltas.len(),
            mask_cnt,
            sc.active_face_set
        );

        let (uv_count, active_uv, active_uv_name, seam_count, has_tex, tex_size) = if let Some(o) = sel {
            let un = o
                .uv_maps
                .get(o.active_uv)
                .map(|c| Self::json_escape(&c.name))
                .unwrap_or_else(|| "UVMap".to_string());
            let ts = o.paint_tex.as_ref().map(|t| t.width).unwrap_or(0);
            (o.uv_maps.len().max(1), o.active_uv, un, o.uv_seams.len(), o.paint_tex.is_some(), ts)
        } else {
            (1, 0, "UVMap".to_string(), 0, false, 0)
        };
        let pc = &self.paint_cfg;
        let paint_json = format!(
            concat!(
                "{{\"color\":[{:.3},{:.3},{:.3}],\"radius\":{:.2},\"strength\":{:.2},",
                "\"blend\":{},\"alpha\":{},\"tool\":{},\"symX\":{},\"symY\":{},\"symZ\":{},",
                "\"pressure\":{},\"hasTex\":{},\"texSize\":{}}}"
            ),
            pc.color[0], pc.color[1], pc.color[2],
            pc.radius, pc.strength,
            pc.blend as i32, pc.alpha as i32, pc.tool as i32,
            pc.sym_x, pc.sym_y, pc.sym_z,
            pc.use_pressure, has_tex, tex_size
        );
        let uv_json = format!(
            "{{\"count\":{},\"active\":{},\"name\":\"{}\",\"seams\":{},\"checker\":{}}}",
            uv_count, active_uv, active_uv_name, seam_count, self.show_uv_checker
        );

        let pbr_json = if let Some(o) = sel {
            let m = &o.material;
            let slot_cnt = o.material_slots.len().max(1);
            let slot_name = o
                .material_slots
                .get(o.active_mat_slot)
                .map(|s| Self::json_escape(&s.name))
                .unwrap_or_else(|| "Mat.000".to_string());
            format!(
                concat!(
                    "{{\"em\":[{:.3},{:.3},{:.3}],\"emStr\":{:.2},\"ao\":{:.2},\"normStr\":{:.2},",
                    "\"alpha\":{:.2},\"alphaMode\":{},\"cutoff\":{:.2},",
                    "\"proc\":{},\"procScale\":{:.1},\"c2\":[{:.3},{:.3},{:.3}],",
                    "\"slotCnt\":{},\"slotIdx\":{},\"slotName\":\"{}\",\"shader\":{},",
                    "\"hasBaseTex\":{},\"hasNormTex\":{}}}"
                ),
                m.emission[0], m.emission[1], m.emission[2], m.emission_strength,
                m.ao_strength, m.normal_strength,
                m.alpha, m.alpha_mode as i32, m.alpha_cutoff,
                m.proc_kind as i32, m.proc_scale,
                m.proc_color2[0], m.proc_color2[1], m.proc_color2[2],
                slot_cnt, o.active_mat_slot, slot_name, o.shader_preset,
                o.pbr_tex.is_some(), o.normal_tex.is_some()
            )
        } else {
            "{\"em\":[0,0,0],\"emStr\":0,\"ao\":1,\"normStr\":0,\"alpha\":1,\"alphaMode\":0,\"cutoff\":0.5,\"proc\":0,\"procScale\":6,\"c2\":[0.2,0.2,0.2],\"slotCnt\":1,\"slotIdx\":0,\"slotName\":\"Mat.000\",\"shader\":0,\"hasBaseTex\":false,\"hasNormTex\":false}".to_string()
        };

        let light_obj_json = if let Some(l) = sel.and_then(|o| o.light.as_ref()) {
            format!(
                "{{\"isLight\":true,\"kind\":{},\"color\":[{:.3},{:.3},{:.3}],\"intensity\":{:.2},\"range\":{:.1},\"spotDeg\":{:.1},\"areaSize\":{:.2},\"shadows\":{}}}",
                l.kind as i32, l.color[0], l.color[1], l.color[2],
                l.intensity, l.range, l.spot_angle_deg, l.area_size, l.cast_shadows
            )
        } else {
            "{\"isLight\":false}".to_string()
        };

        let env_json = format!(
            "{{\"mode\":{},\"elev\":{:.1},\"azim\":{:.1},\"turb\":{:.2},\"exp\":{:.2},\"hasHdr\":{}}}",
            self.env.env_mode as i32,
            self.env.sky.sun_elevation_deg,
            self.env.sky.sun_azimuth_deg,
            self.env.sky.turbidity,
            self.env.sky.exposure,
            self.env.hdr_env.is_some()
        );

        let pp = &self.env.pp;
        let pp_json = format!(
            concat!(
                "{{\"shadows\":{},\"shadowRes\":{},\"catcher\":{},\"toneMap\":{},\"exp\":{:.2},",
                "\"bloom\":{},\"bloomStr\":{:.2},\"ssao\":{},\"ssaoStr\":{:.2},",
                "\"vig\":{:.2},\"fxaa\":{},\"cb\":[{:.2},{:.2},{:.2}]}}"
            ),
            pp.shadow_enabled, pp.shadow_res, pp.shadow_catcher, pp.tone_map as i32, pp.exposure,
            pp.bloom_enabled, pp.bloom_strength, pp.ssao_enabled, pp.ssao_strength,
            pp.vignette_strength, pp.fxaa_enabled,
            pp.color_balance[0], pp.color_balance[1], pp.color_balance[2]
        );
        let rig_json = self.rig_state_json();
        let sim_json = self.sim_render_state_json();
        let v2_json = self.v2_state_json();

        format!(
            concat!(
                "{{\"stateVersion\":{},\"collections\":{},\"objects\":{},\"selIds\":{},\"selCount\":{},",
                "\"selId\":{},\"selName\":\"{}\",\"activeInstCount\":{},\"activeLocked\":{},\"activeParentId\":{},",
                "\"pos\":[{:.3},{:.3},{:.3}],\"rot\":[{:.2},{:.2},{:.2}],\"scale\":[{:.3},{:.3},{:.3}],",
                "\"color\":[{:.3},{:.3},{:.3}],\"metallic\":{:.2},\"roughness\":{:.2},\"smooth\":{},",
                "\"verts\":{},\"tris\":{},\"count\":{},\"fps\":{:.0},",
                "\"mode\":{},\"editElem\":{},\"editStats\":\"{}\",",
                "\"propEnabled\":{},\"propRadius\":{:.2},\"propFalloff\":{},",
                "\"hasCurve\":{},\"curveType\":{},\"curveBevel\":{:.3},\"curveRes\":{},\"curveClosed\":{},",
                "\"modifiers\":{},\"sculpt\":{},\"uv\":{},\"paint\":{},",
                "\"pbr\":{},\"lightObj\":{},\"env\":{},\"pp\":{},\"rig\":{},\"simRender\":{},\"v2\":{},",
                "\"shading\":{},\"tool\":{},\"axis\":{},\"ortho\":{},\"grid\":{},",
                "\"upAxis\":{},\"space\":{},\"multiSelect\":{},",
                "\"snapEnabled\":{},\"snapMove\":{:.2},\"snapRot\":{:.1},\"snapScale\":{:.2},",
                "\"cursor\":[{:.2},{:.2},{:.2}],\"clipCount\":{},\"dragLabel\":\"{}\",",
                "\"measure\":{{\"count\":{},\"dist\":{:.3},\"dx\":{:.3},\"dy\":{:.3},\"dz\":{:.3},\"angle\":{}}},",
                "\"canUndo\":{},\"canRedo\":{},\"undoCount\":{},\"light\":{},\"status\":\"{}\"}}"
            ),
            self.state_version,
            cols,
            objs,
            sel_arr,
            self.scene.selected_ids.len(),
            sel_id,
            sel_name,
            inst_cnt,
            locked,
            parent_id,
            pos.x,
            pos.y,
            pos.z,
            rot.x.to_degrees(),
            rot.y.to_degrees(),
            rot.z.to_degrees(),
            scale.x,
            scale.y,
            scale.z,
            color[0],
            color[1],
            color[2],
            met,
            rough,
            smooth,
            self.scene.total_verts(),
            self.scene.total_tris(),
            self.scene.objects.len(),
            fps,
            self.mode as i32,
            self.edit_element as i32,
            Self::json_escape(&edit_stats),
            self.prop_edit_enabled,
            self.prop_edit_radius,
            self.prop_edit_falloff as i32,
            has_curve,
            c_type,
            c_bevel,
            c_res,
            c_closed,
            mods_json,
            sculpt_json,
            uv_json,
            paint_json,
            pbr_json,
            light_obj_json,
            env_json,
            pp_json,
            rig_json,
            sim_json,
            v2_json,
            self.shading as i32,
            self.tool as i32,
            self.axis as i32,
            self.camera.ortho,
            self.show_grid,
            self.camera.up_axis as i32,
            self.transform_space as i32,
            self.multi_select_mode,
            self.snap.enabled,
            self.snap.move_step,
            self.snap.rot_deg,
            self.snap.scale_step,
            self.cursor_pos.x,
            self.cursor_pos.y,
            self.cursor_pos.z,
            self.clipboard.len(),
            Self::json_escape(&self.drag_live_label),
            self.measure_points.len(),
            m_dist,
            dx,
            dy,
            dz,
            angle_json,
            self.scene.can_undo(),
            self.scene.can_redo(),
            self.scene.undo_count(),
            self.light_preset as i32,
            Self::json_escape(&self.status_message)
        )
    }
}
