//! A QR code for the terminal, so that a phone can open the app by looking at it.
//!
//! Only what an address needs: bytes, up to 106 of them, with the middle one of
//! the three usual levels of repair (15 %).

/// For each size: all code words, those for repair in a block, and the blocks.
const SIZES: [(usize, usize, usize); 6] =
    [(26, 10, 1), (44, 16, 1), (70, 26, 1), (100, 18, 2), (134, 24, 2), (172, 16, 4)];

type Grid = Vec<Vec<bool>>;

/// Multiplies in the field of 256 numbers that QR codes calculate in.
fn times(a: u8, b: u8) -> u8 {
    let (mut a, mut b, mut result) = (u16::from(a), b, 0);
    while b > 0 {
        if b & 1 == 1 {
            result ^= a;
        }
        a <<= 1;
        if a & 0x100 != 0 {
            a ^= 0x11D;
        }
        b >>= 1;
    }
    result as u8
}

/// The words that let a reader repair `data` (Reed-Solomon).
fn repair(data: &[u8], count: usize) -> Vec<u8> {
    let mut divisor = vec![0; count];
    divisor[count - 1] = 1;
    let mut root = 1;
    for _ in 0..count {
        for index in 0..count {
            divisor[index] = times(divisor[index], root) ^ divisor.get(index + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    let mut rest = vec![0; count];
    for byte in data {
        let factor = byte ^ rest.remove(0);
        rest.push(0);
        for (value, part) in rest.iter_mut().zip(&divisor) {
            *value ^= times(*part, factor);
        }
    }
    rest
}

/// The code for a text as rows of modules, `true` for dark ones. `None` if the
/// text is too long.
pub fn encode(text: &str) -> Option<Grid> {
    let data_words = |(all, repair, blocks): (usize, usize, usize)| all - repair * blocks;
    // Two bytes go to the kind and the length of the content.
    let version = SIZES.iter().position(|size| text.len() + 2 <= data_words(*size))? + 1;
    let (_, repair_words, blocks) = SIZES[version - 1];
    let capacity = data_words(SIZES[version - 1]);

    let mut bits: Vec<bool> = Vec::new();
    let mut push = |value: usize, length: usize| bits.extend((0..length).rev().map(|bit| value >> bit & 1 == 1));
    push(0b0100, 4);
    push(text.len(), 8);
    text.bytes().for_each(|byte| push(byte.into(), 8));
    push(0, 4);
    let mut words: Vec<u8> =
        bits.chunks(8).map(|byte| byte.iter().fold(0, |word, bit| word << 1 | u8::from(*bit))).collect();
    let padding = [0xEC, 0x11].into_iter().cycle();
    words.extend(padding.take(capacity - words.len()));

    // Words of the blocks alternate, so that a stain hurts all of them a little.
    let parts: Vec<&[u8]> = words.chunks(capacity / blocks).collect();
    let repairs: Vec<Vec<u8>> = parts.iter().map(|part| repair(part, repair_words)).collect();
    let mut stream: Vec<u8> =
        (0..capacity / blocks).flat_map(|index| parts.iter().map(move |part| part[index])).collect();
    stream.extend((0..repair_words).flat_map(|index| repairs.iter().map(move |part| part[index])));

    (0..8).map(|mask| draw(version, &stream, mask)).min_by_key(penalty)
}

fn draw(version: usize, stream: &[u8], mask: usize) -> Grid {
    let size = 17 + 4 * version;
    let mut grid = vec![vec![false; size]; size];
    let mut fixed = grid.clone();
    let mut set = |x: usize, y: usize, dark: bool| {
        grid[y][x] = dark;
        fixed[y][x] = true;
    };

    for index in 0..size {
        set(6, index, index % 2 == 0);
        set(index, 6, index % 2 == 0);
    }
    // The three large corners, with a light edge around them.
    for (left, top) in [(0, 0), (size - 7, 0), (0, size - 7)] {
        for y in top.saturating_sub(1)..(top + 8).min(size) {
            for x in left.saturating_sub(1)..(left + 8).min(size) {
                let away = x.abs_diff(left + 3).max(y.abs_diff(top + 3));
                set(x, y, away != 2 && away != 4);
            }
        }
    }
    if version > 1 {
        let middle = size - 7;
        for y in middle - 2..=middle + 2 {
            for x in middle - 2..=middle + 2 {
                set(x, y, x.abs_diff(middle).max(y.abs_diff(middle)) != 1);
            }
        }
    }
    // The level of repair (0 for the middle one) and the mask, twice.
    let mut check = mask;
    for _ in 0..10 {
        check = (check << 1) ^ ((check >> 9) * 0x537);
    }
    let format = (mask << 10 | check) ^ 0x5412;
    for bit in 0..15 {
        let dark = format >> bit & 1 == 1;
        match bit {
            0..6 => set(8, bit, dark),
            6..8 => set(8, bit + 1, dark),
            8 => set(7, 8, dark),
            _ => set(14 - bit, 8, dark),
        }
        if bit < 8 { set(size - 1 - bit, 8, dark) } else { set(8, size + bit - 15, dark) }
    }
    set(8, size - 8, true);

    // The content, in columns of two that go up and down from the right.
    let mut bits = stream.iter().flat_map(|word| (0..8).rev().map(move |bit| word >> bit & 1 == 1));
    let columns = (0..size).rev().filter(|x| *x != 6).collect::<Vec<_>>();
    for (turn, pair) in columns.chunks(2).enumerate() {
        for step in 0..size {
            let y = if turn % 2 == 0 { size - 1 - step } else { step };
            for &x in pair {
                if fixed[y][x] {
                    continue;
                }
                let flipped = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                grid[y][x] = bits.next().unwrap_or(false) != flipped;
            }
        }
    }
    grid
}

/// How hard a code is to read: large areas and long lines of one color.
fn penalty(grid: &Grid) -> usize {
    let size = grid.len();
    let at = |x: usize, y: usize| grid[y][x];
    let blocks = (1..size)
        .flat_map(|y| (1..size).map(move |x| (x, y)))
        .filter(|(x, y)| [at(x - 1, *y), at(*x, y - 1), at(x - 1, y - 1)] == [at(*x, *y); 3])
        .count();
    let lines = |across: bool| {
        let line = |outer: usize| {
            let cells: Vec<bool> =
                (0..size).map(|inner| if across { at(inner, outer) } else { at(outer, inner) }).collect();
            cells.chunk_by(|a, b| a == b).filter(|run| run.len() >= 5).map(|run| run.len() - 2).sum::<usize>()
        };
        (0..size).map(line).sum::<usize>()
    };
    blocks * 3 + lines(true) + lines(false)
}

/// The code as lines of text, two rows of modules in each.
pub fn lines(text: &str) -> Option<Vec<String>> {
    /// The light edge every reader needs.
    const EDGE: usize = 3;
    let grid = encode(text)?;
    let size = grid.len() + 2 * EDGE;
    let dark = |x: usize, y: usize| {
        let inside = |at: usize| at.checked_sub(EDGE).filter(|at| *at < grid.len());
        inside(x).zip(inside(y)).is_some_and(|(x, y)| grid[y][x])
    };
    let line = |y: usize| {
        let cells: String = (0..size)
            .map(|x| match (dark(x, y), dark(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            })
            .collect();
        // Black on white, whatever the colors of the terminal are.
        format!("\x1b[38;5;16;48;5;231m{cells}\x1b[0m")
    };
    Some((0..size).step_by(2).map(line).collect())
}

#[cfg(test)]
mod tests {
    use super::{encode, repair};

    #[test]
    fn the_words_for_repair_are_those_of_the_standard() {
        // The example that explains the calculation: "HELLO WORLD" in the smallest code.
        let data = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
        assert_eq!(repair(&data, 10), [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
    }

    #[test]
    fn a_code_grows_with_its_text() {
        let size = |length: usize| encode(&"a".repeat(length)).map(|grid| grid.len());
        assert_eq!([size(14), size(15), size(106), size(107)], [Some(21), Some(25), Some(41), None]);
    }
}
