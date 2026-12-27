//! Compression as PDF and PNG use it (zlib, RFC 1950 and 1951).

const LENGTHS: [(u16, u8); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];
const DISTANCES: [(u16, u8); 30] = [
    (1, 0),
    (2, 0),
    (3, 0),
    (4, 0),
    (5, 1),
    (7, 1),
    (9, 2),
    (13, 2),
    (17, 3),
    (25, 3),
    (33, 4),
    (49, 4),
    (65, 5),
    (97, 5),
    (129, 6),
    (193, 6),
    (257, 7),
    (385, 7),
    (513, 8),
    (769, 8),
    (1025, 9),
    (1537, 9),
    (2049, 10),
    (3073, 10),
    (4097, 11),
    (6145, 11),
    (8193, 12),
    (12289, 12),
    (16385, 13),
    (24577, 13),
];

struct Writer {
    bytes: Vec<u8>,
    bits: u32,
    count: u32,
}

impl Writer {
    fn put(&mut self, value: u32, count: u32) {
        self.bits |= value << self.count;
        self.count += count;
        while self.count >= 8 {
            self.bytes.push(self.bits as u8);
            self.bits >>= 8;
            self.count -= 8;
        }
    }

    /// A code of the fixed table, whose bits go in from the top.
    fn code(&mut self, symbol: u32) {
        let (code, length) = match symbol {
            0..=143 => (0x30 + symbol, 8),
            144..=255 => (0x190 + symbol - 144, 9),
            256..=279 => (symbol - 256, 7),
            _ => (0xC0 + symbol - 280, 8),
        };
        self.put(code.reverse_bits() >> (32 - length), length);
    }
}

fn place(table: &[(u16, u8)], value: usize) -> usize {
    table.partition_point(|(base, _)| usize::from(*base) <= value) - 1
}

/// Packs bytes. Not as small as zlib does it, but close for the text of a page.
pub fn pack(data: &[u8]) -> Vec<u8> {
    let mut out = Writer { bytes: vec![0x78, 0x9C], bits: 0, count: 0 };
    out.put(0b011, 3);
    let hash = |at: usize| {
        let key = u32::from(data[at]) | u32::from(data[at + 1]) << 8 | u32::from(data[at + 2]) << 16;
        (key.wrapping_mul(0x9E37_79B1) >> 17) as usize
    };
    // Where these three bytes stood last, and before that.
    let mut newest = vec![usize::MAX; 1 << 15];
    let mut older = vec![usize::MAX; data.len()];
    // The last two bytes begin nothing that is long enough.
    let ends = data.len().saturating_sub(2);
    let mut at = 0;
    while at < data.len() {
        let (mut best, mut distance) = (0, 0);
        if at + 3 <= data.len() {
            let mut from = newest[hash(at)];
            let longest = (data.len() - at).min(258);
            for _ in 0..32 {
                if from == usize::MAX || at - from > 32_768 {
                    break;
                }
                let length = (0..longest).take_while(|step| data[from + step] == data[at + step]).count();
                if length > best {
                    (best, distance) = (length, at - from);
                }
                from = older[from];
            }
        }
        let step = if best >= 3 {
            let length = place(&LENGTHS, best);
            out.code(257 + length as u32);
            out.put((best - usize::from(LENGTHS[length].0)) as u32, LENGTHS[length].1.into());
            let far = place(&DISTANCES, distance);
            out.put((far as u32).reverse_bits() >> 27, 5);
            out.put((distance - usize::from(DISTANCES[far].0)) as u32, DISTANCES[far].1.into());
            best
        } else {
            out.code(data[at].into());
            1
        };
        for (seen, before) in older.iter_mut().enumerate().take(ends.min(at + step)).skip(at) {
            let slot = hash(seen);
            *before = std::mem::replace(&mut newest[slot], seen);
        }
        at += step;
    }
    out.code(256);
    out.put(0, 7);
    let (mut a, mut b) = (1_u32, 0_u32);
    for byte in data {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    out.bytes.extend((b << 16 | a).to_be_bytes());
    out.bytes
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn bit(&mut self) -> Option<u32> {
        let bit = self.data.get(self.at / 8)? >> (self.at % 8) & 1;
        self.at += 1;
        Some(bit.into())
    }

    fn bits(&mut self, count: u8) -> Option<usize> {
        (0..count).try_fold(0, |value, place| Some(value | (self.bit()? as usize) << place))
    }

    fn symbol(&mut self, table: &Table) -> Option<usize> {
        let (mut code, mut first, mut index) = (0_i32, 0_i32, 0_i32);
        for length in 1..16 {
            code |= self.bit()? as i32;
            let count = table.counts[length];
            if code - count < first {
                return table.symbols.get((index + code - first) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

struct Table {
    counts: [i32; 16],
    symbols: Vec<usize>,
}

impl Table {
    fn new(lengths: &[u8]) -> Table {
        let mut counts = [0; 16];
        lengths.iter().for_each(|length| counts[usize::from(*length)] += 1);
        counts[0] = 0;
        let mut symbols: Vec<usize> = (0..lengths.len()).filter(|symbol| lengths[*symbol] > 0).collect();
        symbols.sort_by_key(|symbol| lengths[*symbol]);
        Table { counts, symbols }
    }
}

/// Unpacks what a PNG holds, up to a size. `None` if it is damaged.
pub fn unpack(data: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut input = Reader { data: data.get(2..)?, at: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let is_last = input.bit()? == 1;
        let (literals, distances) = match input.bits(2)? {
            0 => {
                input.at = input.at.div_ceil(8) * 8;
                let length = input.bits(16)?;
                input.bits(16)?;
                let from = input.at / 8;
                out.extend(input.data.get(from..from + length)?);
                input.at += length * 8;
                if is_last || out.len() > most {
                    return (out.len() <= most).then_some(out);
                }
                continue;
            }
            1 => {
                let mut lengths = [8_u8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                (Table::new(&lengths), Table::new(&[5; 30]))
            }
            2 => {
                let (literals, distances, codes) = (input.bits(5)? + 257, input.bits(5)? + 1, input.bits(4)? + 4);
                let mut lengths = [0_u8; 19];
                for place in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].into_iter().take(codes)
                {
                    lengths[place] = input.bits(3)? as u8;
                }
                let table = Table::new(&lengths);
                let mut lengths: Vec<u8> = Vec::new();
                while lengths.len() < literals + distances {
                    let (value, times) = match input.symbol(&table)? {
                        16 => (*lengths.last()?, 3 + input.bits(2)?),
                        17 => (0, 3 + input.bits(3)?),
                        18 => (0, 11 + input.bits(7)?),
                        length => (length as u8, 1),
                    };
                    lengths.extend(std::iter::repeat_n(value, times));
                }
                (Table::new(&lengths[..literals]), Table::new(&lengths[literals..literals + distances]))
            }
            _ => return None,
        };
        loop {
            match input.symbol(&literals)? {
                byte @ 0..=255 => out.push(byte as u8),
                256 => break,
                symbol => {
                    let (base, extra) = *LENGTHS.get(symbol - 257)?;
                    let length = usize::from(base) + input.bits(extra)?;
                    let (base, extra) = *DISTANCES.get(input.symbol(&distances)?)?;
                    let distance = usize::from(base) + input.bits(extra)?;
                    let from = out.len().checked_sub(distance)?;
                    (from..from + length).for_each(|at| out.push(out[at]));
                }
            }
            if out.len() > most {
                return None;
            }
        }
        if is_last {
            return Some(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_packed_comes_out_the_same() {
        let text = "0.2 0.4 0.6 rg 40 700 Td <0012> Tj ET\n".repeat(500);
        let noise: Vec<u8> = (0..70_000_u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        for data in [&b""[..], b"a", b"aaaaaaaaaaaaaaaaaaaaaa", text.as_bytes(), &noise] {
            assert_eq!(unpack(&pack(data), 1 << 20).as_deref(), Some(data));
        }
        assert!(pack(text.as_bytes()).len() < text.len() / 50);
    }

    #[test]
    fn damaged_data_is_refused() {
        let packed = pack(b"a page of text, a page of text");
        assert_eq!(unpack(&packed[..8], 100), None);
        assert_eq!(unpack(&packed, 5), None, "larger than it may be");
    }
}
