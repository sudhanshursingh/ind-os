# Ind OS Specification: Core Apps Suite (SP-66)

- **Sprint Identifier:** SP-66
- **Phase:** Phase 8 (UX Shell + App Framework)
- **Target Gate:** Gate G8 (USER-READY OS V0.1)
- **Standards:** Ind OS Development Bible v1.0.0.0 §6.3, §6.4, §8.14, §8.20, Table 19.2, REQ-USE-207, REQ-AI-104, REQ-UX-301..302, Rule N-01, Rule N-04
- **Sign-off:** Sudhanshu Raj Singh <sudhanshurajsingh@users.noreply.github.com>

---

## 1. Architectural Objectives

1. **Least-Privilege Core Apps (REQ-USE-207, Bible §8.20 `INV-APP-001` & `INV-APP-003`):**
   - Five native offline-first dogfood applications running inside `AppFrameworkEngine` sandboxes with zero network capability (`CORE_CAP_NETWORK == 0`):
     1. `FilesApp` (`org.indos.files`): IndFS file manager browsing offline files with CRC32C verification and `/sys/` read-only guards (`CORE_CAP_READ`).
     2. `SettingsApp` (`org.indos.settings`): Tamper-evident `indus-store` settings and user consent surface (`KERNEL_CAP_STORE_ADMIN`).
     3. `WhyExplorerApp` (`org.indos.why`): Auditable causal timeline querying `indus-logd::WhyExplanationEngine`, SP-65 `WhyReceipt`s, and SP-62 `ExplanationReceipt`s (`CORE_CAP_READ`).
     4. `TerminalApp` (`org.indos.terminal`): Capability-gated interactive command and pipeline shell backed by `indus-shell::ShellSession` (`CORE_CAP_READ | CORE_CAP_WRITE`).
     5. `NotesApp` (`org.indos.notes`): Offline plain-text notepad backed by `indus-edit::EditorSession` and SP-62 `IndicImeEngine` Devanagari transliteration dogfood (`CORE_CAP_READ | CORE_CAP_WRITE`).
2. **Settings Consent Surface (`INV-COREAPPS-002`, `REQ-UX-302`):**
   - Audits `SettingsAndConsentStore` state and executes grant revocation across `AppFrameworkEngine` + `indus-store` within $\le 3$ user interactions.
3. **Why-Explorer Causal Navigation (`INV-COREAPPS-003`, `REQ-AI-104`):**
   - Unifies diagnostic logs, proactive proposal receipts (including dismissed/snoozed), and intent receipts into a single inspectable timeline.
4. **Universal App Charter Accessibility Parity (`REQ-APP-COMMON-001`, `INV-A11Y-002`):**
   - Every core app exports non-empty labeled semantic nodes to SP-64 `ScreenReaderEngine`.

---

## 2. Invariants & Security Guarantees

| Invariant ID | Requirement | Architectural Invariant |
| :--- | :--- | :--- |
| `INV-COREAPPS-001` | REQ-USE-207, `INV-APP-001`, `INV-APP-003` | All 5 core applications spawn with verified least-privilege capability manifests and zero network capabilities. |
| `INV-COREAPPS-002` | REQ-USE-207, REQ-UX-302 | Settings app consent surface audits and revokes active grants in $\le 3$ interactions across sandbox and store. |
| `INV-COREAPPS-003` | REQ-AI-104, REQ-AI-105 | Why-Explorer retrieves unified causal explanation records from logd, Proactive UI, and Intent UI. |
| `INV-A11Y-002` | REQ-APP-COMMON-001 | Every core app publishes navigable semantic tree nodes with explicit roles and labels. |

---

## 3. Data Structures & API Contract

```rust
pub struct CoreAppDescriptor {
    pub name: &'static str,
    pub app_id: &'static str,
    pub required_caps: u64,
    pub justification: &'static str,
    pub is_running: bool,
    pub sandbox_pid: Option<u32>,
}

pub struct CoreAppsSuite {
    pub files: FilesApp,
    pub settings: SettingsApp,
    pub why_explorer: WhyExplorerApp,
    pub terminal: TerminalApp,
    pub notes: NotesApp,
}
```
