//! The spring that lets glass grow while it is held.

use eframe::egui::{Id, Ui};

use super::theme::{self, Motion};

/// How much the longer side of the glass grows, in points. Large glass grows as far as small glass.
const GROWTH: f32 = 6.0;
/// How strongly the spring pulls.
const STIFFNESS: f32 = 300.0;
/// How quickly the spring comes to rest. Below 1, it swings past its target.
const DAMPING_RATIO: f32 = 0.5;
/// The longest time between two positions, in seconds. The spring gets out of control with much more.
const LONGEST_STEP: f32 = 1.0 / 30.0;
/// The distance to the target, and the speed, below which the spring stands still.
const REST: f32 = 0.001;

/// A spring between 0, where glass has its normal size, and 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Spring {
    /// Where the spring is.
    position: f32,
    /// How far the spring moves in a second.
    speed: f32,
}

impl Spring {
    /// Moves the spring for some time.
    fn advance(&mut self, target: f32, time: f32) {
        let damping = 2.0 * DAMPING_RATIO * STIFFNESS.sqrt();
        let pull = STIFFNESS * (target - self.position);
        self.speed += (pull - damping * self.speed) * time;
        self.position += self.speed * time;
        if (target - self.position).abs() < REST && self.speed.abs() < REST {
            *self = Self {
                position: target,
                speed: 0.0,
            };
        }
    }
}

/// Returns the size of some glass relative to its normal size. `length` is its longer side.
pub fn scale(ui: &Ui, id: Id, length: f32, is_held: bool) -> f32 {
    if theme::appearance(ui.ctx()).motion == Motion::Reduced {
        return 1.0;
    }
    let target = if is_held { 1.0 } else { 0.0 };
    let last: Spring = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let mut spring = last;
    spring.advance(target, ui.input(|input| input.stable_dt).min(LONGEST_STEP));
    if spring != last {
        ui.data_mut(|data| data.insert_temp(id, spring));
        ui.request_repaint();
    }
    1.0 + spring.position * GROWTH / length
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spring_swings_past_its_target_and_comes_to_rest() {
        let mut spring = Spring::default();
        let positions: Vec<f32> = (0..60)
            .map(|_| {
                spring.advance(1.0, 1.0 / 60.0);
                spring.position
            })
            .collect();
        let highest = positions.iter().copied().fold(0.0, f32::max);
        assert!((1.05..1.3).contains(&highest), "{highest}");
        assert_eq!(positions.last(), Some(&1.0));
    }
}
