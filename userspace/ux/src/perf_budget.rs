//! Performance Budget Enforcement & Zero-Heap Render Gate (SP-67, REQ-PERF Series, INV-COMP-002)
//!
//! Standards:
//! - Bible §8.14.3 (SP-67), §9.4 (`REQ-PERF-101..105`), §9.9.3 (`REQ-PERF-401..415`), §16.3–16.4
//! - INV-PERF-001: Compositor frame-time budget (<= 16.6ms / 16,600us at p95)
//! - INV-PERF-002: App cold-start latency within class deadline (<= 250ms default baseline)
//! - INV-PERF-003: Per-app resident memory within class/G4 quota (<= 16MB standard baseline)
//! - INV-COMP-002: Zero-heap allocation render fast-path enforcement
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero `unsafe` code in userspace

use crate::app_framework::SandboxedApp;
use crate::compositor::CompositorEngine;

/// 60 FPS compositor budget in microseconds (16.6ms, `REQ-PERF-104`).
pub const MAX_FRAME_TIME_US: u32 = 16_600;
/// 120 Hz physical shell target in microseconds (`REQ-PERF-415`).
pub const TARGET_120HZ_FRAME_TIME_US: u32 = 8_333;
/// Default standard app cold-start deadline in milliseconds (`REQ-PERF-102`).
pub const MAX_COLD_START_MS: u32 = 250;
/// Standard 16 MB app resident memory baseline in KiB (`REQ-PERF-105` / `DEFAULT_APP_MEMORY_BUDGET_KB`).
pub const MAX_APP_MEMORY_KB: usize = 16_384;
/// Maximum bounded frame-time sample capacity for zero-heap percentile computation.
pub const MAX_FRAME_SAMPLES: usize = 64;
/// Maximum allowed regression over established baseline without accepted rationale (Bible §16.3).
pub const MAX_REGRESSION_PERCENT: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerfBudgetError {
    FrameTimeExceeded,
    ColdStartDeadlineMissed,
    MemoryBudgetExceeded,
    HeapAllocationInRenderPath,
    RegressionGateFailed,
    InsufficientSamples,
}

/// App-class performance budget tiers defined in Bible §9.4 & §9.9.3 (`REQ-PERF-401..415`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppBudgetProfile {
    StandardApp,
    FilesApp,     // REQ-PERF-414: <= 200ms, <= 20MB, <= 32ms frame
    NotesApp,     // REQ-PERF-413: <= 150ms, <= 16MB, <= 16ms frame
    SettingsApp,  // Core settings control surface
    WhyExplorer,  // Core audit viewer
    TerminalApp,  // Core CLI environment
    SystemShell,  // REQ-PERF-415: <= 100ms, <= 32MB, <= 8.33ms (120Hz)
}

impl AppBudgetProfile {
    pub const fn max_cold_start_ms(self) -> u32 {
        match self {
            Self::StandardApp => MAX_COLD_START_MS,
            Self::FilesApp | Self::SettingsApp | Self::WhyExplorer => 200,
            Self::NotesApp | Self::TerminalApp => 150,
            Self::SystemShell => 100,
        }
    }

    pub const fn max_memory_kb(self) -> usize {
        match self {
            Self::StandardApp | Self::NotesApp | Self::SettingsApp | Self::WhyExplorer | Self::TerminalApp => {
                16_384 // 16 MB
            }
            Self::FilesApp => 20_480,    // 20 MB (REQ-PERF-414)
            Self::SystemShell => 32_768, // 32 MB (REQ-PERF-415)
        }
    }

    pub const fn max_frame_time_us(self) -> u32 {
        match self {
            Self::SystemShell => TARGET_120HZ_FRAME_TIME_US,
            Self::NotesApp => 16_000,
            Self::FilesApp => 32_000,
            Self::StandardApp | Self::SettingsApp | Self::WhyExplorer | Self::TerminalApp => {
                MAX_FRAME_TIME_US
            }
        }
    }
}

/// Statistical summary required by Bible §16.4 (`mean, p50, p95, p99, N`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetricStats {
    pub count: usize,
    pub min: u32,
    pub mean: u32,
    pub p50: u32,
    pub p95: u32,
    pub p99: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerfBudgetRecord {
    pub p95_frame_time_us: u32,
    pub cold_start_ms: u32,
    pub app_memory_kb: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaselineTargets {
    pub p95_frame_time_us: u32,
    pub cold_start_ms: u32,
    pub app_memory_kb: usize,
}

/// Computes `mean`, `p50`, `p95`, `p99`, `min`, `max`, `N` on up to `MAX_FRAME_SAMPLES` samples
/// using zero heap allocation (`Rule N-01`, Bible §16.4).
pub fn compute_percentile_stats(samples: &[u32]) -> Result<MetricStats, PerfBudgetError> {
    if samples.is_empty() {
        return Err(PerfBudgetError::InsufficientSamples);
    }

    let n = if samples.len() > MAX_FRAME_SAMPLES {
        MAX_FRAME_SAMPLES
    } else {
        samples.len()
    };

    let mut sorted = [0u32; MAX_FRAME_SAMPLES];
    let mut sum: u64 = 0;
    let mut i = 0;
    while i < n {
        sorted[i] = samples[i];
        sum += samples[i] as u64;
        i += 1;
    }

    // Insertion sort over bounded slice [0..n]
    let mut j = 1;
    while j < n {
        let key = sorted[j];
        let mut k = j;
        while k > 0 && sorted[k - 1] > key {
            sorted[k] = sorted[k - 1];
            k -= 1;
        }
        sorted[k] = key;
        j += 1;
    }

    let p50_idx = (n * 50 + 99) / 100 - 1;
    let p95_idx = ((n * 95 + 99) / 100 - 1).min(n - 1);
    let p99_idx = ((n * 99 + 99) / 100 - 1).min(n - 1);

    Ok(MetricStats {
        count: n,
        min: sorted[0],
        mean: (sum / n as u64) as u32,
        p50: sorted[p50_idx],
        p95: sorted[p95_idx],
        p99: sorted[p99_idx],
        max: sorted[n - 1],
    })
}

pub struct PerfBudgetAuditor {
    records: [Option<PerfBudgetRecord>; 8],
    count: usize,
    frame_samples: [u32; MAX_FRAME_SAMPLES],
    frame_sample_cursor: usize,
    frame_sample_count: usize,
    dropped_frames: u32,
    heap_violations: u32,
}

impl PerfBudgetAuditor {
    pub const fn new() -> Self {
        Self {
            records: [None; 8],
            count: 0,
            frame_samples: [0u32; MAX_FRAME_SAMPLES],
            frame_sample_cursor: 0,
            frame_sample_count: 0,
            dropped_frames: 0,
            heap_violations: 0,
        }
    }

    pub fn audit_frame_time(&self, frame_time_us: u32) -> Result<(), PerfBudgetError> {
        if frame_time_us > MAX_FRAME_TIME_US {
            return Err(PerfBudgetError::FrameTimeExceeded);
        }
        Ok(())
    }

    pub fn audit_cold_start(&self, cold_start_ms: u32) -> Result<(), PerfBudgetError> {
        if cold_start_ms > MAX_COLD_START_MS {
            return Err(PerfBudgetError::ColdStartDeadlineMissed);
        }
        Ok(())
    }

    pub fn audit_memory_allocation(&self, memory_kb: usize) -> Result<(), PerfBudgetError> {
        if memory_kb > MAX_APP_MEMORY_KB {
            return Err(PerfBudgetError::MemoryBudgetExceeded);
        }
        Ok(())
    }

    /// Audits an SP-63 `SandboxedApp` and launch latency against its `AppBudgetProfile` (`REQ-PERF-4xx`).
    pub fn audit_sandbox_app(
        &self,
        app: &SandboxedApp,
        profile: AppBudgetProfile,
        cold_start_ms: u32,
    ) -> Result<(), PerfBudgetError> {
        if cold_start_ms > profile.max_cold_start_ms() {
            return Err(PerfBudgetError::ColdStartDeadlineMissed);
        }
        if app.memory_budget_kb > profile.max_memory_kb() {
            return Err(PerfBudgetError::MemoryBudgetExceeded);
        }
        Ok(())
    }

    /// Drives `CompositorEngine::render_vsync()` while strictly enforcing the zero-heap render
    /// fast-path invariant (`INV-COMP-002`) and capturing frame-time telemetry.
    pub fn record_compositor_frame(
        &mut self,
        compositor: &mut CompositorEngine,
        render_elapsed_us: u32,
        heap_allocations_in_frame: u32,
    ) -> Result<usize, PerfBudgetError> {
        if heap_allocations_in_frame > 0 {
            self.heap_violations += 1;
            return Err(PerfBudgetError::HeapAllocationInRenderPath);
        }

        let damaged = compositor.render_vsync();
        if render_elapsed_us > MAX_FRAME_TIME_US {
            self.dropped_frames += 1;
        }

        self.frame_samples[self.frame_sample_cursor] = render_elapsed_us;
        self.frame_sample_cursor = (self.frame_sample_cursor + 1) % MAX_FRAME_SAMPLES;
        if self.frame_sample_count < MAX_FRAME_SAMPLES {
            self.frame_sample_count += 1;
        }

        Ok(damaged)
    }

    /// Computes statistical frame metrics (`mean, p50, p95, p99, N`) and enforces
    /// `p95 <= MAX_FRAME_TIME_US` (`INV-PERF-001`, Bible §16.4).
    pub fn evaluate_frame_budget(&self) -> Result<MetricStats, PerfBudgetError> {
        let stats = compute_percentile_stats(&self.frame_samples[..self.frame_sample_count])?;
        if stats.p95 > MAX_FRAME_TIME_US {
            return Err(PerfBudgetError::FrameTimeExceeded);
        }
        Ok(stats)
    }

    /// Enforces both absolute ceilings AND the Bible §16.3 **5% CI regression gate**.
    /// Metrics regressing > 5% over `baseline` fail unless `has_accepted_rationale == true`.
    pub fn check_regression_gate(
        &self,
        baseline: &BaselineTargets,
        current: &PerfBudgetRecord,
        has_accepted_rationale: bool,
    ) -> Result<(), PerfBudgetError> {
        self.audit_frame_time(current.p95_frame_time_us)?;
        self.audit_cold_start(current.cold_start_ms)?;
        self.audit_memory_allocation(current.app_memory_kb)?;

        if self.heap_violations > 0 {
            return Err(PerfBudgetError::HeapAllocationInRenderPath);
        }

        let frame_cap = (baseline.p95_frame_time_us as u64 * (100 + MAX_REGRESSION_PERCENT as u64)) / 100;
        let launch_cap = (baseline.cold_start_ms as u64 * (100 + MAX_REGRESSION_PERCENT as u64)) / 100;
        let mem_cap = (baseline.app_memory_kb * (100 + MAX_REGRESSION_PERCENT as usize)) / 100;

        let regressed = (current.p95_frame_time_us as u64) > frame_cap
            || (current.cold_start_ms as u64) > launch_cap
            || current.app_memory_kb > mem_cap;

        if regressed && !has_accepted_rationale {
            return Err(PerfBudgetError::RegressionGateFailed);
        }
        Ok(())
    }

    pub fn record_benchmark(
        &mut self,
        p95_frame_time_us: u32,
        cold_start_ms: u32,
        app_memory_kb: usize,
    ) -> Result<(), PerfBudgetError> {
        self.audit_frame_time(p95_frame_time_us)?;
        self.audit_cold_start(cold_start_ms)?;
        self.audit_memory_allocation(app_memory_kb)?;

        for slot in self.records.iter_mut() {
            if slot.is_none() {
                *slot = Some(PerfBudgetRecord {
                    p95_frame_time_us,
                    cold_start_ms,
                    app_memory_kb,
                });
                self.count += 1;
                return Ok(());
            }
        }
        Ok(())
    }

    pub fn benchmark_count(&self) -> usize {
        self.count
    }

    pub fn frame_sample_count(&self) -> usize {
        self.frame_sample_count
    }

    pub fn dropped_frames(&self) -> u32 {
        self.dropped_frames
    }

    pub fn heap_violations(&self) -> u32 {
        self.heap_violations
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_framework::{AppFrameworkEngine, AppManifest};
    use crate::compositor::{CAP_DISPLAY_RENDER, Rect};

    #[test]
    fn test_inv_perf_001_compositor_frame_percentiles_and_zero_heap_fast_path() {
        let mut auditor = PerfBudgetAuditor::new();
        let mut comp = CompositorEngine::new();
        let win_id = comp
            .create_surface(CAP_DISPLAY_RENDER, 100, Rect::new(0, 0, 1080, 2400), false)
            .unwrap();

        // Any heap allocation on render path violates INV-COMP-002 immediately
        assert_eq!(
            auditor.record_compositor_frame(&mut comp, 6_000, 1),
            Err(PerfBudgetError::HeapAllocationInRenderPath)
        );
        assert_eq!(auditor.heap_violations(), 1);

        // Feed 20 zero-heap frames: 19 frames in [6_000..=11_400] us, 1 spike at 17_200 us
        for i in 0..19u32 {
            comp.post_damage(win_id, Rect::new(0, i * 10, 100, 10)).unwrap();
            let elapsed = 6_000 + i * 300;
            let damaged = auditor.record_compositor_frame(&mut comp, elapsed, 0).unwrap();
            assert_eq!(damaged, 1);
        }
        // Single transient spike > 16,600us yields 1 dropped frame, while p95 stays well below budget
        auditor.record_compositor_frame(&mut comp, 17_200, 0).unwrap();
        assert_eq!(auditor.dropped_frames(), 1);
        assert_eq!(auditor.frame_sample_count(), 20);

        let stats = auditor.evaluate_frame_budget().expect("p95 should pass");
        assert_eq!(stats.count, 20);
        assert_eq!(stats.min, 6_000);
        assert_eq!(stats.max, 17_200);
        assert!(stats.p50 <= stats.p95 && stats.p95 <= MAX_FRAME_TIME_US);
        assert_eq!(stats.p95, 11_400);
        assert_eq!(stats.p99, 17_200);

        // Push sustained slow frames so p95 breaches 16,600 us -> evaluate_frame_budget must fail
        let mut failing = PerfBudgetAuditor::new();
        for _ in 0..20 {
            failing.record_compositor_frame(&mut comp, 17_000, 0).unwrap();
        }
        assert_eq!(
            failing.evaluate_frame_budget(),
            Err(PerfBudgetError::FrameTimeExceeded)
        );
    }

    #[test]
    fn test_inv_perf_002_003_sandbox_app_class_budgets() {
        let auditor = PerfBudgetAuditor::new();
        let mut framework = AppFrameworkEngine::new();

        let notes_manifest = AppManifest {
            app_id: "org.indos.notes",
            display_name: "Notes",
            declared_caps: 0x03,
            justification: "Local encrypted notepad",
        };
        let pid = framework.spawn_app(&notes_manifest, 0x03).unwrap();
        let sandbox = framework.find_app(pid).unwrap();

        // Notes budget: <= 150ms cold start, <= 16MB RAM (REQ-PERF-413)
        assert!(auditor.audit_sandbox_app(sandbox, AppBudgetProfile::NotesApp, 145).is_ok());
        assert_eq!(
            auditor.audit_sandbox_app(sandbox, AppBudgetProfile::NotesApp, 151),
            Err(PerfBudgetError::ColdStartDeadlineMissed)
        );

        // Excessive resident RAM beyond profile limit triggers MemoryBudgetExceeded
        let mut oversized = *sandbox;
        oversized.memory_budget_kb = 16_385;
        assert_eq!(
            auditor.audit_sandbox_app(&oversized, AppBudgetProfile::NotesApp, 100),
            Err(PerfBudgetError::MemoryBudgetExceeded)
        );

        // FilesApp allows up to 20 MB (`REQ-PERF-414`), SystemShell allows up to 32 MB (`REQ-PERF-415`)
        assert!(auditor.audit_sandbox_app(&oversized, AppBudgetProfile::FilesApp, 180).is_ok());
        assert_eq!(
            auditor.audit_sandbox_app(&oversized, AppBudgetProfile::SystemShell, 105),
            Err(PerfBudgetError::ColdStartDeadlineMissed)
        );
    }

    #[test]
    fn test_ci_five_percent_regression_gate() {
        let auditor = PerfBudgetAuditor::new();
        let baseline = BaselineTargets {
            p95_frame_time_us: 10_000, // 10.0 ms
            cold_start_ms: 100,        // 100 ms
            app_memory_kb: 10_000,     // 10 MB
        };

        // Within +5% tolerance passes without override
        let within_5pct = PerfBudgetRecord {
            p95_frame_time_us: 10_500,
            cold_start_ms: 105,
            app_memory_kb: 10_500,
        };
        assert!(auditor.check_regression_gate(&baseline, &within_5pct, false).is_ok());

        // Exceeds +5% over baseline (106ms vs 100ms) -> rejected without rationale
        let regressed_launch = PerfBudgetRecord {
            p95_frame_time_us: 10_200,
            cold_start_ms: 106,
            app_memory_kb: 10_200,
        };
        assert_eq!(
            auditor.check_regression_gate(&baseline, &regressed_launch, false),
            Err(PerfBudgetError::RegressionGateFailed)
        );
        // Accepted rationale permits bounded architectural tradeoff (still under 250ms hard ceiling)
        assert!(auditor.check_regression_gate(&baseline, &regressed_launch, true).is_ok());

        // Hard ceilings (e.g. > 16.6ms) CANNOT be bypassed even with accepted rationale
        let hard_breach = PerfBudgetRecord {
            p95_frame_time_us: 16_601,
            cold_start_ms: 100,
            app_memory_kb: 10_000,
        };
        assert_eq!(
            auditor.check_regression_gate(&baseline, &hard_breach, true),
            Err(PerfBudgetError::FrameTimeExceeded)
        );
    }
}
