// Controller-first spatial navigation utilities

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub struct NavNode {
    pub id: egui::Id,
    pub rect: egui::Rect,
    pub layer: egui::LayerId,
    pub col: u16,
    pub row: u16,
    pub enabled: bool,
    pub kind: NodeKind,
}

pub struct NavigationSystem {
    nodes: Vec<NavNode>,
    current: Option<egui::Id>,
    pending_click: Option<ClickPhase>,
}

impl NavigationSystem {
    pub fn new() -> Self {
        Self { nodes: Vec::new(), current: None, pending_click: None }
    }

    pub fn begin_frame(&mut self) {
        self.nodes.clear();
    }

    /// Emit any pending synthetic input (press/release) before building UI
    pub fn pump_input(&mut self, ctx: &egui::Context) {
        if let Some(phase) = self.pending_click.take() {
            // Emit a full click (press+release) in one pass of pump_input.
            let pos = match phase {
                ClickPhase::Press(p) | ClickPhase::Release(p) => p,
            };
            let kind = self
                .current
                .and_then(|id| self.nodes.iter().find(|n| n.id == id))
                .map(|n| n.kind)
                .unwrap_or(NodeKind::Generic);
            ctx.input_mut(|i| {
                i.events.push(egui::Event::PointerMoved(pos));
                i.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
                i.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                if matches!(kind, NodeKind::Generic) {
                    i.events.push(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
                    i.events.push(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE });
                }
            });
        }
    }

    pub fn register(&mut self, resp: &egui::Response, col: u16, row: u16) {
        self.nodes.push(NavNode {
            id: resp.id,
            rect: resp.rect,
            layer: resp.layer_id,
            col,
            row,
            enabled: true, // Treat all registered items as enabled by default
            kind: NodeKind::Generic,
        });

        if self.current.is_none() && resp.has_focus() {
            self.current = Some(resp.id);
        }
    }

    pub fn register_text(&mut self, resp: &egui::Response, col: u16, row: u16) {
        self.nodes.push(NavNode {
            id: resp.id,
            rect: resp.rect,
            layer: resp.layer_id,
            col,
            row,
            enabled: true,
            kind: NodeKind::TextInput,
        });

        if self.current.is_none() && resp.has_focus() {
            self.current = Some(resp.id);
        }
    }

    pub fn ensure_some_focus(&mut self, ctx: &egui::Context) {
        if self.nodes.is_empty() {
            return;
        }
        // If current points to a node not registered this frame, clear it
        if let Some(cur) = self.current {
            let still_valid = self.nodes.iter().any(|n| n.id == cur);
            if !still_valid {
                self.current = None;
            }
        }
        if self.current.is_none() {
            if let Some(first) = self.nodes.iter().find(|n| n.enabled) {
                self.current = Some(first.id);
                ctx.memory_mut(|m| m.request_focus(first.id));
            }
        }
    }

    pub fn move_dir(&mut self, ctx: &egui::Context, d: Dir) {
        if self.nodes.is_empty() {
            return;
        }
        let Some(cur_id) = self.current else { return; };
        let Some(cur_node) = self.nodes.iter().find(|n| n.id == cur_id) else { return; };

        let next = match d {
            Dir::Up => nearest_in_col(self.nodes.iter(), cur_node.col, cur_node.rect, -1.0),
            Dir::Down => nearest_in_col(self.nodes.iter(), cur_node.col, cur_node.rect, 1.0),
            Dir::Left => nearest_in_adjacent_col(self.nodes.iter(), cur_node.col, cur_node.rect, -1),
            Dir::Right => nearest_in_adjacent_col(self.nodes.iter(), cur_node.col, cur_node.rect, 1),
        };

        if let Some(next) = next {
            self.current = Some(next.id);
            ctx.memory_mut(|m| m.request_focus(next.id));
        }
    }

    /// Returns the currently focused navigation node (if any) for this frame.
    pub fn current_node(&self) -> Option<NavNode> {
        let cur_id = self.current?;
        self.nodes.iter().find(|n| n.id == cur_id).cloned()
    }

    /// Focus the first enabled node in a given column.
    pub fn focus_first_in_col(&mut self, ctx: &egui::Context, col: u16) {
        if let Some(first) = self
            .nodes
            .iter()
            .filter(|n| n.enabled && n.col == col)
            .min_by_key(|n| n.row)
            .cloned()
        {
            self.current = Some(first.id);
            ctx.memory_mut(|m| m.request_focus(first.id));
        }
    }

    /// Focus the node with the exact (col, row) if present.
    /// Returns true if focus was set, false if not found.
    pub fn focus_exact(&mut self, ctx: &egui::Context, col: u16, row: u16) -> bool {
        if let Some(n) = self.nodes.iter().find(|n| n.enabled && n.col == col && n.row == row) {
            self.current = Some(n.id);
            ctx.memory_mut(|m| m.request_focus(n.id));
            return true;
        }
        false
    }

    pub fn request_activate(&mut self) {
        if let Some(cur) = self.current {
            if let Some(node) = self.nodes.iter().find(|n| n.id == cur) {
                let pos = node.rect.center();
                // Schedule a click press now; it will be emitted at start of next frame
                self.pending_click = Some(ClickPhase::Press(pos));
            }
        }
    }

    pub fn reset_focus(&mut self) {
        self.current = None;
        self.pending_click = None;
    }

    pub fn back(&self, ctx: &egui::Context) {
        push_key(ctx, egui::Key::Escape, egui::Modifiers::NONE);
    }

    /// Paint focus and subtle outlines over all registered nodes.
    pub fn paint_overlays(
        &self,
        ctx: &egui::Context,
        focused: egui::Stroke,
        unfocused: egui::Stroke,
    ) {
        if self.nodes.is_empty() {
            return;
        }
        // Paint each node on its own layer, so outlines respect panel stacking
        for node in &self.nodes {
            let stroke = if Some(node.id) == self.current {
                focused
            } else {
                unfocused
            };
            if stroke.width > 0.0 && stroke.color.a() > 0 {
                let painter = ctx.layer_painter(node.layer);
                painter.rect_stroke(
                    node.rect.expand(2.0),
                    egui::CornerRadius::ZERO,
                    stroke,
                    egui::StrokeKind::Outside,
                );
            }
        }
    }

    /// Paint outlines only for widgets that belong to the given `ui` (layer and clip of the ui).
    pub fn paint_overlays_in_ui(
        &self,
        ui: &egui::Ui,
        focused: egui::Stroke,
        unfocused: egui::Stroke,
    ) {
        if self.nodes.is_empty() {
            return;
        }
        let layer = ui.layer_id();
        let painter = ui.painter();
        let clip = ui.clip_rect();
        for node in &self.nodes {
            if node.layer != layer {
                continue;
            }
            if !clip.intersects(node.rect) {
                continue; // outside this ui's clip area (e.g., scrolled out)
            }
            let stroke = if Some(node.id) == self.current { focused } else { unfocused };
            if stroke.width > 0.0 && stroke.color.a() > 0 {
                painter.rect_stroke(
                    node.rect.expand(2.0),
                    egui::CornerRadius::ZERO,
                    stroke,
                    egui::StrokeKind::Outside,
                );
            }
        }
    }
}

fn push_key(ctx: &egui::Context, key: egui::Key, modifiers: egui::Modifiers) {
    ctx.input_mut(|i| {
        i.events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
        i.events.push(egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
    });
}

fn nearest_in_col<'a>(
    it: impl Iterator<Item = &'a NavNode>,
    col: u16,
    cur_rect: egui::Rect,
    dir: f32, // -1 up, 1 down
) -> Option<&'a NavNode> {
    let yc = cur_rect.center().y;
    it.filter(|n| n.enabled && n.col == col)
        .filter(|n| {
            let dy = n.rect.center().y - yc;
            dy.signum() == dir.signum() && dy.abs() > 0.0
        })
        .min_by(|a, b| {
            let da = (a.rect.center().y - yc).abs();
            let db = (b.rect.center().y - yc).abs();
            da.partial_cmp(&db).unwrap()
        })
}

fn nearest_in_adjacent_col<'a>(
    it: impl Iterator<Item = &'a NavNode> + Clone,
    col: u16,
    cur_rect: egui::Rect,
    step: i32, // -1 left, 1 right
) -> Option<&'a NavNode> {
    let target_col = (col as i32 + step) as u16;
    let yc = cur_rect.center().y;
    it.clone()
        .filter(|n| n.enabled && n.col == target_col)
        .min_by(|a, b| {
            let da = (a.rect.center().y - yc).abs();
            let db = (b.rect.center().y - yc).abs();
            da.partial_cmp(&db).unwrap()
        })
}

// Small ergonomic helper: register a widget for nav inline
pub trait NavRegExt {
    fn nav(&self, nav: &mut NavigationSystem, col: u16, row: u16);
    fn nav_text(&self, nav: &mut NavigationSystem, col: u16, row: u16);
}

impl NavRegExt for egui::Response {
    fn nav(&self, nav: &mut NavigationSystem, col: u16, row: u16) {
        nav.register(self, col, row);
    }
    fn nav_text(&self, nav: &mut NavigationSystem, col: u16, row: u16) {
        nav.register_text(self, col, row);
    }
}

#[derive(Clone, Copy)]
enum ClickPhase {
    Press(egui::Pos2),
    Release(egui::Pos2),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Generic,
    TextInput,
}
