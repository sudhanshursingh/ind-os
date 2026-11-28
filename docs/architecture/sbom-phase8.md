# Ind OS Software Bill of Materials (SBOM) - Phase 8: UX Shell + App Framework

- **Target Release:** USER-READY OS V0.1 (Gate G8 Readiness Package)
- **Format:** CycloneDX 1.5 JSON ([docs/evidence/sbom-phase8.json](../evidence/sbom-phase8.json))
- **Compliance Standards:**
  - Rule N-01: Zero external crates across all 12 workspace crates (100% pure in-tree Rust).
  - Rule N-04: Zero `unsafe` blocks across the entire `userspace/ux` crate (verified static scan).

---

## In-Tree Components Inventory (All 12 Workspace Crates)

| Crate | Package Name | TCB | Safe Rust (Rule N-04) | Role |
| :--- | :--- | :--- | :--- | :--- |
| `kernel/` | `aarch64-indk` | Yes | Bounded `unsafe` in arch/MMIO | Dual-granule ARM64 microkernel, capability engine, HAL, QEMU & Moto G60 (`hanoip`) |
| `userspace/libindus/` | `libindus` | No | 100% Safe (`#![no_std]`) | Capability-first IPC bindings, static collections |
| `userspace/init/` | `indus-init` | No | 100% Safe (`#![no_std]`) | Service supervisor, startup dependency graph |
| `userspace/devmgr/` | `indus-devmgr` | No | 100% Safe (`#![no_std]`) | User-mode VirtIO/bus device manager |
| `userspace/logd/` | `indus-logd` | No | 100% Safe (`#![no_std]`) | Redacting `LogBus` and `WhyExplanationEngine` |
| `userspace/store/` | `indus-store` | No | 100% Safe (`#![no_std]`) | Tamper-evident Settings & Consent Store |
| `userspace/shell/` | `indus-shell` | No | 100% Safe (`#![no_std]`) | Interactive bounded pipeline shell (`ShellSession`) |
| `userspace/edit/` | `indus-edit` | No | 100% Safe (`#![no_std]`) | Zero-heap modal text editor (`EditorSession`) |
| `userspace/ais/` | `indus-ais` | No | 100% Safe (`#![no_std]`) | Unprivileged advisory AIS broker, ConsentBrokerV2, Explain |
| `userspace/net/` | `indus-net` | No | Vetted TLS (DEF-004 posture) | Non-TCB userspace networking & Leak Sentinel |
| `userspace/testsuite/` | `indus-testsuite` | No | 100% Safe (`#![no_std]`) | Scripted integration user journeys & soak harness |
| `userspace/ux/` | `indus-ux` | No | **0 `unsafe` blocks verified** | Phase 8 Compositor, Shell v2, Intent/Indic IME, App Framework, A11y, Proactive UI, Core Apps, Perf Budgets, UX Validation & Polish |
