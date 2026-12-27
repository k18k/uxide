//! QR codes and bar codes.

/// Code words for repair in a block and the number of blocks, for each of the 40
/// sizes, at the level that repairs 15 %.
const REPAIR: [usize; 40] = [
    10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28,
    28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
];
const BLOCKS: [usize; 40] = [
    1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33,
    35, 37, 38, 40, 43, 45, 47, 49,
];

/// How many modules hold data and repair in a code of this size.
fn room(version: usize) -> usize {
    let mut room = (16 * version + 128) * version + 64;
    if version >= 2 {
        let marks = version / 7 + 2;
        room -= (25 * marks - 10) * marks - 55;
        room -= if version >= 7 { 36 } else { 0 };
    }
    room
}

fn times(a: u8, b: u8) -> u8 {
    (0..8).rev().fold(0_u8, |product, bit| {
        let product = product << 1 ^ if product & 0x80 != 0 { 0x1D } else { 0 };
        product ^ if b >> bit & 1 == 1 { a } else { 0 }
    })
}

/// The words that let a reader repair the data (Reed-Solomon).
fn repair(data: &[u8], count: usize) -> Vec<u8> {
    let mut divisor = vec![0; count];
    divisor[count - 1] = 1;
    let mut root = 1;
    for _ in 0..count {
        for at in 0..count {
            divisor[at] = times(divisor[at], root) ^ divisor.get(at + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    let mut rest = vec![0; count];
    for byte in data {
        let factor = byte ^ rest.remove(0);
        rest.push(0);
        rest.iter_mut().zip(&divisor).for_each(|(rest, divisor)| *rest ^= times(*divisor, factor));
    }
    rest
}

struct Grid {
    size: usize,
    dark: Vec<bool>,
    /// Marks for the reader, which hold no data.
    fixed: Vec<bool>,
}

impl Grid {
    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y * self.size + x] = dark;
        self.fixed[y * self.size + x] = true;
    }

    fn finder(&mut self, x: isize, y: isize) {
        for down in -4_isize..=4 {
            for right in -4_isize..=4 {
                let (column, line) = (x + right, y + down);
                if (0..self.size as isize).contains(&column) && (0..self.size as isize).contains(&line) {
                    let far = right.abs().max(down.abs());
                    self.set(column as usize, line as usize, far != 2 && far != 4);
                }
            }
        }
    }

    fn marks(&mut self, version: usize) {
        let size = self.size;
        for at in 0..size {
            self.set(6, at, at % 2 == 0);
            self.set(at, 6, at % 2 == 0);
        }
        let far = size as isize - 4;
        for (x, y) in [(3, 3), (far, 3), (3, far)] {
            self.finder(x, y);
        }
        if version >= 2 {
            let count = version / 7 + 2;
            let step = if version == 32 { 26 } else { (version * 4 + count * 2 + 1) / (count * 2 - 2) * 2 };
            let places: Vec<usize> =
                (0..count).map(|at| if at == 0 { 6 } else { size - 7 - (count - 1 - at) * step }).collect();
            for (row, y) in places.iter().enumerate() {
                for (column, x) in places.iter().enumerate() {
                    let is_corner =
                        (row == 0 && (column == 0 || column == count - 1)) || (row == count - 1 && column == 0);
                    if !is_corner {
                        for down in 0..5_usize {
                            for right in 0..5_usize {
                                let far = down.abs_diff(2).max(right.abs_diff(2));
                                self.set(x + right - 2, y + down - 2, far != 1);
                            }
                        }
                    }
                }
            }
        }
        if version >= 7 {
            let mut rest = version;
            (0..12).for_each(|_| rest = (rest << 1) ^ ((rest >> 11) * 0x1F25));
            let bits = version << 12 | rest;
            for at in 0..18 {
                let (a, b) = (size - 11 + at % 3, at / 3);
                self.set(a, b, bits >> at & 1 == 1);
                self.set(b, a, bits >> at & 1 == 1);
            }
        }
        self.format(0);
    }

    fn format(&mut self, mask: usize) {
        // The middle level has the number 0.
        let mut rest = mask;
        (0..10).for_each(|_| rest = (rest << 1) ^ ((rest >> 9) * 0x537));
        let bits = (mask << 10 | rest) ^ 0x5412;
        let bit = |at: usize| bits >> at & 1 == 1;
        for at in 0..6 {
            self.set(8, at, bit(at));
        }
        self.set(8, 7, bit(6));
        self.set(8, 8, bit(7));
        self.set(7, 8, bit(8));
        for at in 9..15 {
            self.set(14 - at, 8, bit(at));
        }
        for at in 0..8 {
            self.set(self.size - 1 - at, 8, bit(at));
        }
        for at in 8..15 {
            self.set(8, self.size - 15 + at, bit(at));
        }
        self.set(8, self.size - 8, true);
    }

    fn data(&mut self, words: &[u8]) {
        let mut bits = words.iter().flat_map(|word| (0..8).rev().map(move |bit| word >> bit & 1 == 1));
        let mut right = self.size as isize - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for step in 0..self.size {
                for x in [right as usize, right as usize - 1] {
                    let y = if (right + 1) & 2 == 0 { self.size - 1 - step } else { step };
                    if !self.fixed[y * self.size + x] {
                        self.dark[y * self.size + x] = bits.next().unwrap_or(false);
                    }
                }
            }
            right -= 2;
        }
    }

    fn mask(&mut self, mask: usize) {
        for y in 0..self.size {
            for x in 0..self.size {
                let turns = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                let at = y * self.size + x;
                self.dark[at] ^= turns && !self.fixed[at];
            }
        }
    }

    /// How hard the code is to read: long runs, squares, things that look like
    /// the corner marks, and too much of one color.
    fn trouble(&self) -> usize {
        let size = self.size;
        let mut trouble = 0;
        for turned in [false, true] {
            for line in 0..size {
                let cells: Vec<bool> =
                    (0..size).map(|at| self.dark[if turned { at * size + line } else { line * size + at }]).collect();
                for run in cells.chunk_by(|a, b| a == b).filter(|run| run.len() >= 5) {
                    trouble += run.len() - 2;
                }
                let mark = [true, false, true, true, true, false, true];
                for at in 0..=size - 7 {
                    if cells[at..at + 7] == mark {
                        let is_light = |from: usize, to: usize| to <= size && !cells[from..to].contains(&true);
                        let before = at >= 4 && is_light(at - 4, at);
                        trouble += 40 * (usize::from(before) + usize::from(is_light(at + 7, at + 11)));
                    }
                }
            }
        }
        for y in 0..size - 1 {
            for x in 0..size - 1 {
                let at = y * size + x;
                let color = self.dark[at];
                if [at + 1, at + size, at + size + 1].iter().all(|other| self.dark[*other] == color) {
                    trouble += 3;
                }
            }
        }
        let dark = self.dark.iter().filter(|dark| **dark).count();
        trouble + (dark * 20).abs_diff(size * size * 10) / (size * size) * 10
    }
}

/// The dark squares of a QR code, line by line. `None` for more than 2331 bytes.
pub(crate) fn qr(data: &[u8]) -> Option<Vec<Vec<bool>>> {
    let words = |version: usize| room(version) / 8 - REPAIR[version - 1] * BLOCKS[version - 1];
    let long = |version: usize| if version < 10 { 8 } else { 16 };
    let version = (1..=40).find(|version| 4 + long(*version) + data.len() * 8 <= words(*version) * 8)?;

    let mut bits: Vec<bool> = Vec::new();
    let mut put = |value: usize, count: usize| bits.extend((0..count).rev().map(|bit| value >> bit & 1 == 1));
    put(4, 4);
    put(data.len(), long(version));
    data.iter().for_each(|byte| put(usize::from(*byte), 8));
    let all = words(version) * 8;
    bits.resize((bits.len() + 4).min(all).next_multiple_of(8), false);
    let mut bytes: Vec<u8> =
        bits.chunks(8).map(|bits| bits.iter().fold(0, |byte, bit| byte << 1 | u8::from(*bit))).collect();
    for fill in [0xEC, 0x11].into_iter().cycle().take(words(version) - bytes.len()) {
        bytes.push(fill);
    }

    let (count, extra) = (BLOCKS[version - 1], REPAIR[version - 1]);
    let short = bytes.len() / count;
    let longer = bytes.len() % count;
    let mut from = 0;
    let blocks: Vec<(&[u8], Vec<u8>)> = (0..count)
        .map(|block| {
            let length = short + usize::from(block >= count - longer);
            let part = &bytes[from..from + length];
            from += length;
            (part, repair(part, extra))
        })
        .collect();
    let mut mixed = Vec::new();
    for at in 0..=short {
        mixed.extend(blocks.iter().filter_map(|(data, _)| data.get(at)));
    }
    for at in 0..extra {
        mixed.extend(blocks.iter().map(|(_, repair)| repair[at]));
    }

    let size = version * 4 + 17;
    let mut grid = Grid { size, dark: vec![false; size * size], fixed: vec![false; size * size] };
    grid.marks(version);
    grid.data(&mixed);
    let trouble = |mask: usize, grid: &mut Grid| {
        grid.mask(mask);
        grid.format(mask);
        let trouble = grid.trouble();
        grid.mask(mask);
        trouble
    };
    let best = (0..8).min_by_key(|mask| trouble(*mask, &mut grid))?;
    grid.mask(best);
    grid.format(best);
    Some(grid.dark.chunks(size).map(<[bool]>::to_vec).collect())
}

/// The widths of bars and gaps for each of the 107 signs of Code 128.
const BARS: &str = "\
212222222122222221121223121322131222122213122312132212221213221312231212112232122132122231113222123122123221223211\
221132221231213212223112312131311222321122321221312212322112322211212123212321232121111323131123131321112313132113\
132311211313231113231311112133112331132131113123113321133121313121211331231131213113213311213131311123311321331121\
312113312311332111314111221411431111111224111422121124121421141122141221112214112412122114122411142112142211241211\
221114413111241112134111111242121142121241114212124112124211411212421112421211212141214121412121111143111341131141\
1141131143114111134113111131411141313111414111312114122112142112322331112";

/// The widths of the bars and gaps of a bar code, beginning with a bar. `None` for
/// letters outside of ASCII.
pub(crate) fn code_128(text: &str) -> Option<Vec<usize>> {
    if text.is_empty() || !text.bytes().all(|byte| (32..127).contains(&byte)) {
        return None;
    }
    // Pairs of digits need half the room.
    let is_number = text.len().is_multiple_of(2) && text.bytes().all(|byte| byte.is_ascii_digit());
    let digit = |byte: &u8| usize::from(byte - b'0');
    let mut signs: Vec<usize> = if is_number {
        let pairs = text.as_bytes().chunks(2).map(|pair| digit(&pair[0]) * 10 + digit(&pair[1]));
        std::iter::once(105).chain(pairs).collect()
    } else {
        std::iter::once(104).chain(text.bytes().map(|byte| usize::from(byte - 32))).collect()
    };
    let check = signs.iter().enumerate().map(|(at, sign)| at.max(1) * sign).sum::<usize>() % 103;
    signs.extend([check, 106]);
    let widths = |sign: usize| &BARS.as_bytes()[sign * 6..if sign == 106 { BARS.len() } else { sign * 6 + 6 }];
    Some(signs.into_iter().flat_map(|sign| widths(sign).iter().map(digit)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_qr_code_grows_with_its_text() {
        assert_eq!(qr(b"https://k18k.github.io").unwrap().len(), 25);
        assert_eq!(qr(&[b'a'; 2331]).unwrap().len(), 177);
        assert!(qr(&[b'a'; 2332]).is_none());
        // The field gives back 1 for a number and its inverse.
        assert_eq!((times(2, 0x8E), times(7, 1)), (1, 7));
    }

    #[test]
    fn each_sign_of_a_bar_code_has_its_own_eleven_units() {
        assert_eq!(BARS.len(), 106 * 6 + 7);
        let signs: std::collections::BTreeSet<&str> = (0..106).map(|sign| &BARS[sign * 6..sign * 6 + 6]).collect();
        assert_eq!(signs.len(), 106);
        assert!(signs.iter().all(|sign| sign.bytes().map(|width| u32::from(width - b'0')).sum::<u32>() == 11));
        assert_eq!(code_128("PJJ123C").unwrap().len(), 9 * 6 + 7);
        assert_eq!(code_128("123456").unwrap().len(), 5 * 6 + 7);
        assert!(code_128("ż").is_none() && code_128("").is_none());
    }
}
