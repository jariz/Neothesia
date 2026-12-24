use nuon::{Point, Ui};
use winit::event::{Touch, TouchPhase};

use super::{MenuScene, Page};
use crate::utils::window::WindowState;

pub(super) struct MenuTouch {
    id: u64,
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
                ui.mouse_down();
                Gesture::Drag
            };
        }
        if matches!(self.gesture, Gesture::Scroll) {
            ui.pan(delta.y);
        } else {
            ui.mouse_move(pos.x, pos.y);
        }
        self.last = pos;
    }
}

impl MenuScene {
    pub(super) fn handle_touch(&mut self, window: &WindowState, touch: &Touch) -> bool {
        let location = touch.location.to_logical::<f32>(window.scale_factor);
        let pos = Point::new(location.x, location.y);
        let Some(active) = &mut self.touch else {
            if !matches!(self.state.current(), Page::Settings | Page::TrackSelection) {
                return false;
            }
            if touch.phase == TouchPhase::Started {
                self.nuon.mouse_move(pos.x, pos.y);
                let gesture = if pos.x >= window.logical_size.width - nuon::SCROLLBAR_WIDTH {
                    self.nuon.mouse_down();
                    Gesture::Drag
                } else {
                    Gesture::Pending
                };
                self.touch = Some(MenuTouch {
                    id: touch.id,
                    last: pos,
                    gesture,
                });
            }
            return true;
        };
        if active.id != touch.id {
            return true;
        }
        match touch.phase {
            TouchPhase::Started => {}
            TouchPhase::Moved => active.moved(&mut self.nuon, pos),
            TouchPhase::Ended => {
                active.moved(&mut self.nuon, pos);
                if matches!(active.gesture, Gesture::Pending) {
                    self.nuon.mouse_down();
                }
                self.nuon.mouse_up();
                self.touch = None;
            }
            TouchPhase::Cancelled => self.cancel_touch(),
        }
        true
    }

    pub(super) fn cancel_touch(&mut self) {
        if let Some(touch) = self.touch.take() {
            // Release outside the controls without pulling a horizontal slider to zero.
            self.nuon.mouse_move(touch.last.x, -1.0);
            self.nuon.mouse_up();
        }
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
            id: 1,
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
