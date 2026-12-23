//! The square control that clicks, holds, and swipes.

use companion::{Button, ButtonState, TouchPhase, TouchPoint};
use eframe::egui::{Id, Pos2, Rect, Response, Sense, Ui, Vec2, pos2, vec2};
use std::time::Duration;

use super::{
    glass::{self, Pane},
    icons::Icon,
    theme::Palette,
    widgets::{self, Hold},
};
use crate::controller::Command;

/// The width and height of the clickpad.
pub const SIZE: f32 = 224.0;
/// The radius of its corners.
const RADIUS: f32 = 32.0;
/// The diameter of the part that selects.
const CENTER_DIAMETER: f32 = 84.0;
/// The distance between the center and the symbols for directions.
const SYMBOL_DISTANCE: f32 = 82.0;
/// The size of the symbols for directions.
const SYMBOL_SIZE: f32 = 16.0;
/// The diameter of the highlight around a symbol, which is almost as large as the round buttons.
const HIGHLIGHT_DIAMETER: f32 = 48.0;
/// The diameter of the mark that follows a swipe.
const SWIPE_MARK_DIAMETER: f32 = 24.0;
/// How far the pointer moves before a press becomes a swipe.
const SWIPE_DISTANCE: f32 = 8.0;
/// How long the pointer stays still before a press becomes a hold.
const HOLD_DELAY: Duration = Duration::from_millis(250);

/// The clickpad, which remembers the gesture in progress.
#[derive(Debug, Default)]
pub struct Clickpad {
    /// What the pointer is doing.
    gesture: Gesture,
}

/// What the pointer is doing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Gesture {
    /// The pointer is not down.
    #[default]
    None,
    /// The pointer went down, and it is too early to tell what follows.
    Undecided {
        /// The button at the pointer.
        button: Button,
        /// Where the pointer went down.
        start: Pos2,
        /// When the pointer went down, in seconds.
        time: f64,
    },
    /// The pointer holds a button.
    Holding(Button),
    /// The pointer swipes.
    Swiping {
        /// Where the pointer went down.
        start: Pos2,
        /// The point reported last.
        point: TouchPoint,
    },
}

impl Clickpad {
    /// Draws the clickpad and reports what the pointer does. `held` lists the buttons that keys
    /// hold.
    pub fn show(&mut self, ui: &mut Ui, held: &[Button], commands: &mut Vec<Command>) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(SIZE), Sense::hover());
        let regions = regions(rect).map(|(button, label, region)| {
            let response = ui.interact(region, ui.scope_id().with(label), widgets::HOLDABLE);
            widgets::describe(ui, &response, label);
            (button, response)
        });

        let (time, is_focused) = ui.input(|input| (input.time, input.focused));
        let pressed = regions
            .iter()
            .find(|(_, response)| response.is_pointer_button_down_on());
        let pointer = pressed
            .filter(|_| ui.is_enabled() && is_focused)
            .and_then(|(_, response)| response.interact_pointer_pos());
        if self.gesture == Gesture::None
            && let Some((button, response)) =
                regions.iter().find(|(_, response)| response.clicked())
        {
            // The pointer went down and up between two frames, or there was no pointer.
            let position = response.interact_pointer_pos();
            tap(
                position.map_or(*button, |position| button_at(rect, position)),
                commands,
            );
        }
        self.gesture = self.advance(rect, pointer, time, commands);
        if matches!(self.gesture, Gesture::Undecided { .. }) {
            ui.request_repaint_after(HOLD_DELAY);
        }
        self.paint(ui, rect, &regions, held, pointer);
    }

    /// Returns the gesture that follows from where the pointer is down, if it is.
    fn advance(
        &self,
        rect: Rect,
        pointer: Option<Pos2>,
        time: f64,
        commands: &mut Vec<Command>,
    ) -> Gesture {
        match (self.gesture, pointer) {
            (Gesture::None, Some(start)) => Gesture::Undecided {
                button: button_at(rect, start),
                start,
                time,
            },
            (Gesture::Undecided { button, .. }, None) => {
                tap(button, commands);
                Gesture::None
            }
            (Gesture::Undecided { start, .. }, Some(position))
                if position.distance(start) > SWIPE_DISTANCE =>
            {
                commands.push(Command::Touch(TouchPhase::Began, touch_point(start, start)));
                let point = touch_point(start, position);
                commands.push(Command::Touch(TouchPhase::Moved, point));
                Gesture::Swiping { start, point }
            }
            (
                Gesture::Undecided {
                    button,
                    time: start,
                    ..
                },
                Some(_),
            ) if time - start >= HOLD_DELAY.as_secs_f64() => {
                commands.push(Command::Button(button, ButtonState::Pressed));
                Gesture::Holding(button)
            }
            (Gesture::Holding(button), None) => {
                commands.push(Command::Button(button, ButtonState::Released));
                Gesture::None
            }
            (Gesture::Swiping { start, point }, Some(position)) => {
                let next = touch_point(start, position);
                if next != point {
                    commands.push(Command::Touch(TouchPhase::Moved, next));
                }
                Gesture::Swiping { start, point: next }
            }
            (Gesture::Swiping { point, .. }, None) => {
                commands.push(Command::Touch(TouchPhase::Ended, point));
                Gesture::None
            }
            (gesture, _) => gesture,
        }
    }

    /// Draws the clickpad.
    fn paint(
        &self,
        ui: &mut Ui,
        rect: Rect,
        regions: &[(Button, Response); 5],
        held: &[Button],
        pointer: Option<Pos2>,
    ) {
        let palette = Palette::of(ui);
        let center = rect.center();
        let hold = |button: Button| match self.gesture {
            Gesture::Undecided { button: other, .. } | Gesture::Holding(other)
                if button == other =>
            {
                Hold::Held
            }
            _ if held.contains(&button) => Hold::Held,
            _ => Hold::Released,
        };
        let is_held = regions
            .iter()
            .any(|(button, response)| widgets::is_held(response, hold(*button)));
        let pane = Pane {
            id: Id::unique("clickpad"),
            rect,
            radius: RADIUS,
            opacity: 1.0,
        };
        glass::control(ui, pane, is_held, |ui| {
            let painter = ui.painter();
            for (button, response) in regions {
                let fill = widgets::highlight(ui, response, hold(*button));
                let Some((icon, direction)) = symbol(*button) else {
                    let radius = CENTER_DIAMETER / 2.0;
                    painter.circle_filled(center, radius, palette.fill);
                    let outline = widgets::inner_outline(ui, response);
                    painter.circle(center, radius, fill, outline);
                    continue;
                };
                let position = center + direction * SYMBOL_DISTANCE;
                painter.circle(
                    position,
                    HIGHLIGHT_DIAMETER / 2.0,
                    fill,
                    widgets::outline(response),
                );
                icon.paint(ui, position, SYMBOL_SIZE);
            }
            if let (Gesture::Swiping { .. }, Some(position)) = (self.gesture, pointer) {
                let limit = Vec2::splat((SIZE - SWIPE_MARK_DIAMETER - RADIUS) / 2.0);
                let offset = (position - center).clamp(-limit, limit);
                painter.circle_filled(center + offset, SWIPE_MARK_DIAMETER / 2.0, palette.pressed);
            }
        });
    }
}

/// Presses and releases a button.
fn tap(button: Button, commands: &mut Vec<Command>) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        commands.push(Command::Button(button, state));
    }
}

/// Divides the clickpad into one region for each button.
fn regions(rect: Rect) -> [(Button, &'static str, Rect); 5] {
    let center = Rect::from_center_size(rect.center(), Vec2::splat(CENTER_DIAMETER));
    let region = |min: Pos2, max: Pos2| Rect::from_min_max(min, max);
    [
        (
            Button::Up,
            "Up",
            region(rect.min, pos2(rect.right(), center.top())),
        ),
        (
            Button::Down,
            "Down",
            region(pos2(rect.left(), center.bottom()), rect.max),
        ),
        (
            Button::Left,
            "Left",
            region(pos2(rect.left(), center.top()), center.left_bottom()),
        ),
        (
            Button::Right,
            "Right",
            region(center.right_top(), pos2(rect.right(), center.bottom())),
        ),
        (Button::Select, "Select", center),
    ]
}

/// Returns the button at a position on the clickpad.
fn button_at(rect: Rect, position: Pos2) -> Button {
    let offset = position - rect.center();
    if offset.length() <= CENTER_DIAMETER / 2.0 {
        Button::Select
    } else if offset.x.abs() > offset.y.abs() {
        if offset.x > 0.0 {
            Button::Right
        } else {
            Button::Left
        }
    } else if offset.y > 0.0 {
        Button::Down
    } else {
        Button::Up
    }
}

/// Returns the symbol for a direction and where it points.
fn symbol(button: Button) -> Option<(Icon, Vec2)> {
    match button {
        Button::Up => Some((Icon::Up, vec2(0.0, -1.0))),
        Button::Down => Some((Icon::Down, vec2(0.0, 1.0))),
        Button::Left => Some((Icon::Left, vec2(-1.0, 0.0))),
        Button::Right => Some((Icon::Right, vec2(1.0, 0.0))),
        _ => None,
    }
}

/// Converts a pointer position to a point on the touch surface. Swipes start in its center, so
/// that they have the same room in every direction.
fn touch_point(start: Pos2, position: Pos2) -> TouchPoint {
    let offset = (position - start) / SIZE;
    TouchPoint::from_fractions(0.5 + offset.x, 0.5 + offset.y)
}
