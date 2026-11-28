//! Accessibility Engine: Semantic Tree, Viewport Magnifier & Switch Scanning (`UX-05`)
//!
//! Bible Alignment (`Version 1.1.0.0`):
//! - `REQ-UX-304` / `REQ-APP-COMMON-001` / `INV-A11Y-001..003` / Appendix C:
//!   - Complete Semantic Tree (`Container`, `Interactive`, `Content`, `Navigation`, `Status`, `Proposal`)
//!   - Clamped Viewport Magnification (`[100..=400]%`) with exact inverse physical-to-logical touch map
//!   - Switch Access Sequential Scanning & `K58` Parity with Speech Announcement state

use crate::ui::shell::{IndosShellState, ShellScreen, UiAction, UiRole, UiTarget};
use crate::ui::tokens::{HANOIP_HEIGHT, HANOIP_WIDTH, NAV_BAR_H, NAV_BAR_Y, STATUS_BAR_H};

pub const MAX_SEMANTIC_NODES: usize = 40;
pub const MAGNIFIER_MIN_PCT: u16 = 100;
pub const MAGNIFIER_MAX_PCT: u16 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticRole {
    Container,
    Interactive,
    Content,
    Navigation,
    Status,
    Proposal,
}

impl SemanticRole {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Container => "Container",
            Self::Interactive => "Interactive",
            Self::Content => "Content",
            Self::Navigation => "Navigation",
            Self::Status => "Status",
            Self::Proposal => "Proposal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticNode {
    pub id: u16,
    pub role: SemanticRole,
    pub label: &'static str,
    pub state_hint: &'static str,
    pub bounds: (u32, u32, u32, u32),
    pub focusable: bool,
    pub target_idx: Option<usize>,
}

impl SemanticNode {
    pub const EMPTY: Self = Self {
        id: 0,
        role: SemanticRole::Container,
        label: "",
        state_hint: "",
        bounds: (0, 0, 0, 0),
        focusable: false,
        target_idx: None,
    };
}

pub struct SemanticTree {
    nodes: [SemanticNode; MAX_SEMANTIC_NODES],
    count: usize,
}

impl SemanticTree {
    pub const fn new() -> Self {
        Self {
            nodes: [SemanticNode::EMPTY; MAX_SEMANTIC_NODES],
            count: 0,
        }
    }

    pub fn push(&mut self, mut node: SemanticNode) {
        if self.count < MAX_SEMANTIC_NODES {
            node.id = self.count as u16;
            self.nodes[self.count] = node;
            self.count += 1;
        }
    }

    pub fn nodes(&self) -> &[SemanticNode] {
        &self.nodes[..self.count]
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn node_for_target(&self, target_idx: usize) -> Option<SemanticNode> {
        self.nodes[..self.count]
            .iter()
            .find(|n| n.target_idx == Some(target_idx))
            .copied()
    }

    /// Validates Appendix C completeness: non-empty labels, valid bounds, focusable interactive parity.
    pub fn audit_complete(&self, expected_targets: usize) -> Result<usize, &'static str> {
        if self.count < expected_targets + 2 {
            return Err("Missing container or target semantic nodes");
        }
        let mut focusable_targets = 0usize;
        for n in &self.nodes[..self.count] {
            if n.label.is_empty() {
                return Err("Semantic node has empty accessible label");
            }
            if n.bounds.2 == 0 || n.bounds.3 == 0 {
                return Err("Semantic node has zero area bounds");
            }
            if n.target_idx.is_some() {
                if !n.focusable {
                    return Err("Interactive target node missing focusable flag");
                }
                focusable_targets += 1;
            }
        }
        if focusable_targets != expected_targets {
            return Err("Mismatch between interactive targets and focusable semantic nodes");
        }
        Ok(self.count)
    }
}

pub fn build_semantic_tree(ui: &IndosShellState, targets: &[UiTarget]) -> SemanticTree {
    let mut tree = SemanticTree::new();
    let scr_title = ui.screen.title(ui.locale());

    // 1. Root viewport & active status announcement
    tree.push(SemanticNode {
        id: 0,
        role: SemanticRole::Container,
        label: scr_title,
        state_hint: ui.status_banner,
        bounds: (0, 0, HANOIP_WIDTH as u32, HANOIP_HEIGHT as u32),
        focusable: false,
        target_idx: None,
    });
    tree.push(SemanticNode {
        id: 0,
        role: SemanticRole::Status,
        label: "System Status Banner",
        state_hint: ui.status_banner,
        bounds: (0, 0, HANOIP_WIDTH as u32, STATUS_BAR_H as u32),
        focusable: false,
        target_idx: None,
    });
    tree.push(SemanticNode {
        id: 0,
        role: SemanticRole::Container,
        label: "Navigation Dock Region",
        state_hint: if ui.screen == ShellScreen::Home { "Home Active" } else { "Back Available" },
        bounds: (0, NAV_BAR_Y as u32, HANOIP_WIDTH as u32, NAV_BAR_H as u32),
        focusable: false,
        target_idx: None,
    });

    // 2. Map every authoritative hit target into semantic tree (`INV-A11Y-001`)
    for (idx, &t) in targets.iter().enumerate() {
        let role = match t.role {
            UiRole::StatusBarPull | UiRole::NavBackBtn | UiRole::NavHomeBtn | UiRole::NavAppsBtn => {
                SemanticRole::Navigation
            }
            UiRole::UnavailableBtn => SemanticRole::Status,
            UiRole::CanvasSurface => SemanticRole::Content,
            UiRole::PrimaryCard | UiRole::SecondaryCard | UiRole::ActionBtn => {
                match t.action {
                    UiAction::CycleAisMode | UiAction::ToggleAisKillSwitch => SemanticRole::Proposal,
                    _ => SemanticRole::Interactive,
                }
            }
        };
        let state_hint = match t.action {
            UiAction::ToggleDnd => {
                if ui.notifications.dnd_enabled { "Enabled" } else { "Off" }
            }
            UiAction::ToggleHighContrast => {
                if ui.settings.high_contrast() { "High Contrast" } else { "Normal" }
            }
            UiAction::ToggleReducedMotion => {
                if ui.reduced_motion() { "Reduced" } else { "Standard" }
            }
            UiAction::ToggleAisKillSwitch | UiAction::CycleAisMode => ui.notifications.ais_mode.label(),
            UiAction::ToggleSwitchAccess => {
                if ui.settings.switch_scan_enabled() { "Scanning Active" } else { "Off" }
            }
            _ => t.label,
        };
        tree.push(SemanticNode {
            id: 0,
            role,
            label: t.label,
            state_hint,
            bounds: (t.x, t.y, t.w, t.h),
            focusable: true,
            target_idx: Some(idx),
        });
    }
    tree
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagnifierViewport {
    pub zoom_percent: u16,
    pub origin_x: u32,
    pub origin_y: u32,
}

impl MagnifierViewport {
    pub const fn identity() -> Self {
        Self {
            zoom_percent: 100,
            origin_x: 0,
            origin_y: 0,
        }
    }

    pub const fn from_focus(zoom_percent: u16, focus_x: u32, focus_y: u32) -> Self {
        let z = clamp_zoom(zoom_percent);
        if z <= 100 {
            return Self::identity();
        }
        let z32 = z as u32;
        let vw = ((HANOIP_WIDTH as u32) * 100) / z32;
        let vh = ((HANOIP_HEIGHT as u32) * 100) / z32;
        let max_ox = (HANOIP_WIDTH as u32).saturating_sub(vw);
        let max_oy = (HANOIP_HEIGHT as u32).saturating_sub(vh);
        let ox = focus_x.saturating_sub(vw / 2);
        let oy = focus_y.saturating_sub(vh / 2);
        Self {
            zoom_percent: z,
            origin_x: if ox > max_ox { max_ox } else { ox },
            origin_y: if oy > max_oy { max_oy } else { oy },
        }
    }

    /// Exact inverse transform from physical touch coordinates into zoomed logical space (`INV-A11Y-002`).
    pub const fn map_physical_to_logical(self, px: u32, py: u32) -> (u32, u32) {
        if self.zoom_percent <= 100 {
            let cx = if px < HANOIP_WIDTH as u32 { px } else { (HANOIP_WIDTH - 1) as u32 };
            let cy = if py < HANOIP_HEIGHT as u32 { py } else { (HANOIP_HEIGHT - 1) as u32 };
            return (cx, cy);
        }
        let z = self.zoom_percent as u32;
        let lx = self.origin_x + (px * 100 + 50) / z;
        let ly = self.origin_y + (py * 100 + 50) / z;
        let cx = if lx < HANOIP_WIDTH as u32 { lx } else { (HANOIP_WIDTH - 1) as u32 };
        let cy = if ly < HANOIP_HEIGHT as u32 { ly } else { (HANOIP_HEIGHT - 1) as u32 };
        (cx, cy)
    }
}

pub const fn clamp_zoom(pct: u16) -> u16 {
    if pct < MAGNIFIER_MIN_PCT {
        MAGNIFIER_MIN_PCT
    } else if pct > MAGNIFIER_MAX_PCT {
        MAGNIFIER_MAX_PCT
    } else {
        pct
    }
}

pub const fn next_zoom_preset(pct: u16) -> u16 {
    match clamp_zoom(pct) {
        100 => 150,
        150 => 200,
        200 => 300,
        300 => 400,
        _ => 100,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchScannerState {
    pub step_count: u32,
    pub activation_count: u32,
    pub last_label: &'static str,
    pub last_role: SemanticRole,
    pub pan_focus_x: u32,
    pub pan_focus_y: u32,
}

impl SwitchScannerState {
    pub const fn new() -> Self {
        Self {
            step_count: 0,
            activation_count: 0,
            last_label: "Ind OS",
            last_role: SemanticRole::Container,
            pan_focus_x: (HANOIP_WIDTH as u32) / 2,
            pan_focus_y: (HANOIP_HEIGHT as u32) / 2,
        }
    }

    pub fn update_announcement(&mut self, tree: &SemanticTree, target_idx: usize) {
        if let Some(node) = tree.node_for_target(target_idx) {
            self.last_label = node.label;
            self.last_role = node.role;
            self.pan_focus_x = node.bounds.0 + node.bounds.2 / 2;
            self.pan_focus_y = node.bounds.1 + node.bounds.3 / 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inv_a11y_002_magnifier_clamping_and_round_trip_inverse_touch() {
        assert_eq!(clamp_zoom(50), 100);
        assert_eq!(clamp_zoom(999), 400);

        for zoom in [100u16, 150, 200, 300, 400] {
            let fx = 540u32;
            let fy = 900u32;
            let vp = MagnifierViewport::from_focus(zoom, fx, fy);
            let px = ((fx - vp.origin_x) * (zoom as u32)) / 100;
            let py = ((fy - vp.origin_y) * (zoom as u32)) / 100;
            let (lx, ly) = vp.map_physical_to_logical(px, py);
            assert!(
                lx.abs_diff(fx) <= 2 && ly.abs_diff(fy) <= 2,
                "zoom {}% inverse drift: ({},{}) != ({},{})",
                zoom,
                lx,
                ly,
                fx,
                fy
            );
        }
    }
}
