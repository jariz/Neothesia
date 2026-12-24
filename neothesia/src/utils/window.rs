use winit::{
    dpi::{LogicalPosition, PhysicalPosition},
    event::{ElementState, KeyEvent, MouseButton},
    keyboard::{Key, ModifiersState},
};

use winit::{
    dpi::{LogicalSize, PhysicalSize},
    event::WindowEvent,
};

#[derive(Default, Clone, Copy, PartialEq)]
pub struct SideCutout {
    pub depth: i32,
    pub start: i32,
    pub end: i32,
}

impl SideCutout {
    fn inset(self, top: f32, bottom: f32) -> i32 {
        if self.start == self.end || ((self.start as f32) < bottom && self.end as f32 > top) {
            self.depth
        } else {
            0
        }
    }
}

/// Physical pixels in window coordinates, independent of transient system bars.
#[derive(Default, Clone, Copy, PartialEq)]
pub struct DisplayInsets {
    pub top: i32,
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
    pub left_cutout: SideCutout,
    pub right_cutout: SideCutout,
    pub top_left_radius: i32,
    pub top_right_radius: i32,
}

impl DisplayInsets {
    fn band(self, width: f32, scale: f32, y: f32, bottom: f32, corners: bool) -> nuon::Rect {
        let top = y * scale;
        let mut left = self.left.max(self.left_cutout.inset(top, bottom * scale));
        let mut right = self.right.max(self.right_cutout.inset(top, bottom * scale));
        if corners {
            left = left.max(self.top_left_radius);
            right = right.max(self.top_right_radius);
        }
        nuon::Rect::new(
            (left as f32 / scale, y).into(),
            (
                (width - (left + right) as f32 / scale).max(0.0),
                (bottom - y).max(0.0),
            )
                .into(),
        )
    }
}

pub struct WindowState {
    pub physical_size: PhysicalSize<u32>,
    pub logical_size: LogicalSize<f32>,
    pub insets: DisplayInsets,

    pub scale_factor: f64,

    pub cursor_physical_position: PhysicalPosition<f64>,
    pub cursor_logical_position: LogicalPosition<f32>,

    pub focused: bool,

    pub modifiers_state: ModifiersState,
    pub left_mouse_btn: bool,
    pub right_mouse_btn: bool,
}

impl WindowState {
    pub fn new(window: &winit::window::Window) -> Self {
        Self::from_size(window.inner_size(), window.scale_factor())
    }

    fn from_size(physical_size: PhysicalSize<u32>, scale_factor: f64) -> Self {
        let logical_size = physical_size.to_logical::<f32>(scale_factor);
        let cursor_physical_position = PhysicalPosition::new(0.0, 0.0);
        let cursor_logical_position = LogicalPosition::new(0.0, 0.0);

        Self {
            physical_size,
            logical_size,
            insets: DisplayInsets::default(),

            scale_factor,

            cursor_physical_position,
            cursor_logical_position,

            focused: false,

            modifiers_state: ModifiersState::default(),
            left_mouse_btn: false,
            right_mouse_btn: false,
        }
    }

    pub fn menu_bounds(&self) -> nuon::Rect {
        let scale = self.scale_factor as f32;
        self.insets.band(
            self.logical_size.width,
            scale,
            self.insets.top as f32 / scale,
            self.logical_size.height - self.insets.bottom as f32 / scale,
            true,
        )
    }

    pub fn toolbar_bounds(&self, height: f32) -> nuon::Rect {
        let scale = self.scale_factor as f32;
        let top = self.insets.top as f32 / scale;
        self.insets
            .band(self.logical_size.width, scale, top, top + height, true)
    }

    pub fn footer_bounds(&self, height: f32) -> nuon::Rect {
        let scale = self.scale_factor as f32;
        let bottom = self.logical_size.height - self.insets.bottom as f32 / scale;
        self.insets.band(
            self.logical_size.width,
            scale,
            bottom - height,
            bottom,
            false,
        )
    }

    pub fn keyboard_bounds(&self) -> nuon::Rect {
        let scale = self.scale_factor as f32;
        let height = self.logical_size.height;
        // The waterfall ends at the top of the keyboard, 80% down the window.
        self.insets.band(
            self.logical_size.width,
            scale,
            height * 0.8,
            height - self.insets.bottom as f32 / scale,
            false,
        )
    }

    pub fn window_event(&mut self, event: &WindowEvent) {
        match event {
            // Windows sets size to 0 on minimise
            WindowEvent::Resized(ps) if ps.width > 0 && ps.height > 0 => {
                self.physical_size.width = ps.width;
                self.physical_size.height = ps.height;
                self.logical_size = ps.to_logical(self.scale_factor);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = *scale_factor;
                self.logical_size = self.physical_size.to_logical(self.scale_factor);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_physical_position = *position;
                self.cursor_logical_position = position.to_logical(self.scale_factor);
            }
            WindowEvent::Focused(f) => {
                self.focused = *f;
            }
            WindowEvent::ModifiersChanged(state) => {
                self.modifiers_state = state.state();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.left_mouse_btn = *state == ElementState::Pressed;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => {
                self.right_mouse_btn = *state == ElementState::Pressed;
            }
            _ => {}
        }
    }
}

#[allow(unused)]
pub trait WinitEvent {
    fn cursor_moved(&self) -> bool;
    fn redraw_requested(&self) -> bool;

    fn mouse_pressed(&self, btn: MouseButton) -> bool;
    fn mouse_released(&self, btn: MouseButton) -> bool;

    fn left_mouse_pressed(&self) -> bool {
        self.mouse_pressed(MouseButton::Left)
    }

    fn left_mouse_released(&self) -> bool {
        self.mouse_released(MouseButton::Left)
    }

    fn right_mouse_pressed(&self) -> bool {
        self.mouse_pressed(MouseButton::Right)
    }

    fn right_mouse_released(&self) -> bool {
        self.mouse_released(MouseButton::Right)
    }

    fn back_mouse_pressed(&self) -> bool {
        self.mouse_pressed(MouseButton::Back)
    }

    fn back_mouse_released(&self) -> bool {
        self.mouse_released(MouseButton::Back)
    }

    fn forward_mouse_pressed(&self) -> bool {
        self.mouse_pressed(MouseButton::Forward)
    }

    fn forward_mouse_released(&self) -> bool {
        self.mouse_released(MouseButton::Forward)
    }

    fn key_pressed(&self, key: Key<&str>) -> bool;
    fn key_released(&self, key: Key<&str>) -> bool;

    fn character_released(&self) -> Option<&str>;
}

impl WinitEvent for WindowEvent {
    fn cursor_moved(&self) -> bool {
        matches!(self, Self::CursorMoved { .. })
    }

    fn redraw_requested(&self) -> bool {
        matches!(self, Self::RedrawRequested { .. })
    }

    fn mouse_pressed(&self, btn: MouseButton) -> bool {
        match self {
            Self::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => button == &btn,
            _ => false,
        }
    }

    fn mouse_released(&self, btn: MouseButton) -> bool {
        match self {
            Self::MouseInput {
                state: ElementState::Released,
                button,
                ..
            } => button == &btn,
            _ => false,
        }
    }

    fn key_pressed(&self, key: Key<&str>) -> bool {
        match self {
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        state: ElementState::Pressed,
                        logical_key,
                        repeat: false,
                        ..
                    },
                ..
            } => logical_key.as_ref() == key,
            _ => false,
        }
    }

    fn key_released(&self, key: Key<&str>) -> bool {
        match self {
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        state: ElementState::Released,
                        logical_key,
                        repeat: false,
                        ..
                    },
                ..
            } => logical_key.as_ref() == key,
            _ => false,
        }
    }

    fn character_released(&self) -> Option<&str> {
        match self {
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        state: ElementState::Released,
                        logical_key: Key::Character(ch),
                        repeat: false,
                        ..
                    },
                ..
            } => Some(ch.as_str()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_only_insets_the_rows_it_intersects() {
        let mut window = WindowState::from_size(PhysicalSize::new(2400, 1080), 2.625);
        let full = window.logical_size.width;
        window.insets.left_cutout = SideCutout {
            depth: 136,
            start: 455,
            end: 600,
        };
        window.insets.top_left_radius = 47;
        assert_eq!(window.menu_bounds().min_x(), 136.0 / 2.625);
        assert_eq!(window.toolbar_bounds(75.0).min_x(), 47.0 / 2.625);
        assert_eq!(window.keyboard_bounds().width(), full);
        assert_eq!(window.footer_bounds(70.0).width(), full);
    }

    #[test]
    fn rotating_a_corner_cutout_moves_padding_between_toolbar_and_keyboard() {
        let mut window = WindowState::from_size(PhysicalSize::new(2000, 1000), 2.0);
        window.insets.left_cutout = SideCutout {
            depth: 100,
            start: 0,
            end: 100,
        };
        assert_eq!(window.toolbar_bounds(75.0).min_x(), 50.0);
        assert_eq!(window.keyboard_bounds().width(), 1000.0);

        window.insets.left_cutout = SideCutout::default();
        window.insets.right_cutout = SideCutout {
            depth: 100,
            start: 900,
            end: 1000,
        };
        assert_eq!(window.toolbar_bounds(75.0).width(), 1000.0);
        assert_eq!(window.keyboard_bounds().max_x(), 950.0);
        assert_eq!(window.footer_bounds(70.0).max_x(), 950.0);
    }
}
