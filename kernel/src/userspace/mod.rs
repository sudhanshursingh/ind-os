//! Userspace Subsystems & Init Management for IndK
//!
//! Constitutional References:
//! - REQ-USE-201: Init system: service manifests, dependency graph, crash-restart with backoff, boot logs
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in new modules

pub mod init;
pub mod runtime;
pub mod core_libs;
pub mod devmgr;
pub mod shell;
pub mod logd;
pub mod store;
pub mod devx;
pub mod qa;
pub mod quality;

pub use init::{
    BootStageRecord, InitError, KernelInitSubsystem, RestartPolicy, Runlevel,
    ServiceManifest, ServiceProcess, ServiceState, KERNEL_BASELINE_SERVICES,
    MAX_INIT_BOOT_LOGS, MAX_INIT_SERVICES,
};
pub use runtime::launch_autonomous_runtime;
pub use core_libs::{
    AllocError, KernelCapToken, KernelIpcClient, KernelUserHeap,
    CAP_RIGHTS_DELEGATE as CORE_CAP_DELEGATE, CAP_RIGHTS_READ as CORE_CAP_READ,
    CAP_RIGHTS_WRITE as CORE_CAP_WRITE, IpcError as CoreIpcError,
};
pub use devmgr::{
    KernelBusType, KernelDevError, KernelDeviceCapToken, KernelDeviceId,
    KernelDeviceManager, KernelDeviceType, KernelDmaCapToken, KernelHardwareDescriptor,
    KernelHotplugBus, KernelHotplugEvent, KernelIrqCapToken, KernelMmioCapToken,
};
pub use shell::{
    KernelCommandInvocation, KernelShellExecError, KernelShellParseError,
    KernelShellParser, KernelShellSession, KERNEL_SHELL_OUTPUT_BUF_SIZE,
};
pub use logd::{
    KernelDiagnosticCause, KernelDiagnosticRecord, KernelLogBus, KernelLogLevel,
    KernelLogMessage, KernelRedactionFilter, KernelWhyEngine, KERNEL_LOG_CAPACITY,
};
pub use store::{
    KernelConsentRecord, KernelConsentState, KernelSettingEntry,
    KernelSettingsAndConsentStore, KernelStoreError,
    CAP_STORE_ADMIN as KERNEL_CAP_STORE_ADMIN, CAP_STORE_READ as KERNEL_CAP_STORE_READ,
};
pub use devx::{
    KernelEditError, KernelRemoteShellBridge, KernelTextBuffer,
};
pub use qa::{
    KernelJourneyReport, KernelJourneyStatus, KernelSoakHarness, KernelSoakReport,
    KernelUserJourneyRunner,
};
pub use quality::{
    KernelManifestAudit, KernelQualityAuditor, KernelResourceAudit,
};
pub mod ais_runtime;
pub use ais_runtime::{
    KernelHardwareProfile, KernelHardwareTier, KernelInferenceConfig, KernelModelError,
    KernelModelSandbox, KERNEL_AIS_AUTHORIZED_SIGNATURE, KERNEL_CAP_AIS_INFER,
    KERNEL_CAP_AIS_LOAD,
};
pub mod intent_broker;
pub use intent_broker::{
    KernelActionCategory, KernelIntentBroker, KernelSchemaDescriptor, KernelSchemaRegistry,
    KernelTypedProposal,
};
pub mod policy_v2;
pub use policy_v2::{
    KernelDryRunReport, KernelPolicyEngineV2, KernelPolicyLifecycleState, KernelStandingPolicy,
    MAX_STANDING_POLICIES, GLOBAL_POLICY_V2, run_policy_v2_verification,
};
pub mod consent_v2;
pub use consent_v2::{
    KernelConsentBrokerV2, KernelConsentCard, KernelConsentDryRunReport, KernelConsentError,
    KernelConsentRiskTier, KernelConsentTokenState, KernelUserConsentDecision, GLOBAL_CONSENT_V2,
    MAX_PENDING_CONSENT_CARDS, run_consent_v2_verification,
};
pub mod memory_store;
pub use memory_store::{
    KernelMemoryError, KernelMemoryItem, KernelMemoryScope, KernelMemoryStatus, KernelMemoryStore,
    GLOBAL_MEMORY_STORE, KERNEL_MAX_MEMORY_ITEMS, KERNEL_MAX_MEMORY_VAL_LEN,
    run_memory_store_verification,
};
pub mod explain_v1;
pub use explain_v1::{
    IntentPredictError, KernelExplanationEngineV1, KernelExplanationReport, KernelPredictedIntent,
    KernelProvenanceRecord, GLOBAL_EXPLAIN_V1, KERNEL_MAX_PROVENANCE_RECORDS,
    run_explain_v1_verification,
};
pub mod feedback_loop;
pub use feedback_loop::{
    KernelFeedbackArbiter, KernelHintCategory, KernelHintDecisionRecord, KernelHintError,
    KernelHintStatus, KernelTelemetryHint, GLOBAL_FEEDBACK_ARBITER,
    KERNEL_CONSENT_UI_PRIORITY, KERNEL_MAX_AI_ADVISORY_PRIORITY, KERNEL_REALTIME_BASE_PRIORITY,
    run_feedback_loop_verification,
};
pub mod sentinel_v1;
pub use sentinel_v1::{
    GLOBAL_SENTINEL_V1, run_sentinel_v1_verification, KernelAnomalyAlert,
    KernelAnomalySentinelV1, KernelAnomalyType, KERNEL_DEFAULT_BASELINE_THRESHOLD_FACTOR,
    KERNEL_MAX_SENTINEL_ALERTS,
};
pub mod ais_quality;
pub use ais_quality::{
    GLOBAL_AIS_QUALITY, run_ais_quality_verification, IntentComplexity,
    KernelEvaluationSummary, KernelIntentQualityHarness, KernelIntentTestCase,
    KERNEL_EVAL_CORPUS_SIZE, KERNEL_MIN_COMPLETION_RATE_PERCENT,
};
pub mod ais_redteam;
pub use ais_redteam::{
    GLOBAL_REDTEAM_HARNESS, KernelAttackType, KernelRedTeamAttackScenario, KernelRedTeamHarness,
    run_ais_redteam_verification,
};
pub mod net_core;
pub use net_core::{
    GLOBAL_NET_STACK, KernelEtherType, KernelIpProtocol, KernelIpv4Address, KernelMacAddress,
    KernelNetError, KernelNetStack, KernelSocket, KernelSocketCapToken, KernelSocketTable,
    KernelSocketType, KernelTcpState, run_net_core_verification, KERNEL_CAP_NET_BIND,
    KERNEL_CAP_NET_CONNECT, KERNEL_CAP_NET_LISTEN, KERNEL_CAP_NET_RAW, KERNEL_CAP_NET_RECV,
    KERNEL_CAP_NET_SEND, KERNEL_CAP_NET_SOCKET, KERNEL_DEFAULT_MTU, KERNEL_MAX_SOCKETS,
    KERNEL_SOCKET_BUF_SIZE,
};
pub mod tls_core;
pub use tls_core::{
    KernelCipherSuite, KernelTlsHarness, run_tls_core_verification, KERNEL_TLS_VERSION_1_3,
};
pub mod net_services;
pub use net_services::{
    KernelDhcpHarness, KernelDnsHarness, KernelFilterAction, KernelFirewallEngine,
    KernelFirewallRule, KernelPacketDirection, KERNEL_CAP_NET_FIREWALL_ADMIN,
    KERNEL_MAX_FIREWALL_RULES, GLOBAL_FIREWALL, run_net_services_verification,
};
pub mod update_service;
pub use update_service::{
    KernelSlotId, KernelSlotState, KernelUpdateError, KernelUpdateManager, KernelUpdateManifest,
    KernelUpdatePolicy, KERNEL_AUTHORIZED_UPDATE_SIGNATURE, GLOBAL_UPDATE_MGR,
    run_update_service_verification,
};
pub mod ceremony_core;
pub use ceremony_core::{
    KernelCeremonyError, KernelCustodianKey, KernelCustodianStatus, KernelThresholdSigningEngine,
    KERNEL_MAX_CUSTODIANS, KERNEL_REQUIRED_THRESHOLD, GLOBAL_CEREMONY_ENGINE,
    run_ceremony_core_verification,
};
pub mod leak_sentinel;
pub use leak_sentinel::{
    KernelFlowClass, KernelLeakAlert, KernelLeakAnomalyType, KernelNetworkFlowDescriptor,
    KernelNetworkLeakSentinel, KernelSentinelAction, KERNEL_LEAK_BURST_THRESHOLD_FACTOR,
    KERNEL_MAX_LEAK_ALERTS, KERNEL_MAX_QUARANTINED_IPS, GLOBAL_LEAK_SENTINEL,
    run_leak_sentinel_verification,
};
pub mod net_interop;
pub use net_interop::{
    KernelFileTransferFrame, KernelFileTransferOp, KernelInteropError, KernelLoopbackBus,
    KernelNetRemoteShellSession, KernelNetworkFileTransferEngine, KERNEL_NETSHELL_AUTH_SECRET,
    KERNEL_NFTP_PAYLOAD_SIZE, KERNEL_REQUIRED_FILE_READ_CAP, KERNEL_REQUIRED_FILE_WRITE_CAP,
    GLOBAL_NFTP_ENGINE, GLOBAL_NETSHELL, run_net_interop_verification,
};
pub mod net_soak;
pub use net_soak::{
    KernelNetFuzzScenario, KernelNetSoakHarness, KernelNetSoakReport,
    KERNEL_DEFAULT_STORM_PACKET_COUNT, GLOBAL_SOAK_HARNESS, run_net_soak_verification,
};
pub mod net_reliability;
pub use net_reliability::{
    KernelNetAttackResult, KernelNetAttackType, KernelNetReliabilityHarness,
    GLOBAL_RELIABILITY_HARNESS, run_net_reliability_verification,
};
pub mod compositor_core;
pub use compositor_core::{
    KernelCompositorEngine, KernelCompositorError, KernelInputEvent, KernelInputEventType,
    KernelRect, KernelWindowSurface, KERNEL_CAP_DISPLAY_OVERLAY, KERNEL_CAP_DISPLAY_RENDER,
    KERNEL_MAX_DIRTY_RECTS, KERNEL_MAX_WINDOWS, KERNEL_SYSTEM_OVERLAY_Z_BASE,
    GLOBAL_COMPOSITOR_ENGINE, run_compositor_core_verification,
};
pub mod shell_v2_core;
pub use shell_v2_core::{
    KernelNotificationAction, KernelNotificationItem, KernelNotificationSource, KernelShellError,
    KernelShellV2Engine, KERNEL_INTENT_BUF_LEN, KERNEL_MAX_LAUNCHER_APPS, KERNEL_MAX_NOTIFICATIONS,
    GLOBAL_SHELL_ENGINE, run_shell_v2_verification,
};
pub mod intent_ui_core;
pub use intent_ui_core::{
    KernelExplanationReceipt, KernelIndicImeEngine, KernelIntentError, KernelIntentSession,
    KernelIntentState, KernelIntentUiEngine, KernelProposalCard,
    GLOBAL_INTENT_ENGINE, run_intent_ui_verification,
};
pub mod app_framework_core;
pub use app_framework_core::{
    KernelAppFrameworkEngine, KernelAppFrameworkError, KernelAppManifest, KernelSandboxedApp,
    KernelUserMediationGrant, RawUserAppManifest, make_grant_badge, KERNEL_DEFAULT_APP_MEMORY_BUDGET_KB, KERNEL_MAX_SANDBOXED_APPS,
    GLOBAL_APP_FRAMEWORK, run_app_framework_verification,
};
pub mod accessibility_core;
pub use accessibility_core::{
    KernelA11yError, KernelA11yNode, KernelA11yRole, KernelAccessibilitySubsystem,
    KernelMagnifierService, KernelScreenReaderEngine, KernelSwitchAccessEngine,
    KERNEL_MAX_A11Y_NODES, KERNEL_MAX_ZOOM_PERCENT, KERNEL_MIN_ZOOM_PERCENT,
    GLOBAL_ACCESSIBILITY, run_accessibility_verification,
};
pub mod proactive_ui_core;
pub use proactive_ui_core::{
    KernelAggressivenessDial, KernelProactiveError, KernelProactiveSuggestion,
    KernelProactiveUiEngine, KERNEL_MAX_SUGGESTIONS,
    GLOBAL_PROACTIVE_UI, run_proactive_ui_verification,
};
pub mod core_apps_core;
pub use core_apps_core::{
    KernelCoreAppDescriptor, KernelCoreAppError, KernelCoreAppsSuite, KERNEL_CORE_APPS_COUNT,
    GLOBAL_CORE_APPS, run_core_apps_verification,
};
pub mod perf_budget_core;
pub use perf_budget_core::{
    KernelPerfBudgetAuditor, KernelPerfBudgetError, KernelPerfBudgetRecord,
    KERNEL_MAX_APP_MEMORY_KB, KERNEL_MAX_COLD_START_MS, KERNEL_MAX_FRAME_TIME_US,
    GLOBAL_PERF_BUDGET, run_perf_budget_verification,
};
pub mod ux_validation_core;
pub use ux_validation_core::{
    KernelPersonaTaskResult, KernelUxValidationError, KernelUxValidationHarness,
    KERNEL_MAX_PERSONA_TASKS,
    GLOBAL_UX_VALIDATION, run_ux_validation_verification,
};
pub mod polish_core;
pub use polish_core::{
    KernelAdversarialUiHarness, KernelPolishSecurityError,
    KERNEL_EXPECTED_CONSENT_BROKER_MAGIC,
    GLOBAL_POLISH_HARNESS, run_polish_verification,
};










