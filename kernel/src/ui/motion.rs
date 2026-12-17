#![forbid(unsafe_code)]

//! Shared interruptible spring & motion engine for Ind OS Liquid Interface.
//!
//! Architecture & Performance Guarantees (Moto G60 / SM7150):
//! - Deterministic 8 ms fixed-timestep second-order spring integrator (integer `i64` arithmetic).
//! - Pre-allocated 32-slot static animation pool inside `MotionState` (zero heap, zero `unsafe`).
//! - Interruptible mid-flight retargeting preserves live position and velocity with zero jumps.
//! - Supports scalar, rectangle (`RectSpring`), and RGB color (`ColorSpring`) channels.
//! - Supports 1:1 finger-follow drag updates with velocity capture on release.
//! - Honors `Reduce Motion`: swaps spatial springs for smooth 120 ms fades in the same code path.
//! - Tracks per-slot dirty bounds and halts cleanly when settled (`is_animating() == false`).

use super::tokens::{
    MOTION_BUTTON_MS, MOTION_HUD_HOLD_MS, MOTION_SCREEN_MS, MOTION_SHEET_MS, MOTION_TAB_MS,
    MOTION_TOAST_MS,
};

pub const SPRING_UNIT: i32 = 1000;
pub const SPRING_FIXED_DT_MS: u64 = 8;
pub const MOTION_MIN_FRAME_INTERVAL_MS: u64 = 8;
pub const MAX_CONCURRENT_SPRINGS: usize = 12;

/// Maps an active display refresh rate (Hz) to its compositor frame interval (ms).
#[inline]
pub const fn interval_ms_for_hz(target_hz: u16) -> u64 {
    if target_hz >= 110 {
        8
    } else if target_hz >= 80 {
        11
    } else {
        16
    }
}
pub const REDUCE_MOTION_FADE_MS: u64 = 120;
pub const SPRING_POOL_CAP: usize = 32;
pub const STAGGER_STEP_MS: u16 = 20;

pub const SPRING_TAG_SCREEN_SCALE: u32 = 1;
pub const SPRING_TAG_SCREEN_SLIDE_X: u32 = 2;
pub const SPRING_TAG_SCREEN_SLIDE_Y: u32 = 3;
pub const SPRING_TAG_SCREEN_FADE: u32 = 4;
pub const SPRING_TAG_DRAG_Y: u32 = 5;
pub const SPRING_TAG_DRAG_X: u32 = 6;
pub const SPRING_TAG_PRESS_SCALE: u32 = 7;
pub const SPRING_TAG_PRESS_GLOW: u32 = 8;
pub const SPRING_TAG_SLIDER_VAL: u32 = 9;
pub const SPRING_TAG_RETICLE_X: u32 = 10;
pub const SPRING_TAG_RETICLE_Y: u32 = 11;
pub const SPRING_TAG_STORE_RING: u32 = 12;
pub const SPRING_TAG_AMBIENT_PHASE: u32 = 13;
pub const SPRING_TAG_LOCK_SWEEP: u32 = 14;
pub const SPRING_TAG_TOGGLE_BASE: u32 = 100;
pub const SPRING_TAG_STAGGER_BASE: u32 = 200;

/// Spring tuning parameters (`stiffness` in ~170..=400, `damping` in ~20..=30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpringParams {
    pub stiffness: u16,
    pub damping: u16,
}

impl SpringParams {
    pub const DEFAULT: Self = Self { stiffness: 220, damping: 24 };
    pub const SCREEN: Self = Self { stiffness: 340, damping: 30 };
    pub const SHEET: Self = Self { stiffness: 200, damping: 23 };
    pub const PRESS: Self = Self { stiffness: 360, damping: 26 };
    pub const TOGGLE: Self = Self { stiffness: 320, damping: 20 };
    pub const RETICLE: Self = Self { stiffness: 280, damping: 24 };
    pub const GENTLE: Self = Self { stiffness: 175, damping: 21 };
}

/// Active transient HUD indicator shown cleanly after Brightness / Volume changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudKind {
    None,
    Brightness,
    Volume,
    SilentMode,
}

#[inline]
pub const fn lerp_i32(a: i32, b: i32, t_permille: u32) -> i32 {
    let t = if t_permille > 1000 { 1000 } else { t_permille } as i32;
    a + (((b - a) * t) / 1000)
}

#[inline]
pub const fn lerp_usize(a: usize, b: usize, t_permille: u32) -> usize {
    let t = if t_permille > 1000 { 1000 } else { t_permille };
    if b >= a {
        a + (((b - a) * t as usize) / 1000)
    } else {
        a - (((a - b) * t as usize) / 1000)
    }
}

/// Smooth ease-out cubic curve (`1 - (1 - t)^3`), scaled `0..=1000 -> 0..=1000`.
#[inline]
pub const fn ease_out_cubic(t_permille: u32) -> u32 {
    let t = if t_permille > 1000 { 1000 } else { t_permille } as u64;
    let inv = 1000 - t;
    let inv3 = (inv * inv * inv) / 1_000_000;
    (1000u64.saturating_sub(inv3)) as u32
}

/// Smooth ease-in-out quadratic curve for sheet expansions and ambient shifts.
#[inline]
pub const fn ease_in_out_quad(t_permille: u32) -> u32 {
    let t = if t_permille > 1000 { 1000 } else { t_permille } as u64;
    if t < 500 {
        ((2 * t * t) / 1000) as u32
    } else {
        let inv = 1000 - t;
        (1000u64.saturating_sub((2 * inv * inv) / 1000)) as u32
    }
}

/// Deterministic 8 ms fixed-timestep spring step (`value`, `velocity` in milli-units & milli-units/s).
/// Returns `(next_value, next_velocity, settled)`.
pub fn step_spring_fixed(
    value: i32,
    velocity: i32,
    target: i32,
    params: SpringParams,
    elapsed_ms: u64,
) -> (i32, i32, bool) {
    if elapsed_ms == 0 {
        let settled = (value - target).abs() <= 2 && velocity.abs() <= 15;
        return if settled { (target, 0, true) } else { (value, velocity, false) };
    }
    let k = (params.stiffness as i64).clamp(60, 800);
    let c = (params.damping as i64).clamp(8, 120);
    const SUB: i64 = 256;
    let tgt_s = (target as i64) * SUB;
    let mut v_s = (value as i64) * SUB;
    let mut vel_s = (velocity as i64) * SUB;
    let substeps = ((elapsed_ms + SPRING_FIXED_DT_MS - 1) / SPRING_FIXED_DT_MS).min(240);

    for _ in 0..substeps {
        let disp = tgt_s - v_s;
        if disp.abs() <= 4 * SUB && vel_s.abs() <= 35 * SUB {
            return (target, 0, true);
        }
        let accel = disp * k - vel_s * c;
        vel_s = (vel_s + (accel * (SPRING_FIXED_DT_MS as i64)) / 1000)
            .clamp(-4_000_000 * SUB, 4_000_000 * SUB);
        v_s = (v_s + (vel_s * (SPRING_FIXED_DT_MS as i64)) / 1000)
            .clamp(-2_000_000 * SUB, 2_000_000 * SUB);
    }

    let settled = (tgt_s - v_s).abs() <= 4 * SUB && vel_s.abs() <= 35 * SUB;
    if settled {
        (target, 0, true)
    } else {
        let v_out = if v_s >= 0 { (v_s + SUB / 2) / SUB } else { (v_s - SUB / 2) / SUB };
        let vel_out = if vel_s >= 0 { (vel_s + SUB / 2) / SUB } else { (vel_s - SUB / 2) / SUB };
        (v_out as i32, vel_out as i32, false)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpringSlot {
    pub occupied: bool,
    pub active: bool,
    pub tag: u32,
    pub value: i32,
    pub target: i32,
    pub velocity: i32,
    pub params: SpringParams,
    pub start_ms: u64,
    pub last_step_ms: u64,
    pub delay_ms: u16,
    pub fade_on_reduce: bool,
    pub fade_start_val: i32,
    pub is_full_screen: bool,
    pub dirty: (usize, usize, usize, usize),
}

impl SpringSlot {
    pub const EMPTY: Self = Self {
        occupied: false,
        active: false,
        tag: 0,
        value: 0,
        target: 0,
        velocity: 0,
        params: SpringParams::DEFAULT,
        start_ms: 0,
        last_step_ms: 0,
        delay_ms: 0,
        fade_on_reduce: false,
        fade_start_val: 0,
        is_full_screen: false,
        dirty: (0, 0, 0, 0),
    };

    /// Steps this spring or 120 ms Reduce Motion fade cleanly in the exact same code path.
    pub fn step(&mut self, now_ms: u64, reduced_motion: bool) -> bool {
        if !self.occupied || !self.active {
            return false;
        }
        let trigger_at = self.start_ms.saturating_add(self.delay_ms as u64);
        if now_ms < trigger_at {
            return false;
        }
        if reduced_motion {
            if !self.fade_on_reduce {
                let changed = self.value != self.target;
                self.value = self.target;
                self.velocity = 0;
                self.active = false;
                self.last_step_ms = now_ms;
                return changed;
            }
            let fade_elapsed = now_ms.saturating_sub(trigger_at);
            if fade_elapsed >= REDUCE_MOTION_FADE_MS {
                let changed = self.value != self.target;
                self.value = self.target;
                self.velocity = 0;
                self.active = false;
                self.last_step_ms = now_ms;
                return changed || true;
            }
            let p = ((fade_elapsed * 1000) / REDUCE_MOTION_FADE_MS) as i32;
            let next = self.fade_start_val + (((self.target - self.fade_start_val) * p) / 1000);
            let changed = next != self.value;
            self.value = next;
            self.velocity = 0;
            self.last_step_ms = now_ms;
            return changed;
        }

        let base_t = self.last_step_ms.max(trigger_at);
        let dt = now_ms.saturating_sub(base_t);
        if dt == 0 {
            return false;
        }
        let (next_val, next_vel, settled) =
            step_spring_fixed(self.value, self.velocity, self.target, self.params, dt);
        let changed = next_val != self.value || settled;
        self.value = next_val;
        self.velocity = next_vel;
        self.last_step_ms = now_ms;
        if settled {
            self.active = false;
        }
        changed
    }
}

/// Fixed-capacity 32-slot static animation pool (`zero heap`, `zero unsafe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpringPool {
    pub slots: [SpringSlot; SPRING_POOL_CAP],
}

impl SpringPool {
    pub const fn new() -> Self {
        Self {
            slots: [SpringSlot::EMPTY; SPRING_POOL_CAP],
        }
    }

    fn find_or_alloc_idx(&mut self, tag: u32) -> usize {
        for (i, s) in self.slots.iter().enumerate() {
            if s.occupied && s.tag == tag {
                return i;
            }
        }
        for (i, s) in self.slots.iter().enumerate() {
            if !s.occupied {
                return i;
            }
        }
        for (i, s) in self.slots.iter().enumerate() {
            if !s.active {
                return i;
            }
        }
        0
    }

    /// Ensures active spring count stays strictly `<= MAX_CONCURRENT_SPRINGS` (`12`) on device
    /// by settling oldest non-critical staggered/gentle slots first without dropping core motion.
    fn enforce_active_cap(&mut self, incoming_tag: u32) {
        let mut active = self.active_count();
        while active >= MAX_CONCURRENT_SPRINGS {
            let mut drop_idx: Option<usize> = None;
            for (i, s) in self.slots.iter().enumerate() {
                if s.occupied && s.active && s.tag != incoming_tag && s.tag >= SPRING_TAG_STAGGER_BASE {
                    drop_idx = Some(i);
                    break;
                }
            }
            if drop_idx.is_none() {
                for (i, s) in self.slots.iter().enumerate() {
                    if s.occupied
                        && s.active
                        && s.tag != incoming_tag
                        && s.tag != SPRING_TAG_PRESS_SCALE
                        && s.tag != SPRING_TAG_DRAG_X
                        && s.tag != SPRING_TAG_DRAG_Y
                    {
                        drop_idx = Some(i);
                        break;
                    }
                }
            }
            if let Some(di) = drop_idx {
                self.slots[di].value = self.slots[di].target;
                self.slots[di].velocity = 0;
                self.slots[di].active = false;
                active = active.saturating_sub(1);
            } else {
                break;
            }
        }
    }

    /// Starts or interruptibly retargets `tag` to `target`.
    /// When `tag` already exists in pool, keeps current live `value` and `velocity` intact (zero jump!).
    pub fn retarget(
        &mut self,
        tag: u32,
        target: i32,
        initial_if_new: i32,
        params: SpringParams,
        now_ms: u64,
        delay_ms: u16,
        fade_on_reduce: bool,
        is_full_screen: bool,
        dirty: (usize, usize, usize, usize),
        reduced_motion: bool,
    ) {
        let idx = self.find_or_alloc_idx(tag);
        let existing_same = self.slots[idx].occupied && self.slots[idx].tag == tag;
        let cur_val = if existing_same { self.slots[idx].value } else { initial_if_new };
        let cur_vel = if existing_same { self.slots[idx].velocity } else { 0 };

        if reduced_motion && !fade_on_reduce {
            self.slots[idx] = SpringSlot {
                occupied: true,
                active: false,
                tag,
                value: target,
                target,
                velocity: 0,
                params,
                start_ms: now_ms,
                last_step_ms: now_ms,
                delay_ms,
                fade_on_reduce,
                fade_start_val: target,
                is_full_screen,
                dirty,
            };
            return;
        }

        let needs_anim = cur_val != target || cur_vel.abs() > 15;
        if needs_anim && !(existing_same && self.slots[idx].active) {
            self.enforce_active_cap(tag);
        }
        self.slots[idx] = SpringSlot {
            occupied: true,
            active: needs_anim,
            tag,
            value: cur_val,
            target,
            velocity: cur_vel,
            params,
            start_ms: now_ms,
            last_step_ms: now_ms,
            delay_ms,
            fade_on_reduce,
            fade_start_val: cur_val,
            is_full_screen,
            dirty,
        };
    }

    /// Resets `tag` explicitly to `start_val` with zero velocity before animating toward `target`.
    pub fn start_from(
        &mut self,
        tag: u32,
        start_val: i32,
        target: i32,
        params: SpringParams,
        now_ms: u64,
        delay_ms: u16,
        fade_on_reduce: bool,
        is_full_screen: bool,
        dirty: (usize, usize, usize, usize),
        reduced_motion: bool,
    ) {
        let idx = self.find_or_alloc_idx(tag);
        if reduced_motion && !fade_on_reduce {
            self.slots[idx] = SpringSlot {
                occupied: true,
                active: false,
                tag,
                value: target,
                target,
                velocity: 0,
                params,
                start_ms: now_ms,
                last_step_ms: now_ms,
                delay_ms,
                fade_on_reduce,
                fade_start_val: target,
                is_full_screen,
                dirty,
            };
            return;
        }
        if start_val != target {
            self.enforce_active_cap(tag);
        }
        self.slots[idx] = SpringSlot {
            occupied: true,
            active: start_val != target,
            tag,
            value: start_val,
            target,
            velocity: 0,
            params,
            start_ms: now_ms,
            last_step_ms: now_ms,
            delay_ms,
            fade_on_reduce,
            fade_start_val: start_val,
            is_full_screen,
            dirty,
        };
    }

    /// Touch-follow drag tracking (1:1 position + live velocity capture).
    pub fn set_drag_follow(
        &mut self,
        tag: u32,
        pos_val: i32,
        vel_val: i32,
        now_ms: u64,
        is_full_screen: bool,
        dirty: (usize, usize, usize, usize),
    ) {
        let idx = self.find_or_alloc_idx(tag);
        self.slots[idx] = SpringSlot {
            occupied: true,
            active: false,
            tag,
            value: pos_val,
            target: pos_val,
            velocity: vel_val,
            params: SpringParams::SHEET,
            start_ms: now_ms,
            last_step_ms: now_ms,
            delay_ms: 0,
            fade_on_reduce: false,
            fade_start_val: pos_val,
            is_full_screen,
            dirty,
        };
    }

    /// Releases a touch-follow drag slot to spring toward `rest_target` preserving captured velocity.
    pub fn release_drag(
        &mut self,
        tag: u32,
        rest_target: i32,
        params: SpringParams,
        now_ms: u64,
        is_full_screen: bool,
        dirty: (usize, usize, usize, usize),
        reduced_motion: bool,
    ) {
        let idx = self.find_or_alloc_idx(tag);
        let cur_val = if self.slots[idx].occupied && self.slots[idx].tag == tag {
            self.slots[idx].value
        } else {
            rest_target
        };
        let cur_vel = if self.slots[idx].occupied && self.slots[idx].tag == tag {
            self.slots[idx].velocity
        } else {
            0
        };
        if reduced_motion {
            self.slots[idx] = SpringSlot {
                occupied: true,
                active: false,
                tag,
                value: rest_target,
                target: rest_target,
                velocity: 0,
                params,
                start_ms: now_ms,
                last_step_ms: now_ms,
                delay_ms: 0,
                fade_on_reduce: false,
                fade_start_val: rest_target,
                is_full_screen,
                dirty,
            };
            return;
        }
        let active = cur_val != rest_target || cur_vel.abs() > 15;
        self.slots[idx] = SpringSlot {
            occupied: true,
            active,
            tag,
            value: cur_val,
            target: rest_target,
            velocity: cur_vel,
            params,
            start_ms: now_ms,
            last_step_ms: now_ms,
            delay_ms: 0,
            fade_on_reduce: false,
            fade_start_val: cur_val,
            is_full_screen,
            dirty,
        };
    }

    pub fn value_or(&self, tag: u32, default_val: i32) -> i32 {
        for s in self.slots.iter() {
            if s.occupied && s.tag == tag {
                return s.value;
            }
        }
        default_val
    }

    pub fn velocity_of(&self, tag: u32) -> i32 {
        for s in self.slots.iter() {
            if s.occupied && s.tag == tag {
                return s.velocity;
            }
        }
        0
    }

    pub fn is_slot_active(&self, tag: u32) -> bool {
        self.slots.iter().any(|s| s.occupied && s.tag == tag && s.active)
    }

    pub fn has_any_active(&self) -> bool {
        self.slots.iter().any(|s| s.occupied && s.active)
    }

    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|s| s.occupied && s.active).count()
    }

    pub fn step_all(
        &mut self,
        now_ms: u64,
        reduced_motion: bool,
    ) -> (bool, bool, Option<(usize, usize, usize, usize)>) {
        let mut any_changed = false;
        let mut needs_full = false;
        let mut dirty_union: Option<(usize, usize, usize, usize)> = None;
        for s in self.slots.iter_mut() {
            let was_active = s.occupied && s.active;
            if !was_active {
                continue;
            }
            let ch = s.step(now_ms, reduced_motion);
            if ch {
                any_changed = true;
                if s.is_full_screen {
                    needs_full = true;
                } else if s.dirty.2 > 0 && s.dirty.3 > 0 {
                    dirty_union = Some(match dirty_union {
                        None => s.dirty,
                        Some(acc) => {
                            let x0 = acc.0.min(s.dirty.0);
                            let y0 = acc.1.min(s.dirty.1);
                            let x1 = acc.0.saturating_add(acc.2).max(s.dirty.0.saturating_add(s.dirty.2));
                            let y1 = acc.1.saturating_add(acc.3).max(s.dirty.1.saturating_add(s.dirty.3));
                            (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
                        }
                    });
                }
            }
        }
        (any_changed, needs_full, dirty_union)
    }
}

/// Animated 4-channel rectangle driven by `SpringPool` tags (`tag_base..tag_base+3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectSpring {
    pub tag_base: u32,
}

impl RectSpring {
    pub const fn new(tag_base: u32) -> Self {
        Self { tag_base }
    }

    pub fn retarget(
        self,
        pool: &mut SpringPool,
        from: (i32, i32, i32, i32),
        to: (i32, i32, i32, i32),
        params: SpringParams,
        now_ms: u64,
        reduced_motion: bool,
    ) {
        let vals = [
            (from.0 * 1000, to.0 * 1000),
            (from.1 * 1000, to.1 * 1000),
            (from.2 * 1000, to.2 * 1000),
            (from.3 * 1000, to.3 * 1000),
        ];
        for (i, &(a, b)) in vals.iter().enumerate() {
            pool.retarget(
                self.tag_base + i as u32,
                b,
                a,
                params,
                now_ms,
                0,
                false,
                true,
                (0, 0, 0, 0),
                reduced_motion,
            );
        }
    }

    pub fn current_rect(self, pool: &SpringPool, default_rect: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        (
            pool.value_or(self.tag_base, default_rect.0 * 1000) / 1000,
            pool.value_or(self.tag_base + 1, default_rect.1 * 1000) / 1000,
            pool.value_or(self.tag_base + 2, default_rect.2 * 1000) / 1000,
            pool.value_or(self.tag_base + 3, default_rect.3 * 1000) / 1000,
        )
    }
}

/// Animated RGB color triplet driven smoothly through `SpringPool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSpring {
    pub tag_base: u32,
}

impl ColorSpring {
    pub const fn new(tag_base: u32) -> Self {
        Self { tag_base }
    }

    pub fn retarget(
        self,
        pool: &mut SpringPool,
        from_rgb: u32,
        to_rgb: u32,
        params: SpringParams,
        now_ms: u64,
        reduced_motion: bool,
    ) {
        let ch = [
            ((((from_rgb >> 16) & 0xFF) as i32) * 1000, (((to_rgb >> 16) & 0xFF) as i32) * 1000),
            ((((from_rgb >> 8) & 0xFF) as i32) * 1000, (((to_rgb >> 8) & 0xFF) as i32) * 1000),
            (((from_rgb & 0xFF) as i32) * 1000, ((to_rgb & 0xFF) as i32) * 1000),
        ];
        for (i, &(a, b)) in ch.iter().enumerate() {
            pool.retarget(
                self.tag_base + i as u32,
                b,
                a,
                params,
                now_ms,
                0,
                true,
                true,
                (0, 0, 0, 0),
                reduced_motion,
            );
        }
    }

    pub fn current_rgb(self, pool: &SpringPool, default_rgb: u32) -> u32 {
        let dr = (((default_rgb >> 16) & 0xFF) as i32) * 1000;
        let dg = (((default_rgb >> 8) & 0xFF) as i32) * 1000;
        let db = ((default_rgb & 0xFF) as i32) * 1000;
        let r = (pool.value_or(self.tag_base, dr) / 1000).clamp(0, 255) as u32;
        let g = (pool.value_or(self.tag_base + 1, dg) / 1000).clamp(0, 255) as u32;
        let b = (pool.value_or(self.tag_base + 2, db) / 1000).clamp(0, 255) as u32;
        0xFF00_0000 | (r << 16) | (g << 8) | b
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedTween {
    pub active: bool,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub progress_permille: u32,
}

impl TimedTween {
    pub const fn completed() -> Self {
        Self {
            active: false,
            start_ms: 0,
            duration_ms: 1,
            progress_permille: 1000,
        }
    }

    pub fn trigger(&mut self, now_ms: u64, duration_ms: u64, reduced_motion: bool) {
        if reduced_motion || duration_ms == 0 {
            self.active = false;
            self.start_ms = now_ms;
            self.duration_ms = 1;
            self.progress_permille = 1000;
            return;
        }
        self.active = true;
        self.start_ms = now_ms;
        self.duration_ms = duration_ms.max(1);
        self.progress_permille = 0;
    }

    /// Steps tween using `now_ms`. Returns true if visible progress changed cleanly.
    pub fn step(&mut self, now_ms: u64, reduced_motion: bool) -> bool {
        if !self.active {
            return false;
        }
        if reduced_motion {
            self.active = false;
            self.progress_permille = 1000;
            return true;
        }
        let elapsed = now_ms.saturating_sub(self.start_ms);
        if elapsed >= self.duration_ms {
            let changed = self.progress_permille != 1000;
            self.progress_permille = 1000;
            self.active = false;
            return changed || true;
        }
        let lin = ((elapsed * 1000) / self.duration_ms).min(1000) as u32;
        let eased = ease_out_cubic(lin);
        let changed = eased != self.progress_permille;
        self.progress_permille = eased;
        changed
    }
}

/// Shared shell animation state with 32-slot spring pool + Reduce Motion 120ms fades.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionState {
    pub springs: SpringPool,
    pub transition_dir: i8,
    pub screen: TimedTween,
    pub tab: TimedTween,
    pub prev_tab_idx: usize,
    pub cur_tab_idx: usize,
    pub sheet: TimedTween,
    pub panel: TimedTween,
    pub lock: TimedTween,
    pub press: TimedTween,
    pub press_rect: (usize, usize, usize, usize),
    pub media_art: TimedTween,
    pub shutter_flash: TimedTween,
    pub notif_arrival: TimedTween,
    pub notif_banner_until_ms: u64,
    pub hud_kind: HudKind,
    pub hud_value_pct: u8,
    pub hud_until_ms: u64,
    pub hud_fade: TimedTween,
    pub loading_active: bool,
    pub loading_phase_permille: u32,
    pub last_step_ms: u64,
    pub drag_velocity_x: i32,
    pub drag_velocity_y: i32,
}

impl MotionState {
    pub const fn new() -> Self {
        Self {
            springs: SpringPool::new(),
            transition_dir: 0,
            screen: TimedTween::completed(),
            tab: TimedTween::completed(),
            prev_tab_idx: 0,
            cur_tab_idx: 0,
            sheet: TimedTween::completed(),
            panel: TimedTween::completed(),
            lock: TimedTween::completed(),
            press: TimedTween::completed(),
            press_rect: (0, 0, 0, 0),
            media_art: TimedTween::completed(),
            shutter_flash: TimedTween::completed(),
            notif_arrival: TimedTween::completed(),
            notif_banner_until_ms: 0,
            hud_kind: HudKind::None,
            hud_value_pct: 0,
            hud_until_ms: 0,
            hud_fade: TimedTween::completed(),
            loading_active: false,
            loading_phase_permille: 0,
            last_step_ms: 0,
            drag_velocity_x: 0,
            drag_velocity_y: 0,
        }
    }

    /// Unified shared container transition (`dir = +1` push, `-1` pop).
    /// Animates scale `0.94 -> 1.0`, edge slide, fade (or `120 ms` fade under Reduce Motion), and child staggers.
    pub fn trigger_container_transition(&mut self, dir: i8, now_ms: u64, reduced_motion: bool) {
        self.transition_dir = if dir >= 0 { 1 } else { -1 };
        let start_scale = if dir >= 0 { 940 } else { 970 };
        let start_slide = if dir >= 0 { 1000 } else { -750 };

        self.springs.start_from(
            SPRING_TAG_SCREEN_SCALE,
            start_scale,
            1000,
            SpringParams::SCREEN,
            now_ms,
            0,
            false,
            true,
            (0, 0, 0, 0),
            reduced_motion,
        );
        self.springs.start_from(
            SPRING_TAG_SCREEN_SLIDE_X,
            start_slide,
            0,
            SpringParams::SCREEN,
            now_ms,
            0,
            false,
            true,
            (0, 0, 0, 0),
            reduced_motion,
        );
        self.springs.start_from(
            SPRING_TAG_SCREEN_SLIDE_Y,
            start_slide,
            0,
            SpringParams::SCREEN,
            now_ms,
            0,
            false,
            true,
            (0, 0, 0, 0),
            reduced_motion,
        );
        self.springs.start_from(
            SPRING_TAG_SCREEN_FADE,
            400,
            1000,
            SpringParams::SCREEN,
            now_ms,
            0,
            true,
            true,
            (0, 0, 0, 0),
            reduced_motion,
        );

        // Trigger up to 8 child staggered entrances (`24 ms` stagger intervals; 0 delay in Reduce Motion 120 ms fade)
        for child_idx in 0..8usize {
            let delay = if reduced_motion {
                0
            } else {
                (child_idx as u16) * STAGGER_STEP_MS
            };
            self.springs.start_from(
                SPRING_TAG_STAGGER_BASE + child_idx as u32,
                0,
                1000,
                SpringParams::SCREEN,
                now_ms,
                delay,
                true,
                true,
                (0, 0, 0, 0),
                reduced_motion,
            );
        }
    }

    pub fn on_screen_push(&mut self, now_ms: u64, reduced_motion: bool) {
        self.screen.trigger(now_ms, MOTION_SCREEN_MS, reduced_motion);
        self.press = TimedTween::completed();
        self.trigger_container_transition(1, now_ms, reduced_motion);
    }

    pub fn on_screen_pop(&mut self, now_ms: u64, reduced_motion: bool) {
        self.screen.trigger(now_ms, MOTION_SCREEN_MS, reduced_motion);
        self.press = TimedTween::completed();
        self.trigger_container_transition(-1, now_ms, reduced_motion);
    }

    /// Triggers subtle screen entrance transition (~220ms).
    pub fn on_screen_change(&mut self, now_ms: u64, reduced_motion: bool) {
        self.on_screen_push(now_ms, reduced_motion);
    }

    /// Snaps spatial container channels cleanly to resting state (e.g. during non-navigation instant state changes).
    pub fn snap_container_settled(&mut self, now_ms: u64) {
        self.transition_dir = 0;
        self.springs.start_from(SPRING_TAG_SCREEN_SCALE, 1000, 1000, SpringParams::SCREEN, now_ms, 0, false, true, (0, 0, 0, 0), true);
        self.springs.start_from(SPRING_TAG_SCREEN_SLIDE_X, 0, 0, SpringParams::SCREEN, now_ms, 0, false, true, (0, 0, 0, 0), true);
        self.springs.start_from(SPRING_TAG_SCREEN_SLIDE_Y, 0, 0, SpringParams::SCREEN, now_ms, 0, false, true, (0, 0, 0, 0), true);
        self.springs.start_from(SPRING_TAG_SCREEN_FADE, 1000, 1000, SpringParams::SCREEN, now_ms, 0, false, true, (0, 0, 0, 0), true);
    }

    /// Returns `(scale_permille, offset_x_px, offset_y_px, alpha_permille)` for shared container transition + live drag.
    #[inline]
    pub fn container_transform(&self) -> (u32, i32, i32, u32) {
        let scale = (self.springs.value_or(SPRING_TAG_SCREEN_SCALE, 1000)).clamp(900, 1050) as u32;
        let sx = (self.springs.value_or(SPRING_TAG_SCREEN_SLIDE_X, 0) * 36) / 1000;
        let sy = (self.springs.value_or(SPRING_TAG_SCREEN_SLIDE_Y, 0) * 18) / 1000;
        let dx = self.springs.value_or(SPRING_TAG_DRAG_X, 0) / 1000;
        let dy = self.springs.value_or(SPRING_TAG_DRAG_Y, 0) / 1000;
        let alpha = self.springs.value_or(SPRING_TAG_SCREEN_FADE, 1000).clamp(0, 1000) as u32;
        (scale, sx + dx, sy + dy, alpha)
    }

    /// Returns `(y_offset_px, alpha_permille)` for staggered entrance child `child_idx`.
    #[inline]
    pub fn stagger_child(&self, child_idx: usize) -> (i32, u32) {
        let idx = child_idx.min(7) as u32;
        let prog = self.springs.value_or(SPRING_TAG_STAGGER_BASE + idx, 1000).clamp(0, 1200);
        let y_off = ((1000 - prog.min(1000)) * 22) / 1000;
        let alpha = prog.clamp(250, 1000) as u32;
        (y_off, alpha)
    }

    /// Triggers animated tab switch (`prev -> next`, ~190ms).
    pub fn on_tab_switch(&mut self, prev: usize, next: usize, now_ms: u64, reduced_motion: bool) {
        self.prev_tab_idx = prev;
        self.cur_tab_idx = next;
        self.tab.trigger(now_ms, MOTION_TAB_MS, reduced_motion);
    }

    /// Triggers expanding bottom sheet / panel transition (~260ms).
    pub fn on_sheet_open(&mut self, now_ms: u64, reduced_motion: bool) {
        self.sheet.trigger(now_ms, MOTION_SHEET_MS, reduced_motion);
        self.springs.start_from(
            SPRING_TAG_DRAG_Y,
            180_000,
            0,
            SpringParams::SHEET,
            now_ms,
            0,
            false,
            true,
            (0, 0, 0, 0),
            reduced_motion,
        );
    }

    pub fn on_panel_expand(&mut self, now_ms: u64, reduced_motion: bool) {
        self.panel.trigger(now_ms, MOTION_SHEET_MS, reduced_motion);
    }

    pub fn on_lock_transition(&mut self, now_ms: u64, reduced_motion: bool) {
        self.lock.trigger(now_ms, MOTION_SCREEN_MS, reduced_motion);
        self.trigger_container_transition(-1, now_ms, reduced_motion);
    }

    /// Down micro-feedback: springs target scale -> `0.96` & brightness shift within button dirty rect.
    pub fn on_press(&mut self, rect: (usize, usize, usize, usize), now_ms: u64, reduced_motion: bool) {
        self.press_rect = rect;
        self.press.trigger(now_ms, MOTION_BUTTON_MS, reduced_motion);
        if !reduced_motion {
            self.springs.retarget(
                SPRING_TAG_PRESS_SCALE,
                960,
                1000,
                SpringParams::PRESS,
                now_ms,
                0,
                false,
                false,
                rect,
                false,
            );
            self.springs.retarget(
                SPRING_TAG_PRESS_GLOW,
                1000,
                0,
                SpringParams::PRESS,
                now_ms,
                0,
                false,
                false,
                rect,
                false,
            );
        }
    }

    /// Release micro-feedback: springs button scale smoothly back `0.96 -> 1.0`.
    pub fn on_press_release(&mut self, now_ms: u64, reduced_motion: bool) {
        if !reduced_motion && self.press_rect.2 > 0 {
            self.springs.retarget(
                SPRING_TAG_PRESS_SCALE,
                1000,
                960,
                SpringParams::PRESS,
                now_ms,
                0,
                false,
                false,
                self.press_rect,
                false,
            );
            self.springs.retarget(
                SPRING_TAG_PRESS_GLOW,
                0,
                1000,
                SpringParams::PRESS,
                now_ms,
                0,
                false,
                false,
                self.press_rect,
                false,
            );
        }
    }

    #[inline]
    pub fn press_scale_permille(&self) -> u32 {
        self.springs.value_or(SPRING_TAG_PRESS_SCALE, 1000).clamp(900, 1040) as u32
    }

    pub fn on_toggle_change(
        &mut self,
        toggle_id: u32,
        enabled: bool,
        now_ms: u64,
        dirty: (usize, usize, usize, usize),
        reduced_motion: bool,
    ) {
        let target = if enabled { 1000 } else { 0 };
        let initial = if enabled { 0 } else { 1000 };
        self.springs.retarget(
            SPRING_TAG_TOGGLE_BASE + toggle_id,
            target,
            initial,
            SpringParams::TOGGLE,
            now_ms,
            0,
            false,
            false,
            dirty,
            reduced_motion,
        );
    }

    #[inline]
    pub fn toggle_progress_permille(&self, toggle_id: u32, fallback_on: bool) -> i32 {
        self.springs.value_or(
            SPRING_TAG_TOGGLE_BASE + toggle_id,
            if fallback_on { 1000 } else { 0 },
        )
    }

    pub fn on_reticle_touch(
        &mut self,
        px: i32,
        py: i32,
        cur_x: i32,
        cur_y: i32,
        now_ms: u64,
        dirty: (usize, usize, usize, usize),
        reduced_motion: bool,
    ) {
        self.springs.retarget(
            SPRING_TAG_RETICLE_X,
            px * 1000,
            cur_x * 1000,
            SpringParams::RETICLE,
            now_ms,
            0,
            false,
            false,
            dirty,
            reduced_motion,
        );
        self.springs.retarget(
            SPRING_TAG_RETICLE_Y,
            py * 1000,
            cur_y * 1000,
            SpringParams::RETICLE,
            now_ms,
            0,
            false,
            false,
            dirty,
            reduced_motion,
        );
    }

    #[inline]
    pub fn reticle_pos_px(&self, default_x: i32, default_y: i32) -> (i32, i32) {
        (
            self.springs.value_or(SPRING_TAG_RETICLE_X, default_x * 1000) / 1000,
            self.springs.value_or(SPRING_TAG_RETICLE_Y, default_y * 1000) / 1000,
        )
    }

    /// 1:1 finger-follow drag displacement with captured velocity in milli-px/s.
    pub fn set_drag_follow(
        &mut self,
        offset_x_px: i32,
        offset_y_px: i32,
        vel_x_px_s: i32,
        vel_y_px_s: i32,
        now_ms: u64,
    ) {
        self.drag_velocity_x = vel_x_px_s;
        self.drag_velocity_y = vel_y_px_s;
        self.springs.set_drag_follow(SPRING_TAG_DRAG_X, offset_x_px * 1000, vel_x_px_s * 1000, now_ms, true, (0, 0, 0, 0));
        self.springs.set_drag_follow(SPRING_TAG_DRAG_Y, offset_y_px * 1000, vel_y_px_s * 1000, now_ms, true, (0, 0, 0, 0));
    }

    /// Releases touch drag so springs settle back smoothly carrying captured release velocity.
    pub fn release_drag_follow(&mut self, now_ms: u64, reduced_motion: bool) {
        self.springs.release_drag(SPRING_TAG_DRAG_X, 0, SpringParams::SHEET, now_ms, true, (0, 0, 0, 0), reduced_motion);
        self.springs.release_drag(SPRING_TAG_DRAG_Y, 0, SpringParams::SHEET, now_ms, true, (0, 0, 0, 0), reduced_motion);
    }

    pub fn on_media_track_change(&mut self, now_ms: u64, reduced_motion: bool) {
        self.media_art.trigger(now_ms, MOTION_SHEET_MS, reduced_motion);
    }

    pub fn on_camera_capture(&mut self, now_ms: u64, reduced_motion: bool) {
        self.shutter_flash.trigger(now_ms, 140, reduced_motion);
    }

    pub fn on_notification_arrived(&mut self, now_ms: u64, reduced_motion: bool) {
        self.notif_arrival.trigger(now_ms, MOTION_TOAST_MS, reduced_motion);
        self.notif_banner_until_ms = now_ms.saturating_add(2400);
    }

    pub fn trigger_hud(&mut self, kind: HudKind, value_pct: u8, now_ms: u64, reduced_motion: bool) {
        self.hud_kind = kind;
        self.hud_value_pct = value_pct.min(100);
        self.hud_until_ms = now_ms.saturating_add(MOTION_HUD_HOLD_MS);
        self.hud_fade.trigger(now_ms, MOTION_BUTTON_MS, reduced_motion);
    }

    pub fn set_loading(&mut self, active: bool) {
        if self.loading_active != active {
            self.loading_active = active;
            if !active {
                self.loading_phase_permille = 0;
            }
        }
    }

    /// True whenever any transition, spring slot, active HUD timer, or active loading indicator needs ticks.
    pub fn is_animating(&self, now_ms: u64) -> bool {
        self.screen.active
            || self.tab.active
            || self.sheet.active
            || self.panel.active
            || self.lock.active
            || self.press.active
            || self.media_art.active
            || self.shutter_flash.active
            || self.notif_arrival.active
            || self.hud_fade.active
            || self.springs.has_any_active()
            || (self.hud_kind != HudKind::None && now_ms <= self.hud_until_ms)
            || (self.notif_banner_until_ms > now_ms)
            || self.loading_active
    }

    /// Advances active animations and returns `(changed, needs_full_frame, opt_dirty_rect)`.
    /// Dirty region covering floating Brightness / Volume / Sound HUD pill across slide range.
    const HUD_DIRTY_RECT: (usize, usize, usize, usize) = (276, 112, 528, 100);

    #[inline]
    fn merge_opt_rect(
        a: Option<(usize, usize, usize, usize)>,
        b: (usize, usize, usize, usize),
    ) -> Option<(usize, usize, usize, usize)> {
        if b.2 == 0 || b.3 == 0 {
            return a;
        }
        Some(match a {
            None => b,
            Some(r) => {
                let x0 = r.0.min(b.0);
                let y0 = r.1.min(b.1);
                let x1 = r.0.saturating_add(r.2).max(b.0.saturating_add(b.2));
                let y1 = r.1.saturating_add(r.3).max(b.1.saturating_add(b.3));
                (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
            }
        })
    }

    /// Advances active animations at target display cadence (`60/90/120 Hz`), returning
    /// `(changed, full_frame_needed, merged_dirty_rect)` for fast partial scanout updates.
    pub fn step_with_dirty_at_hz(
        &mut self,
        now_ms: u64,
        reduced_motion: bool,
        active_audio_playing: bool,
        target_hz: u32,
    ) -> (bool, bool, Option<(usize, usize, usize, usize)>) {
        if reduced_motion {
            let had_full_tween = self.screen.active
                || self.tab.active
                || self.sheet.active
                || self.panel.active
                || self.lock.active
                || self.media_art.active
                || self.shutter_flash.active
                || self.notif_arrival.active;
            let had_press = self.press.active;
            let had_hud = self.hud_fade.active;
            let _ = self.screen.step(now_ms, true);
            let _ = self.tab.step(now_ms, true);
            let _ = self.sheet.step(now_ms, true);
            let _ = self.panel.step(now_ms, true);
            let _ = self.lock.step(now_ms, true);
            let _ = self.press.step(now_ms, true);
            let _ = self.media_art.step(now_ms, true);
            let _ = self.shutter_flash.step(now_ms, true);
            let _ = self.notif_arrival.step(now_ms, true);
            let _ = self.hud_fade.step(now_ms, true);
            let (sp_ch, sp_full, mut sp_dirty) = self.springs.step_all(now_ms, true);
            if had_press {
                sp_dirty = Self::merge_opt_rect(sp_dirty, self.press_rect);
            }
            let mut hud_expired = false;
            if self.hud_kind != HudKind::None && now_ms >= self.hud_until_ms {
                self.hud_kind = HudKind::None;
                hud_expired = true;
            }
            if had_hud || hud_expired {
                sp_dirty = Self::merge_opt_rect(sp_dirty, Self::HUD_DIRTY_RECT);
            }
            let mut notif_expired = false;
            if self.notif_banner_until_ms != 0 && now_ms >= self.notif_banner_until_ms {
                self.notif_banner_until_ms = 0;
                notif_expired = true;
            }
            let any = had_full_tween || had_press || had_hud || hud_expired || notif_expired || sp_ch;
            return (any, had_full_tween || sp_full || notif_expired, sp_dirty);
        }

        // Pace continuous frame redraws to the active display target (`~7ms` 120Hz / `~10ms` 90Hz / `~14ms` 60Hz)
        let min_step_ms: u64 = if target_hz >= 110 {
            7
        } else if target_hz >= 85 {
            10
        } else {
            14
        };
        if now_ms.saturating_sub(self.last_step_ms) < min_step_ms && self.is_animating(now_ms) {
            return (false, false, None);
        }
        self.last_step_ms = now_ms;

        let mut full = false;
        let mut tween_dirty = false;
        let press_was_active = self.press.active;
        let hud_was_active = self.hud_fade.active;

        let sc_ch = self.screen.step(now_ms, false);
        let tab_ch = self.tab.step(now_ms, false);
        let sh_ch = self.sheet.step(now_ms, false);
        let pn_ch = self.panel.step(now_ms, false);
        let lk_ch = self.lock.step(now_ms, false);
        let pr_ch = self.press.step(now_ms, false);
        let ma_ch = self.media_art.step(now_ms, false);
        let sf_ch = self.shutter_flash.step(now_ms, false);
        let na_ch = self.notif_arrival.step(now_ms, false);
        let hf_ch = self.hud_fade.step(now_ms, false);

        if sc_ch || tab_ch || sh_ch || pn_ch || lk_ch || ma_ch || sf_ch || na_ch {
            full = true;
        }
        if pr_ch || hf_ch || press_was_active || hud_was_active {
            tween_dirty = true;
        }

        let (sp_ch, sp_full, mut dirty_rect) = self.springs.step_all(now_ms, false);
        full |= sp_full;

        if pr_ch || press_was_active {
            dirty_rect = Self::merge_opt_rect(dirty_rect, self.press_rect);
        }

        let mut hud_expired = false;
        if self.hud_kind != HudKind::None && now_ms >= self.hud_until_ms {
            self.hud_kind = HudKind::None;
            hud_expired = true;
            tween_dirty = true;
        }
        if hf_ch || hud_was_active || hud_expired {
            dirty_rect = Self::merge_opt_rect(dirty_rect, Self::HUD_DIRTY_RECT);
        }
        if self.notif_banner_until_ms != 0 && now_ms >= self.notif_banner_until_ms {
            self.notif_banner_until_ms = 0;
            full = true;
        }

        if self.loading_active {
            self.loading_phase_permille = (self.loading_phase_permille + 55) % 1000;
            full = true;
        }

        if active_audio_playing && ((now_ms / 48) & 1 == 1 || full) {
            full = true;
        }

        let any = full || tween_dirty || sp_ch;
        (any, full, dirty_rect)
    }

    pub fn step_with_dirty(
        &mut self,
        now_ms: u64,
        reduced_motion: bool,
        active_audio_playing: bool,
    ) -> (bool, bool, Option<(usize, usize, usize, usize)>) {
        self.step_with_dirty_at_hz(now_ms, reduced_motion, active_audio_playing, 60)
    }

    /// Advances active animations cleanly (~60fps cadence). Returns true if a UI frame repaint is warranted.
    pub fn step(&mut self, now_ms: u64, reduced_motion: bool, active_audio_playing: bool) -> bool {
        let (any, _, _) = self.step_with_dirty(now_ms, reduced_motion, active_audio_playing);
        any
    }

    /// Returns a gentle vertical reveal offset during screen transitions.
    #[inline]
    pub fn screen_slide_y_px(&self) -> usize {
        let sp = self.springs.value_or(SPRING_TAG_SCREEN_SLIDE_Y, 0);
        if sp > 0 {
            return sp as usize / 1000;
        }
        if !self.screen.active {
            return 0;
        }
        lerp_usize(18, 0, self.screen.progress_permille)
    }

    /// Returns a sheet entrance offset while opening bottom sheets or menus.
    #[inline]
    pub fn sheet_reveal_px(&self, max_travel: usize) -> usize {
        if !self.sheet.active {
            return 0;
        }
        lerp_usize(max_travel, 0, self.sheet.progress_permille)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tween_progresses_smoothly_and_terminates_idle() {
        let mut m = MotionState::new();
        assert!(!m.is_animating(0));
        m.on_screen_change(100, false);
        assert!(m.is_animating(100));
        assert!(m.step(140, false, false));
        assert!(m.screen.progress_permille > 0 && m.screen.progress_permille < 1000);
        assert!(m.step(1200, false, false));
        assert!(!m.screen.active);
        assert!(!m.is_animating(1200));
    }

    #[test]
    fn reduced_motion_snaps_micro_and_fades_screen_120ms() {
        let mut m = MotionState::new();
        m.on_tab_switch(0, 2, 100, true);
        assert_eq!(m.tab.progress_permille, 1000);
        assert!(!m.is_animating(100));

        // Screen transition swaps spring for 120ms fade cleanly in same code path
        m.on_screen_change(200, true);
        assert_eq!(m.container_transform().0, 1000); // zero spatial scale jump
        assert_eq!(m.container_transform().3, 400);  // fade starts mid-alpha
        assert!(m.step(260, true, false));
        let alpha_mid = m.container_transform().3;
        assert!(alpha_mid > 400 && alpha_mid < 1000);
        assert!(m.step(330, true, false));
        assert_eq!(m.container_transform().3, 1000);
        assert!(!m.is_animating(330));
    }

    #[test]
    fn interruptible_retarget_preserves_continuity_no_jump() {
        let mut pool = SpringPool::new();
        pool.start_from(50, 0, 1000, SpringParams::DEFAULT, 100, 0, false, false, (0, 0, 40, 40), false);
        let _ = pool.step_all(164, false);
        let val_before = pool.value_or(50, 0);
        let vel_before = pool.velocity_of(50);
        assert!(val_before > 100 && val_before < 1000 && vel_before > 0);

        // Retarget mid-flight back to 0: value and velocity MUST remain continuous!
        pool.retarget(50, 0, 0, SpringParams::DEFAULT, 164, 0, false, false, (0, 0, 40, 40), false);
        assert_eq!(pool.value_or(50, -1), val_before);
        assert_eq!(pool.velocity_of(50), vel_before);
    }

    #[test]
    fn drag_velocity_carried_into_spring_release() {
        let mut m = MotionState::new();
        m.set_drag_follow(0, 120, 0, 900, 100);
        m.release_drag_follow(100, false);
        assert!(m.step(124, false, false));
        // Positive downward throw velocity temporarily carries y > 120 before snapping back toward 0!
        let (_, _, y_mid, _) = m.container_transform();
        assert!(y_mid >= 120, "Captured downward velocity should carry momentum forward: {}", y_mid);
        let _ = m.step(1200, false, false);
        assert_eq!(m.container_transform().2, 0);
    }
}
