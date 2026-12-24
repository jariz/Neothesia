use nuon::{Point, Ui};
use winit::event::{Touch, TouchPhase};

use super::MenuScene;
use crate::{context::Context, utils::window::WindowState};

pub(super) struct MenuTouch {
    id: nuon::Id,
    start: Point,
    last: Point,
    gesture: Gesture,
}

enum Gesture {
    Pending,
    Scroll,
    Drag,
}

impl MenuTouch {
    fn moved(&mut self, ui: &mut Ui, pos: Point) {
        let delta = pos - self.last;
        // Defer presses until we can distinguish taps and slider drags from swipes.
        if matches!(self.gesture, Gesture::Pending) {
            if delta.length() < 8.0 {
                return;
            }
            self.gesture = if delta.y.abs() > delta.x.abs() {
                Gesture::Scroll
            } else {
                ui.touch_start(self.id, self.start);
                Gesture::Drag
            };
        }
        if matches!(self.gesture, Gesture::Scroll) {
            ui.pan_at(self.start, delta.y);
        } else {
            ui.touch_move(self.id, pos);
        }
        self.last = pos;
    }
}

impl MenuScene {
    pub(super) fn handle_touch(&mut self, window: &WindowState, touch: &Touch) {
        let location = touch.location.to_logical::<f32>(window.scale_factor);
        let pos = Point::new(location.x, location.y);
        let id = nuon::Id::hash((touch.device_id, touch.id));
        if touch.phase == TouchPhase::Started {
            let bounds = window.menu_bounds();
            let gesture = if bounds.contains(pos) && pos.x >= bounds.max_x() - nuon::SCROLLBAR_WIDTH
            {
                self.nuon.touch_start(id, pos);
                Gesture::Drag
            } else {
                Gesture::Pending
            };
            self.touches.push(MenuTouch {
                id,
                start: pos,
                last: pos,
                gesture,
            });
            return;
        }
        let Some(index) = self.touches.iter().position(|t| t.id == id) else {
            return;
        };
        let active = &mut self.touches[index];
        match touch.phase {
            TouchPhase::Started => {}
            TouchPhase::Moved => active.moved(&mut self.nuon, pos),
            TouchPhase::Ended => {
                active.moved(&mut self.nuon, pos);
                if matches!(active.gesture, Gesture::Pending) {
                    self.nuon.touch_start(id, active.start);
                }
                self.nuon.touch_end(id, pos);
                self.touches.swap_remove(index);
            }
            TouchPhase::Cancelled => {
                self.nuon.touch_cancel(id);
                self.touches.swap_remove(index);
            }
        }
    }

    pub(super) fn cancel_input(&mut self, ctx: &Context) {
        self.touches.clear();
        self.nuon.cancel_input();
        self.preview = None;
        self.piano_input.release_all(|message| {
            ctx.output_manager
                .connection()
                .midi_event(0.into(), message);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipe_over_a_control_moves_only_the_page() {
        let mut ui = Ui::new();
        let page = nuon::scroll("page").scissor_size(100.0, 100.0);
        let frame = |ui: &mut Ui, expected_y: f32| {
            page.build(ui, |ui| {
                assert_eq!(ui.translation_stack.offset().y, expected_y);
                assert_eq!(nuon::scroll_area().size(100.0, 200.0).build(ui), 0.0);
                let control = nuon::click_area("control").size(100.0, 200.0).build(ui);
                assert!(!control.is_pressed() && !control.is_clicked());
                nuon::translate().y(200.0).add_to_current(ui);
            });
            ui.done();
        };
        ui.mouse_move(50.0, 70.0);
        let mut touch = MenuTouch {
            id: 1.into(),
            start: Point::new(50.0, 70.0),
            last: Point::new(50.0, 70.0),
            gesture: Gesture::Pending,
        };
        frame(&mut ui, 0.0);
        touch.moved(&mut ui, Point::new(51.0, 67.0));
        frame(&mut ui, 0.0);
        touch.moved(&mut ui, Point::new(51.0, 55.0));
        touch.moved(&mut ui, Point::new(51.0, 20.0));
        frame(&mut ui, -50.0);
        touch.moved(&mut ui, Point::new(50.0, 80.0));
        frame(&mut ui, 0.0);
    }
}
