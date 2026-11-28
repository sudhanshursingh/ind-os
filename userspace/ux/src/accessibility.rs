//! Accessibility Services Engine (SP-64, REQ-UX-304, P0 Standard)
//!
//! Architectural Invariants:
//! - INV-A11Y-001: Screen reader over accessibility IPC bus with semantic tree traversal
//! - INV-A11Y-002: Viewport magnification factor clamped in [1.0x, 4.0x] (100..=400)
//! - INV-A11Y-003: Switch access sequential focus scanning, dual-switch input, and debounce
//!
//! Rule N-01: Zero external crates (TCB compliance)
//! Rule N-04: Zero unsafe code in userspace

pub const MAX_A11Y_NODES: usize = 32;
pub const MIN_ZOOM_PERCENT: u32 = 100; // 1.0x (normal)
pub const MAX_ZOOM_PERCENT: u32 = 400; // 4.0x (maximum magnification)
pub const SCREEN_WIDTH: u32 = 1080;
pub const SCREEN_HEIGHT: u32 = 2400;
pub const MAX_SPEECH_TOKENS: usize = 8;
pub const MAX_IPC_EVENTS: usize = 16;
pub const SWITCH_DEBOUNCE_MS: u32 = 50;
pub const DEFAULT_AUTO_SCAN_MS: u32 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yError {
    NodeTableFull,
    NodeNotFound,
    InvalidZoomLevel,
    ScanOutOfBounds,
    QueueFull,
    InvalidAction,
    Debounced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yRole {
    Button,
    TextBox,
    Heading,
    Checkbox,
    Dialog,
    Slider,
    ListItem,
    Switch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yAction {
    Click,
    Focus,
    Increment,
    Decrement,
    Dismiss,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A11yRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl A11yRect {
    pub const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: u32, py: u32) -> bool {
        px >= self.x && px < (self.x + self.w) && py >= self.y && py < (self.y + self.h)
    }

    pub fn center(&self) -> (u32, u32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A11yNode {
    pub id: u32,
    pub role: A11yRole,
    pub label: &'static str,
    pub value: &'static str,
    pub bounds: A11yRect,
    pub is_focused: bool,
    pub is_enabled: bool,
    pub is_checked: bool,
    pub parent_id: Option<u32>,
}

impl A11yNode {
    pub const fn new(
        id: u32,
        role: A11yRole,
        label: &'static str,
        value: &'static str,
        bounds: A11yRect,
    ) -> Self {
        Self {
            id,
            role,
            label,
            value,
            bounds,
            is_focused: false,
            is_enabled: true,
            is_checked: false,
            parent_id: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechLanguage {
    English,
    Hindi,
    Hinglish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeechAnnouncement {
    pub node_id: u32,
    pub label: &'static str,
    pub role_str: &'static str,
    pub state_str: &'static str,
    pub language: SpeechLanguage,
}

pub struct ScreenReaderEngine {
    nodes: [Option<A11yNode>; MAX_A11Y_NODES],
    node_count: usize,
    focused_node_id: Option<u32>,
    speech_queue: [Option<SpeechAnnouncement>; MAX_SPEECH_TOKENS],
    speech_head: usize,
    speech_tail: usize,
    speech_count: usize,
    current_lang: SpeechLanguage,
}

impl ScreenReaderEngine {
    pub const fn new() -> Self {
        Self {
            nodes: [None; MAX_A11Y_NODES],
            node_count: 0,
            focused_node_id: None,
            speech_queue: [None; MAX_SPEECH_TOKENS],
            speech_head: 0,
            speech_tail: 0,
            speech_count: 0,
            current_lang: SpeechLanguage::English,
        }
    }

    pub fn set_language(&mut self, lang: SpeechLanguage) {
        self.current_lang = lang;
    }

    pub fn register_node(&mut self, node: A11yNode) -> Result<(), A11yError> {
        for slot in self.nodes.iter_mut() {
            if let Some(existing) = slot {
                if existing.id == node.id {
                    *existing = node;
                    return Ok(());
                }
            }
        }

        for slot in self.nodes.iter_mut() {
            if slot.is_none() {
                *slot = Some(node);
                self.node_count += 1;
                return Ok(());
            }
        }
        Err(A11yError::NodeTableFull)
    }

    pub fn unregister_node(&mut self, id: u32) -> Result<(), A11yError> {
        for slot in self.nodes.iter_mut() {
            if let Some(ref n) = slot {
                if n.id == id {
                    *slot = None;
                    self.node_count = self.node_count.saturating_sub(1);
                    if self.focused_node_id == Some(id) {
                        self.focused_node_id = None;
                    }
                    return Ok(());
                }
            }
        }
        Err(A11yError::NodeNotFound)
    }

    pub fn set_focus(&mut self, id: u32) -> Result<SpeechAnnouncement, A11yError> {
        let mut target_node: Option<A11yNode> = None;
        for slot in self.nodes.iter_mut() {
            if let Some(ref mut n) = slot {
                if n.id == id {
                    n.is_focused = true;
                    target_node = Some(*n);
                } else {
                    n.is_focused = false;
                }
            }
        }

        match target_node {
            Some(n) => {
                self.focused_node_id = Some(id);
                let ann = self.generate_announcement(&n, self.current_lang);
                let _ = self.enqueue_announcement(ann);
                Ok(ann)
            }
            None => Err(A11yError::NodeNotFound),
        }
    }

    pub fn focus_next(&mut self) -> Result<Option<u32>, A11yError> {
        if self.node_count == 0 {
            return Ok(None);
        }

        let current_idx = match self.focused_node_id {
            Some(id) => self.find_index_by_id(id).unwrap_or(0),
            None => usize::MAX,
        };

        for offset in 1..=MAX_A11Y_NODES {
            let next_idx = (current_idx.wrapping_add(offset)) % MAX_A11Y_NODES;
            if let Some(ref n) = self.nodes[next_idx] {
                if n.is_enabled {
                    let next_id = n.id;
                    self.set_focus(next_id)?;
                    return Ok(Some(next_id));
                }
            }
        }
        Ok(None)
    }

    pub fn focus_prev(&mut self) -> Result<Option<u32>, A11yError> {
        if self.node_count == 0 {
            return Ok(None);
        }

        let current_idx = match self.focused_node_id {
            Some(id) => self.find_index_by_id(id).unwrap_or(0),
            None => 0,
        };

        for offset in 1..=MAX_A11Y_NODES {
            let prev_idx = (current_idx + MAX_A11Y_NODES - (offset % MAX_A11Y_NODES)) % MAX_A11Y_NODES;
            if let Some(ref n) = self.nodes[prev_idx] {
                if n.is_enabled {
                    let prev_id = n.id;
                    self.set_focus(prev_id)?;
                    return Ok(Some(prev_id));
                }
            }
        }
        Ok(None)
    }

    pub fn get_focused_node(&self) -> Option<&A11yNode> {
        let id = self.focused_node_id?;
        for slot in self.nodes.iter() {
            if let Some(ref n) = slot {
                if n.id == id {
                    return Some(n);
                }
            }
        }
        None
    }

    pub fn node_count(&self) -> usize {
        self.node_count
    }

    pub fn generate_announcement(&self, node: &A11yNode, lang: SpeechLanguage) -> SpeechAnnouncement {
        let (role_str, state_str) = match lang {
            SpeechLanguage::English => {
                let r = match node.role {
                    A11yRole::Button => "Button",
                    A11yRole::TextBox => "Text box",
                    A11yRole::Heading => "Heading",
                    A11yRole::Checkbox => "Checkbox",
                    A11yRole::Dialog => "Dialog",
                    A11yRole::Slider => "Slider",
                    A11yRole::ListItem => "List item",
                    A11yRole::Switch => "Switch",
                };
                let s = if !node.is_enabled {
                    "disabled"
                } else if node.is_checked {
                    "checked"
                } else if node.is_focused {
                    "focused"
                } else {
                    ""
                };
                (r, s)
            }
            SpeechLanguage::Hindi => {
                let r = match node.role {
                    A11yRole::Button => "बटन",
                    A11yRole::TextBox => "पाठ बॉक्स",
                    A11yRole::Heading => "शीर्षक",
                    A11yRole::Checkbox => "चेकबॉक्स",
                    A11yRole::Dialog => "संवाद",
                    A11yRole::Slider => "स्लाइडर",
                    A11yRole::ListItem => "सूची आइटम",
                    A11yRole::Switch => "स्विच",
                };
                let s = if !node.is_enabled {
                    "अक्षम"
                } else if node.is_checked {
                    "चयनित"
                } else if node.is_focused {
                    "सक्रिय"
                } else {
                    ""
                };
                (r, s)
            }
            SpeechLanguage::Hinglish => {
                let r = match node.role {
                    A11yRole::Button => "Button",
                    A11yRole::TextBox => "Text box",
                    A11yRole::Heading => "Heading",
                    A11yRole::Checkbox => "Checkbox",
                    A11yRole::Dialog => "Dialog box",
                    A11yRole::Slider => "Slider",
                    A11yRole::ListItem => "List item",
                    A11yRole::Switch => "Switch",
                };
                let s = if !node.is_enabled {
                    "band hai"
                } else if node.is_checked {
                    "ticked hai"
                } else if node.is_focused {
                    "selected"
                } else {
                    ""
                };
                (r, s)
            }
        };

        SpeechAnnouncement {
            node_id: node.id,
            label: node.label,
            role_str,
            state_str,
            language: lang,
        }
    }

    pub fn enqueue_announcement(&mut self, ann: SpeechAnnouncement) -> Result<(), A11yError> {
        if self.speech_count >= MAX_SPEECH_TOKENS {
            return Err(A11yError::QueueFull);
        }
        self.speech_queue[self.speech_tail] = Some(ann);
        self.speech_tail = (self.speech_tail + 1) % MAX_SPEECH_TOKENS;
        self.speech_count += 1;
        Ok(())
    }

    pub fn pop_announcement(&mut self) -> Option<SpeechAnnouncement> {
        if self.speech_count == 0 {
            return None;
        }
        let ann = self.speech_queue[self.speech_head].take();
        self.speech_head = (self.speech_head + 1) % MAX_SPEECH_TOKENS;
        self.speech_count -= 1;
        ann
    }

    pub fn pending_announcements(&self) -> usize {
        self.speech_count
    }

    fn find_index_by_id(&self, id: u32) -> Option<usize> {
        for (i, slot) in self.nodes.iter().enumerate() {
            if let Some(ref n) = slot {
                if n.id == id {
                    return Some(i);
                }
            }
        }
        None
    }
}

pub struct MagnifierService {
    zoom_percent: u32,
    center_x: u32,
    center_y: u32,
}

impl MagnifierService {
    pub const fn new() -> Self {
        Self {
            zoom_percent: 100, // 1.0x
            center_x: SCREEN_WIDTH / 2,
            center_y: SCREEN_HEIGHT / 2,
        }
    }

    pub fn set_zoom(&mut self, percent: u32, x: u32, y: u32) -> Result<(), A11yError> {
        if percent < MIN_ZOOM_PERCENT || percent > MAX_ZOOM_PERCENT {
            return Err(A11yError::InvalidZoomLevel);
        }
        self.zoom_percent = percent;

        // Viewport width and height in screen space
        let vw = (SCREEN_WIDTH * 100) / percent;
        let vh = (SCREEN_HEIGHT * 100) / percent;

        let half_w = vw / 2;
        let half_h = vh / 2;

        let clamped_x = if x < half_w {
            half_w
        } else if x > SCREEN_WIDTH.saturating_sub(half_w) {
            SCREEN_WIDTH.saturating_sub(half_w)
        } else {
            x
        };

        let clamped_y = if y < half_h {
            half_h
        } else if y > SCREEN_HEIGHT.saturating_sub(half_h) {
            SCREEN_HEIGHT.saturating_sub(half_h)
        } else {
            y
        };

        self.center_x = clamped_x;
        self.center_y = clamped_y;
        Ok(())
    }

    pub fn zoom_percent(&self) -> u32 {
        self.zoom_percent
    }

    pub fn center(&self) -> (u32, u32) {
        (self.center_x, self.center_y)
    }

    pub fn viewport_rect(&self) -> A11yRect {
        let vw = (SCREEN_WIDTH * 100) / self.zoom_percent;
        let vh = (SCREEN_HEIGHT * 100) / self.zoom_percent;
        let half_w = vw / 2;
        let half_h = vh / 2;

        let x = self.center_x.saturating_sub(half_w);
        let y = self.center_y.saturating_sub(half_h);

        A11yRect::new(x, y, vw, vh)
    }

    pub fn screen_to_magnified(&self, sx: u32, sy: u32) -> Option<(u32, u32)> {
        let vp = self.viewport_rect();
        if !vp.contains(sx, sy) {
            return None;
        }

        let rel_x = sx.saturating_sub(vp.x);
        let rel_y = sy.saturating_sub(vp.y);

        let mx = (rel_x * self.zoom_percent) / 100;
        let my = (rel_y * self.zoom_percent) / 100;

        Some((mx, my))
    }

    pub fn follow_focus(&mut self, node_bounds: A11yRect) -> bool {
        let (cx, cy) = node_bounds.center();
        let vp = self.viewport_rect();

        if !vp.contains(cx, cy) {
            let _ = self.set_zoom(self.zoom_percent, cx, cy);
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchMode {
    SingleSwitchAutoScan,
    DualSwitchStep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchAction {
    StepNext(usize),
    Activate(usize),
    None,
}

pub struct SwitchAccessEngine {
    current_scan_index: usize,
    total_elements: usize,
    mode: SwitchMode,
    auto_scan_interval_ms: u32,
    accumulated_tick_ms: u32,
    last_switch_time_ms: u32,
}

impl SwitchAccessEngine {
    pub const fn new() -> Self {
        Self {
            current_scan_index: 0,
            total_elements: 0,
            mode: SwitchMode::DualSwitchStep,
            auto_scan_interval_ms: DEFAULT_AUTO_SCAN_MS,
            accumulated_tick_ms: 0,
            last_switch_time_ms: 0,
        }
    }

    pub fn configure(&mut self, total: usize, mode: SwitchMode) {
        self.total_elements = total;
        self.current_scan_index = 0;
        self.mode = mode;
        self.accumulated_tick_ms = 0;
    }

    pub fn configure_elements(&mut self, total: usize) {
        self.total_elements = total;
        self.current_scan_index = 0;
    }

    pub fn step_next(&mut self) -> usize {
        if self.total_elements == 0 {
            return 0;
        }
        self.current_scan_index = (self.current_scan_index + 1) % self.total_elements;
        self.current_scan_index
    }

    pub fn step_prev(&mut self) -> usize {
        if self.total_elements == 0 {
            return 0;
        }
        self.current_scan_index = (self.current_scan_index + self.total_elements - 1) % self.total_elements;
        self.current_scan_index
    }

    pub fn current_selection(&self) -> usize {
        self.current_scan_index
    }

    pub fn handle_switch_press(&mut self, switch_id: u8, now_ms: u32) -> Result<SwitchAction, A11yError> {
        if now_ms.saturating_sub(self.last_switch_time_ms) < SWITCH_DEBOUNCE_MS {
            return Err(A11yError::Debounced);
        }
        self.last_switch_time_ms = now_ms;

        if self.total_elements == 0 {
            return Ok(SwitchAction::None);
        }

        match self.mode {
            SwitchMode::SingleSwitchAutoScan => {
                // In single switch auto-scan, a button press selects the currently highlighted item
                Ok(SwitchAction::Activate(self.current_scan_index))
            }
            SwitchMode::DualSwitchStep => {
                match switch_id {
                    0 => {
                        // Switch 0 = Step Next
                        let next_idx = self.step_next();
                        Ok(SwitchAction::StepNext(next_idx))
                    }
                    1 => {
                        // Switch 1 = Select / Activate
                        Ok(SwitchAction::Activate(self.current_scan_index))
                    }
                    _ => Err(A11yError::InvalidAction),
                }
            }
        }
    }

    pub fn tick(&mut self, delta_ms: u32) -> Option<usize> {
        if self.mode != SwitchMode::SingleSwitchAutoScan || self.total_elements == 0 {
            return None;
        }

        self.accumulated_tick_ms += delta_ms;
        if self.accumulated_tick_ms >= self.auto_scan_interval_ms {
            self.accumulated_tick_ms = 0;
            Some(self.step_next())
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yIpcMessage {
    RegisterNode(A11yNode),
    UnregisterNode(u32),
    SetFocus(u32),
    PerformAction { id: u32, action: A11yAction },
    ConfigureMagnifier { zoom_percent: u32, center_x: u32, center_y: u32 },
    SwitchPress { switch_id: u8, timestamp_ms: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yEvent {
    FocusChanged(u32),
    SpeechEmitted(SpeechAnnouncement),
    MagnifierUpdated(A11yRect),
    ActionDispatched { node_id: u32, action: A11yAction },
    SwitchSelectionChanged(usize),
}

pub struct A11yIpcBus {
    events: [Option<A11yEvent>; MAX_IPC_EVENTS],
    head: usize,
    tail: usize,
    count: usize,
}

impl A11yIpcBus {
    pub const fn new() -> Self {
        Self {
            events: [None; MAX_IPC_EVENTS],
            head: 0,
            tail: 0,
            count: 0,
        }
    }

    pub fn push(&mut self, ev: A11yEvent) -> Result<(), A11yError> {
        if self.count >= MAX_IPC_EVENTS {
            return Err(A11yError::QueueFull);
        }
        self.events[self.tail] = Some(ev);
        self.tail = (self.tail + 1) % MAX_IPC_EVENTS;
        self.count += 1;
        Ok(())
    }

    pub fn pop(&mut self) -> Option<A11yEvent> {
        if self.count == 0 {
            return None;
        }
        let ev = self.events[self.head].take();
        self.head = (self.head + 1) % MAX_IPC_EVENTS;
        self.count -= 1;
        ev
    }

    pub fn len(&self) -> usize {
        self.count
    }
}

pub struct AccessibilitySubsystem {
    pub screen_reader: ScreenReaderEngine,
    pub magnifier: MagnifierService,
    pub switch_access: SwitchAccessEngine,
    pub ipc_bus: A11yIpcBus,
}

impl AccessibilitySubsystem {
    pub const fn new() -> Self {
        Self {
            screen_reader: ScreenReaderEngine::new(),
            magnifier: MagnifierService::new(),
            switch_access: SwitchAccessEngine::new(),
            ipc_bus: A11yIpcBus::new(),
        }
    }

    pub fn dispatch_message(&mut self, msg: A11yIpcMessage) -> Result<Option<A11yEvent>, A11yError> {
        match msg {
            A11yIpcMessage::RegisterNode(node) => {
                self.screen_reader.register_node(node)?;
                self.switch_access.configure_elements(self.screen_reader.node_count());
                Ok(None)
            }
            A11yIpcMessage::UnregisterNode(id) => {
                self.screen_reader.unregister_node(id)?;
                self.switch_access.configure_elements(self.screen_reader.node_count());
                Ok(None)
            }
            A11yIpcMessage::SetFocus(id) => {
                let ann = self.screen_reader.set_focus(id)?;
                let ev = A11yEvent::FocusChanged(id);
                let _ = self.ipc_bus.push(ev);
                let _ = self.ipc_bus.push(A11yEvent::SpeechEmitted(ann));

                if let Some(node) = self.screen_reader.get_focused_node() {
                    if self.magnifier.follow_focus(node.bounds) {
                        let _ = self.ipc_bus.push(A11yEvent::MagnifierUpdated(self.magnifier.viewport_rect()));
                    }
                }
                Ok(Some(ev))
            }
            A11yIpcMessage::PerformAction { id, action } => {
                let ev = A11yEvent::ActionDispatched { node_id: id, action };
                let _ = self.ipc_bus.push(ev);
                Ok(Some(ev))
            }
            A11yIpcMessage::ConfigureMagnifier { zoom_percent, center_x, center_y } => {
                self.magnifier.set_zoom(zoom_percent, center_x, center_y)?;
                let ev = A11yEvent::MagnifierUpdated(self.magnifier.viewport_rect());
                let _ = self.ipc_bus.push(ev);
                Ok(Some(ev))
            }
            A11yIpcMessage::SwitchPress { switch_id, timestamp_ms } => {
                let action = self.switch_access.handle_switch_press(switch_id, timestamp_ms)?;
                match action {
                    SwitchAction::StepNext(idx) => {
                        let ev = A11yEvent::SwitchSelectionChanged(idx);
                        let _ = self.ipc_bus.push(ev);
                        Ok(Some(ev))
                    }
                    SwitchAction::Activate(idx) => {
                        // Find node by scan index
                        let mut target_id = None;
                        let mut current_idx = 0;
                        for slot in self.screen_reader.nodes.iter() {
                            if let Some(ref n) = slot {
                                if current_idx == idx {
                                    target_id = Some(n.id);
                                    break;
                                }
                                current_idx += 1;
                            }
                        }

                        if let Some(node_id) = target_id {
                            let ev = A11yEvent::ActionDispatched {
                                node_id,
                                action: A11yAction::Click,
                            };
                            let _ = self.ipc_bus.push(ev);
                            Ok(Some(ev))
                        } else {
                            Ok(None)
                        }
                    }
                    SwitchAction::None => Ok(None),
                }
            }
        }
    }

    pub fn tick(&mut self, delta_ms: u32) -> Option<A11yEvent> {
        if let Some(next_idx) = self.switch_access.tick(delta_ms) {
            let ev = A11yEvent::SwitchSelectionChanged(next_idx);
            let _ = self.ipc_bus.push(ev);
            Some(ev)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_a11y_001_screen_reader_traversal_and_speech() {
        let mut sr = ScreenReaderEngine::new();
        assert_eq!(sr.node_count(), 0);

        let n1 = A11yNode::new(1, A11yRole::Heading, "Ind OS Welcome", "", A11yRect::new(100, 100, 880, 80));
        let n2 = A11yNode::new(2, A11yRole::Button, "Continue", "", A11yRect::new(200, 500, 680, 100));
        let mut n3 = A11yNode::new(3, A11yRole::Checkbox, "Enable AIS Telemetry", "", A11yRect::new(200, 700, 680, 60));
        n3.is_checked = true;

        assert!(sr.register_node(n1).is_ok());
        assert!(sr.register_node(n2).is_ok());
        assert!(sr.register_node(n3).is_ok());
        assert_eq!(sr.node_count(), 3);

        // Focus node 2
        let ann = sr.set_focus(2).expect("focus failed");
        assert_eq!(ann.node_id, 2);
        assert_eq!(ann.label, "Continue");
        assert_eq!(ann.role_str, "Button");
        assert_eq!(ann.state_str, "focused");

        // Traversal next -> wraps to 3
        let next_id = sr.focus_next().expect("focus next failed");
        assert_eq!(next_id, Some(3));
        assert_eq!(sr.get_focused_node().unwrap().id, 3);

        // Traversal next -> wraps around to 1
        let wrap_id = sr.focus_next().expect("wrap focus failed");
        assert_eq!(wrap_id, Some(1));

        // Traversal prev -> wraps back to 3
        let prev_id = sr.focus_prev().expect("prev focus failed");
        assert_eq!(prev_id, Some(3));

        // Verify multi-language announcements
        sr.set_language(SpeechLanguage::Hindi);
        let ann_hi = sr.generate_announcement(&n3, SpeechLanguage::Hindi);
        assert_eq!(ann_hi.role_str, "चेकबॉक्स");
        assert_eq!(ann_hi.state_str, "चयनित");

        sr.set_language(SpeechLanguage::Hinglish);
        let ann_hing = sr.generate_announcement(&n3, SpeechLanguage::Hinglish);
        assert_eq!(ann_hing.role_str, "Checkbox");
        assert_eq!(ann_hing.state_str, "ticked hai");

        // Verify speech queue
        assert!(sr.pending_announcements() > 0);
        let popped = sr.pop_announcement();
        assert!(popped.is_some());
    }

    #[test]
    fn test_inv_a11y_002_magnifier_zoom_bounds_and_clamping() {
        let mut mag = MagnifierService::new();
        assert_eq!(mag.zoom_percent(), 100);

        // Zoom < 100 must fail with InvalidZoomLevel
        assert_eq!(mag.set_zoom(99, 540, 1200), Err(A11yError::InvalidZoomLevel));

        // Zoom > 400 must fail with InvalidZoomLevel
        assert_eq!(mag.set_zoom(401, 540, 1200), Err(A11yError::InvalidZoomLevel));

        // Valid zoom: 200% (2.0x)
        assert!(mag.set_zoom(200, 540, 1200).is_ok());
        assert_eq!(mag.zoom_percent(), 200);

        let vp = mag.viewport_rect();
        assert_eq!(vp.w, SCREEN_WIDTH / 2); // 540
        assert_eq!(vp.h, SCREEN_HEIGHT / 2); // 1200

        // Clamping check: center near corner (x=10, y=10)
        assert!(mag.set_zoom(200, 10, 10).is_ok());
        let (cx, cy) = mag.center();
        assert_eq!(cx, vp.w / 2); // clamped to half viewport width
        assert_eq!(cy, vp.h / 2);

        // Screen to magnified coordinate translation
        let mag_coord = mag.screen_to_magnified(cx, cy);
        assert!(mag_coord.is_some());

        // Coordinate outside viewport returns None
        let outside = mag.screen_to_magnified(1000, 2300);
        assert!(outside.is_none());
    }

    #[test]
    fn test_inv_a11y_003_switch_access_and_debounce() {
        let mut sa = SwitchAccessEngine::new();
        sa.configure(4, SwitchMode::DualSwitchStep);
        assert_eq!(sa.current_selection(), 0);

        // Switch 0: step next
        let act1 = sa.handle_switch_press(0, 100).expect("switch press failed");
        assert_eq!(act1, SwitchAction::StepNext(1));
        assert_eq!(sa.current_selection(), 1);

        // Fast tap within debounce window (40ms later) must fail
        let debounced = sa.handle_switch_press(0, 140);
        assert_eq!(debounced, Err(A11yError::Debounced));

        // Tap after debounce window (60ms later) succeeds
        let act2 = sa.handle_switch_press(0, 210).expect("switch press failed");
        assert_eq!(act2, SwitchAction::StepNext(2));
        assert_eq!(sa.current_selection(), 2);

        // Switch 1: select
        let act3 = sa.handle_switch_press(1, 300).expect("switch press failed");
        assert_eq!(act3, SwitchAction::Activate(2));

        // Test single switch auto-scan
        sa.configure(3, SwitchMode::SingleSwitchAutoScan);
        assert_eq!(sa.tick(500), None);
        assert_eq!(sa.tick(500), Some(1));
        assert_eq!(sa.current_selection(), 1);
        assert_eq!(sa.tick(1000), Some(2));
        assert_eq!(sa.current_selection(), 2);
        // Wrap around
        assert_eq!(sa.tick(1000), Some(0));
        assert_eq!(sa.current_selection(), 0);
    }

    #[test]
    fn test_req_ux_304_accessibility_subsystem_ipc_integration() {
        let mut a11y = AccessibilitySubsystem::new();

        let node = A11yNode::new(10, A11yRole::Button, "Confirm Consent", "", A11yRect::new(200, 1800, 680, 120));
        let reg_msg = A11yIpcMessage::RegisterNode(node);
        assert!(a11y.dispatch_message(reg_msg).is_ok());

        // Set focus over IPC
        let focus_msg = A11yIpcMessage::SetFocus(10);
        let res = a11y.dispatch_message(focus_msg).expect("focus dispatch failed");
        assert_eq!(res, Some(A11yEvent::FocusChanged(10)));

        // Verify event in IPC bus
        assert!(a11y.ipc_bus.len() >= 2); // FocusChanged + SpeechEmitted

        // Configure magnifier over IPC
        let mag_msg = A11yIpcMessage::ConfigureMagnifier {
            zoom_percent: 250,
            center_x: 540,
            center_y: 1200,
        };
        assert!(a11y.dispatch_message(mag_msg).is_ok());
        assert_eq!(a11y.magnifier.zoom_percent(), 250);

        // Perform action over IPC
        let act_msg = A11yIpcMessage::PerformAction {
            id: 10,
            action: A11yAction::Click,
        };
        let act_res = a11y.dispatch_message(act_msg).expect("action dispatch failed");
        assert_eq!(
            act_res,
            Some(A11yEvent::ActionDispatched {
                node_id: 10,
                action: A11yAction::Click
            })
        );
    }
}
