#[derive(Clone, Copy)]
struct NavLinks {
    up: Option<usize>,
    down: Option<usize>,
    left: Option<usize>,
    right: Option<usize>,
}

impl Default for NavLinks {
    fn default() -> Self {
        Self {
            up: None,
            down: None,
            left: None,
            right: None,
        }
    }
}

struct NavNode {
    id: egui::Id,
    links: NavLinks,
    // Additional navigation metadata
    is_focusable: bool,
    priority: u32, // For sorting navigation order
}

pub struct NavigationSystem {
    nodes: Vec<NavNode>,
    current_focus: Option<usize>,
    focus_history: Vec<usize>,
}

impl NavigationSystem {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            current_focus: None,
            focus_history: Vec::new(),
        }
    }

    pub fn add_node(&mut self, id: egui::Id, is_focusable: bool) -> usize {
        let index = self.nodes.len();
        self.nodes.push(NavNode {
            id,
            links: NavLinks::default(),
            is_focusable,
            priority: 0,
        });
        index
    }

    pub fn link_nodes(&mut self, from: usize, direction: NavDirection, to: usize) {
        match direction {
            NavDirection::Up => self.nodes[from].links.up = Some(to),
            NavDirection::Down => self.nodes[from].links.down = Some(to),
            NavDirection::Left => self.nodes[from].links.left = Some(to),
            NavDirection::Right => self.nodes[from].links.right = Some(to),
        }
    }

    pub fn navigate(&mut self, direction: NavDirection) -> Option<egui::Id> {
        let current = self.current_focus?;
        let links = self.nodes[current].links;

        let next_index = match direction {
            NavDirection::Up => links.up,
            NavDirection::Down => links.down,
            NavDirection::Left => links.left,
            NavDirection::Right => links.right,
        }?;

        if self.nodes[next_index].is_focusable {
            self.current_focus = Some(next_index);
            Some(self.nodes[next_index].id)
        } else {
            None
        }
    }
}

enum NavDirection {
    Up,
    Down,
    Left,
    Right,
}
