//! Hardware Input Controller Core for Motorola Moto G60 (Qualcomm SM7150)
//!
//! Provides debounced physical button handling for:
//! - Google Assistant Key: GPIO 58 (West TLMM tile, Active LOW)
//!   - Single Click: Navigate Next Card
//!   - Double Click: Navigate Previous Card
//!   - Long Press: Reset / Primary Action
//! - Volume Up Key: GPIO 89 (North TLMM tile, Active LOW)
//! - Volume Down Key: GPIO 88 (North TLMM tile, Active LOW)

// West Tile: GPIO 58 (Google Assistant Key - physical hardware button)
pub const TLMM_WEST_GPIO_CFG_58: usize = 0x0353_A000;
pub const TLMM_WEST_GPIO_IN_OUT_58: usize = 0x0353_A004;
pub const TLMM_WEST_GPIO_INTR_CFG_58: usize = 0x0353_A008;
pub const TLMM_WEST_GPIO_INTR_STATUS_58: usize = 0x0353_A00C;

// North Tile: GPIO 88 & 89 (Volume Keys)
pub const TLMM_NORTH_GPIO_CFG_88: usize = 0x0395_8000;
pub const TLMM_NORTH_GPIO_IN_OUT_88: usize = 0x0395_8004;
pub const TLMM_NORTH_GPIO_CFG_89: usize = 0x0395_9000;
pub const TLMM_NORTH_GPIO_IN_OUT_89: usize = 0x0395_9004;
pub const TLMM_NORTH_GPIO_INTR_CFG_89: usize = 0x0395_9008;
pub const TLMM_NORTH_GPIO_INTR_STATUS_89: usize = 0x0395_900C;

pub const KERNEL_HANOIP_GENI_I2C1_BASE: usize = 0x0880_0000;
pub const KERNEL_TOUCH_I2C_SLAVE_ADDR: u16 = 0x38;
pub const KERNEL_TOUCH_QUEUE_CAPACITY: usize = 32;

pub static mut FAULT_COUNT: u32 = 0;
pub static mut TELEM_TOUCH_COUNT: u32 = 0;
pub static mut TELEM_K58_VAL: u32 = 1;

pub unsafe fn get_telemetry() -> (u32, u32) {
    (TELEM_K58_VAL, TELEM_TOUCH_COUNT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelTouchAction {
    Down,
    Up,
    Move,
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

#[inline(always)]
unsafe fn mmio_read(addr: usize) -> u32 {
    let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u32>(addr);
    core::ptr::read_volatile(ptr)
}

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
    btn58_release_tick: u64,
    btn58_pending_single: bool,
    btn58_long_fired: bool,

    btn89_last_raw: bool,
    btn89_change_tick: u64,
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
            btn58_release_tick: 0,
            btn58_pending_single: false,
            btn58_long_fired: false,

            btn89_last_raw: false,
            btn89_change_tick: 0,
        }
    }

    pub fn map_bus(&mut self, _base: usize, _addr: u16) -> Result<(), KernelTouchError> {
        Ok(())
    }

    /// Configure physical button GPIO pins on Qualcomm SM7150 TLMM
    pub fn init_hardware_pins(&mut self) {
        #[cfg(target_arch = "aarch64")]
        unsafe {
            // GPIO 58: Google Assistant Key on West tile
            // Func 0 (GPIO), Input (OE=0), 8mA drive (DRV=3), Internal Pull-Up (PULL=3)
            let cfg58 = (0u32 << 9) | (3u32 << 6) | 3u32;
            mmio_write(TLMM_WEST_GPIO_CFG_58, cfg58);
            // Edge detection: Active-LOW falling edge
            let intr_cfg = (3u32 << 5) | (2u32 << 2) | (1u32 << 1) | 1u32;
            mmio_write(TLMM_WEST_GPIO_INTR_CFG_58, intr_cfg);
            mmio_write(TLMM_WEST_GPIO_INTR_STATUS_58, 1);

            // GPIO 88 & 89: Volume Keys on North tile
            let cfg_vol = (0u32 << 9) | (3u32 << 6) | 3u32;
            mmio_write(TLMM_NORTH_GPIO_CFG_88, cfg_vol);
            mmio_write(TLMM_NORTH_GPIO_CFG_89, cfg_vol);
            mmio_write(TLMM_NORTH_GPIO_INTR_CFG_89, intr_cfg);
            mmio_write(TLMM_NORTH_GPIO_INTR_STATUS_89, 1);

            let k58_init = mmio_read(TLMM_WEST_GPIO_IN_OUT_58) & 1;
            TELEM_K58_VAL = k58_init;
        }

        self.gpio_live = true;
    }

    pub fn post_event(&mut self, pt: KernelTouchPoint) -> Result<(), KernelTouchError> {
        if self.queue_count >= KERNEL_TOUCH_QUEUE_CAPACITY {
            return Err(KernelTouchError::QueueFull);
        }
        self.event_queue[self.queue_tail] = Some(pt);
        self.queue_tail = (self.queue_tail + 1) % KERNEL_TOUCH_QUEUE_CAPACITY;
        self.queue_count += 1;
        Ok(())
    }

    pub fn pop_event(&mut self) -> Option<KernelTouchPoint> {
        if self.queue_count == 0 {
            return None;
        }
        let pt = self.event_queue[self.queue_head].take();
        self.queue_head = (self.queue_head + 1) % KERNEL_TOUCH_QUEUE_CAPACITY;
        self.queue_count -= 1;
        pt
    }

    pub fn is_touch_down(&self) -> bool {
        self.btn58_stable_state
    }

    pub fn count(&self) -> usize {
        self.queue_count
    }

    /// Polls physical buttons and queues events based on clicks / double-clicks / long-presses.
    pub fn poll_hardware(&mut self, _is_hanoip: bool, current_tick: u64, _current_card: usize) -> bool {
        #[cfg(target_arch = "aarch64")]
        let (raw_btn58_pressed, raw_btn89_pressed) = unsafe {
            let io58 = mmio_read(TLMM_WEST_GPIO_IN_OUT_58) & 1;
            TELEM_K58_VAL = io58;
            let io89 = mmio_read(TLMM_NORTH_GPIO_IN_OUT_89) & 1;

            let irq58 = mmio_read(TLMM_WEST_GPIO_INTR_STATUS_58) & 1;
            if irq58 != 0 {
                mmio_write(TLMM_WEST_GPIO_INTR_STATUS_58, 1);
            }
            let irq89 = mmio_read(TLMM_NORTH_GPIO_INTR_STATUS_89) & 1;
            if irq89 != 0 {
                mmio_write(TLMM_NORTH_GPIO_INTR_STATUS_89, 1);
            }

            (io58 == 0, io89 == 0)
        };

        #[cfg(not(target_arch = "aarch64"))]
        let (raw_btn58_pressed, raw_btn89_pressed) = (false, false);

        if !self.gpio_live {
            return false;
        }

        const TICKS_PER_MS: u64 = 19_200;
        let debounce_ticks = 8 * TICKS_PER_MS;
        let double_click_window = 280 * TICKS_PER_MS;
        let long_press_ticks = 450 * TICKS_PER_MS;

        // 1. Google Assistant Key (GPIO 58) Debouncing
        if raw_btn58_pressed != self.btn58_last_raw {
            self.btn58_last_raw = raw_btn58_pressed;
            self.btn58_change_tick = current_tick;
        }

        let stable58_ticks = current_tick.saturating_sub(self.btn58_change_tick);
        if stable58_ticks >= debounce_ticks && self.btn58_stable_state != self.btn58_last_raw {
            self.btn58_stable_state = self.btn58_last_raw;

            if self.btn58_stable_state {
                // Button Pressed
                self.btn58_press_tick = current_tick;
                self.btn58_long_fired = false;

                if self.btn58_pending_single {
                    // Double Click detected!
                    self.btn58_pending_single = false;
                    unsafe { TELEM_TOUCH_COUNT = TELEM_TOUCH_COUNT.wrapping_add(1); }
                    let _ = self.post_event(KernelTouchPoint {
                        id: 0x59, // Double Click tag (Prev Card)
                        x: 540,
                        y: 1200,
                        pressure: 128,
                        action: KernelTouchAction::Down,
                    });
                }
            } else {
                // Button Released
                self.btn58_release_tick = current_tick;
                let hold_duration = current_tick.saturating_sub(self.btn58_press_tick);
                if hold_duration < long_press_ticks && !self.btn58_long_fired {
                    self.btn58_pending_single = true;
                }
            }
        }

        // Check for Single Click timeout expiration
        if self.btn58_pending_single && !self.btn58_stable_state {
            if current_tick.saturating_sub(self.btn58_release_tick) >= double_click_window {
                self.btn58_pending_single = false;
                unsafe { TELEM_TOUCH_COUNT = TELEM_TOUCH_COUNT.wrapping_add(1); }
                let _ = self.post_event(KernelTouchPoint {
                    id: 0x58, // Single Click tag (Next Card)
                    x: 540,
                    y: 1200,
                    pressure: 128,
                    action: KernelTouchAction::Down,
                });
            }
        }

        // Check for Long Press hold
        if self.btn58_stable_state && !self.btn58_long_fired {
            if current_tick.saturating_sub(self.btn58_press_tick) >= long_press_ticks {
                self.btn58_long_fired = true;
                self.btn58_pending_single = false;
                unsafe { TELEM_TOUCH_COUNT = TELEM_TOUCH_COUNT.wrapping_add(1); }
                let _ = self.post_event(KernelTouchPoint {
                    id: 0x5A, // Long Press tag (Action)
                    x: 540,
                    y: 1200,
                    pressure: 255,
                    action: KernelTouchAction::Down,
                });
            }
        }

        // 2. Volume Up Button (GPIO 89)
        if raw_btn89_pressed != self.btn89_last_raw {
            self.btn89_last_raw = raw_btn89_pressed;
            self.btn89_change_tick = current_tick;
        }
        if current_tick.saturating_sub(self.btn89_change_tick) >= debounce_ticks && raw_btn89_pressed {
            let _ = self.post_event(KernelTouchPoint {
                id: 0x89,
                x: 540,
                y: 600,
                pressure: 128,
                action: KernelTouchAction::Down,
            });
        }

        self.btn58_stable_state
    }
}
