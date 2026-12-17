//! Leveled Logging Framework, Non-Blocking Diagnostic Ring & Boot-Stage Routing for IndK
//! Implements SP-05 and M0-D requirements:
//! - Always-available bounded non-blocking diagnostic ring (`DiagRing`, zero heap)
//! - Deferred non-blocking USB CDC-ACM staging FIFO (`UsbDeferredRing`, zero UI stall)
//! - Explicit overflow counters & contention-safe `try_lock` (never blocks ISR/panic paths)
//! - Pluggable sinks (`console`, `ramoops`, persistent UFS snapshot)

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Trace = 0,
    Debug = 1,
    Info = 2,
    Warn = 3,
    Error = 4,
}

impl LogLevel {
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO ",
            Self::Warn => "WARN ",
            Self::Error => "ERROR",
        }
    }
}

/// Diagnostic sink readiness bitmask tracking active routing channels across boot stages.
pub const DIAG_ROUTE_RING: u32 = 1 << 0;
pub const DIAG_ROUTE_EARLY_CONSOLE: u32 = 1 << 1;
pub const DIAG_ROUTE_RAMOOPS: u32 = 1 << 2;
pub const DIAG_ROUTE_PERSIST_FS: u32 = 1 << 3;
pub const DIAG_ROUTE_USB_DEFERRED: u32 = 1 << 4;

pub const DIAG_RING_CAPACITY: usize = 8192;
pub const USB_DEFERRED_CAPACITY: usize = 4096;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DiagStatsSnapshot {
    pub total_records: u64,
    pub total_bytes: u64,
    pub dropped_records: u64,
    pub dropped_bytes: u64,
    pub contention_drops: u64,
    pub usb_dropped_bytes: u64,
    pub ring_used: usize,
    pub usb_pending: usize,
    pub active_routes: u32,
}

/// Fixed-capacity FIFO byte ring with wraparound and explicit overflow tracking (`no_std`, zero heap).
pub struct ByteRing<const N: usize> {
    buf: [u8; N],
    head: usize,
    len: usize,
    pub total_bytes: u64,
    pub total_records: u64,
    pub dropped_bytes: u64,
    pub dropped_records: u64,
}

impl<const N: usize> ByteRing<N> {
    pub const fn new() -> Self {
        Self {
            buf: [0; N],
            head: 0,
            len: 0,
            total_bytes: 0,
            total_records: 0,
            dropped_bytes: 0,
            dropped_records: 0,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }

    /// Pushes a raw byte slice cleanly, overwriting oldest bytes on overflow and updating counters.
    pub fn push_bytes(&mut self, bytes: &[u8]) {
        if bytes.is_empty() || N == 0 {
            return;
        }
        let mut record_overflowed = false;
        let mut src = bytes;
        if src.len() > N {
            let skip = src.len() - N;
            self.dropped_bytes = self.dropped_bytes.saturating_add(skip as u64);
            self.total_bytes = self.total_bytes.saturating_add(skip as u64);
            src = &src[skip..];
            record_overflowed = true;
        }
        for &b in src {
            if self.len == N {
                self.head = (self.head + 1) % N;
                self.len -= 1;
                self.dropped_bytes = self.dropped_bytes.saturating_add(1);
                record_overflowed = true;
            }
            let tail = (self.head + self.len) % N;
            self.buf[tail] = b;
            self.len += 1;
            self.total_bytes = self.total_bytes.saturating_add(1);
        }
        self.total_records = self.total_records.saturating_add(1);
        if record_overflowed {
            self.dropped_records = self.dropped_records.saturating_add(1);
        }
    }

    /// Reads currently buffered bytes in chronological order into `out` without removing them.
    pub fn copy_snapshot(&self, out: &mut [u8]) -> usize {
        let take = self.len.min(out.len());
        let skip = self.len.saturating_sub(take);
        for i in 0..take {
            out[i] = self.buf[(self.head + skip + i) % N];
        }
        take
    }

    /// Consumes up to `out.len()` bytes from the oldest end of the ring.
    pub fn pop_chunk(&mut self, out: &mut [u8]) -> usize {
        let take = self.len.min(out.len());
        for i in 0..take {
            out[i] = self.buf[(self.head + i) % N];
        }
        self.head = (self.head + take) % N;
        self.len -= take;
        take
    }
}

struct LineFmtBuf<const CAP: usize> {
    buf: [u8; CAP],
    len: usize,
}

impl<const CAP: usize> LineFmtBuf<CAP> {
    const fn new() -> Self {
        Self {
            buf: [0; CAP],
            len: 0,
        }
    }

    fn push_bytes(&mut self, b: &[u8]) {
        let room = CAP.saturating_sub(self.len);
        let take = b.len().min(room);
        self.buf[self.len..self.len + take].copy_from_slice(&b[..take]);
        self.len += take;
    }

    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl<const CAP: usize> core::fmt::Write for LineFmtBuf<CAP> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.push_bytes(s.as_bytes());
        Ok(())
    }
}

/// Non-blocking `AtomicBool`-guarded wrapper (never spins waiting on contended producers or USB).
struct TryLockRing<const N: usize> {
    busy: AtomicBool,
    inner: core::cell::UnsafeCell<ByteRing<N>>,
}

// SAFETY: Access to `inner` is serialized exclusively by atomic CAS acquisition of `busy`.
unsafe impl<const N: usize> Sync for TryLockRing<N> {}

impl<const N: usize> TryLockRing<N> {
    const fn new() -> Self {
        Self {
            busy: AtomicBool::new(false),
            inner: core::cell::UnsafeCell::new(ByteRing::new()),
        }
    }

    #[inline]
    fn with_try<R>(&self, f: impl FnOnce(&mut ByteRing<N>) -> R) -> Option<R> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return None;
        }
        // SAFETY: `busy` CAS succeeded, granting exclusive mutable access until Release below.
        let res = f(unsafe { &mut *self.inner.get() });
        self.busy.store(false, Ordering::Release);
        Some(res)
    }

    /// Bounded read/pop helper (used only by explicit drain/snapshot paths outside ISRs).
    #[inline]
    fn with_bounded<R>(&self, max_spins: usize, f: impl FnOnce(&mut ByteRing<N>) -> R) -> Option<R> {
        let mut spins = 0usize;
        while self
            .busy
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spins += 1;
            if spins >= max_spins.max(1) {
                return None;
            }
            core::hint::spin_loop();
        }
        // SAFETY: `busy` CAS succeeded cleanly.
        let res = f(unsafe { &mut *self.inner.get() });
        self.busy.store(false, Ordering::Release);
        Some(res)
    }
}

static DIAG_RING: TryLockRing<DIAG_RING_CAPACITY> = TryLockRing::new();
static USB_DEFERRED_RING: TryLockRing<USB_DEFERRED_CAPACITY> = TryLockRing::new();
static DIAG_CONTENTION_DROPS: AtomicU64 = AtomicU64::new(0);
static DIAG_ROUTE_MASK: AtomicU32 = AtomicU32::new(DIAG_ROUTE_RING | DIAG_ROUTE_USB_DEFERRED);

static CURRENT_LOG_LEVEL: AtomicU8 = AtomicU8::new(LogLevel::Debug as u8);
static RAMOOPS_STAGE_HOOK: AtomicUsize = AtomicUsize::new(0);
static IN_RAMOOPS_HOOK: AtomicBool = AtomicBool::new(false);

/// Registers an optional persistent ramoops sink `fn(&str, &str)` without coupling standalone bins.
pub fn register_ramoops_sink(sink: fn(&str, &str)) {
    RAMOOPS_STAGE_HOOK.store(sink as usize, Ordering::Release);
    DIAG_ROUTE_MASK.fetch_or(DIAG_ROUTE_RAMOOPS, Ordering::Release);
}

/// Marks early console or persistent FS routes active/inactive in diagnostic routing telemetry.
pub fn set_route_active(route_bit: u32, active: bool) {
    if active {
        DIAG_ROUTE_MASK.fetch_or(route_bit, Ordering::Release);
    } else {
        DIAG_ROUTE_MASK.fetch_and(!route_bit, Ordering::Release);
    }
}

/// Set the runtime maximum log level
#[allow(dead_code)]
pub fn set_log_level(level: LogLevel) {
    CURRENT_LOG_LEVEL.store(level as u8, Ordering::Relaxed);
}

/// Retrieve the active runtime log level
#[allow(dead_code)]
pub fn get_log_level() -> LogLevel {
    match CURRENT_LOG_LEVEL.load(Ordering::Relaxed) {
        0 => LogLevel::Trace,
        1 => LogLevel::Debug,
        2 => LogLevel::Info,
        3 => LogLevel::Warn,
        _ => LogLevel::Error,
    }
}

fn push_nonblocking_line(line: &[u8]) {
    if DIAG_RING.with_try(|r| r.push_bytes(line)).is_none() {
        DIAG_CONTENTION_DROPS.fetch_add(1, Ordering::Relaxed);
    }
    let _ = USB_DEFERRED_RING.with_try(|r| r.push_bytes(line));
}

fn forward_ramoops_hook(tag: &str, msg: &str) {
    let raw = RAMOOPS_STAGE_HOOK.load(Ordering::Acquire);
    if raw == 0 || IN_RAMOOPS_HOOK.swap(true, Ordering::Acquire) {
        return;
    }
    // SAFETY: `register_ramoops_sink` stores only valid `fn(&str, &str)` function pointers.
    let f: fn(&str, &str) = unsafe { core::mem::transmute(raw) };
    f(tag, msg);
    IN_RAMOOPS_HOOK.store(false, Ordering::Release);
}

/// Drains deferred USB diagnostic bytes non-blockingly for CDC-ACM Bulk IN TX (`poll()`).
pub fn drain_usb_deferred(out: &mut [u8]) -> usize {
    USB_DEFERRED_RING
        .with_try(|r| r.pop_chunk(out))
        .unwrap_or(0)
}

/// Enqueues raw text into the deferred USB TX ring without touching DWC3 MMIO or spinning.
pub fn push_usb_deferred(bytes: &[u8]) {
    let _ = USB_DEFERRED_RING.with_try(|r| r.push_bytes(bytes));
}

/// Copies the chronological tail of the kernel diagnostic ring into `out`.
pub fn copy_diag_ring(out: &mut [u8]) -> usize {
    DIAG_RING
        .with_bounded(64, |r| r.copy_snapshot(out))
        .unwrap_or(0)
}

/// Returns a bounded diagnostic statistics snapshot including overflow and drop counters.
pub fn diag_stats() -> DiagStatsSnapshot {
    let (total_records, total_bytes, dropped_records, dropped_bytes, ring_used) = DIAG_RING
        .with_bounded(64, |r| {
            (
                r.total_records,
                r.total_bytes,
                r.dropped_records,
                r.dropped_bytes,
                r.len(),
            )
        })
        .unwrap_or((0, 0, 0, 0, 0));
    let (usb_dropped_bytes, usb_pending) = USB_DEFERRED_RING
        .with_bounded(64, |r| (r.dropped_bytes, r.len()))
        .unwrap_or((0, 0));

    DiagStatsSnapshot {
        total_records,
        total_bytes,
        dropped_records,
        dropped_bytes,
        contention_drops: DIAG_CONTENTION_DROPS.load(Ordering::Relaxed),
        usb_dropped_bytes,
        ring_used,
        usb_pending,
        active_routes: DIAG_ROUTE_MASK.load(Ordering::Acquire),
    }
}

/// Emit a boot-stage transition marker per Bible §8.7 standard
pub fn emit_stage(stage_id: &str, description: &str) {
    let mut line = LineFmtBuf::<256>::new();
    let _ = core::fmt::write(&mut line, format_args!("[STAGE:{}] {}\n", stage_id, description));
    push_nonblocking_line(line.as_bytes());
    #[cfg(not(test))]
    crate::println!("[STAGE:{}] {}", stage_id, description);
    forward_ramoops_hook(stage_id, description);
}

/// Records an urgent panic line into the non-blocking diagnostic ring and deferred USB buffer.
pub fn emit_panic_line(tag: &str, msg: &str) {
    let mut line = LineFmtBuf::<256>::new();
    let _ = core::fmt::write(&mut line, format_args!("[PANIC:{}] {}\n", tag, msg));
    push_nonblocking_line(line.as_bytes());
}

/// Dispatcher for leveled logging (non-blocking ring + ramoops sink + early console)
#[doc(hidden)]
pub fn _log(level: LogLevel, module: &str, args: core::fmt::Arguments) {
    if (level as u8) >= CURRENT_LOG_LEVEL.load(Ordering::Relaxed) {
        let mut line = LineFmtBuf::<256>::new();
        let _ = core::fmt::write(
            &mut line,
            format_args!("[{}] {}: {}\n", level.tag(), module, args),
        );
        push_nonblocking_line(line.as_bytes());

        #[cfg(not(test))]
        crate::print!("[{}] {}: {}\n", level.tag(), module, args);

        let mut body = LineFmtBuf::<224>::new();
        let _ = core::fmt::write(&mut body, format_args!("{}: {}", module, args));
        let body_str = core::str::from_utf8(body.as_bytes()).unwrap_or("");
        forward_ramoops_hook(level.tag(), body_str);
    }
}

/// Emit a boot stage transition marker
#[macro_export]
macro_rules! stage_marker {
    ($id:expr, $desc:expr) => {
        $crate::logger::emit_stage($id, $desc);
    };
}

/// Log a message at TRACE level
#[macro_export]
macro_rules! log_trace {
    ($module:expr, $($arg:tt)*) => {
        $crate::logger::_log($crate::logger::LogLevel::Trace, $module, format_args!($($arg)*));
    };
}

/// Log a message at DEBUG level
#[macro_export]
macro_rules! log_debug {
    ($module:expr, $($arg:tt)*) => {
        $crate::logger::_log($crate::logger::LogLevel::Debug, $module, format_args!($($arg)*));
    };
}

/// Log a message at INFO level
#[macro_export]
macro_rules! log_info {
    ($module:expr, $($arg:tt)*) => {
        $crate::logger::_log($crate::logger::LogLevel::Info, $module, format_args!($($arg)*));
    };
}

/// Log a message at WARN level
#[macro_export]
macro_rules! log_warn {
    ($module:expr, $($arg:tt)*) => {
        $crate::logger::_log($crate::logger::LogLevel::Warn, $module, format_args!($($arg)*));
    };
}

/// Log a message at ERROR level
#[macro_export]
macro_rules! log_error {
    ($module:expr, $($arg:tt)*) => {
        $crate::logger::_log($crate::logger::LogLevel::Error, $module, format_args!($($arg)*));
    };
}
