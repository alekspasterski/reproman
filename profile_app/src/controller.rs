use gilrs::{Axis, Button, Event, Gilrs};
use std::collections::HashMap;

#[derive(Copy, Clone, Debug)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Activate,
    Back,
    NextTab,
    PrevTab,
}

pub struct GamepadManager {
    gilrs: Gilrs,
    connected_gamepads: HashMap<gilrs::GamepadId, GamepadState>,
    active_gamepad: Option<gilrs::GamepadId>,
    hold: HoldRepeat,
}

#[derive(Clone)]
pub struct GamepadState {
    buttons: HashMap<Button, bool>,
    axes: HashMap<Axis, f32>,
    last_activity: std::time::Instant,
}

impl Default for GamepadState {
    fn default() -> Self {
        Self {
            buttons: HashMap::default(),
            axes: HashMap::default(),
            last_activity: std::time::Instant::now(), // Use current time as default
        }
    }
}

impl GamepadState {
        pub fn button_pressed(&self, button: Button) -> bool {
        self.buttons.get(&button).copied().unwrap_or(false)
    }
}

impl GamepadManager {
    pub fn new() -> Result<Self, gilrs::Error> {
        let gilrs = Gilrs::new()?;
        Ok(Self {
            gilrs,
            connected_gamepads: HashMap::new(),
            active_gamepad: None,
            hold: HoldRepeat::new(),
        })
    }

    pub fn list_gamepads (&self) {
        for (_id, gamepad) in self.gilrs.gamepads() {
            println!("{} is {:?}", gamepad.name(), gamepad.power_info());
        }
    }

    /// Drain gilrs events and emit high-level actions with hold-repeat
    pub fn take_actions(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        while let Some(Event { id, event, .. }) = self.gilrs.next_event() {
            let state = self
                .connected_gamepads
                .entry(id)
                .or_insert_with(GamepadState::default);
            state.last_activity = std::time::Instant::now();

            use gilrs::EventType as E;
            match event {
                E::ButtonPressed(b, _) => {
                    state.buttons.insert(b, true);
                    self.active_gamepad = Some(id);
                    match b {
                        Button::DPadUp => out.push(Action::Up),
                        Button::DPadDown => out.push(Action::Down),
                        Button::DPadLeft => out.push(Action::Left),
                        Button::DPadRight => out.push(Action::Right),
                        Button::South => out.push(Action::Activate),   // A
                        Button::East => out.push(Action::Back),        // B
                        Button::LeftTrigger => out.push(Action::PrevTab),
                        Button::RightTrigger => out.push(Action::NextTab),
                        _ => {}
                    }
                    self.hold.note_pressed(b);
                }
                E::ButtonReleased(b, _) => {
                    state.buttons.insert(b, false);
                    self.hold.note_released(b);
                }
                // E::AxisChanged(Axis::LeftStickY, v, _) => {
                //     self.active_gamepad = Some(id);
                //     state.axes.insert(Axis::LeftStickY, v);
                //     if v < -0.6 { out.push(Action::Up); }
                //     if v > 0.6 { out.push(Action::Down); }
                // }
                // E::AxisChanged(Axis::LeftStickX, v, _) => {
                //     self.active_gamepad = Some(id);
                //     state.axes.insert(Axis::LeftStickX, v);
                //     if v < -0.6 { out.push(Action::Left); }
                //     if v > 0.6 { out.push(Action::Right); }
                // }
                E::Connected => {
                    println!("Gamepad connected: {}", self.gilrs.gamepad(id).name());
                }
                E::Disconnected => {
                    println!("Gamepad disconnected");
                    self.connected_gamepads.remove(&id);
                    if self.active_gamepad == Some(id) {
                        self.active_gamepad = None;
                    }
                }
                _ => {}
            }
        }

        // repeats for D-pad directions
        if let Some(id) = self.active_gamepad {
            if let Some(state) = self.connected_gamepads.get(&id) {
                for &(b, act) in &[
                    (Button::DPadUp, Action::Up),
                    (Button::DPadDown, Action::Down),
                    (Button::DPadLeft, Action::Left),
                    (Button::DPadRight, Action::Right),
                ] {
                    if state.button_pressed(b) && self.hold.should_repeat(b) {
                        out.push(act);
                    }
                }
            }
        }

        out
    }

    pub fn get_active_state(&self) -> Option<&GamepadState> {
        self.active_gamepad
            .and_then(|id| self.connected_gamepads.get(&id))
    }
}

struct HoldRepeat {
    pressed_at: HashMap<Button, std::time::Instant>,
    last_emit: HashMap<Button, std::time::Instant>,
    initial: std::time::Duration,
    repeat: std::time::Duration,
}

impl HoldRepeat {
    fn new() -> Self {
        Self {
            pressed_at: HashMap::new(),
            last_emit: HashMap::new(),
            initial: std::time::Duration::from_millis(250),
            repeat: std::time::Duration::from_millis(90),
        }
    }
    fn note_pressed(&mut self, b: Button) {
        let now = std::time::Instant::now();
        self.pressed_at.insert(b, now);
        self.last_emit.insert(b, now);
    }
    fn note_released(&mut self, b: Button) {
        self.pressed_at.remove(&b);
        self.last_emit.remove(&b);
    }
    fn should_repeat(&mut self, b: Button) -> bool {
        let now = std::time::Instant::now();
        let Some(pressed_time) = self.pressed_at.get(&b).copied() else { return false; };
        let Some(last_emit) = self.last_emit.get(&b).copied() else { return false; };
        let since_pressed = now.saturating_duration_since(pressed_time);
        if since_pressed < self.initial {
            return false;
        }
        if now.saturating_duration_since(last_emit) >= self.repeat {
            self.last_emit.insert(b, now);
            return true;
        }
        false
    }
}
