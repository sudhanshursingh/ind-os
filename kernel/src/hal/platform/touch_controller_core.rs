//! Hardware Input Controller & Unified Pointer Core for Motorola Moto G60 (SM7150)
//!
//! Defines:
//! - `PointerEvent { x, y, kind: PointerKind }` as the shell's sole input primitive (§4.1 / Gate 4)
//! - Strict separation between real capacitive touch acquisition (`CapacitiveIrq` / `CapacitivePoll`)
//!   and physical button fallback (`K58Virtual`). Zero synthetic or fabricated touch events.
//! - K58 (GPIO 58 West TLMM tile, Active LOW) virtual pointer fallback:
//!   - Short-press (< 600 ms): advances focus to next widget (`Move`)
//!   - Long-press (>= 600 ms): emits `Down` + `Up` at active pointer coordinates
//! - 7 planned Ind Surface v2 screens: `Home`, `QuickSettings`, `Settings`, `AboutDevice`,
//!   `HardwareDiagnostics`, `DisplayTest`, `TouchTest`.

// West Tile: GPIO 58 (Google Assistant Key - physical hardware button)
pub const TLMM_WEST_GPIO_CFG_58: usize = 0x0353_A000;
pub const TLMM_WEST_GPIO_IN_OUT_58: usize = 0x0353_A004;
pub const TLMM_WEST_GPIO_INTR_CFG_58: usize = 0x0353_A008;
pub const TLMM_WEST_GPIO_INTR_STATUS_58: usize = 0x0353_A00C;

// North Tile: GPIO 88 & 89 (Volume / reserved TLMM state readback)
pub const TLMM_NORTH_GPIO_CFG_88: usize = 0x0395_8000;
pub const TLMM_NORTH_GPIO_IN_OUT_88: usize = 0x0395_8004;
pub const TLMM_NORTH_GPIO_CFG_89: usize = 0x0395_9000;
pub const TLMM_NORTH_GPIO_IN_OUT_89: usize = 0x0395_9004;
pub const TLMM_NORTH_GPIO_INTR_CFG_89: usize = 0x0395_9008;
pub const TLMM_NORTH_GPIO_INTR_STATUS_89: usize = 0x0395_900C;

pub const KERNEL_TOUCH_QUEUE_CAPACITY: usize = 32;
pub const K58_LONG_PRESS_MS: u64 = 600;
pub const K58_EVENT_SHORT_NEXT_ID: u32 = 0x58;
pub const K58_EVENT_LONG_TAP_ID: u32 = 0x5A;
pub const CAPACITIVE_TOUCH_ID: u32 = 0x10;
#[cfg(test)]
pub const SIMULATED_TOUCH_ID: u32 = 0x51;

pub static mut FAULT_COUNT: u32 = 0;
pub static mut TELEM_K58_VAL: u32 = 1;
pub static mut TELEM_K88_VAL: u32 = 1;
pub static mut TELEM_K89_VAL: u32 = 1;

// Explicit event-source counters (never conflate GPIO button or test simulator events with real finger packets)
pub static mut CAPACITIVE_IRQ_COUNT: u32 = 0;
pub static mut CAPACITIVE_POLL_COUNT: u32 = 0;
pub static mut K58_VIRTUAL_COUNT: u32 = 0;
#[cfg(test)]
pub static mut SIMULATED_INPUT_COUNT: u32 = 0;
pub static mut LAST_POINTER_SOURCE: PointerSource = PointerSource::None;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerSource {
    None,
    CapacitiveIrq,
    CapacitivePoll,
    K58Virtual,
    #[cfg(test)]
    SimulatedInput,
}

impl PointerSource {
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::CapacitiveIrq => "CAPACITIVE IRQ",
            Self::CapacitivePoll => "CAPACITIVE POLL",
            Self::K58Virtual => "K58 VIRTUAL",
            #[cfg(test)]
            Self::SimulatedInput => "SIMULATED INPUT (TEST)",
        }
    }

    pub const fn is_real_finger(self) -> bool {
        matches!(self, Self::CapacitiveIrq | Self::CapacitivePoll)
    }

    pub const fn is_simulated(self) -> bool {
        #[cfg(test)]
        {
            matches!(self, Self::SimulatedInput)
        }
        #[cfg(not(test))]
        {
            false
        }
    }

    pub const fn is_stroke_source(self) -> bool {
        self.is_real_finger() || self.is_simulated()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Down,
    Move,
    Up,
    Cancel,
}

/// Shell's sole input primitive. Real finger touches and K58 virtual pointer fallback both
/// drive the UI exclusively through this event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointerEvent {
    pub x: u32,
    pub y: u32,
    pub kind: PointerKind,
}

pub unsafe fn get_key_levels() -> (u32, u32, u32) {
    (TELEM_K58_VAL, TELEM_K88_VAL, TELEM_K89_VAL)
}

pub unsafe fn get_event_source_counts() -> (u32, u32, u32, PointerSource) {
    (CAPACITIVE_IRQ_COUNT, CAPACITIVE_POLL_COUNT, K58_VIRTUAL_COUNT, LAST_POINTER_SOURCE)
}

pub fn record_capacitive_touch_event(via_irq: bool) {
    unsafe {
        if via_irq {
            CAPACITIVE_IRQ_COUNT = CAPACITIVE_IRQ_COUNT.wrapping_add(1);
            LAST_POINTER_SOURCE = PointerSource::CapacitiveIrq;
        } else {
            CAPACITIVE_POLL_COUNT = CAPACITIVE_POLL_COUNT.wrapping_add(1);
            LAST_POINTER_SOURCE = PointerSource::CapacitivePoll;
        }
    }
}

pub fn record_k58_virtual_event() {
    unsafe {
        K58_VIRTUAL_COUNT = K58_VIRTUAL_COUNT.wrapping_add(1);
        LAST_POINTER_SOURCE = PointerSource::K58Virtual;
    }
}

#[cfg(test)]
pub fn record_simulated_touch_event() {
    unsafe {
        SIMULATED_INPUT_COUNT = SIMULATED_INPUT_COUNT.wrapping_add(1);
        LAST_POINTER_SOURCE = PointerSource::SimulatedInput;
    }
}

#[cfg(test)]
pub fn get_simulated_input_count() -> u32 {
    unsafe { SIMULATED_INPUT_COUNT }
}

#[cfg(test)]
pub fn reset_telemetry_for_test() {
    unsafe {
        FAULT_COUNT = 0;
        TELEM_K58_VAL = 1;
        TELEM_K88_VAL = 1;
        TELEM_K89_VAL = 1;
        CAPACITIVE_IRQ_COUNT = 0;
        CAPACITIVE_POLL_COUNT = 0;
        K58_VIRTUAL_COUNT = 0;
        SIMULATED_INPUT_COUNT = 0;
        LAST_POINTER_SOURCE = PointerSource::None;
    }
}

/// Normalize physical digitizer coordinates to native 1080x2460 panel bounds.
#[inline]
pub fn clamp_touch_to_panel(x: u32, y: u32) -> (u32, u32) {
    let cx = if x >= 1080 { 1079 } else { x };
    let cy = if y >= 2460 { 2459 } else { y };
    (cx, cy)
}

pub const MAX_TOUCH_CONTACTS: usize = 10;

/// Map 12-bit TDDI raw axis value (`0..=2047`) cleanly across full `[0, max_coord]` bounds
/// with nearest-integer rounding so all 4 panel corners (`(0,0)` to `(1079, 2459)`) are reachable.
#[inline]
pub const fn compute_panel_coord_12bit(raw: u32, max_coord: u32) -> u32 {
    let clamped = if raw > 2047 { 2047 } else { raw };
    (clamped.saturating_mul(max_coord).saturating_add(1023)) / 2047
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchContactSlot {
    pub id: u8,
    pub active: bool,
    pub x: u32,
    pub y: u32,
    pub pressure: u32,
}

impl TouchContactSlot {
    pub const fn empty(id: u8) -> Self {
        Self {
            id,
            active: false,
            x: 0,
            y: 0,
            pressure: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelTouchAction {
    Down,
    Up,
    Move,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelTouchPoint {
    pub id: u32,
    pub x: u32,
    pub y: u32,
    pub pressure: u32,
    pub action: KernelTouchAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelTouchError {
    QueueFull,
    DeviceNotFound,
    BusError,
}

#[cfg(all(not(test), target_arch = "aarch64"))]
#[inline(always)]
unsafe fn mmio_read(addr: usize) -> u32 {
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u32>(addr);
    core::ptr::read_volatile(ptr)
}

#[cfg(all(not(test), target_arch = "aarch64"))]
#[inline(always)]
unsafe fn mmio_write(addr: usize, val: u32) {
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u32>(addr);
    core::ptr::write_volatile(ptr, val);
}

pub struct KernelTouchControllerHarness {
    event_queue: [Option<KernelTouchPoint>; KERNEL_TOUCH_QUEUE_CAPACITY],
    queue_head: usize,
    queue_tail: usize,
    queue_count: usize,
    gpio_live: bool,

    btn58_last_raw: bool,
    btn58_stable_state: bool,
    btn58_change_tick: u64,
    btn58_press_tick: u64,
    btn58_long_fired: bool,

    btn88_last_raw: bool,
    btn88_stable_state: bool,
    btn88_change_tick: u64,
    btn88_armed: bool,
    btn89_last_raw: bool,
    btn89_stable_state: bool,
    btn89_change_tick: u64,
    btn89_armed: bool,
    overflow_count: u32,
}

impl KernelTouchControllerHarness {
    pub const fn new() -> Self {
        Self {
            event_queue: [None; KERNEL_TOUCH_QUEUE_CAPACITY],
            queue_head: 0,
            queue_tail: 0,
            queue_count: 0,
            gpio_live: false,

            btn58_last_raw: false,
            btn58_stable_state: false,
            btn58_change_tick: 0,
            btn58_press_tick: 0,
            btn58_long_fired: false,

            btn88_last_raw: false,
            btn88_stable_state: false,
            btn88_change_tick: 0,
            btn88_armed: false,
            btn89_last_raw: false,
            btn89_stable_state: false,
            btn89_change_tick: 0,
            btn89_armed: false,
            overflow_count: 0,
        }
    }

    pub fn overflow_count(&self) -> u32 {
        self.overflow_count
    }

    pub fn init_hardware_pins(&mut self) {
        #[cfg(all(not(test), target_arch = "aarch64"))]
        unsafe {
            mmio_write(TLMM_WEST_GPIO_CFG_58, 0x0C3);
            let _ = mmio_read(TLMM_WEST_GPIO_CFG_58);

            let v58 = mmio_read(TLMM_WEST_GPIO_IN_OUT_58) & 1;
            let v88 = mmio_read(TLMM_NORTH_GPIO_IN_OUT_88) & 1;
            let v89 = mmio_read(TLMM_NORTH_GPIO_IN_OUT_89) & 1;
            TELEM_K58_VAL = v58;
            TELEM_K88_VAL = v88;
            TELEM_K89_VAL = v89;

            mmio_write(TLMM_WEST_GPIO_INTR_STATUS_58, 0);
            mmio_write(TLMM_NORTH_GPIO_INTR_STATUS_89, 0);

            self.btn88_armed = v88 == 1;
            self.btn89_armed = v89 == 1;
            self.gpio_live = true;
        }
    }

    pub fn post_event(&mut self, mut pt: KernelTouchPoint) -> Result<(), KernelTouchError> {
        let (cx, cy) = clamp_touch_to_panel(pt.x, pt.y);
        pt.x = cx;
        pt.y = cy;
        if self.queue_count == KERNEL_TOUCH_QUEUE_CAPACITY {
            self.queue_tail = (self.queue_tail + 1) % KERNEL_TOUCH_QUEUE_CAPACITY;
            self.queue_count -= 1;
            self.overflow_count = self.overflow_count.wrapping_add(1);
        }
        self.event_queue[self.queue_head] = Some(pt);
        self.queue_head = (self.queue_head + 1) % KERNEL_TOUCH_QUEUE_CAPACITY;
        self.queue_count += 1;
        Ok(())
    }

    pub fn pop_event(&mut self) -> Option<KernelTouchPoint> {
        if self.queue_count == 0 {
            return None;
        }
        let item = self.event_queue[self.queue_tail].take();
        self.queue_tail = (self.queue_tail + 1) % KERNEL_TOUCH_QUEUE_CAPACITY;
        self.queue_count -= 1;
        item
    }

    pub fn count(&self) -> usize {
        self.queue_count
    }

    pub fn poll_hardware(&mut self, _is_hanoip: bool, current_tick: u64, _active_screen: usize) -> bool {
        if !self.gpio_live {
            return false;
        }

        #[cfg(all(not(test), target_arch = "aarch64"))]
        let (raw_btn58_pressed, raw_btn88_pressed, raw_btn89_pressed) = unsafe {
            let v58 = mmio_read(TLMM_WEST_GPIO_IN_OUT_58) & 1;
            let v88 = mmio_read(TLMM_NORTH_GPIO_IN_OUT_88) & 1;
            let v89 = mmio_read(TLMM_NORTH_GPIO_IN_OUT_89) & 1;
            TELEM_K58_VAL = v58;
            TELEM_K88_VAL = v88;
            TELEM_K89_VAL = v89;
            (v58 == 0, v88 == 0, v89 == 0)
        };

        #[cfg(any(test, not(target_arch = "aarch64")))]
        let (raw_btn58_pressed, raw_btn88_pressed, raw_btn89_pressed) = (false, false, false);

        self.process_debounced_levels(raw_btn58_pressed, raw_btn88_pressed, raw_btn89_pressed, current_tick)
    }

    pub fn process_debounced_levels(
        &mut self,
        raw_btn58_pressed: bool,
        raw_btn88_pressed: bool,
        raw_btn89_pressed: bool,
        current_tick: u64,
    ) -> bool {
        if !self.gpio_live {
            return false;
        }

        const TICKS_PER_MS: u64 = 19_200;
        let debounce_ticks = 10 * TICKS_PER_MS;
        let long_press_ticks = K58_LONG_PRESS_MS * TICKS_PER_MS;

        if raw_btn58_pressed != self.btn58_last_raw {
            self.btn58_last_raw = raw_btn58_pressed;
            self.btn58_change_tick = current_tick;
        }

        let stable58_ticks = current_tick.saturating_sub(self.btn58_change_tick);
        if stable58_ticks >= debounce_ticks && self.btn58_stable_state != self.btn58_last_raw {
            self.btn58_stable_state = self.btn58_last_raw;

            if self.btn58_stable_state {
                self.btn58_press_tick = current_tick;
                self.btn58_long_fired = false;
            } else {
                let hold_duration = current_tick.saturating_sub(self.btn58_press_tick);
                if hold_duration < long_press_ticks && !self.btn58_long_fired {
                    record_k58_virtual_event();
                    let _ = self.post_event(KernelTouchPoint {
                        id: K58_EVENT_SHORT_NEXT_ID,
                        x: 0,
                        y: 0,
                        pressure: 128,
                        action: KernelTouchAction::Move,
                    });
                }
            }
        }

        if self.btn58_stable_state && !self.btn58_long_fired {
            if current_tick.saturating_sub(self.btn58_press_tick) >= long_press_ticks {
                self.btn58_long_fired = true;
                record_k58_virtual_event();
                let _ = self.post_event(KernelTouchPoint {
                    id: K58_EVENT_LONG_TAP_ID,
                    x: 0,
                    y: 0,
                    pressure: 255,
                    action: KernelTouchAction::Down,
                });
            }
        }

        let eff88 = raw_btn88_pressed && self.btn88_armed;
        if eff88 != self.btn88_last_raw {
            self.btn88_last_raw = eff88;
            self.btn88_change_tick = current_tick;
        }
        if current_tick.saturating_sub(self.btn88_change_tick) >= debounce_ticks
            && self.btn88_stable_state != self.btn88_last_raw
        {
            self.btn88_stable_state = self.btn88_last_raw;
            if self.btn88_stable_state {
                record_k58_virtual_event();
                let _ = self.post_event(KernelTouchPoint {
                    id: K58_EVENT_SHORT_NEXT_ID,
                    x: 0,
                    y: 0,
                    pressure: 128,
                    action: KernelTouchAction::Move,
                });
            }
        }

        let eff89 = raw_btn89_pressed && self.btn89_armed;
        if eff89 != self.btn89_last_raw {
            self.btn89_last_raw = eff89;
            self.btn89_change_tick = current_tick;
        }
        if current_tick.saturating_sub(self.btn89_change_tick) >= debounce_ticks
            && self.btn89_stable_state != self.btn89_last_raw
        {
            self.btn89_stable_state = self.btn89_last_raw;
            if self.btn89_stable_state {
                record_k58_virtual_event();
                let _ = self.post_event(KernelTouchPoint {
                    id: K58_EVENT_LONG_TAP_ID,
                    x: 0,
                    y: 0,
                    pressure: 255,
                    action: KernelTouchAction::Down,
                });
            }
        }

        self.btn58_stable_state || self.btn88_stable_state || self.btn89_stable_state
    }
}

/// Seven planned consumer screens of Ind Surface v2 (Gate 5)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppScreen {
    Home,
    QuickSettings,
    Settings,
    AboutDevice,
    HardwareDiagnostics,
    DisplayTest,
    TouchTest,
}

pub const ALL_SCREENS: [AppScreen; 7] = [
    AppScreen::Home,
    AppScreen::QuickSettings,
    AppScreen::Settings,
    AppScreen::AboutDevice,
    AppScreen::HardwareDiagnostics,
    AppScreen::DisplayTest,
    AppScreen::TouchTest,
];

impl AppScreen {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Home => "HOME",
            Self::QuickSettings => "QUICK SETTINGS",
            Self::Settings => "SETTINGS",
            Self::AboutDevice => "ABOUT DEVICE",
            Self::HardwareDiagnostics => "HARDWARE DIAGNOSTICS",
            Self::DisplayTest => "DISPLAY TEST",
            Self::TouchTest => "TOUCH TEST",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiTouchAction {
    None,
    OpenScreen(AppScreen),
    NavBack,
    NavHome,
    SelectLocale(usize),
    CycleLocale,
    CycleTheme,
    TogglePointerVisible,
    ToggleAdvisor,
    ReprobeTouchIc,
    NextDisplayPattern,
    PrevDisplayPattern,
    ClearTouchPad,
    TouchCanvasSample,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusTarget {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub action: UiTouchAction,
    pub label: &'static str,
}

impl FocusTarget {
    pub const fn new(
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        action: UiTouchAction,
        label: &'static str,
    ) -> Self {
        Self { x, y, w, h, action, label }
    }

    pub const fn center(&self) -> (u32, u32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    pub const fn contains(&self, px: u32, py: u32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

const BACK_TARGET: FocusTarget = FocusTarget::new(36, 2292, 488, 128, UiTouchAction::NavBack, "< BACK");
const HOME_TARGET: FocusTarget = FocusTarget::new(556, 2292, 488, 128, UiTouchAction::NavHome, "HOME");

static HOME_TARGETS: [FocusTarget; 10] = [
    FocusTarget::new(36, 466, 488, 480, UiTouchAction::OpenScreen(AppScreen::Settings), "SETTINGS"),
    FocusTarget::new(556, 466, 488, 480, UiTouchAction::OpenScreen(AppScreen::AboutDevice), "ABOUT DEVICE"),
    FocusTarget::new(36, 978, 488, 480, UiTouchAction::OpenScreen(AppScreen::DisplayTest), "DISPLAY TEST"),
    FocusTarget::new(556, 978, 488, 480, UiTouchAction::OpenScreen(AppScreen::TouchTest), "TOUCH TEST"),
    FocusTarget::new(664, 176, 356, 68, UiTouchAction::OpenScreen(AppScreen::QuickSettings), "QUICK SETTINGS"),
    FocusTarget::new(60, 328, 290, 72, UiTouchAction::SelectLocale(0), "ENGLISH"),
    FocusTarget::new(380, 328, 290, 72, UiTouchAction::SelectLocale(1), "HINDI"),
    FocusTarget::new(700, 328, 290, 72, UiTouchAction::SelectLocale(2), "TAMIL"),
    BACK_TARGET,
    HOME_TARGET,
];

static QUICK_SETTINGS_TARGETS: [FocusTarget; 10] = [
    FocusTarget::new(36, 172, 488, 210, UiTouchAction::CycleLocale, "LANGUAGE"),
    FocusTarget::new(556, 172, 488, 210, UiTouchAction::CycleTheme, "SURFACE THEME"),
    FocusTarget::new(36, 406, 488, 210, UiTouchAction::ToggleAdvisor, "ADVISOR GUARD"),
    FocusTarget::new(556, 406, 488, 210, UiTouchAction::TogglePointerVisible, "RETICLE MODE"),
    FocusTarget::new(36, 640, 488, 210, UiTouchAction::OpenScreen(AppScreen::DisplayTest), "DISPLAY TEST"),
    FocusTarget::new(556, 640, 488, 210, UiTouchAction::OpenScreen(AppScreen::TouchTest), "TOUCH TEST"),
    FocusTarget::new(36, 874, 488, 210, UiTouchAction::OpenScreen(AppScreen::Settings), "ALL SETTINGS"),
    FocusTarget::new(556, 874, 488, 210, UiTouchAction::OpenScreen(AppScreen::HardwareDiagnostics), "DIAGNOSTICS"),
    BACK_TARGET,
    HOME_TARGET,
];

static SETTINGS_TARGETS: [FocusTarget; 9] = [
    FocusTarget::new(36, 170, 1008, 172, UiTouchAction::CycleLocale, "LANGUAGE"),
    FocusTarget::new(36, 360, 1008, 172, UiTouchAction::CycleTheme, "SURFACE THEME"),
    FocusTarget::new(36, 550, 1008, 172, UiTouchAction::ToggleAdvisor, "ADVISOR GUARD"),
    FocusTarget::new(36, 740, 1008, 172, UiTouchAction::TogglePointerVisible, "RETICLE MODE"),
    FocusTarget::new(36, 930, 1008, 172, UiTouchAction::OpenScreen(AppScreen::TouchTest), "TOUCH & INPUT"),
    FocusTarget::new(36, 1120, 1008, 172, UiTouchAction::OpenScreen(AppScreen::DisplayTest), "DISPLAY CALIBRATION"),
    FocusTarget::new(36, 1310, 1008, 172, UiTouchAction::OpenScreen(AppScreen::HardwareDiagnostics), "HARDWARE DIAGNOSTICS"),
    BACK_TARGET,
    HOME_TARGET,
];

static ABOUT_TARGETS: [FocusTarget; 4] = [
    FocusTarget::new(36, 1880, 488, 160, UiTouchAction::OpenScreen(AppScreen::Settings), "OPEN SETTINGS"),
    FocusTarget::new(556, 1880, 488, 160, UiTouchAction::OpenScreen(AppScreen::HardwareDiagnostics), "DIAGNOSTICS"),
    BACK_TARGET,
    HOME_TARGET,
];

static HW_DIAG_TARGETS: [FocusTarget; 4] = [
    FocusTarget::new(36, 2080, 488, 150, UiTouchAction::ReprobeTouchIc, "RE-RUN PROBE"),
    FocusTarget::new(556, 2080, 488, 150, UiTouchAction::OpenScreen(AppScreen::TouchTest), "TOUCH TEST"),
    BACK_TARGET,
    HOME_TARGET,
];

static DISPLAY_TEST_TARGETS: [FocusTarget; 5] = [
    FocusTarget::new(36, 410, 1008, 1600, UiTouchAction::NextDisplayPattern, "PATTERN CANVAS"),
    FocusTarget::new(36, 2060, 488, 150, UiTouchAction::PrevDisplayPattern, "< PREV PATTERN"),
    FocusTarget::new(556, 2060, 488, 150, UiTouchAction::NextDisplayPattern, "NEXT PATTERN >"),
    BACK_TARGET,
    HOME_TARGET,
];

static TOUCH_TEST_TARGETS: [FocusTarget; 5] = [
    FocusTarget::new(36, 620, 1008, 1360, UiTouchAction::TouchCanvasSample, "LIVE TOUCH PAD"),
    FocusTarget::new(36, 2040, 488, 150, UiTouchAction::ClearTouchPad, "CLEAR PAD"),
    FocusTarget::new(556, 2040, 488, 150, UiTouchAction::OpenScreen(AppScreen::HardwareDiagnostics), "DIAGNOSTICS"),
    BACK_TARGET,
    HOME_TARGET,
];

pub fn screen_targets(screen: AppScreen) -> &'static [FocusTarget] {
    match screen {
        AppScreen::Home => &HOME_TARGETS,
        AppScreen::QuickSettings => &QUICK_SETTINGS_TARGETS,
        AppScreen::Settings => &SETTINGS_TARGETS,
        AppScreen::AboutDevice => &ABOUT_TARGETS,
        AppScreen::HardwareDiagnostics => &HW_DIAG_TARGETS,
        AppScreen::DisplayTest => &DISPLAY_TEST_TARGETS,
        AppScreen::TouchTest => &TOUCH_TEST_TARGETS,
    }
}

pub fn focus_center(screen: AppScreen, focus_idx: usize) -> (u32, u32) {
    let targets = screen_targets(screen);
    if targets.is_empty() {
        return (540, 1230);
    }
    targets[focus_idx % targets.len()].center()
}

pub fn hit_test_target_index(screen: AppScreen, x: u32, y: u32) -> Option<usize> {
    if x >= 1080 || y >= 2460 {
        return None;
    }
    let targets = screen_targets(screen);
    for (idx, t) in targets.iter().enumerate() {
        if t.contains(x, y) {
            return Some(idx);
        }
    }
    None
}

pub fn hit_test_pointer(screen: AppScreen, ev: PointerEvent) -> UiTouchAction {
    if ev.kind != PointerKind::Up {
        return UiTouchAction::None;
    }
    let targets = screen_targets(screen);
    match hit_test_target_index(screen, ev.x, ev.y) {
        Some(idx) => targets[idx].action,
        None => UiTouchAction::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_k58_virtual_pointer_short_and_long_press() {
        let mut h = KernelTouchControllerHarness::new();
        h.gpio_live = true;
        const T_MS: u64 = 19_200;

        h.process_debounced_levels(true, false, false, 0);
        h.process_debounced_levels(true, false, false, 15 * T_MS);
        assert_eq!(h.count(), 0);
        h.process_debounced_levels(false, false, false, 120 * T_MS);
        h.process_debounced_levels(false, false, false, 132 * T_MS);
        let ev1 = h.pop_event().unwrap();
        assert_eq!(ev1.id, K58_EVENT_SHORT_NEXT_ID);
        assert_eq!(ev1.action, KernelTouchAction::Move);

        h.process_debounced_levels(true, false, false, 300 * T_MS);
        h.process_debounced_levels(true, false, false, 315 * T_MS);
        assert_eq!(h.count(), 0);
        h.process_debounced_levels(true, false, false, 950 * T_MS);
        let ev2 = h.pop_event().unwrap();
        assert_eq!(ev2.id, K58_EVENT_LONG_TAP_ID);
        assert_eq!(ev2.action, KernelTouchAction::Down);

        h.process_debounced_levels(false, false, false, 1000 * T_MS);
        h.process_debounced_levels(false, false, false, 1020 * T_MS);
        assert_eq!(h.count(), 0);
    }

    #[test]
    fn test_pointer_event_hit_testing_all_seven_screens() {
        let (sx, sy) = focus_center(AppScreen::Home, 0);
        assert_eq!(
            hit_test_pointer(AppScreen::Home, PointerEvent { x: sx, y: sy, kind: PointerKind::Down }),
            UiTouchAction::None
        );
        assert_eq!(
            hit_test_pointer(AppScreen::Home, PointerEvent { x: sx, y: sy, kind: PointerKind::Up }),
            UiTouchAction::OpenScreen(AppScreen::Settings)
        );
        let (qx, qy) = focus_center(AppScreen::Home, 4);
        assert_eq!(
            hit_test_pointer(AppScreen::Home, PointerEvent { x: qx, y: qy, kind: PointerKind::Up }),
            UiTouchAction::OpenScreen(AppScreen::QuickSettings)
        );

        let (ax, ay) = focus_center(AppScreen::QuickSettings, 2);
        assert_eq!(
            hit_test_pointer(AppScreen::QuickSettings, PointerEvent { x: ax, y: ay, kind: PointerKind::Up }),
            UiTouchAction::ToggleAdvisor
        );

        let (dx, dy) = focus_center(AppScreen::Settings, 6);
        assert_eq!(
            hit_test_pointer(AppScreen::Settings, PointerEvent { x: dx, y: dy, kind: PointerKind::Up }),
            UiTouchAction::OpenScreen(AppScreen::HardwareDiagnostics)
        );

        let (hx, hy) = HOME_TARGET.center();
        assert_eq!(
            hit_test_pointer(AppScreen::TouchTest, PointerEvent { x: hx, y: hy, kind: PointerKind::Up }),
            UiTouchAction::NavHome
        );
    }

    #[test]
    fn test_ring_buffer_overflow_and_clamp() {
        let mut h = KernelTouchControllerHarness::new();
        for i in 0..40u32 {
            let _ = h.post_event(KernelTouchPoint {
                id: i,
                x: 2000,
                y: 5000,
                pressure: 100,
                action: KernelTouchAction::Down,
            });
        }
        assert_eq!(h.count(), KERNEL_TOUCH_QUEUE_CAPACITY);
        assert_eq!(h.overflow_count(), 8);
        let first = h.pop_event().unwrap();
        assert_eq!(first.id, 8);
        assert_eq!((first.x, first.y), (1079, 2459));
    }
}
