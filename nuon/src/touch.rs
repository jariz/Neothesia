use crate::{ClickAreaEvent, Id, Point, Rect, Ui};

struct Contact {
    id: Id,
    start: Point,
    pos: Point,
    new: bool,
    ended: bool,
    cancelled: bool,
    widget: Option<Id>,
    seen: bool,
}

#[derive(Default)]
pub(crate) struct Touches(Vec<Contact>);

impl Ui {
    pub fn touch_start(&mut self, id: impl Into<Id>, pos: Point) {
        let id = id.into();
        self.touch_cancel(id);
        self.touches.0.push(Contact {
            id,
            start: pos,
            pos,
            new: true,
            ended: false,
            cancelled: false,
            widget: None,
            seen: false,
        });
    }

    pub fn touch_move(&mut self, id: impl Into<Id>, pos: Point) {
        if let Some(touch) = self.touches.get(id.into()) {
            touch.pos = pos;
        }
    }

    pub fn touch_end(&mut self, id: impl Into<Id>, pos: Point) {
        if let Some(touch) = self.touches.get(id.into()) {
            touch.pos = pos;
            touch.ended = true;
        }
    }

    pub fn touch_cancel(&mut self, id: impl Into<Id>) {
        if let Some(touch) = self.touches.get(id.into()) {
            touch.cancelled = true;
            touch.ended = true;
        }
    }
}

impl Touches {
    fn get(&mut self, id: Id) -> Option<&mut Contact> {
        self.0.iter_mut().find(|t| t.id == id && !t.ended)
    }

    pub fn starts(&self) -> impl Iterator<Item = Point> + '_ {
        self.0
            .iter()
            .filter(|t| t.new && !t.cancelled)
            .map(|t| t.start)
    }

    pub fn check(&mut self, id: Id, rect: Rect, clip: Option<Rect>) -> Option<ClickAreaEvent> {
        // A drag stays with the widget under the initial press, even outside its bounds.
        let inside = |p| rect.contains(p) && clip.is_none_or(|r| r.contains(p));
        let mut event = None;
        for t in &mut self.0 {
            if t.widget == Some(id) && !t.seen {
                t.seen = true;
                let local_pos = (t.pos - rect.origin).to_point();
                event = Some(if t.ended {
                    ClickAreaEvent::PressEnd {
                        clicked: !t.cancelled && inside(t.pos),
                        local_pos,
                    }
                } else {
                    ClickAreaEvent::Idle {
                        hovered: false,
                        pressed: true,
                        local_pos,
                    }
                });
            }
        }
        for t in &mut self.0 {
            if t.new && !t.cancelled && t.widget.is_none() && inside(t.start) {
                // Don't let a second finger press a control underneath this one.
                if event.is_none() {
                    t.widget = Some(id);
                    t.seen = true;
                    event = Some(ClickAreaEvent::PressStart {
                        local_pos: (t.pos - rect.origin).to_point(),
                    });
                } else {
                    t.new = false;
                }
            }
        }
        event
    }

    pub fn done(&mut self) {
        self.0.retain_mut(|t| {
            // A tap between frames still needs its PressEnd on the next frame.
            let just_pressed = std::mem::take(&mut t.new);
            std::mem::take(&mut t.seen) && (just_pressed || !t.ended)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::click_area;

    #[test]
    fn crossed_drags_keep_their_own_controls_and_local_positions() {
        let mut ui = Ui::new();
        let left = click_area("left").size(40.0, 40.0);
        let right = click_area("right").x(40.0).size(40.0, 40.0);
        let a = Point::new(10.0, 10.0);
        let b = Point::new(65.0, 10.0);
        ui.touch_start(1, a);
        ui.touch_start(2, b);
        assert!(left.build(&mut ui).is_press_start());
        assert!(right.build(&mut ui).is_press_start());
        ui.done();
        ui.touch_move(1, b);
        ui.touch_move(2, a);
        assert_eq!(right.build(&mut ui).local_pos().x, -30.0);
        assert_eq!(left.build(&mut ui).local_pos().x, 65.0);
        ui.done();
        ui.touch_end(1, a);
        assert!(left.build(&mut ui).is_clicked());
        assert!(right.build(&mut ui).is_pressed());
        ui.done();
        ui.touch_move(2, b);
        ui.touch_cancel(2);
        let event = right.build(&mut ui);
        assert!(event.is_press_end() && !event.is_clicked());
    }

    #[test]
    fn short_tap_clicks_once_without_releasing_mouse_or_clicking_through() {
        let mut ui = Ui::new();
        let button = click_area("button").size(30.0, 30.0);
        let below = click_area("below").size(30.0, 30.0);
        let mouse = click_area("mouse").x(50.0).size(30.0, 30.0);
        ui.mouse_move(55.0, 10.0);
        ui.mouse_down();
        let pos = Point::new(12.0, 10.0);
        ui.touch_start(0, pos);
        ui.touch_end(0, pos);
        assert!(button.build(&mut ui).is_press_start());
        assert!(!below.build(&mut ui).is_pressed());
        assert!(mouse.build(&mut ui).is_press_start());
        ui.done();
        assert!(button.build(&mut ui).is_clicked());
        assert!(mouse.build(&mut ui).is_pressed());
        ui.done();
        assert!(!button.build(&mut ui).is_clicked());
        ui.mouse_up();
        assert!(mouse.build(&mut ui).is_clicked());
    }
}
