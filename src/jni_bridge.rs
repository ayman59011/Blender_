#![cfg(target_os = "android")]
#![allow(non_snake_case, clippy::missing_safety_doc)]

use crate::engine::{Engine, LightPreset};
use crate::gl::raw::{log_error, log_info};
use crate::renderer::Renderer;
use crate::scene::{AxisConstraint, ShadingMode, ToolMode};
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
const IDX_GET_BYTE_ARRAY_ELEMENTS: usize = 184;
const IDX_RELEASE_BYTE_ARRAY_ELEMENTS: usize = 192;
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

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_onSurfaceCreated(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        // Recreate renderer safely when GL context is created or restored.
        app.renderer = None;
        match Renderer::new() {
            Ok(r) => {
                app.renderer = Some(r);
                log_info("Rust Renderer ready");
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
            // Reset after idle pauses in RENDERMODE_WHEN_DIRTY so FPS reflects active rendering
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
        let id = app.engine.scene.add_primitive(kind);
        if let Some(name) = app.engine.scene.find(id).map(|o| o.name.clone()) {
            app.engine.status_message = format!("Added {name}");
        }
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
        if id < 0 {
            app.engine.scene.selected_id = None;
            app.engine.mark_dirty();
        } else {
            let uid = id as u32;
            if let Some(name) = app.engine.scene.find(uid).map(|o| o.name.clone()) {
                app.engine.scene.selected_id = Some(uid);
                app.engine.status_message = format!("Selected: {name}");
                app.engine.mark_dirty();
            }
        }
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
            app.engine.mark_dirty();
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_editAction(
    env: JNIEnv,
    _cls: JClass,
    action: JInt,
) -> JString {
    let msg = with_app("Error".to_string(), |app| match app.engine.edit_action(action) {
        Ok(m) => {
            app.engine.status_message = m.clone();
            m
        }
        Err(e) => {
            app.engine.status_message = e.clone();
            format!("ERR:{e}")
        }
    });
    unsafe { new_jstring(env, &msg) }
}

#[no_mangle]
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_pushMaterialUndo(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        if app.engine.scene.selected_id.is_some() {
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
pub extern "system" fn Java_com_blenderrs_app_NativeBridge_undo(
    _env: JNIEnv,
    _cls: JClass,
) {
    with_app((), |app| {
        if app.engine.scene.undo() {
            app.engine.status_message = "Undo".to_string();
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
        if app.engine.scene.redo() {
            app.engine.status_message = "Redo".to_string();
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
        // TRIM_MEMORY_RUNNING_CRITICAL = 15, TRIM_MEMORY_COMPLETE = 80, TRIM_MEMORY_UI_HIDDEN = 20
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
