//! Engine side-tables for Phase 12/13: armatures, skins, camera objects, animation + `.brs` v6 blob.

use std::collections::{BTreeMap, HashMap};

use crate::animation::{Animation, Interp, Key, Track};
use crate::armature::{ArmatureData, Bone, PoseEntry, SkinData, MAX_BONES};
use crate::math::Vec3;

#[derive(Clone, Debug)]
pub struct CameraObj {
    pub focal_mm: f32,
    pub dof: bool,
    pub focus_dist: f32,
    pub fstop: f32,
}

impl Default for CameraObj {
    fn default() -> Self {
        Self { focal_mm: 50.0, dof: false, focus_dist: 6.0, fstop: 2.8 }
    }
}

impl CameraObj {
    /// Vertical FOV in degrees for a 24 mm tall sensor.
    pub fn fovy_deg(&self) -> f32 {
        (2.0 * (12.0 / self.focal_mm.max(8.0)).atan()).to_degrees()
    }
}

/// v4.4.0: Morph target / Shape Key storing per-vertex positions.
#[derive(Clone, Debug)]
pub struct ShapeKey {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub weight: f32,
}

/// v4.8.0: Reusable Non-Linear Animation (NLA) action clip.
#[derive(Clone, Debug)]
pub struct NlaClip {
    pub name: String,
    pub start_frame: f32,
    pub end_frame: f32,
    pub tracks: Vec<Track>,
}

pub struct RigState {
    pub armatures: BTreeMap<u32, ArmatureData>,
    /// Keyed by the skinned *mesh* object id.
    pub skins: BTreeMap<u32, SkinData>,
    pub cameras: BTreeMap<u32, CameraObj>,
    /// Keyed by mesh object id (index 0 = Basis).
    pub shape_keys: BTreeMap<u32, Vec<ShapeKey>>,
    /// v4.8.0: Saved NLA action clips for chaining/reusing animation.
    pub nla_clips: Vec<NlaClip>,
    pub anim: Animation,
    pub active_cam: Option<u32>,
    pub cam_view: bool,
    pub safe_frames: bool,
    pub wp_active: bool,
    pub wp_radius: f32,
    pub wp_strength: f32,
    pub wp_subtract: bool,
    pub last_tf: HashMap<u32, [f32; 9]>,
    pub last_bones: HashMap<u32, Vec<[f32; 6]>>,
    pub ik_chain: usize,
}

impl Default for RigState {
    fn default() -> Self {
        Self {
            armatures: BTreeMap::new(),
            skins: BTreeMap::new(),
            cameras: BTreeMap::new(),
            shape_keys: BTreeMap::new(),
            nla_clips: Vec::new(),
            anim: Animation::default(),
            active_cam: None,
            cam_view: false,
            safe_frames: true,
            wp_active: false,
            wp_radius: 0.35,
            wp_strength: 0.5,
            wp_subtract: false,
            last_tf: HashMap::new(),
            last_bones: HashMap::new(),
            ik_chain: 2,
        }
    }
}

// ---------- tiny binary helpers ----------
struct W(Vec<u8>);
impl W {
    fn u8(&mut self, v: u8) { self.0.push(v); }
    fn u32(&mut self, v: u32) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn i32(&mut self, v: i32) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn f32(&mut self, v: f32) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn v3(&mut self, v: Vec3) { self.f32(v.x); self.f32(v.y); self.f32(v.z); }
    fn s(&mut self, s: &str) { self.u32(s.len() as u32); self.0.extend_from_slice(s.as_bytes()); }
}
struct R<'a>(&'a [u8], usize);
impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let e = self.1.checked_add(n).ok_or("rig overflow")?;
        if e > self.0.len() {
            return Err("Unexpected end of rig/animation block".to_string());
        }
        let s = &self.0[self.1..e];
        self.1 = e;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> { Ok(self.take(1)?[0]) }
    fn u32(&mut self) -> Result<u32, String> { let s = self.take(4)?; Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]])) }
    fn i32(&mut self) -> Result<i32, String> { Ok(self.u32()? as i32) }
    fn f32(&mut self) -> Result<f32, String> { Ok(f32::from_bits(self.u32()?)) }
    fn v3(&mut self) -> Result<Vec3, String> { Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?)) }
    fn s(&mut self) -> Result<String, String> {
        let n = self.u32()? as usize;
        if n > 65536 {
            return Err("rig string too long".to_string());
        }
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| "bad utf8".to_string())
    }
    fn count(&mut self, max: usize) -> Result<usize, String> {
        let n = self.u32()? as usize;
        if n > max {
            return Err("rig count out of range".to_string());
        }
        Ok(n)
    }
}

impl RigState {
    pub fn is_empty(&self) -> bool {
        self.armatures.is_empty() && self.skins.is_empty() && self.cameras.is_empty() && self.anim.tracks.is_empty()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = W(Vec::new());
        w.u32(self.armatures.len() as u32);
        for (id, a) in &self.armatures {
            w.u32(*id);
            w.u8(a.xray as u8);
            w.u32(a.active_bone as u32);
            w.u32(a.bones.len() as u32);
            for b in &a.bones {
                w.s(&b.name);
                w.i32(b.parent);
                w.v3(b.head);
                w.v3(b.tail);
                w.f32(b.roll);
                w.v3(b.pose_loc);
                w.v3(b.pose_rot);
                w.v3(b.pose_scale);
            }
            w.u32(a.poses.len() as u32);
            for p in &a.poses {
                w.s(&p.name);
                w.u32(p.data.len() as u32);
                for d in &p.data {
                    for v in d {
                        w.f32(*v);
                    }
                }
            }
        }
        w.u32(self.skins.len() as u32);
        for (id, s) in &self.skins {
            w.u32(*id);
            w.u32(s.armature_id);
            w.u32(s.idx.len() as u32);
            for i in 0..s.idx.len() {
                for k in 0..4 {
                    w.u8(s.idx[i][k]);
                }
                for k in 0..4 {
                    w.f32(s.w[i][k]);
                }
            }
        }
        w.u32(self.cameras.len() as u32);
        for (id, c) in &self.cameras {
            w.u32(*id);
            w.f32(c.focal_mm);
            w.u8(c.dof as u8);
            w.f32(c.focus_dist);
            w.f32(c.fstop);
        }
        w.i32(self.active_cam.map(|c| c as i32).unwrap_or(-1));
        let a = &self.anim;
        w.f32(a.frame);
        w.i32(a.start);
        w.i32(a.end);
        w.u32(a.fps);
        w.u8(a.looping as u8);
        w.u8(a.autokey as u8);
        w.u8(a.default_interp as u8);
        w.u32(a.tracks.len() as u32);
        for t in &a.tracks {
            w.u32(t.obj);
            w.u32(t.chan as u32);
            w.i32(t.bone);
            w.u32(t.keys.len() as u32);
            for k in &t.keys {
                w.f32(k.frame);
                w.f32(k.value);
                w.u8(k.interp as u8);
            }
        }
        w.0
    }

    pub fn from_bytes(data: &[u8]) -> Result<RigState, String> {
        let mut r = R(data, 0);
        let mut st = RigState::default();
        for _ in 0..r.count(4096)? {
            let id = r.u32()?;
            let mut a = ArmatureData { xray: r.u8()? != 0, ..ArmatureData::default() };
            a.active_bone = r.u32()? as usize;
            let nb = r.count(MAX_BONES)?;
            for i in 0..nb {
                let name = r.s()?;
                let parent = r.i32()?;
                if parent >= i as i32 {
                    return Err("Invalid bone parent order".to_string());
                }
                let mut b = Bone::new(&name, parent, r.v3()?, r.v3()?);
                b.roll = r.f32()?;
                b.pose_loc = r.v3()?;
                b.pose_rot = r.v3()?;
                b.pose_scale = r.v3()?;
                a.bones.push(b);
            }
            for _ in 0..r.count(256)? {
                let name = r.s()?;
                let n = r.count(MAX_BONES)?;
                let mut d = Vec::with_capacity(n);
                for _ in 0..n {
                    let mut e = [0.0f32; 9];
                    for v in &mut e {
                        *v = r.f32()?;
                    }
                    d.push(e);
                }
                a.poses.push(PoseEntry { name, data: d });
            }
            a.clamp_active();
            st.armatures.insert(id, a);
        }
        for _ in 0..r.count(4096)? {
            let id = r.u32()?;
            let arm = r.u32()?;
            let n = r.count(4_000_000)?;
            let mut s = SkinData::empty(arm, n);
            for i in 0..n {
                for k in 0..4 {
                    s.idx[i][k] = r.u8()?;
                }
                for k in 0..4 {
                    s.w[i][k] = r.f32()?.clamp(0.0, 1.0);
                }
            }
            st.skins.insert(id, s);
        }
        for _ in 0..r.count(4096)? {
            let id = r.u32()?;
            let c = CameraObj {
                focal_mm: r.f32()?.clamp(8.0, 400.0),
                dof: r.u8()? != 0,
                focus_dist: r.f32()?.clamp(0.1, 1000.0),
                fstop: r.f32()?.clamp(0.7, 32.0),
            };
            st.cameras.insert(id, c);
        }
        let ac = r.i32()?;
        st.active_cam = if ac >= 0 { Some(ac as u32) } else { None };
        st.anim.frame = r.f32()?;
        st.anim.start = r.i32()?;
        st.anim.end = r.i32()?;
        st.anim.fps = r.u32()?.clamp(1, 240);
        st.anim.looping = r.u8()? != 0;
        st.anim.autokey = r.u8()? != 0;
        st.anim.default_interp = Interp::from_i32(r.u8()? as i32);
        for _ in 0..r.count(100_000)? {
            let obj = r.u32()?;
            let chan = r.u32()? as u16;
            let bone = r.i32()?;
            let mut keys = Vec::new();
            for _ in 0..r.count(100_000)? {
                let frame = r.f32()?;
                let value = r.f32()?;
                let interp = Interp::from_i32(r.u8()? as i32);
                keys.push(Key { frame, value, interp });
            }
            st.anim.tracks.push(Track { obj, chan, bone, keys });
        }
        if st.anim.end < st.anim.start {
            st.anim.end = st.anim.start;
        }
        st.anim.clamp_frame();
        Ok(st)
    }
}
