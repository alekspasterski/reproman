use gilrs::{Gilrs, Event, Button, Axis};
use std::collections::HashMap;

pub struct GamepadManager {
    gilrs: Gilrs,
    connected_gamepads: HashMap<gilrs::GamepadId, GamepadState>,
    active_gamepad: Option<gilrs::GamepadId>,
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
        })
    }

    pub fn list_gamepads (&self) {
        for (_id, gamepad) in self.gilrs.gamepads() {
            println!("{} is {:?}", gamepad.name(), gamepad.power_info());
        }
    }

    pub fn update(&mut self) {
        // Process all pending events
        // println!("Checking gamepad state for updates");
        while let Some(Event { id, event, time, .. }) = self.gilrs.next_event() {
            // println!("{:?} New event from {}: {:?}", time, id, event);
            let state = self.connected_gamepads.entry(id).or_insert_with(|| {
                GamepadState::default()
            });

            state.last_activity = std::time::Instant::now();

            match event {
                gilrs::EventType::ButtonPressed(button, _) => {
                    state.buttons.insert(button, true);
                    self.active_gamepad = Some(id);
                }
                gilrs::EventType::ButtonReleased(button, _) => {
                    state.buttons.insert(button, false);
                }
                gilrs::EventType::AxisChanged(axis, value, _) => {
                    state.axes.insert(axis, value);
                    self.active_gamepad = Some(id);
                }
                gilrs::EventType::Connected => {
                    println!("Gamepad connected: {}", self.gilrs.gamepad(id).name());
                }
                gilrs::EventType::Disconnected => {
                    println!("Gamepad disconnected");
                    self.connected_gamepads.remove(&id);
                    if self.active_gamepad == Some(id) {
                        self.active_gamepad = None;
                    }
                }
                _ => {}
            }
        }
    }

    pub fn get_active_state(&self) -> Option<&GamepadState> {
        self.active_gamepad
            .and_then(|id| self.connected_gamepads.get(&id))
    }
}
