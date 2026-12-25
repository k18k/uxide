//! What fills an area: a color, or a gradient between colors.

use std::rc::Rc;

use crate::view::Color;

/// What fills a container or a shape of a [`Canvas`](crate::Canvas): a
/// [`Color`] or a [`Gradient`]. Both turn into it by themselves.
#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    Color(Color),
    Gradient(Gradient),
}

impl From<Color> for Fill {
    fn from(color: Color) -> Fill {
        Fill::Color(color)
    }
}

impl From<Gradient> for Fill {
    fn from(gradient: Gradient) -> Fill {
        Fill::Gradient(gradient)
    }
}

/// A color of a [`Gradient`], with the place where it is reached. Made from a
/// color, or from a place between 0 and 1 and a color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    at: Option<f64>,
    color: Color,
}

impl From<Color> for Stop {
    fn from(color: Color) -> Stop {
        Stop { at: None, color }
    }
}

impl From<(f64, Color)> for Stop {
    fn from((at, color): (f64, Color)) -> Stop {
        Stop { at: Some(at), color }
    }
}

/// Colors that run into each other, for a `background` or a shape. They
/// follow the theme and dark mode like any other color.
///
/// ```
/// use uxide::prelude::*;
///
/// const TOP: Color = Color::hex(0x7C3AED);
///
/// let card = ux! {
///     View {
///         background: Gradient::vertical([TOP, Color::Accent]), corner_radius: 16, padding: 24,
///         Text { color: Color::WHITE, "Premium" }
///     }
/// };
///
/// // Over a picture: nothing down to the middle, then darker.
/// let shade = Gradient::vertical([(0.5, Color::Clear), (1.0, Color::BLACK.alpha(0.6))]);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    /// From where to where it goes, in parts of the width and the height;
    /// `None` for one that goes from the middle to the sides.
    ends: Option<(Place, Place)>,
    stops: Rc<[Stop]>,
}

type Place = (f64, f64);

impl Gradient {
    fn new<S: Into<Stop>>(ends: Option<(Place, Place)>, colors: impl IntoIterator<Item = S>) -> Gradient {
        Gradient { ends, stops: colors.into_iter().map(Into::into).collect() }
    }

    /// From the top to the bottom.
    pub fn vertical<S: Into<Stop>>(colors: impl IntoIterator<Item = S>) -> Gradient {
        Gradient::new(Some(((0.0, 0.0), (0.0, 1.0))), colors)
    }

    /// From the left to the right.
    pub fn horizontal<S: Into<Stop>>(colors: impl IntoIterator<Item = S>) -> Gradient {
        Gradient::new(Some(((0.0, 0.0), (1.0, 0.0))), colors)
    }

    /// From the top left corner to the bottom right one.
    pub fn diagonal<S: Into<Stop>>(colors: impl IntoIterator<Item = S>) -> Gradient {
        Gradient::new(Some(((0.0, 0.0), (1.0, 1.0))), colors)
    }

    /// From the bottom left corner to the top right one.
    pub fn rising<S: Into<Stop>>(colors: impl IntoIterator<Item = S>) -> Gradient {
        Gradient::new(Some(((0.0, 1.0), (1.0, 0.0))), colors)
    }

    /// From the middle to the sides, as a circle or, where the area is not a
    /// square, an ellipse.
    pub fn radial<S: Into<Stop>>(colors: impl IntoIterator<Item = S>) -> Gradient {
        Gradient::new(None, colors)
    }

    /// For backends: from where to where it goes, in parts of the width and
    /// the height; `None` for a radial one.
    pub fn ends(&self) -> Option<(Place, Place)> {
        self.ends
    }

    /// For backends: at least two places from 0 to 1 in rising order, each
    /// with a color that is not see-through and how much of it there is.
    pub fn stops(&self) -> Vec<(f64, Color, f64)> {
        let parts: Vec<_> = self.stops.iter().map(|stop| (stop.at, stop.color, stop.color.parts())).collect();
        // Towards nothing a color fades out as itself, not by way of black.
        let seen =
            |(_, color, (base, _)): &(Option<f64>, Color, (Color, f64))| (*color != Color::Clear).then_some(*base);
        let count = parts.len();
        let mut stops: Vec<(f64, Color, f64)> = Vec::with_capacity(count.max(2));
        for index in 0..count {
            let (at, _, (_, alpha)) = parts[index];
            let near = parts[..=index].iter().rev().chain(&parts[index..]).find_map(seen);
            let before = stops.last().map_or(0.0, |(at, ..)| *at);
            let at = at.unwrap_or_else(|| {
                if index == 0 {
                    return 0.0;
                }
                // Evenly between the places that are given.
                let next = (index..count).find_map(|later| parts[later].0.map(|at| (later, at)));
                let (later, end) = next.unwrap_or((count - 1, 1.0));
                before + (end - before) / (later + 1 - index) as f64
            });
            stops.push((at.clamp(before, 1.0), near.unwrap_or(Color::BLACK), alpha));
        }
        match stops.first().copied() {
            None => vec![(0.0, Color::BLACK, 0.0), (1.0, Color::BLACK, 0.0)],
            Some(only) if count == 1 => vec![only, (1.0, only.1, only.2)],
            Some(_) => stops,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_without_a_place_are_spread_evenly() {
        let places = |gradient: Gradient| gradient.stops().iter().map(|(at, ..)| *at).collect::<Vec<_>>();
        let color = Color::Accent;
        assert_eq!(places(Gradient::vertical([color; 3])), [0.0, 0.5, 1.0]);
        assert_eq!(places(Gradient::vertical([color; 1])), [0.0, 1.0]);
        assert_eq!(places(Gradient::radial(Vec::<Color>::new())), [0.0, 1.0]);
        let mixed: [Stop; 4] = [color.into(), color.into(), (0.8, color).into(), color.into()];
        assert_eq!(places(Gradient::horizontal(mixed)), [0.0, 0.4, 0.8, 1.0]);
        assert_eq!(places(Gradient::vertical([(0.7, color), (0.2, color)])), [0.7, 0.7]);
    }

    #[test]
    fn a_color_fades_to_nothing_without_turning_gray() {
        let stops = Gradient::vertical([Color::Clear, Color::Danger.alpha(0.6), Color::Clear]).stops();
        assert!(stops.iter().all(|(_, color, _)| *color == Color::Danger));
        assert_eq!(stops.iter().map(|(.., alpha)| *alpha).collect::<Vec<_>>(), [0.0, 0.6, 0.0]);
    }
}
