use std::time::Duration;

use winit::event::WindowEvent;

use super::MidiPlayer;
use crate::{context::Context, utils::window::WinitEvent};

pub enum RewindController {
    Keyboard { speed: i64, was_paused: bool },
    Mouse { was_paused: bool },
    None,
}

impl RewindController {
    pub fn new() -> Self {
        Self::None
    }

    pub fn is_rewinding(&self) -> bool {
        !matches!(self, RewindController::None)
    }

    pub fn is_keyboard_rewinding(&self) -> bool {
        matches!(self, RewindController::Keyboard { .. })
    }

    pub fn is_mouse_rewinding(&self) -> bool {
        matches!(self, RewindController::Mouse { .. })
    }

    pub fn start_mouse_rewind(&mut self, player: &mut MidiPlayer) {
        let was_paused = player.is_paused();
        self.start_rewind(player, RewindController::Mouse { was_paused });
    }

    fn start_keyboard_rewind(&mut self, player: &mut MidiPlayer, speed: i64) {
        let was_paused = player.is_paused();
        self.start_rewind(player, RewindController::Keyboard { speed, was_paused });
    }

    fn start_rewind(&mut self, player: &mut MidiPlayer, controller: RewindController) {
        player.pause();
        *self = controller;
    }

    pub fn stop_rewind(&mut self, player: &mut MidiPlayer) {
        let controller = std::mem::replace(self, RewindController::None);

        let was_paused = match controller {
            RewindController::Keyboard { was_paused, .. } => Some(was_paused),
            RewindController::Mouse { was_paused } => Some(was_paused),
            RewindController::None => None,
        };

        if was_paused == Some(false) {
            player.resume();
        }
    }

    #[profiling::function]
    pub fn update(&self, player: &mut MidiPlayer, ctx: &Context, delta: Duration) {
        if let RewindController::Keyboard { speed, .. } = self {
            let v = if ctx.window_state.modifiers_state.shift_key() {
                *speed * 2
            } else if ctx.window_state.modifiers_state.control_key() {
                *speed / 2
            } else {
                *speed
            };

            player.rewind((100.0 * v as f32 * delta.as_secs_f32()).round() as i64);
        }
    }

    pub fn handle_window_event(&mut self, event: &WindowEvent, player: &mut MidiPlayer) {
        use winit::keyboard::{Key, NamedKey};

        if event.key_pressed(Key::Named(NamedKey::ArrowLeft)) {
            if !self.is_rewinding() {
                self.start_keyboard_rewind(player, -100);
            }
            return;
        }

        if event.key_pressed(Key::Named(NamedKey::ArrowRight)) {
            if !self.is_rewinding() {
                self.start_keyboard_rewind(player, 100);
            }
            return;
        }

        if self.is_keyboard_rewinding()
            && (event.key_released(Key::Named(NamedKey::ArrowLeft))
                || event.key_released(Key::Named(NamedKey::ArrowRight)))
        {
            self.stop_rewind(player);
        }
    }
}
