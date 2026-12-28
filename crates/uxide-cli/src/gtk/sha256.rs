//! SHA-256, for downloads and for packages.

/// The first bits of a root of the first prime numbers, computed as the standard says.
fn roots<const N: usize>(power: f64) -> [u32; N] {
    let mut found = [0; N];
    let primes = (2_u32..)
        .filter(|number| (2..*number).take_while(|part| part * part <= *number).all(|part| number % part != 0));
    for (place, prime) in found.iter_mut().zip(primes) {
        *place = (f64::from(prime).powf(power).fract() * 2_f64.powi(32)) as u32;
    }
    found
}

pub fn digest(data: &[u8]) -> [u8; 32] {
    // Exact for these numbers: the tests compare with known digests.
    let parts: [u32; 64] = roots(1.0 / 3.0);
    let mut state: [u32; 8] = roots(0.5);
    let mut end = data[data.len() / 64 * 64..].to_vec();
    end.push(0x80);
    while end.len() % 64 != 56 {
        end.push(0);
    }
    end.extend((data.len() as u64 * 8).to_be_bytes());
    for block in data.as_chunks::<64>().0.iter().chain(end.as_chunks::<64>().0) {
        let mut words = [0_u32; 64];
        for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for place in 16..64 {
            let (one, two) = (words[place - 15], words[place - 2]);
            let one = one.rotate_right(7) ^ one.rotate_right(18) ^ one >> 3;
            let two = two.rotate_right(17) ^ two.rotate_right(19) ^ two >> 10;
            words[place] = words[place - 16].wrapping_add(one).wrapping_add(words[place - 7]).wrapping_add(two);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (word, part) in words.iter().zip(parts) {
            let sum = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let one = h.wrapping_add(sum).wrapping_add(e & f ^ !e & g).wrapping_add(part).wrapping_add(*word);
            let sum = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let two = sum.wrapping_add(a & b ^ a & c ^ b & c);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(one), c, b, a, one.wrapping_add(two));
        }
        for (old, new) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *old = old.wrapping_add(new);
        }
    }
    let mut all = [0; 32];
    for (bytes, word) in all.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *bytes = word.to_be_bytes();
    }
    all
}

pub fn hex(data: &[u8]) -> String {
    digest(data).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::hex;

    #[test]
    fn digests_are_those_of_the_standard() {
        assert_eq!(hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&[b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }
}
