//! Controller navigation (Xbox/PlayStation pads, Steam Deck via Steam Input).
//!
//! A background thread reads the controller with `gilrs` and turns it into
//! [`Action`]s. The app feeds them into egui: the D-pad / left stick move the
//! keyboard focus spatially (egui's own focus navigation), Ⓐ "presses" the
//! focused widget (Enter), Ⓑ is Escape/back, the right stick scrolls.
//!
//! | Button        | Action                         |
//! |---------------|--------------------------------|
//! | D-pad / L-stick | move focus                   |
//! | Ⓐ (South)     | activate                       |
//! | Ⓑ (East)      | back / close dialog            |
//! | Ⓨ (North), ☰ Start | play / install (main button) |
//! | Ⓧ (West)      | add games (catalog)            |
//! | LB / RB       | previous / next game           |
//! | LT / RT       | previous / next page           |
//! | R-stick       | scroll                         |

use eframe::egui;
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Move(Dir),
    Activate,
    Back,
    Primary,
    Catalog,
    PrevGame,
    NextGame,
    PrevPage,
    NextPage,
    /// Scroll speed (points per event, + = content down).
    Scroll(f32),
    Connected(bool),
}

const FIRST_REPEAT: Duration = Duration::from_millis(380);
const REPEAT: Duration = Duration::from_millis(110);
const STICK_ON: f32 = 0.55;
const STICK_OFF: f32 = 0.35;
const SCROLL_DEADZONE: f32 = 0.2;

/// Direction held via D-pad or stick, with auto-repeat.
#[derive(Default)]
struct Held {
    dir: Option<Dir>,
    next: Option<Instant>,
}

impl Held {
    fn press(&mut self, dir: Dir, out: &mut Vec<Action>) {
        if self.dir != Some(dir) {
            self.dir = Some(dir);
            self.next = Some(Instant::now() + FIRST_REPEAT);
            out.push(Action::Move(dir));
        }
    }
    fn release(&mut self, dir: Dir) {
        if self.dir == Some(dir) {
            self.dir = None;
            self.next = None;
        }
    }
    fn tick(&mut self, out: &mut Vec<Action>) {
        if let (Some(dir), Some(next)) = (self.dir, self.next) {
            if Instant::now() >= next {
                out.push(Action::Move(dir));
                self.next = Some(Instant::now() + REPEAT);
            }
        }
    }
}

/// Controller input reduced to what the mapping needs (testable without a device).
#[derive(Debug, Clone, Copy)]
enum Input {
    Pressed(gilrs::Button),
    Released(gilrs::Button),
    Axis(gilrs::Axis, f32),
    Connected,
    Disconnected,
}

fn input_of(ev: &gilrs::EventType) -> Option<Input> {
    use gilrs::EventType;
    Some(match ev {
        EventType::ButtonPressed(b, _) => Input::Pressed(*b),
        EventType::ButtonReleased(b, _) => Input::Released(*b),
        EventType::AxisChanged(a, v, _) => Input::Axis(*a, *v),
        EventType::Connected => Input::Connected,
        EventType::Disconnected => Input::Disconnected,
        _ => return None,
    })
}

/// Map one controller event to actions (pure, unit-tested).
fn map_event(
    ev: &Input,
    held: &mut Held,
    stick: &mut (f32, f32),
    scroll: &mut f32,
    out: &mut Vec<Action>,
) {
    use gilrs::{Axis, Button};
    match ev {
        Input::Pressed(b) => match b {
            Button::DPadUp => held.press(Dir::Up, out),
            Button::DPadDown => held.press(Dir::Down, out),
            Button::DPadLeft => held.press(Dir::Left, out),
            Button::DPadRight => held.press(Dir::Right, out),
            Button::South => out.push(Action::Activate),
            Button::East => out.push(Action::Back),
            Button::North | Button::Start => out.push(Action::Primary),
            Button::West => out.push(Action::Catalog),
            Button::LeftTrigger => out.push(Action::PrevGame),
            Button::RightTrigger => out.push(Action::NextGame),
            Button::LeftTrigger2 => out.push(Action::PrevPage),
            Button::RightTrigger2 => out.push(Action::NextPage),
            _ => {}
        },
        Input::Released(b) => match b {
            Button::DPadUp => held.release(Dir::Up),
            Button::DPadDown => held.release(Dir::Down),
            Button::DPadLeft => held.release(Dir::Left),
            Button::DPadRight => held.release(Dir::Right),
            _ => {}
        },
        Input::Axis(axis, v) => match axis {
            Axis::LeftStickX | Axis::LeftStickY => {
                if *axis == Axis::LeftStickX {
                    stick.0 = *v;
                } else {
                    stick.1 = *v;
                }
                let (x, y) = *stick;
                let dir = if x.abs() >= y.abs() {
                    if x > STICK_ON {
                        Some(Dir::Right)
                    } else if x < -STICK_ON {
                        Some(Dir::Left)
                    } else {
                        None
                    }
                } else if y > STICK_ON {
                    Some(Dir::Up) // gilrs: +Y = up
                } else if y < -STICK_ON {
                    Some(Dir::Down)
                } else {
                    None
                };
                match dir {
                    Some(d) => held.press(d, out),
                    None if x.abs() < STICK_OFF && y.abs() < STICK_OFF => {
                        if let Some(d) = held.dir {
                            held.release(d);
                        }
                    }
                    None => {}
                }
            }
            Axis::RightStickY => *scroll = if v.abs() > SCROLL_DEADZONE { *v } else { 0.0 },
            _ => {}
        },
        Input::Connected => out.push(Action::Connected(true)),
        Input::Disconnected => out.push(Action::Connected(false)),
    }
}

/// Start the reader thread. Returns the action channel (None = no controller support).
pub fn spawn(ctx: egui::Context) -> Option<mpsc::Receiver<Action>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("gamepad".into())
        .spawn(move || {
            let Ok(mut gilrs) = gilrs::Gilrs::new() else {
                return;
            };
            if gilrs.gamepads().next().is_some() {
                let _ = tx.send(Action::Connected(true));
                ctx.request_repaint();
            }
            let mut held = Held::default();
            let mut stick = (0.0f32, 0.0f32);
            let mut scroll = 0.0f32;
            loop {
                let busy = held.dir.is_some() || scroll != 0.0;
                let timeout = if busy {
                    Duration::from_millis(16)
                } else {
                    Duration::from_millis(250)
                };
                let mut out = Vec::new();
                let mut handle = |ev: gilrs::Event, out: &mut Vec<Action>| {
                    if let Some(input) = input_of(&ev.event) {
                        map_event(&input, &mut held, &mut stick, &mut scroll, out);
                    }
                };
                if let Some(ev) = gilrs.next_event_blocking(Some(timeout)) {
                    handle(ev, &mut out);
                    while let Some(ev) = gilrs.next_event() {
                        handle(ev, &mut out);
                    }
                }
                held.tick(&mut out);
                if scroll != 0.0 {
                    // ~60 events/s while the stick is deflected
                    out.push(Action::Scroll(-scroll * 22.0));
                }
                if !out.is_empty() {
                    for a in out {
                        if tx.send(a).is_err() {
                            return; // app closed
                        }
                    }
                    ctx.request_repaint();
                }
            }
        })
        .ok()?;
    Some(rx)
}

/// Next scripted action from `GACHAHUB_GAMEPAD_SCRIPT` (developer aid).
pub fn script_step(ctx: &egui::Context) -> Option<Action> {
    use std::sync::Mutex;
    static SCRIPT: Mutex<Option<(Vec<Action>, f64)>> = Mutex::new(None);
    let mut guard = SCRIPT.lock().ok()?;
    if guard.is_none() {
        let raw = std::env::var("GACHAHUB_GAMEPAD_SCRIPT").ok()?;
        let actions = raw
            .split(',')
            .filter_map(|t| {
                Some(match t.trim() {
                    "up" => Action::Move(Dir::Up),
                    "down" => Action::Move(Dir::Down),
                    "left" => Action::Move(Dir::Left),
                    "right" => Action::Move(Dir::Right),
                    "a" => Action::Activate,
                    "b" => Action::Back,
                    "y" => Action::Primary,
                    "x" => Action::Catalog,
                    "lb" => Action::PrevGame,
                    "rb" => Action::NextGame,
                    "lt" => Action::PrevPage,
                    "rt" => Action::NextPage,
                    "connect" => Action::Connected(true),
                    _ => return None,
                })
            })
            .rev()
            .collect();
        *guard = Some((actions, 1.5));
    }
    let (queue, next) = guard.as_mut()?;
    let now = ctx.input(|i| i.time);
    ctx.request_repaint_after(Duration::from_millis(100));
    if now < *next {
        return None;
    }
    *next = now + 0.3;
    queue.pop()
}

/// Turn actions that egui understands into input events; everything else is
/// returned for the app to handle (switch game/page, primary action, …).
pub fn apply(ctx: &egui::Context, raw: &mut egui::RawInput, actions: Vec<Action>) -> Vec<Action> {
    let mut rest = Vec::new();
    let key = |raw: &mut egui::RawInput, key: egui::Key| {
        for pressed in [true, false] {
            raw.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
    };
    for a in actions {
        match a {
            Action::Move(d) => {
                // egui's own spatial focus navigation reacts to arrow keys;
                // with nothing focused yet, Tab focuses the first widget.
                let k = if ctx.memory(|m| m.focused().is_none()) {
                    egui::Key::Tab
                } else {
                    match d {
                        Dir::Up => egui::Key::ArrowUp,
                        Dir::Down => egui::Key::ArrowDown,
                        Dir::Left => egui::Key::ArrowLeft,
                        Dir::Right => egui::Key::ArrowRight,
                    }
                };
                key(raw, k);
                rest.push(a);
            }
            Action::Activate => key(raw, egui::Key::Enter),
            Action::Back => {
                key(raw, egui::Key::Escape);
                rest.push(a);
            }
            Action::Scroll(dy) => raw.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, dy),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            }),
            other => rest.push(other),
        }
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use gilrs::{Axis, Button};

    #[test]
    fn maps_buttons_sticks_and_repeat() {
        let (mut held, mut stick, mut scroll, mut out) =
            (Held::default(), (0.0, 0.0), 0.0, Vec::new());
        let mut ev = |e: Input, out: &mut Vec<Action>, held: &mut Held| {
            map_event(&e, held, &mut stick, &mut scroll, out)
        };
        ev(Input::Pressed(Button::South), &mut out, &mut held);
        ev(Input::Pressed(Button::RightTrigger), &mut out, &mut held);
        ev(Input::Pressed(Button::DPadDown), &mut out, &mut held);
        // holding down: one move now, repeats later
        held.tick(&mut out);
        assert_eq!(
            out,
            vec![Action::Activate, Action::NextGame, Action::Move(Dir::Down)]
        );
        held.next = Some(Instant::now() - Duration::from_millis(1));
        held.tick(&mut out);
        assert_eq!(out.last(), Some(&Action::Move(Dir::Down)));
        ev(Input::Released(Button::DPadDown), &mut out, &mut held);
        assert!(held.dir.is_none());

        // left stick to the left, back to centre
        out.clear();
        ev(Input::Axis(Axis::LeftStickX, -0.9), &mut out, &mut held);
        assert_eq!(out, vec![Action::Move(Dir::Left)]);
        ev(Input::Axis(Axis::LeftStickX, -0.1), &mut out, &mut held);
        assert!(held.dir.is_none());
        // gilrs +Y is up
        ev(Input::Axis(Axis::LeftStickY, 0.8), &mut out, &mut held);
        assert_eq!(out.last(), Some(&Action::Move(Dir::Up)));
    }

    #[test]
    fn apply_turns_actions_into_egui_input() {
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        let rest = apply(
            &ctx,
            &mut raw,
            vec![
                Action::Activate,
                Action::Scroll(-20.0),
                Action::NextGame,
                Action::Back,
            ],
        );
        assert_eq!(rest, vec![Action::NextGame, Action::Back]);
        let keys: Vec<_> = raw
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key {
                    key, pressed: true, ..
                } => Some(*key),
                _ => None,
            })
            .collect();
        assert_eq!(keys, vec![egui::Key::Enter, egui::Key::Escape]);
        assert!(raw
            .events
            .iter()
            .any(|e| matches!(e, egui::Event::MouseWheel { .. })));
    }
}
