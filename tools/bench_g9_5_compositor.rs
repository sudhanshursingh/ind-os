//! Phase 9.5 Host Compositor Pixel-Fill Benchmark (`SP-110` / `SP-113`)
//!
//! Compiles and times the production `hanoip_display::render_screen_frame` renderer
//! on a genuine `1080x2460` 32-bit ARGB framebuffer (`N = 50` iterations).
//! Host CPU timing only — NOT physical Moto G60 hardware performance.

#[path = "../kernel/src/ui/mod.rs"]
mod ui;
#[path = "../kernel/src/hal/platform/geni_spi.rs"]
mod geni_spi;
#[path = "../kernel/src/hal/platform/touch_controller_core.rs"]
mod touch_controller_core;
#[path = "../kernel/src/hal/platform/ilitek_tddi.rs"]
mod ilitek_tddi;
#[path = "../kernel/src/hal/platform/hanoip_display.rs"]
mod hanoip_display;

use hanoip_display::{
    render_screen_frame, HardwareScreenPainter, ShellUiState, HANOIP_PANEL_HEIGHT, HANOIP_PANEL_WIDTH,
};
use std::time::Instant;
use touch_controller_core::AppScreen;
use ui::shell::{render_shell_frame, render_status_only};
use ui::{IndosShellState, ShellScreen, SystemSnapshot};

fn summarize(samples: &mut [u64]) -> (u64, u64, u64, u64, u64, u64) {
    samples.sort_unstable();
    let n = samples.len();
    let sum: u128 = samples.iter().map(|&v| v as u128).sum();
    (
        samples[0],
        (sum / n as u128) as u64,
        samples[(n - 1) * 50 / 100],
        samples[(n - 1) * 95 / 100],
        samples[(n - 1) * 99 / 100],
        samples[n - 1],
    )
}

fn bench_screen(tag: &str, screen: AppScreen, full_frame: bool, iters: usize) {
    let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
    let mut ui = ShellUiState::new();
    ui.screen = screen;

    unsafe {
        let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
        render_screen_frame(&mut p, 10, full_frame, &ui);
    }

    let mut samples = Vec::with_capacity(iters);
    let mut last_writes = 0usize;
    for sec in 0..iters {
        let t0 = Instant::now();
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            render_screen_frame(&mut p, 20 + sec as u32, full_frame, &ui);
            last_writes = std::hint::black_box(p.writes);
        }
        samples.push(t0.elapsed().as_micros() as u64);
    }
    let (min, mean, p50, p95, p99, max) = summarize(&mut samples);
    println!(
        "  [G9.5:HOST_COMP] {:<22} N={} px_writes={} us(min/mean/p50/p95/p99/max)={}/{}/{}/{}/{}/{}",
        tag, iters, last_writes, min, mean, p50, p95, p99, max
    );
}

fn bench_shell(tag: &str, screen: ShellScreen, status_only: bool, iters: usize) {
    let mut fb = vec![0u32; HANOIP_PANEL_WIDTH * HANOIP_PANEL_HEIGHT];
    let mut ui = IndosShellState::new();
    ui.screen = screen;
    let mut snap = SystemSnapshot::empty();
    snap.timer_live = true;
    snap.display_verified = true;

    unsafe {
        let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
        if status_only {
            render_status_only(&mut p, &ui, &snap);
        } else {
            render_shell_frame(&mut p, &ui, &snap);
        }
    }

    let mut samples = Vec::with_capacity(iters);
    let mut last_writes = 0usize;
    for sec in 0..iters {
        snap.uptime_sec = 20 + sec as u32;
        let t0 = Instant::now();
        unsafe {
            let mut p = HardwareScreenPainter::from_host_buffer(&mut fb, HANOIP_PANEL_WIDTH, HANOIP_PANEL_HEIGHT);
            if status_only {
                render_status_only(&mut p, &ui, &snap);
            } else {
                render_shell_frame(&mut p, &ui, &snap);
            }
            last_writes = std::hint::black_box(p.writes);
        }
        samples.push(t0.elapsed().as_micros() as u64);
    }
    let (min, mean, p50, p95, p99, max) = summarize(&mut samples);
    println!(
        "  [G9.5:HOST_COMP] {:<22} N={} px_writes={} us(min/mean/p50/p95/p99/max)={}/{}/{}/{}/{}/{}",
        tag, iters, last_writes, min, mean, p50, p95, p99, max
    );
}

fn main() {
    let tag = std::env::args().nth(1).unwrap_or_else(|| "HOST_COMPOSITOR".to_string());
    println!("==================================================");
    println!(" Ind OS Phase 9.5 Compositor Benchmark ({})", tag);
    println!(" NOTE: Host CPU measurement on 1080x2460 ARGB buffer — NOT Moto G60 silicon.");
    bench_screen("Home_FullFrame", AppScreen::Home, true, 100);
    bench_screen("Settings_FullFrame", AppScreen::Settings, true, 100);
    bench_screen("HwDiag_FullFrame", AppScreen::HardwareDiagnostics, true, 100);
    bench_shell("Shell_Home_Full", ShellScreen::Home, false, 100);
    bench_shell("Shell_Settings_Full", ShellScreen::Settings, false, 100);
    bench_shell("Shell_StatusBarOnly", ShellScreen::Home, true, 100);
    println!("==================================================");
}
