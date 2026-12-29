//! Where the children of a container go: the rules of columns and rows.
//!
//! The iOS backend places its views with this. Android's `BoxView` follows the
//! same rules in Kotlin and the web in CSS, so change all three together.

use crate::view::{Align, Edges, Justify};

/// How much width there is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Space {
    /// As much as the content wants.
    Open,
    AtMost(f64),
    Exactly(f64),
}

impl Space {
    fn less(self, taken: f64) -> Space {
        match self {
            Space::Open => Space::Open,
            Space::AtMost(width) => Space::AtMost((width - taken).max(0.0)),
            Space::Exactly(width) => Space::Exactly((width - taken).max(0.0)),
        }
    }

    fn limit(self) -> f64 {
        match self {
            Space::Open => f64::INFINITY,
            Space::AtMost(width) | Space::Exactly(width) => width,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Extent {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    /// From the start, so from the right where text runs from right to left.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What a child asks for.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Wish {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub min_width: Option<f64>,
    pub max_width: Option<f64>,
    /// Its share of the space that is left.
    pub grow: f64,
    /// Whether it wants all the height there is, as something that scrolls does.
    pub fills: bool,
    /// Keeps its height in a row that would stretch it, as texts do.
    pub keeps_height: bool,
    /// Keeps its width in a column that would stretch it. A switch draws itself at the start of a
    /// wider space, and a touch in the middle of that, as screen readers send it, would miss it.
    pub keeps_width: bool,
}

impl Wish {
    fn clamp(&self, width: f64) -> f64 {
        width.min(self.max_width.unwrap_or(f64::INFINITY)).max(self.min_width.unwrap_or(0.0))
    }

    fn share(&self, fixed: Option<f64>) -> f64 {
        match fixed {
            Some(_) => 0.0,
            None if self.grow > 0.0 => self.grow,
            None => f64::from(u8::from(self.fills)),
        }
    }
}

/// The children of a container.
pub trait Children {
    fn count(&self) -> usize;
    fn wish(&self, child: usize) -> Wish;
    /// How large a child is with that much width.
    fn size(&self, child: usize, space: Space) -> Extent;
}

/// How a container arranges its children.
#[derive(Debug, Clone, Copy)]
pub struct Flow {
    pub horizontal: bool,
    pub wrap: bool,
    pub gap: f64,
    pub padding: Edges,
    pub align: Align,
    pub justify: Justify,
}

impl Flow {
    pub fn column() -> Flow {
        Flow {
            horizontal: false,
            wrap: false,
            gap: 0.0,
            padding: Edges::default(),
            align: Align::Stretch,
            justify: Justify::Start,
        }
    }

    /// The size of the container with that much width.
    pub fn size(&self, children: &dyn Children, space: Space) -> Extent {
        let Edges { top, bottom, start, end } = self.padding;
        let inner = space.less(start + end);
        let (width, height) = if self.wrap {
            let (_, size) = self.lines(children, inner);
            (size.width, size.height)
        } else if self.horizontal {
            let widths = self.row_widths(children, inner);
            let height = widths
                .iter()
                .enumerate()
                .fold(0.0, |height: f64, (child, width)| height.max(tall(children, child, *width)));
            (widths.iter().sum::<f64>() + self.gaps(widths.len()), height)
        } else {
            let count = children.count();
            let natural = |child| wide(children, child, inner);
            let widest = match inner {
                Space::Exactly(width) => width,
                _ => (0..count).map(natural).fold(0.0, f64::max),
            };
            let heights = (0..count).map(|child| tall(children, child, self.across(children, child, widest)));
            (widest, heights.sum::<f64>() + self.gaps(count))
        };
        let width = match space {
            Space::Exactly(width) => width,
            _ => (width + start + end).min(space.limit()),
        };
        Extent { width, height: height + top + bottom }
    }

    /// The places of the children in a container of this size.
    pub fn place(&self, children: &dyn Children, size: Extent) -> Vec<Place> {
        let Edges { top, bottom, start, end } = self.padding;
        let inner =
            Extent { width: (size.width - start - end).max(0.0), height: (size.height - top - bottom).max(0.0) };
        let mut places = if self.wrap {
            self.lines(children, Space::Exactly(inner.width)).0
        } else if self.horizontal {
            self.place_row(children, inner)
        } else {
            self.place_column(children, inner)
        };
        for place in &mut places {
            place.x += start;
            place.y += top;
        }
        places
    }

    fn gaps(&self, count: usize) -> f64 {
        self.gap * count.saturating_sub(1) as f64
    }

    /// The width of a child in a column.
    fn across(&self, children: &dyn Children, child: usize, space: f64) -> f64 {
        let wish = children.wish(child);
        match wish.width {
            Some(width) => width,
            None if self.align == Align::Stretch && !wish.keeps_width => wish.clamp(space),
            None => wide(children, child, Space::AtMost(space)),
        }
    }

    fn place_column(&self, children: &dyn Children, inner: Extent) -> Vec<Place> {
        let count = children.count();
        let share = |child| {
            let wish = children.wish(child);
            wish.share(wish.height)
        };
        let mut places: Vec<Place> = (0..count)
            .map(|child| {
                let width = self.across(children, child, inner.width);
                let height = if share(child) > 0.0 { 0.0 } else { tall(children, child, width) };
                Place { x: offset(self.align, inner.width - width), y: 0.0, width, height }
            })
            .collect();
        let shares: f64 = (0..count).map(share).sum();
        let left = (inner.height - self.gaps(count) - places.iter().map(|place| place.height).sum::<f64>()).max(0.0);
        if shares > 0.0 {
            for (child, place) in places.iter_mut().enumerate().filter(|(child, _)| share(*child) > 0.0) {
                place.height = left * share(child) / shares;
            }
        }
        let (mut y, between) = self.leftover(if shares > 0.0 { 0.0 } else { left }, count);
        for place in &mut places {
            place.y = y;
            y += place.height + self.gap + between;
        }
        places
    }

    fn place_row(&self, children: &dyn Children, inner: Extent) -> Vec<Place> {
        let widths = self.row_widths(children, Space::Exactly(inner.width));
        let left = (inner.width - self.gaps(widths.len()) - widths.iter().sum::<f64>()).max(0.0);
        let (mut x, between) = self.leftover(left, widths.len());
        widths
            .into_iter()
            .enumerate()
            .map(|(child, width)| {
                let wish = children.wish(child);
                let stretches = self.align == Align::Stretch && !wish.keeps_height;
                let height = match wish.height {
                    Some(height) => height,
                    None if stretches || wish.fills => inner.height,
                    None => tall(children, child, width),
                };
                let place = Place { x, y: offset(self.align, inner.height - height), width, height };
                x += width + self.gap + between;
                place
            })
            .collect()
    }

    /// Where the first child starts and what is added to each gap.
    fn leftover(&self, left: f64, count: usize) -> (f64, f64) {
        match self.justify {
            Justify::Start => (0.0, 0.0),
            Justify::Center => (left / 2.0, 0.0),
            Justify::End => (left, 0.0),
            Justify::SpaceBetween if count > 1 => (0.0, left / (count - 1) as f64),
            Justify::SpaceBetween => (0.0, 0.0),
        }
    }

    /// The widths of the children of a row. Those that grow share what the
    /// others leave. When the others need too much, the widest give way first,
    /// so a short text stays whole beside a long one.
    fn row_widths(&self, children: &dyn Children, inner: Space) -> Vec<f64> {
        let wishes: Vec<Wish> = (0..children.count()).map(|child| children.wish(child)).collect();
        let natural: Vec<f64> = (0..wishes.len()).map(|child| wide(children, child, Space::Open)).collect();
        let gaps = self.gaps(wishes.len());
        let room = match inner {
            Space::Open => return natural,
            Space::AtMost(width) if natural.iter().sum::<f64>() + gaps <= width => return natural,
            Space::AtMost(width) | Space::Exactly(width) => (width - gaps).max(0.0),
        };
        let shares: Vec<f64> = wishes.iter().map(|wish| wish.share(wish.width)).collect();
        let mut widths = natural;
        let gives = |child: &usize| wishes[*child].width.is_none() && shares[*child] == 0.0;
        let kept: f64 =
            (0..wishes.len()).filter(|child| wishes[*child].width.is_some()).map(|child| widths[child]).sum();
        let mut giving: Vec<usize> = (0..wishes.len()).filter(gives).collect();
        giving.sort_by(|a, b| widths[*a].total_cmp(&widths[*b]));
        let mut left = (room - kept).max(0.0);
        for (index, child) in giving.iter().enumerate() {
            // From the narrowest on, each may take an equal part of the rest.
            let part = left / (giving.len() - index) as f64;
            widths[*child] = widths[*child].min(part.max(wishes[*child].min_width.unwrap_or(0.0)));
            left = (left - widths[*child]).max(0.0);
        }
        let mut growing: Vec<usize> = (0..wishes.len()).filter(|child| shares[*child] > 0.0).collect();
        while !growing.is_empty() {
            let all: f64 = growing.iter().map(|child| shares[*child]).sum();
            // One that reaches its limit leaves the rest to the others.
            let limited = growing.iter().position(|child| {
                let part = left * shares[*child] / all;
                (wishes[*child].clamp(part) - part).abs() > 0.01
            });
            let Some(limited) = limited else {
                for child in &growing {
                    widths[*child] = left * shares[*child] / all;
                }
                break;
            };
            let child = growing.remove(limited);
            widths[child] = wishes[child].clamp(left * shares[child] / all);
            left = (left - widths[child]).max(0.0);
        }
        widths
    }

    /// Breaks a row into lines.
    fn lines(&self, children: &dyn Children, inner: Space) -> (Vec<Place>, Extent) {
        let space = inner.limit();
        let sizes: Vec<Extent> = (0..children.count())
            .map(|child| {
                let width = wide(children, child, Space::AtMost(space));
                Extent { width, height: tall(children, child, width) }
            })
            .collect();
        let mut lines: Vec<(std::ops::Range<usize>, f64)> = Vec::new();
        for (child, size) in sizes.iter().enumerate() {
            match lines.last_mut() {
                Some((line, used)) if *used + self.gap + size.width <= space + 0.01 => {
                    line.end = child + 1;
                    *used += self.gap + size.width;
                }
                _ => lines.push((child..child + 1, size.width)),
            }
        }
        let longest = lines.iter().fold(0.0, |longest: f64, (_, used)| longest.max(*used));
        let width = if let Space::Exactly(width) = inner { width } else { longest };
        let (mut places, mut y) = (Vec::new(), 0.0);
        for (line, used) in lines {
            let height = sizes[line.clone()].iter().fold(0.0, |height: f64, size| height.max(size.height));
            let (mut x, between) = self.leftover((width - used).max(0.0), line.len());
            for size in &sizes[line] {
                places.push(Place {
                    x,
                    y: y + offset(self.align, height - size.height),
                    width: size.width,
                    height: size.height,
                });
                x += size.width + self.gap + between;
            }
            y += height + self.gap;
        }
        let height = if places.is_empty() { 0.0 } else { y - self.gap };
        (places, Extent { width, height })
    }
}

fn offset(align: Align, left: f64) -> f64 {
    match align {
        Align::Start | Align::Stretch => 0.0,
        Align::Center => left / 2.0,
        Align::End => left,
    }
}

/// The natural width of a child, as far as there is space for it.
fn wide(children: &dyn Children, child: usize, space: Space) -> f64 {
    let wish = children.wish(child);
    if let Some(width) = wish.width {
        return width;
    }
    let most = space.limit().min(wish.max_width.unwrap_or(f64::INFINITY));
    let within = if most.is_finite() { Space::AtMost(most) } else { Space::Open };
    wish.clamp(children.size(child, within).width)
}

fn tall(children: &dyn Children, child: usize, width: f64) -> f64 {
    children.wish(child).height.unwrap_or_else(|| children.size(child, Space::Exactly(width)).height)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texts with letters 10 wide and lines 20 high, and boxes of them.
    enum Thing {
        Text(&'static str),
        Box(Flow, Vec<(Wish, Thing)>),
    }

    struct Things<'a>(&'a [(Wish, Thing)]);

    impl Children for Things<'_> {
        fn count(&self) -> usize {
            self.0.len()
        }

        fn wish(&self, child: usize) -> Wish {
            self.0[child].0
        }

        fn size(&self, child: usize, space: Space) -> Extent {
            match &self.0[child].1 {
                Thing::Box(flow, things) => flow.size(&Things(things), space),
                Thing::Text(text) => {
                    let (mut lines, mut used, mut longest) = (1, 0.0, 0.0_f64);
                    for word in text.split(' ') {
                        let word = word.len() as f64 * 10.0;
                        if used > 0.0 && used + 10.0 + word > space.limit() {
                            lines += 1;
                            used = word;
                        } else {
                            used += if used > 0.0 { 10.0 + word } else { word };
                        }
                        longest = longest.max(used);
                    }
                    Extent { width: longest.min(space.limit()), height: f64::from(lines) * 20.0 }
                }
            }
        }
    }

    fn text(text: &'static str) -> (Wish, Thing) {
        (Wish { keeps_height: true, ..Wish::default() }, Thing::Text(text))
    }

    fn row() -> Flow {
        Flow { horizontal: true, ..Flow::column() }
    }

    fn places(flow: Flow, things: &[(Wish, Thing)], width: f64, height: f64) -> Vec<(f64, f64, f64, f64)> {
        let size = Extent { width, height };
        flow.place(&Things(things), size).iter().map(|place| (place.x, place.y, place.width, place.height)).collect()
    }

    const BUBBLE: &str = "one two three four"; // 180 wide

    #[test]
    fn a_column_in_a_row_is_as_wide_as_its_longest_text() {
        let bubble = (Wish::default(), Thing::Box(Flow::column(), vec![text("bob"), text(BUBBLE)]));
        assert_eq!(
            places(Flow { justify: Justify::End, ..row() }, &[bubble], 300.0, 40.0),
            [(120.0, 0.0, 180.0, 40.0)]
        );
    }

    #[test]
    fn a_text_in_a_column_in_a_row_wraps() {
        let things = [(Wish::default(), Thing::Box(Flow::column(), vec![text("bob"), text(BUBBLE)]))];
        assert_eq!(row().size(&Things(&things), Space::Exactly(100.0)), Extent { width: 100.0, height: 60.0 });
    }

    #[test]
    fn a_switch_in_a_column_is_only_as_wide_as_it_is_drawn() {
        let switch = (Wish { keeps_width: true, ..Wish::default() }, Thing::Text("abcd"));
        let places = places(Flow::column(), &[switch, text("abcd")], 300.0, 40.0);
        assert_eq!(places, [(0.0, 0.0, 40.0, 20.0), (0.0, 20.0, 300.0, 20.0)]);
    }

    #[test]
    fn a_short_text_stays_whole_beside_a_long_one() {
        let things = [text("Left"), text("one two three four five six"), text("Right")];
        let places = places(Flow { gap: 10.0, ..row() }, &things, 260.0, 60.0);
        assert_eq!(places, [(0.0, 0.0, 40.0, 20.0), (50.0, 0.0, 150.0, 40.0), (210.0, 0.0, 50.0, 20.0)]);
    }

    #[test]
    fn a_low_child_does_not_cut_off_a_high_one_beside_it() {
        let low = (Wish { width: Some(48.0), height: Some(20.0), ..Wish::default() }, Thing::Text(""));
        let high =
            (Wish { grow: 1.0, ..Wish::default() }, Thing::Box(Flow::column(), vec![text("a"), text("b"), text("c")]));
        let things = [low, high];
        assert_eq!(row().size(&Things(&things), Space::Exactly(100.0)).height, 60.0);
        assert_eq!(places(row(), &things, 100.0, 60.0), [(0.0, 0.0, 48.0, 20.0), (48.0, 0.0, 52.0, 60.0)]);
    }

    #[test]
    fn growing_children_share_what_is_left() {
        let grow = |grow| (Wish { grow, ..Wish::default() }, Thing::Text(BUBBLE));
        let things = [text("abcd"), grow(1.0), grow(2.0)];
        let widths: Vec<f64> = places(row(), &things, 340.0, 40.0).iter().map(|place| place.2).collect();
        assert_eq!(widths, [40.0, 100.0, 200.0]);
        // The height is that of the text at the width it gets.
        assert_eq!(row().size(&Things(&things), Space::Exactly(340.0)).height, 40.0);
    }

    #[test]
    fn max_width_wraps_a_text_and_lets_a_short_one_be_narrow() {
        let most = Wish { max_width: Some(100.0), ..Wish::default() };
        let column = Flow { align: Align::End, ..Flow::column() };
        let things = [(most, Thing::Text(BUBBLE)), (most, Thing::Text("hi"))];
        assert_eq!(places(column, &things, 300.0, 100.0), [(200.0, 0.0, 100.0, 40.0), (280.0, 40.0, 20.0, 20.0)]);
    }

    #[test]
    fn a_growing_child_stops_at_its_max_width() {
        let limited = Wish { grow: 1.0, max_width: Some(50.0), ..Wish::default() };
        let things = [(limited, Thing::Text("a")), (Wish { grow: 1.0, ..Wish::default() }, Thing::Text("b"))];
        let widths: Vec<f64> = places(row(), &things, 300.0, 20.0).iter().map(|place| place.2).collect();
        assert_eq!(widths, [50.0, 250.0]);
    }

    #[test]
    fn what_scrolls_takes_the_height_that_is_left() {
        let list = (Wish { fills: true, ..Wish::default() }, Thing::Text("a"));
        let things = [text("title"), list, text("end")];
        let heights: Vec<f64> = places(Flow::column(), &things, 100.0, 300.0).iter().map(|place| place.3).collect();
        assert_eq!(heights, [20.0, 260.0, 20.0]);
    }

    #[test]
    fn a_row_with_wrap_goes_on_in_another_line() {
        let things = [text("aaaa"), text("bbbb"), text("cccc")];
        let flow = Flow { wrap: true, gap: 10.0, justify: Justify::End, ..row() };
        assert_eq!(flow.size(&Things(&things), Space::AtMost(100.0)), Extent { width: 90.0, height: 50.0 });
        assert_eq!(
            places(flow, &things, 100.0, 50.0),
            [(10.0, 0.0, 40.0, 20.0), (60.0, 0.0, 40.0, 20.0), (60.0, 30.0, 40.0, 20.0)]
        );
    }
}
