# Ind OS Specification: Performance Budget Enforcement (SP-67)

- **Sprint Identifier:** SP-67
- **Phase:** Phase 8 (UX Shell + App Framework)
- **Target Gate:** Gate G8 (USER-READY OS V0.1)
- **Standards:** Ind OS Development Bible v1.0.0.0 §8.14.3, §9.4 (`REQ-PERF-101..105`), §9.9.3 (`REQ-PERF-401..415`), §16.3–16.4, `INV-COMP-002`, Rule N-01, Rule N-04
- **Sign-off:** Sudhanshu Raj Singh <sudhanshurajsingh@users.noreply.github.com>

---

## 1. Architectural Objectives

1. **Frame-Time Budgeting & Percentile Telemetry (`REQ-PERF-104`, Bible §16.4):**
   - Compositor frame-time budget $\le 16.6\text{ ms}$ ($16,600\ \mu\text{s}$ @ p95) on 60 Hz baseline and $\le 8.333\text{ ms}$ on 120 Hz shell surfaces (`REQ-PERF-415`).
   - `compute_percentile_stats` computes bounded zero-heap `mean, p50, p95, p99, N` across up to 64 frame samples (`INV-PERF-001`).
2. **Zero-Heap Render Fast-Path Enforcement (`INV-COMP-002`):**
   - `CompositorEngine::render_vsync()` executes without dynamic heap allocations; `record_compositor_frame()` rejects any non-zero allocation count (`HeapAllocationInRenderPath`).
3. **Cold-Start & Per-App Memory Budgeting (`REQ-PERF-102`, `REQ-PERF-105`, `REQ-PERF-401..415`):**
   - App-class `AppBudgetProfile` validates SP-63 `SandboxedApp` memory quotas and cold-start deadlines (16 MB / 250 ms standard; 20 MB / 200 ms FilesApp; 16 MB / 150 ms NotesApp; 32 MB / 100 ms SystemShell).
4. **CI 5% Regression Gate (Bible §16.3):**
   - Enforces both hard architectural ceilings and a $\le 5\%$ regression ceiling relative to established baselines (`check_regression_gate`) via `ci/check_perf_budget.py`.

---

## 2. Invariants & Security Guarantees

| Invariant ID | Requirement | Architectural Invariant |
| :--- | :--- | :--- |
| `INV-PERF-001` | REQ-PERF-104 | Compositor p95 frame time strictly $\le 16,600\ \mu\text{s}$ across `mean/p50/p95/p99/N` series. |
| `INV-PERF-002` | REQ-PERF-102, REQ-PERF-4xx | App cold-start latency stays within class deadline ($\le 250\text{ ms}$ default). |
| `INV-PERF-003` | REQ-PERF-105, REQ-PERF-4xx | Per-app resident memory verified against `AppBudgetProfile` and G4 baselines. |
| `INV-COMP-002` | SP-67, Bible §8.14.3 | Render fast-path performs zero heap allocations; statically and dynamically enforced in CI. |
