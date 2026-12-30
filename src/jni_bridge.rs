#![cfg(target_os = "android")]
#![allow(non_snake_case, clippy::missing_safety_doc)]

use crate::bmesh::{FalloffType, SelectElement};
use crate::camera::UpAxis;
use crate::engine::{Engine, LightPreset};
use crate::gl::raw::{log_error, log_info};
use crate::math::Vec3;
use crate::project_brs;
use crate::renderer::Renderer;
use crate::scene::{AxisConstraint, InteractionMode, ShadingMode, ToolMode, TransformSpace};
use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

// Standard NDK r28c JNI types & vtable offsets (verified against sysroot/usr/include/jni.h)
pub type JNIEnv = *const *const *const c_void;
pub type JObject = *mut c_void;
pub type JClass = *mut c_void;
pub type JString = *mut c_void;
pub type JByteArray = *mut c_void;
pub type JInt = i32;
pub type JFloat = f32;
pub type JBoolean = u8;

const IDX_NEW_STRING_UTF: usize = 167;
const IDX_GET_STRING_UTF_CHARS: usize = 169;
const IDX_RELEASE_STRING_UTF_CHARS: usize = 170;
const IDX_GET_ARRAY_LENGTH: usize = 171;
const IDX_NEW_BYTE_ARRAY: usize = 176;
const IDX_GET_BYTE_ARRAY_ELEMENTS: usize = 184;
const IDX_RELEASE_BYTE_ARRAY_ELEMENTS: usize = 192;
const IDX_SET_BYTE_ARRAY_REGION: usize = 208;
const JNI_ABORT: JInt = 2;

unsafe fn jni_fn<T: Copy>(env: JNIEnv, idx: usize) -> T {
    let table = *env;
    let ptr = *table.add(idx);
    std::mem::transmute_copy(&ptr)
}

unsafe fn new_jstring(env: JNIEnv, s: &str) -> JString {
    let f: extern "system" fn(JNIEnv, *const c_char) -> JString = jni_fn(env, IDX_NEW_STRING_UTF);
    let safe = CString::new(s).unwrap_or_else(|_| CString::new(s.replace('\0', "")).unwrap());
    f(env, safe.as_ptr())
}

unsafe fn new_jbyte_array(env: JNIEnv, bytes: &[u8]) -> JByteArray {
    let new_f: extern "system" fn(JNIEnv, JInt) -> JByteArray = jni_fn(env, IDX_NEW_BYTE_ARRAY);
    let set_f: extern "system" fn(JNIEnv, JByteArray, JInt, JInt, *const i8) =
        jni_fn(env, IDX_SET_BYTE_ARRAY_REGION);
    let arr = new_f(env, bytes.len() as JInt);
    if !arr.is_null() && !bytes.is_empty() {
        set_f(env, arr, 0, bytes.len() as JInt, bytes.as_ptr() as *const i8);
    }
    arr
}

unsafe fn get_string(env: JNIEnv, js: JString) -> String {
    if js.is_null() {
        return String::new();
    }
    let get_f: extern "system" fn(JNIEnv, JString, *mut JBoolean) -> *const c_char =
        jni_fn(env, IDX_GET_STRING_UTF_CHARS);
    let rel_f: extern "system" fn(JNIEnv, JString, *const c_char) =
        jni_fn(env, IDX_RELEASE_STRING_UTF_CHARS);
    let ptr = get_f(env, js, ptr::null_mut());
    if ptr.is_null() {
        return String::new();
    }
    let out = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    rel_f(env, js, ptr);
    out
}

unsafe fn get_byte_array(env: JNIEnv, arr: JByteArray) -> Vec<u8> {
    if arr.is_null() {
        return Vec::new();
    }
    let len_f: extern "system" fn(JNIEnv, JByteArray) -> JInt = jni_fn(env, IDX_GET_ARRAY_LENGTH);
    let get_f: extern "system" fn(JNIEnv, JByteArray, *mut JBoolean) -> *mut i8 =
        jni_fn(env, IDX_GET_BYTE_ARRAY_ELEMENTS);
    let rel_f: extern "system" fn(JNIEnv, JByteArray, *mut i8, JInt) =
        jni_fn(env, IDX_RELEASE_BYTE_ARRAY_ELEMENTS);
    let len = len_f(env, arr);
    if len <= 0 {
        return Vec::new();
    }
    let ptr = get_f(env, arr, ptr::null_mut());
    if ptr.is_null() {
        return Vec::new();
    }
    let slice = std::slice::from_raw_parts(ptr as *const u8, len as usize);
    let out = slice.to_vec();
    rel_f(env, arr, ptr, JNI_ABORT);
    out
}

struct AppState {
    engine: Engine,
    renderer: Option<Renderer>,
    frame_count: u32,
    fps_timer: Instant,
    fps: f32,
}

impl AppState {
    fn new() -> Self {
        Self {
            engine: Engine::default(),
            renderer: None,
            frame_count: 0,
            fps_timer: Instant::now(),
            fps: 60.0,
        }
    }
}

static APP: OnceLock<Mutex<AppState>> = OnceLock::new();

fn with_app<R>(default: R, f: impl FnOnce(&mut AppState) -> R) -> R {
    let lock = APP.get_or_init(|| Mutex::new(AppState::new()));
    let res = catch_unwind(AssertUnwindSafe(|| {
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        f(&mut guard)
    }));
    match res {
        Ok(v) => v,
        Err(_) => {
            log_error("Caught Rust panic in JNI call");
            default
        }
    }
}

fn result_to_msg(engine: &mut Engine, res: Result<String, String>) -> String {
    match res {
        Ok(m) => {
            engine.status_message = m.clone();
            m
        }
        Err(e) => {
            engine.status_message = e.clone();
            format!("ERR:{e}")
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onSurfaceCreated(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        app.renderer = None;
        match Renderer::new() {
            Ok(r) => {
                app.renderer = Some(r);
                log_info("Rust Renderer v6.0.0 ready");
            }
            Err(e) => {
                log_error(&format!("Renderer init error: {e}"));
                app.engine.status_message = format!("GL Error: {e}");
            }
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onSurfaceChanged(
    _env: JNIEnv,
    _cls: JClass,
    width: JInt,
    height: JInt,
) {
    with_app((), |app| {
        app.engine.resize(width as f32, height as f32);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onDrawFrame(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        if let Some(ref mut renderer) = app.renderer {
            renderer.draw(&app.engine);
        }
        app.frame_count += 1;
        let elapsed = app.fps_timer.elapsed().as_secs_f32();
        if elapsed > 0.75 {
            app.frame_count = 0;
            app.fps_timer = Instant::now();
        } else if elapsed >= 0.35 {
            app.fps = (app.frame_count as f32 / elapsed).clamp(1.0, 240.0);
            app.frame_count = 0;
            app.fps_timer = Instant::now();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onTouchDown(
    _env: JNIEnv,
    _cls: JClass,
    x: JFloat,
    y: JFloat,
) {
    with_app((), |app| app.engine.touch_down(x, y));
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onTouchMove(
    _env: JNIEnv,
    _cls: JClass,
    x: JFloat,
    y: JFloat,
) {
    with_app((), |app| app.engine.touch_move(x, y));
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onTouchUp(
    _env: JNIEnv,
    _cls: JClass,
    x: JFloat,
    y: JFloat,
) {
    with_app((), |app| app.engine.touch_up(x, y));
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onTouchTwoFinger(
    _env: JNIEnv,
    _cls: JClass,
    x1: JFloat,
    y1: JFloat,
    x2: JFloat,
    y2: JFloat,
    start: JBoolean,
) {
    with_app((), |app| {
        app.engine.touch_two_finger(x1, y1, x2, y2, start != 0);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onTouchTwoFingerEnd(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| app.engine.touch_two_finger_end());
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setShadingMode(
    _env: JNIEnv,
    _cls: JClass,
    mode: JInt,
) {
    with_app((), |app| {
        app.engine.shading = ShadingMode::from_i32(mode);
        app.engine.status_message = match app.engine.shading {
            ShadingMode::Wireframe => "Shading: Wireframe",
            ShadingMode::Solid => "Shading: Solid",
            ShadingMode::Material => "Shading: Material",
            ShadingMode::XRay => "Shading: X-Ray",
            ShadingMode::MatCapClay => "Shading: MatCap Clay",
            ShadingMode::MatCapChrome => "Shading: MatCap Chrome",
        }
        .to_string();
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setToolMode(
    _env: JNIEnv,
    _cls: JClass,
    mode: JInt,
) {
    with_app((), |app| {
        app.engine.tool = ToolMode::from_i32(mode);
        app.engine.status_message = match app.engine.tool {
            ToolMode::Select => "Tool: Select",
            ToolMode::Move => "Tool: Move (G)",
            ToolMode::Rotate => "Tool: Rotate (R)",
            ToolMode::Scale => "Tool: Scale (S)",
            ToolMode::Cursor => "Tool: 3D Cursor",
            ToolMode::Measure => "Tool: Measure",
            ToolMode::BoxSelect => "Tool: Box Select",
            ToolMode::LassoSelect => "Tool: Lasso Select",
            ToolMode::Knife => "Tool: Knife Cut",
        }
        .to_string();
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setAxisConstraint(
    _env: JNIEnv,
    _cls: JClass,
    axis: JInt,
) {
    with_app((), |app| {
        app.engine.axis = AxisConstraint::from_i32(axis);
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setTransformSpace(
    _env: JNIEnv,
    _cls: JClass,
    space: JInt,
) {
    with_app((), |app| {
        app.engine.transform_space = TransformSpace::from_i32(space);
        app.engine.status_message = match app.engine.transform_space {
            TransformSpace::World => "Space: World".to_string(),
            TransformSpace::Local => "Space: Local".to_string(),
        };
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setUpAxis(
    _env: JNIEnv,
    _cls: JClass,
    axis: JInt,
) {
    with_app((), |app| {
        app.engine.set_up_axis(UpAxis::from_i32(axis));
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setSnapSettings(
    _env: JNIEnv,
    _cls: JClass,
    enabled: JBoolean,
    moveStep: JFloat,
    rotDeg: JFloat,
    scaleStep: JFloat,
) {
    with_app((), |app| {
        app.engine.snap.enabled = enabled != 0;
        app.engine.snap.move_step = moveStep.clamp(0.01, 100.0);
        app.engine.snap.rot_deg = rotDeg.clamp(1.0, 180.0);
        app.engine.snap.scale_step = scaleStep.clamp(0.01, 10.0);
        app.engine.status_message = if app.engine.snap.enabled {
            format!("Snap ON ({:.2} / {:.0}°)", app.engine.snap.move_step, app.engine.snap.rot_deg)
        } else {
            "Snap OFF".to_string()
        };
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setMultiSelectMode(
    _env: JNIEnv,
    _cls: JClass,
    enabled: JBoolean,
) {
    with_app((), |app| {
        app.engine.multi_select_mode = enabled != 0;
        app.engine.status_message = if app.engine.multi_select_mode {
            "Multi-Select ON".to_string()
        } else {
            "Multi-Select OFF".to_string()
        };
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setCameraPreset(
    _env: JNIEnv,
    _cls: JClass,
    preset: JInt,
) {
    with_app((), |app| {
        app.engine.camera.set_preset(preset);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_toggleOrtho(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        app.engine.camera.ortho = !app.engine.camera.ortho;
        app.engine.status_message = if app.engine.camera.ortho {
            "View: Orthographic".to_string()
        } else {
            "View: Perspective".to_string()
        };
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_toggleGrid(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        app.engine.show_grid = !app.engine.show_grid;
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_cycleLight(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        let next = ((app.engine.light_preset as i32) + 1) % 3;
        app.engine.light_preset = LightPreset::from_i32(next);
        app.engine.status_message = match app.engine.light_preset {
            LightPreset::Studio => "Lighting: Studio",
            LightPreset::Warm => "Lighting: Warm",
            LightPreset::Cool => "Lighting: Cool",
        }
        .to_string();
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addPrimitive(
    _env: JNIEnv,
    _cls: JClass,
    kind: JInt,
) {
    with_app((), |app| {
        if app.engine.mode == InteractionMode::Edit {
            app.engine.sync_edit_bmesh_to_object();
            app.engine.exit_edit_mode_silent();
        } else if app.engine.mode == InteractionMode::Sculpt {
            app.engine.exit_sculpt_mode_silent();
        }
        let up = app.engine.camera.up_axis;
        let id = app.engine.scene.add_primitive_at(kind, up, None);
        if let Some(name) = app.engine.scene.find(id).map(|o| o.name.clone()) {
            app.engine.status_message = format!("Added {name}");
        }
        app.engine.bump_overlay();
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_selectObject(
    _env: JNIEnv,
    _cls: JClass,
    id: JInt,
) {
    with_app((), |app| {
        if app.engine.mode == InteractionMode::Edit
            && (id < 0 || app.engine.edit_object_id != Some(id as u32))
        {
            app.engine.sync_edit_bmesh_to_object();
            app.engine.exit_edit_mode_silent();
        } else if app.engine.mode == InteractionMode::Sculpt
            && (id < 0 || app.engine.sculpt_session.object_id != Some(id as u32))
        {
            app.engine.exit_sculpt_mode_silent();
        }
        if id < 0 {
            app.engine.scene.deselect_all();
            app.engine.mark_dirty();
        } else {
            let uid = id as u32;
            if let Some(name) = app.engine.scene.find(uid).map(|o| o.name.clone()) {
                app.engine.scene.select_only(uid);
                app.engine.status_message = format!("Selected: {name}");
                app.engine.mark_dirty();
            }
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_toggleSelectObject(
    _env: JNIEnv,
    _cls: JClass,
    id: JInt,
) {
    with_app((), |app| {
        app.engine.scene.toggle_select(id as u32);
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_selectAllAction(
    _env: JNIEnv,
    _cls: JClass,
    mode: JInt,
) {
    with_app((), |app| {
        match mode {
            0 => app.engine.scene.select_all(),
            1 => app.engine.scene.deselect_all(),
            2 => app.engine.scene.invert_selection(),
            _ => {}
        }
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_toggleVisibility(
    _env: JNIEnv,
    _cls: JClass,
    id: JInt,
) {
    with_app((), |app| {
        if let Some(obj) = app.engine.scene.find_mut(id as u32) {
            obj.visible = !obj.visible;
            app.engine.bump_overlay();
            app.engine.mark_dirty();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_toggleLock(
    _env: JNIEnv,
    _cls: JClass,
    id: JInt,
) {
    with_app((), |app| {
        if let Some(obj) = app.engine.scene.find_mut(id as u32) {
            obj.locked = !obj.locked;
            app.engine.mark_dirty();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_renameObject(
    env: JNIEnv,
    _cls: JClass,
    id: JInt,
    newName: JString,
) -> JString {
    let name = unsafe { get_string(env, newName) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .scene
            .rename_object(id as u32, &name)
            .map(|_| format!("Renamed to {name}"));
        if res.is_ok() {
            app.engine.mark_dirty();
        }
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setTransformNumeric(
    env: JNIEnv,
    _cls: JClass,
    px: JFloat,
    py: JFloat,
    pz: JFloat,
    rx: JFloat,
    ry: JFloat,
    rz: JFloat,
    sx: JFloat,
    sy: JFloat,
    sz: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .set_transform_numeric(
                Vec3::new(px, py, pz),
                Vec3::new(rx, ry, rz),
                Vec3::new(sx, sy, sz),
            )
            .map(|_| "Transform updated".to_string());
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_applyTransforms(
    env: JNIEnv,
    _cls: JClass,
    applyLoc: JBoolean,
    applyRot: JBoolean,
    applyScale: JBoolean,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .apply_transforms(applyLoc != 0, applyRot != 0, applyScale != 0);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_parentSelectedToActive(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .scene
            .parent_selected_to_active()
            .map(|n| format!("Parented {n} object(s)"));
        if res.is_ok() {
            app.engine.bump_overlay();
            app.engine.mark_dirty();
        }
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_clearParentSelected(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .scene
            .clear_parent_selected()
            .map(|n| format!("Unparented {n} object(s)"));
        if res.is_ok() {
            app.engine.bump_overlay();
            app.engine.mark_dirty();
        }
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addCollection(
    env: JNIEnv,
    _cls: JClass,
    name: JString,
) -> JInt {
    let n = unsafe { get_string(env, name) };
    with_app(-1, |app| {
        let id = app.engine.scene.add_collection(&n);
        app.engine.status_message = "Added collection".to_string();
        app.engine.mark_dirty();
        id as JInt
    })
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_renameCollection(
    env: JNIEnv,
    _cls: JClass,
    colId: JInt,
    newName: JString,
) -> JString {
    let n = unsafe { get_string(env, newName) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .scene
            .rename_collection(colId as u32, &n)
            .map(|_| format!("Renamed collection to {n}"));
        if res.is_ok() {
            app.engine.mark_dirty();
        }
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_deleteCollection(
    env: JNIEnv,
    _cls: JClass,
    colId: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .scene
            .delete_collection(colId as u32)
            .map(|_| "Deleted collection".to_string());
        if res.is_ok() {
            app.engine.bump_overlay();
            app.engine.mark_dirty();
        }
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_toggleCollectionVisibility(
    _env: JNIEnv,
    _cls: JClass,
    colId: JInt,
) {
    with_app((), |app| {
        if let Some(c) = app.engine.scene.find_collection_mut(colId as u32) {
            c.visible = !c.visible;
            app.engine.bump_overlay();
            app.engine.mark_dirty();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_toggleCollectionLock(
    _env: JNIEnv,
    _cls: JClass,
    colId: JInt,
) {
    with_app((), |app| {
        if let Some(c) = app.engine.scene.find_collection_mut(colId as u32) {
            c.locked = !c.locked;
            app.engine.mark_dirty();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_cycleCollectionColor(
    _env: JNIEnv,
    _cls: JClass,
    colId: JInt,
) {
    with_app((), |app| {
        app.engine.scene.cycle_collection_color(colId as u32);
        app.engine.mark_dirty();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_moveSelectedToCollection(
    env: JNIEnv,
    _cls: JClass,
    colId: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .scene
            .move_selected_to_collection(colId as u32)
            .map(|n| format!("Moved {n} object(s)"));
        if res.is_ok() {
            app.engine.bump_overlay();
            app.engine.mark_dirty();
        }
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_cursorAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.cursor_action(action);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_placeCursorAtScreen(
    _env: JNIEnv,
    _cls: JClass,
    x: JFloat,
    y: JFloat,
) {
    with_app((), |app| {
        app.engine.place_cursor_at_screen(x, y);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_clipboardAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.clipboard_action(action);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_measureAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.measure_action(action);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_saveProjectBrs(
    env: JNIEnv,
    _cls: JClass,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| project_brs::save_project(&app.engine));
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_loadProjectBrs(
    env: JNIEnv,
    _cls: JClass,
    bytes: JByteArray,
) -> JString {
    let data = unsafe { get_byte_array(env, bytes) };
    let msg = with_app("ERR:Internal panic".to_string(), |app| {
        let res = project_brs::load_project(&mut app.engine, &data);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_editAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        if app.engine.mode == InteractionMode::Edit && action != 5 {
            app.engine.sync_edit_bmesh_to_object();
            if matches!(action, 4 | 6) {
                app.engine.exit_edit_mode_silent();
            }
        }
        let res = app.engine.edit_action(action);
        if app.engine.mode == InteractionMode::Edit && res.is_ok() && action != 5 {
            app.engine.after_scene_undo_redo();
        }
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setInteractionMode(
    env: JNIEnv,
    _cls: JClass,
    mode: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.set_mode(InteractionMode::from_i32(mode));
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setEditElement(
    _env: JNIEnv,
    _cls: JClass,
    elem: JInt,
) {
    with_app((), |app| {
        app.engine.set_edit_element(SelectElement::from_i32(elem));
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setProportionalEdit(
    _env: JNIEnv,
    _cls: JClass,
    enabled: JBoolean,
    radius: JFloat,
    falloff: JInt,
) {
    with_app((), |app| {
        app.engine.set_proportional_edit(
            enabled != 0,
            radius,
            FalloffType::from_i32(falloff),
        );
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_bmeshSelectAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.bmesh_select_action(action);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_bmeshOp(
    env: JNIEnv,
    _cls: JClass,
    op: JInt,
    param1: JFloat,
    param2: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.bmesh_op(op, param1, param2);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_booleanOp(
    env: JNIEnv,
    _cls: JClass,
    op: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.boolean_with_active(op);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addCurve(
    env: JNIEnv,
    _cls: JClass,
    kind: JInt,
    bevelRadius: JFloat,
    resolution: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.add_curve(kind, bevelRadius, resolution);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_updateActiveCurve(
    env: JNIEnv,
    _cls: JClass,
    bevelRadius: JFloat,
    resolution: JInt,
    closed: JBoolean,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .update_active_curve(bevelRadius, resolution, closed != 0);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_convertCurveToMesh(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.convert_curve_to_mesh();
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addProcedural(
    env: JNIEnv,
    _cls: JClass,
    kind: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.add_procedural(kind);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addText3d(
    env: JNIEnv,
    _cls: JClass,
    text: JString,
    size: JFloat,
    depth: JFloat,
    bevel: JFloat,
) -> JString {
    let s = unsafe { get_string(env, text) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.add_3d_text(&s, size, depth, bevel);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_spinLathe(
    env: JNIEnv,
    _cls: JClass,
    segments: JInt,
    angleDeg: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.spin_lathe_action(segments, angleDeg);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_pushMaterialUndo(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        if app.engine.scene.active_id.is_some() {
            app.engine.scene.push_undo();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setMaterial(
    _env: JNIEnv,
    _cls: JClass,
    r: JFloat,
    g: JFloat,
    b: JFloat,
    metallic: JFloat,
    roughness: JFloat,
) {
    with_app((), |app| {
        if let Some(obj) = app.engine.scene.selected_mut() {
            obj.material.base_color = [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)];
            obj.material.metallic = metallic.clamp(0.0, 1.0);
            obj.material.roughness = roughness.clamp(0.05, 1.0);
            app.engine.mark_dirty();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addModifier(
    env: JNIEnv,
    _cls: JClass,
    kind: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.add_modifier(kind);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_modifierAction(
    env: JNIEnv,
    _cls: JClass,
    modId: JInt,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.modifier_action(modId as u32, action);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_updateModifier(
    env: JNIEnv,
    _cls: JClass,
    modId: JInt,
    p1: JFloat,
    p2: JFloat,
    count: JInt,
    subMode: JInt,
    flags: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app
            .engine
            .update_modifier(modId as u32, p1, p2, count, subMode, flags as u8);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setSculptBrush(
    _env: JNIEnv,
    _cls: JClass,
    brush: JInt,
) {
    with_app((), |app| app.engine.set_sculpt_brush(brush));
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setSculptSettings(
    _env: JNIEnv,
    _cls: JClass,
    radius: JFloat,
    strength: JFloat,
    invert: JBoolean,
    symX: JBoolean,
    symY: JBoolean,
    symZ: JBoolean,
    radial: JInt,
    dyntopo: JBoolean,
    usePressure: JBoolean,
    palmReject: JBoolean,
) {
    with_app((), |app| {
        app.engine.set_sculpt_settings(
            radius,
            strength,
            invert != 0,
            symX != 0,
            symY != 0,
            symZ != 0,
            radial,
            dyntopo != 0,
            usePressure != 0,
            palmReject != 0,
        );
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onSculptTouch(
    _env: JNIEnv,
    _cls: JClass,
    phase: JInt,
    x: JFloat,
    y: JFloat,
    pressure: JFloat,
    tilt: JFloat,
    invert: JBoolean,
) -> JBoolean {
    let hit = with_app(false, |app| {
        app.engine
            .sculpt_touch(phase, x, y, pressure, tilt, invert != 0)
    });
    u8::from(hit)
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_sculptMaskAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.sculpt_mask_action(action);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_sculptVoxelRemesh(
    env: JNIEnv,
    _cls: JClass,
    resolution: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.sculpt_voxel_remesh(resolution);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_uvUnwrap(
    env: JNIEnv,
    _cls: JClass,
    method: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.uv_unwrap(method);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_uvPack(
    env: JNIEnv,
    _cls: JClass,
    margin: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.uv_pack(margin);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_uvTransform(
    env: JNIEnv,
    _cls: JClass,
    du: JFloat,
    dv: JFloat,
    rotDeg: JFloat,
    scale: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.uv_transform(du, dv, rotDeg, scale);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setUvChecker(
    _env: JNIEnv,
    _cls: JClass,
    enabled: JBoolean,
) {
    with_app((), |app| app.engine.set_uv_checker(enabled != 0));
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_seamAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.seam_action(action);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_uvChannelAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.uv_channel_action(action);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_getUvLayoutJson(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let json = with_app("[]".to_string(), |app| app.engine.uv_layout_json());
    unsafe { new_jstring(env, &json) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setPaintSettings(
    _env: JNIEnv,
    _cls: JClass,
    r: JFloat,
    g: JFloat,
    b: JFloat,
    radius: JFloat,
    strength: JFloat,
    blend: JInt,
    alpha: JInt,
    tool: JInt,
    symX: JBoolean,
    symY: JBoolean,
    symZ: JBoolean,
    usePressure: JBoolean,
) {
    with_app((), |app| {
        app.engine.set_paint_settings(
            r, g, b, radius, strength, blend, alpha, tool,
            symX != 0, symY != 0, symZ != 0, usePressure != 0,
        );
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onPaintTouch(
    _env: JNIEnv,
    _cls: JClass,
    phase: JInt,
    x: JFloat,
    y: JFloat,
    pressure: JFloat,
) -> JBoolean {
    let hit = with_app(false, |app| app.engine.paint_touch(phase, x, y, pressure));
    u8::from(hit)
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_paintFillAll(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.paint_fill_all();
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_bakeTexture(
    env: JNIEnv,
    _cls: JClass,
    kind: JInt,
    size: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.bake_active_texture(kind, size);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_undo(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        if app.engine.mode == InteractionMode::Sculpt && app.engine.sculpt_undo_delta() {
            return;
        }
        if app.engine.scene.undo() {
            app.engine.after_scene_undo_redo();
            if app.engine.mode == InteractionMode::Sculpt {
                app.engine.exit_sculpt_mode_silent();
            }
            app.engine.status_message = "Undo".to_string();
            app.engine.bump_overlay();
            app.engine.mark_dirty();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_redo(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        if app.engine.mode == InteractionMode::Sculpt && app.engine.sculpt_redo_delta() {
            return;
        }
        if app.engine.scene.redo() {
            app.engine.after_scene_undo_redo();
            if app.engine.mode == InteractionMode::Sculpt {
                app.engine.exit_sculpt_mode_silent();
            }
            app.engine.status_message = "Redo".to_string();
            app.engine.bump_overlay();
            app.engine.mark_dirty();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onTrimMemory(
    _env: JNIEnv,
    _cls: JClass,
    level: JInt,
) {
    with_app((), |app| {
        let keep = if level >= 15 && level < 20 || level >= 60 {
            4
        } else {
            8
        };
        let before = app.engine.scene.undo_count();
        app.engine.scene.trim_undo_keep(keep);
        let after = app.engine.scene.undo_count();
        if after < before {
            log_info(&format!("onTrimMemory({level}): trimmed undo stack {before} -> {after}"));
            app.engine.mark_dirty();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_frameAll(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        app.engine.frame_selected_or_all();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_importFile(
    env: JNIEnv,
    _cls: JClass,
    fileName: JString,
    bytes: JByteArray,
) -> JString {
    let name = unsafe { get_string(env, fileName) };
    let data = unsafe { get_byte_array(env, bytes) };
    let msg = with_app("ERR:Internal panic".to_string(), |app| {
        match app.engine.import_bytes(&name, &data) {
            Ok(n) => format!("Imported {n} object(s)"),
            Err(e) => {
                app.engine.status_message = e.clone();
                format!("ERR:{e}")
            }
        }
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportObj(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let obj_text = with_app(String::new(), |app| app.engine.export_obj_string());
    unsafe { new_jstring(env, &obj_text) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_getStateJson(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let json = with_app("{}".to_string(), |app| app.engine.state_json(app.fps));
    unsafe { new_jstring(env, &json) }
}

// --- Phase 9 (v1.0) PBR, Material Slots, Shader Graph, Textures & Phase 10 (v1.1) Lights/Env/Post ---

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setMaterialPbr(
    _env: JNIEnv,
    _cls: JClass,
    er: JFloat,
    eg: JFloat,
    eb: JFloat,
    eStr: JFloat,
    ao: JFloat,
    normStr: JFloat,
    alpha: JFloat,
    alphaMode: JInt,
    cutoff: JFloat,
    procKind: JInt,
    procScale: JFloat,
    r2: JFloat,
    g2: JFloat,
    b2: JFloat,
) {
    with_app((), |app| {
        app.engine.set_material_pbr(
            [er, eg, eb], eStr, ao, normStr, alpha, alphaMode, cutoff,
            procKind, procScale, [r2, g2, b2],
        );
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_applyMaterialPreset(
    env: JNIEnv,
    _cls: JClass,
    presetId: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.apply_material_preset(presetId);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_materialSlotAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
    name: JString,
) -> JString {
    let s = unsafe { get_string(env, name) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.material_slot_action(action, &s);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setShaderGraphPreset(
    env: JNIEnv,
    _cls: JClass,
    presetId: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.set_shader_graph_preset(presetId);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_getShaderGraphJson(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let json = with_app("{}".to_string(), |app| app.engine.shader_graph_json());
    unsafe { new_jstring(env, &json) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_loadImageTexture(
    env: JNIEnv,
    _cls: JClass,
    slot: JInt,
    width: JInt,
    height: JInt,
    rgba: JByteArray,
) -> JString {
    let data = unsafe { get_byte_array(env, rgba) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.load_image_texture_rgba(
            slot,
            width.max(0) as u32,
            height.max(0) as u32,
            data,
        );
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_loadHdrEnv(
    env: JNIEnv,
    _cls: JClass,
    bytes: JByteArray,
) -> JString {
    let data = unsafe { get_byte_array(env, bytes) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.load_hdr_env_bytes(&data);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addLight(
    env: JNIEnv,
    _cls: JClass,
    kind: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.add_light_object(kind);
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_updateActiveLight(
    env: JNIEnv,
    _cls: JClass,
    r: JFloat,
    g: JFloat,
    b: JFloat,
    intensity: JFloat,
    range: JFloat,
    spotDeg: JFloat,
    areaSize: JFloat,
    castShadows: JBoolean,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let res = app.engine.update_active_light(
            [r, g, b], intensity, range, spotDeg, areaSize, castShadows != 0,
        );
        result_to_msg(&mut app.engine, res)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setEnvSettings(
    _env: JNIEnv,
    _cls: JClass,
    envMode: JInt,
    sunElev: JFloat,
    sunAzim: JFloat,
    turbidity: JFloat,
    exposure: JFloat,
) {
    with_app((), |app| {
        app.engine.set_env_settings(envMode, sunElev, sunAzim, turbidity, exposure);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setPostProcess(
    _env: JNIEnv,
    _cls: JClass,
    shadowOn: JBoolean,
    shadowRes: JInt,
    shadowCatcher: JBoolean,
    toneMap: JInt,
    exposure: JFloat,
    bloomOn: JBoolean,
    bloomStr: JFloat,
    ssaoOn: JBoolean,
    ssaoStr: JFloat,
    vignette: JFloat,
    fxaa: JBoolean,
    cbR: JFloat,
    cbG: JFloat,
    cbB: JFloat,
) {
    with_app((), |app| {
        app.engine.set_post_process(
            shadowOn != 0,
            shadowRes.max(512) as u32,
            shadowCatcher != 0,
            toneMap,
            exposure,
            bloomOn != 0,
            bloomStr,
            ssaoOn != 0,
            ssaoStr,
            vignette,
            fxaa != 0,
            [cbR, cbG, cbB],
        );
    });
}

// --- Phase 11 (v1.2) Comprehensive Asset I/O & 3D Print Inspection ---

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportAsset(
    env: JNIEnv,
    _cls: JClass,
    format: JInt,
    selectedOnly: JBoolean,
    applyMods: JBoolean,
    scaleUnit: JFloat,
    zUp: JBoolean,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        let opts = crate::asset_io::ExportOptions {
            selected_only: selectedOnly != 0,
            apply_modifiers: applyMods != 0,
            scale_unit: scaleUnit,
            z_up: zUp != 0,
        };
        app.engine.export_asset_bytes(format, opts)
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_importGltfBundle(
    env: JNIEnv,
    _cls: JClass,
    mainName: JString,
    mainBytes: JByteArray,
    packedExtras: JByteArray,
) -> JString {
    let name = unsafe { get_string(env, mainName) };
    let main_b = unsafe { get_byte_array(env, mainBytes) };
    let packed = unsafe { get_byte_array(env, packedExtras) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        match app.engine.import_gltf_bundle_packed(&name, &main_b, &packed) {
            Ok(n) => format!("Imported {n} object(s) from {name}"),
            Err(e) => {
                app.engine.status_message = e.clone();
                format!("ERR:{e}")
            }
        }
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_inspectPrint3d(
    env: JNIEnv,
    _cls: JClass,
    scaleToMeters: JFloat,
) -> JString {
    let json = with_app("{}".to_string(), |app| {
        app.engine
            .inspect_active_for_print(scaleToMeters)
            .unwrap_or_else(|e| format!("{{\"err\":\"{}\"}}", e.replace('"', "'")))
    });
    unsafe { new_jstring(env, &json) }
}

// =========================================================================
// Phase 12 (v1.3): Rigging, Skinning, Weight Paint, IK & Pose Library
// Phase 13 (v1.4): Camera Objects, Timeline, Keyframes & Graph Editor
// =========================================================================

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addArmatureObject(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_armature_object();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_armatureAddBone(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.armature_add_bone();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_armatureDeleteBone(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.armature_delete_bone();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_armatureSelectBone(
    env: JNIEnv,
    _cls: JClass,
    idx: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.armature_select_bone(idx);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_armatureSetPose(
    env: JNIEnv,
    _cls: JClass,
    lx: JFloat,
    ly: JFloat,
    lz: JFloat,
    rxDeg: JFloat,
    ryDeg: JFloat,
    rzDeg: JFloat,
    sx: JFloat,
    sy: JFloat,
    sz: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.armature_set_pose([lx, ly, lz, rxDeg, ryDeg, rzDeg, sx, sy, sz]);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_armatureSetXray(
    env: JNIEnv,
    _cls: JClass,
    on: JBoolean,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.armature_set_xray(on != 0);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_armatureResetPose(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.armature_reset_pose();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_parentAutoWeights(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.parent_auto_weights();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_weightPaintEnable(
    env: JNIEnv,
    _cls: JClass,
    on: JBoolean,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.weight_paint_enable(on != 0);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setWeightBrush(
    _env: JNIEnv,
    _cls: JClass,
    radius: JFloat,
    strength: JFloat,
    subtract: JBoolean,
) {
    with_app((), |app| {
        app.engine.set_weight_brush(radius, strength, subtract != 0);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onWeightPaintTouch(
    _env: JNIEnv,
    _cls: JClass,
    phase: JInt,
    x: JFloat,
    y: JFloat,
    pressure: JFloat,
) -> JBoolean {
    let hit = with_app(false, |app| app.engine.weight_paint_touch(phase, x, y, pressure));
    u8::from(hit)
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_weightNormalize(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.weight_normalize();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_solveIkToCursor(
    env: JNIEnv,
    _cls: JClass,
    chain: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.solve_ik_to_cursor(chain);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_poseSave(
    env: JNIEnv,
    _cls: JClass,
    name: JString,
) -> JString {
    let n = unsafe { get_string(env, name) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.pose_save(&n);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_poseApply(
    env: JNIEnv,
    _cls: JClass,
    idx: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.pose_apply(idx);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_poseDelete(
    env: JNIEnv,
    _cls: JClass,
    idx: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.pose_delete(idx);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addCameraObject(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_camera_object();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_updateActiveCamera(
    env: JNIEnv,
    _cls: JClass,
    focal: JFloat,
    dof: JBoolean,
    focus: JFloat,
    fstop: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.update_active_camera(focal, dof != 0, focus, fstop);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setCameraView(
    env: JNIEnv,
    _cls: JClass,
    on: JBoolean,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.set_camera_view(on != 0);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_cycleCamera(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.cycle_camera();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setSafeFrames(
    _env: JNIEnv,
    _cls: JClass,
    on: JBoolean,
) {
    with_app((), |app| {
        app.engine.set_safe_frames(on != 0);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_animSetFrame(
    _env: JNIEnv,
    _cls: JClass,
    frame: JFloat,
) {
    with_app((), |app| {
        app.engine.anim_set_frame(frame);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_animTick(
    _env: JNIEnv,
    _cls: JClass,
    dtMs: JFloat,
) -> JFloat {
    with_app(-1.0, |app| app.engine.anim_tick(dtMs))
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_animSetPlaying(
    _env: JNIEnv,
    _cls: JClass,
    on: JBoolean,
) {
    with_app((), |app| {
        app.engine.anim_set_playing(on != 0);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_animSetConfig(
    _env: JNIEnv,
    _cls: JClass,
    fps: JInt,
    start: JInt,
    end: JInt,
    looping: JBoolean,
    autokey: JBoolean,
) {
    with_app((), |app| {
        app.engine.anim_set_config(fps, start, end, looping != 0, autokey != 0);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_insertKeyframe(
    env: JNIEnv,
    _cls: JClass,
    kind: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.insert_keyframe(kind);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_deleteKeyframe(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.delete_keyframe();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_animSetInterp(
    env: JNIEnv,
    _cls: JClass,
    interp: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.anim_set_interp(interp);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_animClearSelected(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.anim_clear_selected();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_getGraphJson(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let json = with_app("{\"tracks\":[]}".to_string(), |app| app.engine.graph_json());
    unsafe { new_jstring(env, &json) }
}

// =========================================================================
// Phase 14 (v1.5): Simulation & Procedural Generation
// Phase 15 (v1.6): CPU Path Tracer, Compositor & Blender Desktop Bridge
// =========================================================================

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addTerrainObject(
    env: JNIEnv,
    _cls: JClass,
    segs: JInt,
    height: JFloat,
    seed: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_terrain_object(segs, height, seed);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_sculptTerrainAtCursor(
    env: JNIEnv,
    _cls: JClass,
    radius: JFloat,
    strength: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.sculpt_terrain_at_cursor(radius, strength);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setTerrainBrushRaise(
    _env: JNIEnv,
    _cls: JClass,
    raise: JBoolean,
) {
    with_app((), |app| {
        app.engine.sim.terrain_brush_raise = raise != 0;
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_runGeoNodesLite(
    env: JNIEnv,
    _cls: JClass,
    count: JInt,
    noiseAmp: JFloat,
    seed: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.run_geo_nodes_lite(count, noiseAmp, seed);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_scatterActiveObject(
    env: JNIEnv,
    _cls: JClass,
    count: JInt,
    radius: JFloat,
    seed: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.scatter_active_object(count, radius, seed);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addRigidBodyActive(
    env: JNIEnv,
    _cls: JClass,
    isStatic: JBoolean,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_rigid_body_active(isStatic != 0);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_stepRigidBodies(
    _env: JNIEnv,
    _cls: JClass,
    dt: JFloat,
) -> JInt {
    with_app(0, |app| app.engine.step_rigid_bodies(dt) as JInt)
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_bakeRigidToKeyframes(
    env: JNIEnv,
    _cls: JClass,
    frames: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.bake_rigid_to_keyframes(frames);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addClothObject(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_cloth_object();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_stepClothSims(
    env: JNIEnv,
    _cls: JClass,
    steps: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.step_cloth_sims(steps);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setCompositor(
    _env: JNIEnv,
    _cls: JClass,
    exposure: JFloat,
    contrast: JFloat,
    saturation: JFloat,
    bloom: JFloat,
    denoise: JFloat,
) {
    with_app((), |app| {
        app.engine.set_compositor(exposure, contrast, saturation, bloom, denoise);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_renderPathTracePng(
    env: JNIEnv,
    _cls: JClass,
    width: JInt,
    height: JInt,
    samples: JInt,
    transparentBg: JBoolean,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        app.engine.render_path_trace_png(
            width.max(64) as u32,
            height.max(64) as u32,
            samples.max(1) as u32,
            transparentBg != 0,
        )
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_sendToDesktopBridge(
    env: JNIEnv,
    _cls: JClass,
    hostPort: JString,
    asBrs: JBoolean,
) -> JString {
    let hp = unsafe { get_string(env, hostPort) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.send_to_desktop_bridge(&hp, asBrs != 0);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

// =========================================================================
// Phase 16 (v2.0): Safe Scripting DSL & Local Asset Browser
// =========================================================================

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_runScript(
    env: JNIEnv,
    _cls: JClass,
    script: JString,
) -> JString {
    let s = unsafe { get_string(env, script) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.run_script(&s);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_getScriptPreset(
    env: JNIEnv,
    _cls: JClass,
    index: JInt,
) -> JString {
    let s = crate::engine::Engine::script_preset(index);
    unsafe { new_jstring(env, s) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_spawnAssetPreset(
    env: JNIEnv,
    _cls: JClass,
    index: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.spawn_asset_preset(index);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_resetScene(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        let (w, h) = (app.engine.camera.width, app.engine.camera.height);
        app.engine = Engine::default();
        app.engine.resize(w, h);
    });
}

// =========================================================================
// v2.1.0 & v2.2.0: glTF Skins + Animated GLB, PNG Seq ZIP, GPU Instancing, 2-way Bridge
// =========================================================================

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportAnimatedGlb(
    env: JNIEnv,
    _cls: JClass,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        crate::export_v21_v22::export_animated_skinned_glb(&app.engine)
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportPngSequenceZip(
    env: JNIEnv,
    _cls: JClass,
    width: JInt,
    height: JInt,
    frames: JInt,
    samples: JInt,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        crate::export_v21_v22::export_png_sequence_zip(
            &mut app.engine,
            width.max(64) as u32,
            height.max(64) as u32,
            frames.max(1) as u32,
            samples.max(1) as u32,
        )
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_scatterGpuInstanced(
    env: JNIEnv,
    _cls: JClass,
    count: JInt,
    radius: JFloat,
    seed: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.scatter_gpu_instanced(count, radius, seed);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_bridgeRequestRender(
    env: JNIEnv,
    _cls: JClass,
    hostPort: JString,
) -> JByteArray {
    let hp = unsafe { get_string(env, hostPort) };
    let bytes = with_app(Vec::new(), |app| {
        let glb = crate::export_v21_v22::export_animated_skinned_glb(&app.engine);
        crate::export_v21_v22::bridge_request_render(&hp, "scene.glb", &glb).unwrap_or_default()
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

// =========================================================================
// v2.3.0: Persistent User Asset Library, Undo Cap & Split View Preview
// =========================================================================

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportActiveAssetBytes(
    env: JNIEnv,
    _cls: JClass,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        app.engine.export_active_asset_bytes().unwrap_or_default()
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_importAssetBytes(
    env: JNIEnv,
    _cls: JClass,
    data: JByteArray,
) -> JString {
    let bytes = unsafe { get_byte_array(env, data) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.import_asset_bytes(&bytes);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setUndoCap(
    _env: JNIEnv,
    _cls: JClass,
    maxKeep: JInt,
) {
    with_app((), |app| {
        app.engine.set_undo_cap(maxKeep.max(5) as usize);
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_renderSplitViewPng(
    env: JNIEnv,
    _cls: JClass,
    viewPreset: JInt,
    width: JInt,
    height: JInt,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        app.engine.render_split_view_png(
            viewPreset,
            width.max(64) as u32,
            height.max(64) as u32,
        )
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

// =========================================================================
// v3.0.0: Vulkan Runtime Probe & Parallel Compute Kernels
// =========================================================================

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_probeVulkanCaps(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| app.engine.probe_vulkan_backend());
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setGfxBackend(
    env: JNIEnv,
    _cls: JClass,
    backendId: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.set_gfx_backend(backendId);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_runComputeKernel(
    env: JNIEnv,
    _cls: JClass,
    kind: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.run_compute_kernel(kind);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_importRiggedGlb(
    env: JNIEnv,
    _cls: JClass,
    data: JByteArray,
) -> JString {
    let bytes = unsafe { get_byte_array(env, data) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = crate::import_gltf_rig::import_rigged_glb(&mut app.engine, &bytes);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_runComputeBenchmark(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| app.engine.run_compute_benchmark());
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_getShaderGraphGlsl(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let glsl = with_app("ERR:Panic".to_string(), |app| app.engine.shader_graph_glsl());
    unsafe { new_jstring(env, &glsl) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_weightMirrorX(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.weight_mirror_x();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addBoneConstraint(
    env: JNIEnv,
    _cls: JClass,
    kind: JInt,
    influence: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_bone_constraint(kind, influence);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_clearBoneConstraints(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.clear_bone_constraints();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_applyLightingRig(
    env: JNIEnv,
    _cls: JClass,
    preset: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.apply_lighting_rig(preset);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_paintTextureFilter(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.paint_texture_filter(action);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addShapeKey(
    env: JNIEnv,
    _cls: JClass,
    name: JString,
) -> JString {
    let n = unsafe { get_string(env, name) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_shape_key(&n);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setShapeKeyWeight(
    env: JNIEnv,
    _cls: JClass,
    index: JInt,
    weight: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.set_shape_key_weight(index, weight);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_clearShapeKeys(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.clear_shape_keys();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setActiveCollider(
    env: JNIEnv,
    _cls: JClass,
    shapeId: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.set_active_collider(shapeId);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_spawnParticleBurst(
    env: JNIEnv,
    _cls: JClass,
    count: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.spawn_particle_burst(count);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_sculptMultiresSubdivide(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.sculpt_multires_subdivide();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_sculptRetopoSnap(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.sculpt_retopo_snap();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addHumanoidArmature(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_humanoid_armature();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_saveNlaClip(
    env: JNIEnv,
    _cls: JClass,
    name: JString,
) -> JString {
    let n = unsafe { get_string(env, name) };
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.save_nla_clip(&n);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_applyNlaClip(
    env: JNIEnv,
    _cls: JClass,
    index: JInt,
    offsetFrames: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.apply_nla_clip(index, offsetFrames);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_clearNlaClips(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.clear_nla_clips();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_bakeTurntableKeyframes(
    env: JNIEnv,
    _cls: JClass,
    frames: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.bake_turntable_keyframes(frames);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_runGeoNodesPreset(
    env: JNIEnv,
    _cls: JClass,
    preset: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.run_geonodes_preset(preset);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportPbrBundleZip(
    env: JNIEnv,
    _cls: JClass,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        crate::export_v21_v22::export_pbr_bundle_zip(&app.engine)
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportBakedPbrMapsZip(
    env: JNIEnv,
    _cls: JClass,
    size: JInt,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        crate::export_v21_v22::export_baked_pbr_maps_zip(&app.engine, size.max(64) as u32)
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_renderAovPng(
    env: JNIEnv,
    _cls: JClass,
    pass: JInt,
    width: JInt,
    height: JInt,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        app.engine.render_aov_png(pass, width.max(64) as u32, height.max(64) as u32)
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportUsda(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let usda = with_app(String::new(), |app| {
        crate::export_v21_v22::export_usda(&app.engine)
    });
    unsafe { new_jstring(env, &usda) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportBpackZip(
    env: JNIEnv,
    _cls: JClass,
) -> JByteArray {
    let bytes = with_app(Vec::new(), |app| {
        crate::export_v21_v22::export_bpack_zip(&app.engine)
    });
    unsafe { new_jbyte_array(env, &bytes) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addFluidSurface(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_fluid_surface();
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_stepFluidRipples(
    env: JNIEnv,
    _cls: JClass,
    dt: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.step_fluid_ripples(dt);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setColorManagement(
    env: JNIEnv,
    _cls: JClass,
    mode: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.set_color_management(mode);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setCinematicPreset(
    env: JNIEnv,
    _cls: JClass,
    preset: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.set_cinematic_preset(preset);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_getStudioDiagnostics(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        app.engine.studio_diagnostics_report()
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportDesktopBridgeV2Json(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("{}".to_string(), |app| {
        app.engine.export_desktop_bridge_v2_json()
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_exportBlenderSyncPy(
    env: JNIEnv,
    _cls: JClass,
) -> JString {
    let msg = with_app("# error\n".to_string(), |app| {
        app.engine.export_blender_sync_py()
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setCameraFov(
    _env: JNIEnv,
    _cls: JClass,
    fov_deg: crate::jni_bridge::JFloat,
) -> crate::jni_bridge::JFloat {
    with_app(46.0f32, |app| {
        let clamped = fov_deg.clamp(25.0, 90.0);
        app.engine.camera.fovy_deg = clamped;
        app.engine.status_message = format!("Camera FOV: {clamped:.0}°");
        clamped
    })
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_paintLayerOp(
    env: JNIEnv,
    _cls: JClass,
    op: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.paint_layer_op(op);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_applyCompositorChain(
    env: JNIEnv,
    _cls: JClass,
    bloom: JBoolean,
    ssao: JBoolean,
    fxaa: JBoolean,
    vignette: JBoolean,
    exposure: JFloat,
    tone_map: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.set_compositor_node_chain(
            bloom != 0,
            ssao != 0,
            fxaa != 0,
            vignette != 0,
            exposure,
            tone_map,
        );
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_addHairCurves(
    env: JNIEnv,
    _cls: JClass,
    strands: JInt,
    length: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.add_hair_curves(strands, length);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_applySoftBodyBounce(
    env: JNIEnv,
    _cls: JClass,
    intensity: JFloat,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let r = app.engine.apply_soft_body_bounce(intensity);
        result_to_msg(&mut app.engine, r)
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_setViewportStyle(
    env: JNIEnv,
    _cls: JClass,
    style: JInt,
) -> JString {
    let msg = with_app("ERR:Panic".to_string(), |app| {
        let s = if style == 1 { 1 } else { 0 };
        app.engine.viewport_style = s;
        let label = if s == 1 {
            "Viewport Style: Roblox Studio"
        } else {
            "Viewport Style: Blender"
        };
        app.engine.status_message = label.to_string();
        app.engine.mark_dirty();
        label.to_string()
    });
    unsafe { new_jstring(env, &msg) }
}
