//! Phase 13 (v1.4): keyframes, interpolation (Constant / Linear / Bezier / Ease), timeline state.

pub const CH_POS: u16 = 0; // 0..=2
pub const CH_ROT: u16 = 3; // 3..=5 (radians)
pub const CH_SCALE: u16 = 6; // 6..=8
pub const CH_COLOR: u16 = 9; // 9..=11 material base color
pub const CH_LIGHT: u16 = 12; // light intensity
pub const CH_BONE_ROT: u16 = 13; // 13..=15
pub const CH_BONE_LOC: u16 = 16; // 16..=18
pub const CH_FOCAL: u16 = 19; // camera focal length

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Interp {
    Constant = 0,
    Linear = 1,
    Bezier = 2,
    Ease = 3,
}

impl Interp {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Constant,
            2 => Self::Bezier,
            3 => Self::Ease,
            _ => Self::Linear,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub frame: f32,
    pub value: f32,
    pub interp: Interp,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub obj: u32,
    pub chan: u16,
    /// Bone index for bone channels, otherwise `-1`.
    pub bone: i32,
    pub keys: Vec<Key>,
}

impl Track {
    pub fn set_key(&mut self, frame: f32, value: f32, interp: Interp) {
        if let Some(k) = self.keys.iter_mut().find(|k| (k.frame - frame).abs() < 0.001) {
            k.value = value;
            return;
        }
        let pos = self.keys.iter().position(|k| k.frame > frame).unwrap_or(self.keys.len());
        self.keys.insert(pos, Key { frame, value, interp });
    }

    pub fn remove_key_at(&mut self, frame: f32) -> bool {
        let n = self.keys.len();
        self.keys.retain(|k| (k.frame - frame).abs() >= 0.001);
        n != self.keys.len()
    }

    fn tangent(&self, i: usize) -> f32 {
        let n = self.keys.len();
        if i == 0 || i + 1 >= n {
            return 0.0;
        }
        let (p, c, nx) = (&self.keys[i - 1], &self.keys[i], &self.keys[i + 1]);
        // Auto-clamped handles: flat at local extrema to avoid overshoot.
        if (c.value - p.value) * (nx.value - c.value) <= 0.0 {
            return 0.0;
        }
        (nx.value - p.value) / (nx.frame - p.frame).max(1e-4)
    }

    pub fn eval(&self, frame: f32) -> Option<f32> {
        let n = self.keys.len();
        if n == 0 {
            return None;
        }
        if frame <= self.keys[0].frame {
            return Some(self.keys[0].value);
        }
        if frame >= self.keys[n - 1].frame {
            return Some(self.keys[n - 1].value);
        }
        let i = self.keys.iter().position(|k| k.frame > frame).unwrap_or(n - 1) - 1;
        let (a, b) = (&self.keys[i], &self.keys[i + 1]);
        let span = (b.frame - a.frame).max(1e-6);
        let t = ((frame - a.frame) / span).clamp(0.0, 1.0);
        Some(match a.interp {
            Interp::Constant => a.value,
            Interp::Linear => a.value + (b.value - a.value) * t,
            Interp::Ease => {
                let s = t * t * (3.0 - 2.0 * t);
                a.value + (b.value - a.value) * s
            }
            Interp::Bezier => {
                let (m0, m1) = (self.tangent(i) * span, self.tangent(i + 1) * span);
                let (t2, t3) = (t * t, t * t * t);
                (2.0 * t3 - 3.0 * t2 + 1.0) * a.value
                    + (t3 - 2.0 * t2 + t) * m0
                    + (-2.0 * t3 + 3.0 * t2) * b.value
                    + (t3 - t2) * m1
            }
        })
    }
}

#[derive(Clone, Debug)]
pub struct Animation {
    pub tracks: Vec<Track>,
    pub frame: f32,
    pub start: i32,
    pub end: i32,
    pub fps: u32,
    pub playing: bool,
    pub looping: bool,
    pub autokey: bool,
    pub default_interp: Interp,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            tracks: Vec::new(),
            frame: 1.0,
            start: 1,
            end: 120,
            fps: 24,
            playing: false,
            looping: true,
            autokey: false,
            default_interp: Interp::Bezier,
        }
    }
}

impl Animation {
    pub fn track_mut(&mut self, obj: u32, chan: u16, bone: i32) -> &mut Track {
        if let Some(i) = self.tracks.iter().position(|t| t.obj == obj && t.chan == chan && t.bone == bone) {
            return &mut self.tracks[i];
        }
        self.tracks.push(Track { obj, chan, bone, keys: Vec::new() });
        self.tracks.last_mut().unwrap()
    }

    pub fn find_track(&self, obj: u32, chan: u16, bone: i32) -> Option<&Track> {
        self.tracks.iter().find(|t| t.obj == obj && t.chan == chan && t.bone == bone)
    }

    pub fn has_keys(&self, obj: u32) -> bool {
        self.tracks.iter().any(|t| t.obj == obj && !t.keys.is_empty())
    }

    pub fn key_frames_of(&self, obj: u32) -> Vec<f32> {
        let mut v: Vec<f32> = self
            .tracks
            .iter()
            .filter(|t| t.obj == obj)
            .flat_map(|t| t.keys.iter().map(|k| k.frame))
            .collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v.dedup_by(|a, b| (*a - *b).abs() < 0.001);
        v
    }

    pub fn cleanup(&mut self) {
        self.tracks.retain(|t| !t.keys.is_empty());
    }

    pub fn clamp_frame(&mut self) {
        let lo = self.start as f32;
        let hi = (self.end.max(self.start)) as f32;
        self.frame = self.frame.clamp(lo, hi);
    }

    /// Advances playback. Returns `true` when the frame changed.
    pub fn advance(&mut self, dt_ms: f32) -> bool {
        if !self.playing {
            return false;
        }
        let step = dt_ms.max(0.0) * 0.001 * self.fps as f32;
        let lo = self.start as f32;
        let hi = self.end.max(self.start) as f32;
        let mut f = self.frame + step;
        if f > hi {
            if self.looping && hi > lo {
                f = lo + (f - lo) % (hi - lo + 1.0);
            } else {
                f = hi;
                self.playing = false;
            }
        }
        let changed = (f - self.frame).abs() > 1e-5;
        self.frame = f;
        changed
    }
}
