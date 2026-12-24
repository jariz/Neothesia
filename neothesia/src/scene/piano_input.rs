use midi_file::midly::MidiMessage;
use nuon::{Point, Rect};
use piano_layout::KeyboardLayout;
use winit::event::{DeviceId, TouchPhase, WindowEvent};

use super::playing_scene::Keyboard;
use crate::{
    NeothesiaEvent,
    context::Context,
    utils::window::{WindowState, WinitEvent},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pointer {
    Mouse,
    Finger(DeviceId, u64),
}

#[derive(Default)]
pub(super) struct PianoInput {
    // Keep ownership even when a finger slides off the keyboard and back.
    held: Vec<(Pointer, Option<u8>)>,
}

pub(super) struct PianoArea {
    pub layout: KeyboardLayout,
    pub origin: Point,
    pub clip: Option<Rect>,
}

impl PianoArea {
    fn note_at(&self, pos: Point) -> Option<u8> {
        if self.clip.is_some_and(|clip| !clip.contains(pos)) {
            return None;
        }
        let local = (pos - self.origin).to_point();
        if !Rect::new(
            Point::zero(),
            (self.layout.width, self.layout.height).into(),
        )
        .contains(local)
        {
            return None;
        }
        let keys = &self.layout.keys;
        keys.iter()
            .filter(|k| k.kind().is_sharp())
            .chain(keys.iter().filter(|k| k.kind().is_neutral()))
            .find(|key| Rect::new(Point::new(key.x(), 0.0), key.size().into()).contains(local))
            .map(|key| self.layout.range.start() + key.id() as u8)
    }
}

impl PianoInput {
    pub fn handle(&mut self, keyboard: &Keyboard, ctx: &Context, event: &WindowEvent) -> bool {
        let area = PianoArea {
            layout: keyboard.layout().clone(),
            origin: Point::new(keyboard.pos().x, keyboard.pos().y),
            clip: None,
        };
        self.handle_area(&area, &ctx.window_state, event, |message| {
            let _ = ctx.proxy.send_event(NeothesiaEvent::MidiInput {
                channel: 0,
                message,
            });
        })
    }

    pub fn handle_area(
        &mut self,
        area: &PianoArea,
        window: &WindowState,
        event: &WindowEvent,
        send: impl FnMut(MidiMessage),
    ) -> bool {
        if matches!(event, WindowEvent::Focused(false)) {
            self.release_all(send);
            return false;
        }
        let (pointer, phase, pos) = if let WindowEvent::Touch(t) = event {
            let pos = t.location.to_logical::<f32>(window.scale_factor);
            (
                Pointer::Finger(t.device_id, t.id),
                t.phase,
                Point::new(pos.x, pos.y),
            )
        } else {
            let phase = if event.left_mouse_pressed() {
                TouchPhase::Started
            } else if event.left_mouse_released() {
                TouchPhase::Ended
            } else if event.cursor_moved() {
                TouchPhase::Moved
            } else {
                return false;
            };
            let pos = window.cursor_logical_position;
            (Pointer::Mouse, phase, Point::new(pos.x, pos.y))
        };
        self.update(pointer, phase, pos, area, send)
    }

    fn update(
        &mut self,
        pointer: Pointer,
        phase: TouchPhase,
        pos: Point,
        area: &PianoArea,
        mut send: impl FnMut(MidiMessage),
    ) -> bool {
        let index = self.held.iter().position(|(id, _)| *id == pointer);
        if index.is_none() && phase != TouchPhase::Started {
            return false;
        }
        let ended = matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled);
        let note = if ended { None } else { area.note_at(pos) };
        if index.is_none() && note.is_none() {
            return false;
        }
        let old = index.and_then(|i| self.held.swap_remove(i).1);
        // Only the first press and the last release of a shared key reach MIDI.
        if old != note {
            if let Some(key) = old
                && !self.is_pressed(key)
            {
                send(note_off(key));
            }
            if let Some(key) = note
                && !self.is_pressed(key)
            {
                send(MidiMessage::NoteOn {
                    key: key.into(),
                    vel: 100.into(),
                });
            }
        }
        if !ended {
            self.held.push((pointer, note));
        }
        true
    }

    pub fn is_pressed(&self, key: u8) -> bool {
        self.held.iter().any(|(_, note)| *note == Some(key))
    }

    pub fn release_all(&mut self, mut send: impl FnMut(MidiMessage)) {
        while let Some((_, note)) = self.held.pop() {
            if let Some(key) = note
                && !self.is_pressed(key)
            {
                send(note_off(key));
            }
        }
    }
}

fn note_off(key: u8) -> MidiMessage {
    MidiMessage::NoteOff {
        key: key.into(),
        vel: 0.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::*;
    use piano_layout::{KeyboardRange, Sizing};

    fn area() -> PianoArea {
        PianoArea {
            layout: KeyboardLayout::from_range(
                Sizing::new(20.0, 100.0),
                KeyboardRange::new(60..72),
            ),
            origin: Point::new(100.0, 50.0),
            clip: None,
        }
    }

    fn finger(id: u64) -> Pointer {
        Pointer::Finger(DeviceId::dummy(), id)
    }

    fn on(key: u8) -> MidiMessage {
        MidiMessage::NoteOn {
            key: key.into(),
            vel: 100.into(),
        }
    }

    #[test]
    fn corner_padding_does_not_trigger_the_outer_keys() {
        let mut area = area();
        area.layout = area.layout.with_horizontal_padding(25.0, 10.0);
        let hit = |x| area.note_at(Point::new(x, 145.0));
        assert_eq!(hit(124.0), None);
        assert_eq!(hit(130.0), Some(60));
        assert_eq!(hit(260.0), Some(71));
        assert_eq!(hit(268.0), None);
    }

    #[test]
    fn independent_fingers_slide_share_and_cancel() {
        let mut input = PianoInput::default();
        let area = area();
        let mut messages = vec![];
        let mut touch = |id, phase, x| {
            assert!(
                input.update(finger(id), phase, Point::new(x, 145.0), &area, |m| messages
                    .push(m))
            );
        };
        touch(3, Started, 110.0);
        touch(7, Started, 150.0);
        touch(3, Moved, 130.0);
        touch(3, Moved, 150.0);
        touch(7, Ended, 150.0);
        touch(3, Cancelled, 0.0);
        assert_eq!(
            messages,
            [
                on(60),
                on(64),
                note_off(60),
                on(62),
                note_off(62),
                note_off(64)
            ]
        );
    }

    #[test]
    fn captured_finger_can_leave_and_return_but_a_toolbar_drag_cannot_play() {
        let mut input = PianoInput::default();
        let mut area = area();
        area.clip = Some(Rect::new(Point::new(100.0, 50.0), (140.0, 80.0).into()));
        let black = Point::new(120.0, 60.0);
        let outside = Point::new(120.0, 145.0);
        let mut messages = vec![];
        let mut send = |m| messages.push(m);
        assert!(!input.update(finger(1), Started, outside, &area, &mut send));
        assert!(!input.update(finger(1), Moved, black, &area, &mut send));
        assert!(input.update(finger(2), Started, black, &area, &mut send));
        assert!(input.update(finger(2), Moved, outside, &area, &mut send));
        assert!(input.update(finger(2), Moved, black, &area, &mut send));
        assert!(input.update(Pointer::Mouse, Started, black, &area, &mut send));
        input.release_all(&mut send);
        assert!(!input.update(finger(2), Moved, black, &area, &mut send));
        assert_eq!(messages, [on(61), note_off(61), on(61), note_off(61)]);
    }
}
