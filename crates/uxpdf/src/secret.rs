//! Passwords: AES with 256 bits, as PDF 2.0 has it (ISO 32000-2, 7.6.4).

use std::cell::RefCell;
use std::fmt::Write;

#[rustfmt::skip]
const ROUNDS: [u64; 80] = [
    0x428A_2F98_D728_AE22, 0x7137_4491_23EF_65CD, 0xB5C0_FBCF_EC4D_3B2F, 0xE9B5_DBA5_8189_DBBC,
    0x3956_C25B_F348_B538, 0x59F1_11F1_B605_D019, 0x923F_82A4_AF19_4F9B, 0xAB1C_5ED5_DA6D_8118,
    0xD807_AA98_A303_0242, 0x1283_5B01_4570_6FBE, 0x2431_85BE_4EE4_B28C, 0x550C_7DC3_D5FF_B4E2,
    0x72BE_5D74_F27B_896F, 0x80DE_B1FE_3B16_96B1, 0x9BDC_06A7_25C7_1235, 0xC19B_F174_CF69_2694,
    0xE49B_69C1_9EF1_4AD2, 0xEFBE_4786_384F_25E3, 0x0FC1_9DC6_8B8C_D5B5, 0x240C_A1CC_77AC_9C65,
    0x2DE9_2C6F_592B_0275, 0x4A74_84AA_6EA6_E483, 0x5CB0_A9DC_BD41_FBD4, 0x76F9_88DA_8311_53B5,
    0x983E_5152_EE66_DFAB, 0xA831_C66D_2DB4_3210, 0xB003_27C8_98FB_213F, 0xBF59_7FC7_BEEF_0EE4,
    0xC6E0_0BF3_3DA8_8FC2, 0xD5A7_9147_930A_A725, 0x06CA_6351_E003_826F, 0x1429_2967_0A0E_6E70,
    0x27B7_0A85_46D2_2FFC, 0x2E1B_2138_5C26_C926, 0x4D2C_6DFC_5AC4_2AED, 0x5338_0D13_9D95_B3DF,
    0x650A_7354_8BAF_63DE, 0x766A_0ABB_3C77_B2A8, 0x81C2_C92E_47ED_AEE6, 0x9272_2C85_1482_353B,
    0xA2BF_E8A1_4CF1_0364, 0xA81A_664B_BC42_3001, 0xC24B_8B70_D0F8_9791, 0xC76C_51A3_0654_BE30,
    0xD192_E819_D6EF_5218, 0xD699_0624_5565_A910, 0xF40E_3585_5771_202A, 0x106A_A070_32BB_D1B8,
    0x19A4_C116_B8D2_D0C8, 0x1E37_6C08_5141_AB53, 0x2748_774C_DF8E_EB99, 0x34B0_BCB5_E19B_48A8,
    0x391C_0CB3_C5C9_5A63, 0x4ED8_AA4A_E341_8ACB, 0x5B9C_CA4F_7763_E373, 0x682E_6FF3_D6B2_B8A3,
    0x748F_82EE_5DEF_B2FC, 0x78A5_636F_4317_2F60, 0x84C8_7814_A1F0_AB72, 0x8CC7_0208_1A64_39EC,
    0x90BE_FFFA_2363_1E28, 0xA450_6CEB_DE82_BDE9, 0xBEF9_A3F7_B2C6_7915, 0xC671_78F2_E372_532B,
    0xCA27_3ECE_EA26_619C, 0xD186_B8C7_21C0_C207, 0xEADA_7DD6_CDE0_EB1E, 0xF57D_4F7F_EE6E_D178,
    0x06F0_67AA_7217_6FBA, 0x0A63_7DC5_A2C8_98A6, 0x113F_9804_BEF9_0DAE, 0x1B71_0B35_131C_471B,
    0x28DB_77F5_2304_7D84, 0x32CA_AB7B_40C7_2493, 0x3C9E_BE0A_15C9_BEBC, 0x431D_67C4_9C10_0D4C,
    0x4CC5_D4BE_CB3E_42B6, 0x597F_299C_FC65_7E2A, 0x5FCB_6FAB_3AD6_FAEC, 0x6C44_198C_4A47_5817,
];
#[rustfmt::skip]
const START_512: [u64; 8] = [
    0x6A09_E667_F3BC_C908, 0xBB67_AE85_84CA_A73B, 0x3C6E_F372_FE94_F82B, 0xA54F_F53A_5F1D_36F1,
    0x510E_527F_ADE6_82D1, 0x9B05_688C_2B3E_6C1F, 0x1F83_D9AB_FB41_BD6B, 0x5BE0_CD19_137E_2179,
];
#[rustfmt::skip]
const START_384: [u64; 8] = [
    0xCBBB_9D5D_C105_9ED8, 0x629A_292A_367C_D507, 0x9159_015A_3070_DD17, 0x152F_ECD8_F70E_5939,
    0x6733_2667_FFC0_0B31, 0x8EB4_4A87_6858_1511, 0xDB0C_2E0D_64F9_8FA7, 0x47B5_481D_BEFA_4FA4,
];

pub(crate) fn sha256(data: &[u8]) -> Vec<u8> {
    let mut state = START_512.map(|start| (start >> 32) as u32);
    let mut data = data.to_vec();
    let bits = data.len() as u64 * 8;
    data.push(0x80);
    data.resize((data.len() + 8).next_multiple_of(64) - 8, 0);
    data.extend(bits.to_be_bytes());
    for block in data.chunks(64) {
        let mut words = [0_u32; 64];
        for (word, bytes) in words.iter_mut().zip(block.chunks(4)) {
            *word = bytes.iter().fold(0, |word, byte| word << 8 | u32::from(*byte));
        }
        for at in 16..64 {
            let (a, b) = (words[at - 15], words[at - 2]);
            let a = a.rotate_right(7) ^ a.rotate_right(18) ^ a >> 3;
            let b = b.rotate_right(17) ^ b.rotate_right(19) ^ b >> 10;
            words[at] = words[at - 16].wrapping_add(a).wrapping_add(words[at - 7]).wrapping_add(b);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (word, round) in words.iter().zip(ROUNDS) {
            let mixed = (e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25)).wrapping_add(e & f ^ !e & g);
            let first = h.wrapping_add(mixed).wrapping_add((round >> 32) as u32).wrapping_add(*word);
            let second =
                (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add(a & b ^ a & c ^ b & c);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(first), c, b, a, first.wrapping_add(second));
        }
        for (part, more) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *part = part.wrapping_add(more);
        }
    }
    state.iter().flat_map(|part| part.to_be_bytes()).collect()
}

fn sha512(data: &[u8], start: [u64; 8], length: usize) -> Vec<u8> {
    let mut state = start;
    let mut data = data.to_vec();
    let bits = data.len() as u128 * 8;
    data.push(0x80);
    data.resize((data.len() + 16).next_multiple_of(128) - 16, 0);
    data.extend(bits.to_be_bytes());
    for block in data.chunks(128) {
        let mut words = [0_u64; 80];
        for (word, bytes) in words.iter_mut().zip(block.chunks(8)) {
            *word = bytes.iter().fold(0, |word, byte| word << 8 | u64::from(*byte));
        }
        for at in 16..80 {
            let (a, b) = (words[at - 15], words[at - 2]);
            let a = a.rotate_right(1) ^ a.rotate_right(8) ^ a >> 7;
            let b = b.rotate_right(19) ^ b.rotate_right(61) ^ b >> 6;
            words[at] = words[at - 16].wrapping_add(a).wrapping_add(words[at - 7]).wrapping_add(b);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (word, round) in words.iter().zip(ROUNDS) {
            let mixed = (e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41)).wrapping_add(e & f ^ !e & g);
            let first = h.wrapping_add(mixed).wrapping_add(round).wrapping_add(*word);
            let second =
                (a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39)).wrapping_add(a & b ^ a & c ^ b & c);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(first), c, b, a, first.wrapping_add(second));
        }
        for (part, more) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *part = part.wrapping_add(more);
        }
    }
    state.iter().flat_map(|part| part.to_be_bytes()).take(length).collect()
}

struct Aes {
    keys: Vec<[u8; 16]>,
    table: [u8; 256],
}

fn double(value: u8) -> u8 {
    value << 1 ^ if value & 0x80 != 0 { 0x1B } else { 0 }
}

impl Aes {
    /// With a key of 16 or 32 bytes.
    fn new(key: &[u8]) -> Aes {
        // The table comes from the inverse of each number, found by walking
        // through all of them in two directions.
        let mut table = [0x63_u8; 256];
        let (mut p, mut q) = (1_u8, 1_u8);
        loop {
            p ^= double(p);
            q ^= q << 1;
            q ^= q << 2;
            q ^= q << 4;
            q ^= if q & 0x80 != 0 { 0x09 } else { 0 };
            table[usize::from(p)] =
                q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63;
            if p == 1 {
                break;
            }
        }
        let words = key.len() / 4;
        let mut bytes = key.to_vec();
        let mut constant = 1_u8;
        for at in words..4 * (words + 7) {
            let mut word: [u8; 4] = bytes[at * 4 - 4..].try_into().expect("a word has four bytes");
            if at % words == 0 {
                word.rotate_left(1);
                word = word.map(|byte| table[usize::from(byte)]);
                word[0] ^= constant;
                constant = double(constant);
            } else if words == 8 && at % 8 == 4 {
                word = word.map(|byte| table[usize::from(byte)]);
            }
            for (index, byte) in word.into_iter().enumerate() {
                bytes.push(bytes[(at - words) * 4 + index] ^ byte);
            }
        }
        Aes { keys: bytes.chunks(16).map(|key| key.try_into().expect("a key has 16 bytes")).collect(), table }
    }

    fn block(&self, mut block: [u8; 16]) -> [u8; 16] {
        let mix = |block: &mut [u8; 16], key: &[u8; 16]| block.iter_mut().zip(key).for_each(|(byte, key)| *byte ^= key);
        mix(&mut block, &self.keys[0]);
        for (round, key) in self.keys.iter().enumerate().skip(1) {
            let mut next = [0; 16];
            for (index, byte) in next.iter_mut().enumerate() {
                // Each row moves by its number.
                *byte = self.table[usize::from(block[(index + 4 * (index % 4)) % 16])];
            }
            if round + 1 < self.keys.len() {
                for column in next.chunks_mut(4) {
                    let all = column.iter().fold(0, |all, byte| all ^ byte);
                    let first = column[0];
                    for index in 0..4 {
                        let neighbor = if index == 3 { first } else { column[index + 1] };
                        column[index] ^= all ^ double(column[index] ^ neighbor);
                    }
                }
            }
            block = next;
            mix(&mut block, key);
        }
        block
    }

    /// Each block is mixed with the one before. The data has whole blocks.
    fn chain(&self, start: [u8; 16], data: &[u8]) -> Vec<u8> {
        let mut last = start;
        let mut out = Vec::with_capacity(data.len());
        for block in data.chunks(16) {
            last.iter_mut().zip(block).for_each(|(byte, more)| *byte ^= more);
            last = self.block(last);
            out.extend(last);
        }
        out
    }
}

thread_local! {
    static SEED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Random bytes for keys, from outside: WebAssembly has no source of its own.
pub fn seed(bytes: &[u8]) {
    SEED.with_borrow_mut(|seed| {
        let old = std::mem::take(seed);
        *seed = sha256(&[&old, bytes].concat());
    });
}

/// 32 bytes that nobody can guess, or `None` where there is no source of them.
fn random() -> Option<[u8; 32]> {
    #[cfg(unix)]
    {
        use std::io::Read;
        let mut bytes = [0; 32];
        std::fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut bytes)).ok()?;
        seed(&bytes);
    }
    #[cfg(windows)]
    {
        use std::hash::{BuildHasher, Hasher};
        // Its two numbers come from the random source of Windows.
        let state = std::collections::hash_map::RandomState::new();
        for index in 0..8_u64 {
            let mut hasher = state.build_hasher();
            hasher.write_u64(index);
            seed(&hasher.finish().to_le_bytes());
        }
    }
    SEED.with_borrow_mut(|seed| {
        if seed.is_empty() {
            return None;
        }
        let bytes = sha256(&[seed.as_slice(), b"out"].concat());
        *seed = sha256(&[seed.as_slice(), b"next"].concat());
        bytes.try_into().ok()
    })
}

/// The slow hash that turns a password into a key (algorithm 2.B).
fn stretch(password: &[u8], salt: &[u8], user: &[u8]) -> Vec<u8> {
    let mut key = sha256(&[password, salt, user].concat());
    let mut round = 0;
    loop {
        let text = [password, &key, user].concat().repeat(64);
        let start = key[16..32].try_into().expect("it has 16 bytes");
        let mixed = Aes::new(&key[..16]).chain(start, &text);
        key = match mixed[..16].iter().map(|byte| u32::from(*byte)).sum::<u32>() % 3 {
            0 => sha256(&mixed),
            1 => sha512(&mixed, START_384, 48),
            _ => sha512(&mixed, START_512, 64),
        };
        round += 1;
        if round >= 64 && u32::from(*mixed.last().expect("it is not empty")) <= round - 32 {
            key.truncate(32);
            return key;
        }
    }
}

/// What a reader may do without the password of the owner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Forbidden {
    pub printing: bool,
    pub copying: bool,
    pub changing: bool,
}

pub(crate) struct Secret {
    key: Aes,
    /// The dictionary that says how to open the file.
    pub about: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::from("<"), |mut text, byte| {
        let _ = write!(text, "{byte:02X}");
        text
    }) + ">"
}

impl Secret {
    /// `None` if there are no random numbers.
    pub fn new(user: &str, owner: &str, forbidden: Forbidden) -> Option<Secret> {
        // More does not count.
        let [user, owner] = [user, owner].map(|password| &password.as_bytes()[..password.len().min(127)]);
        let (key, salts, more) = (random()?, random()?, random()?);
        let aes = Aes::new(&key);
        let entry = |password: &[u8], salts: &[u8], user: &[u8]| {
            let check = [&stretch(password, &salts[..8], user), salts].concat();
            let wrapped = Aes::new(&stretch(password, &salts[8..16], user)).chain([0; 16], &key);
            (check, wrapped)
        };
        let (u, ue) = entry(user, &salts[..16], &[]);
        let (o, oe) = entry(owner, &salts[16..], &u);
        // Readers for blind people may always take the text.
        let mut allowed = 0xFFFF_F0C0_u32 | 512;
        allowed |= if forbidden.printing { 0 } else { 4 | 2048 };
        allowed |= if forbidden.copying { 0 } else { 16 };
        allowed |= if forbidden.changing { 0 } else { 8 | 32 | 1024 };
        // Filling in a form is no change of the document.
        allowed |= 256;
        let mut rights = [0xFF; 16];
        rights[..4].copy_from_slice(&allowed.to_le_bytes());
        rights[8..12].copy_from_slice(b"Tadb");
        rights[12..].copy_from_slice(&more[..4]);
        let about = format!(
            "<< /Filter /Standard /V 5 /R 6 /Length 256 /P {} /U {} /UE {} /O {} /OE {} /Perms {} \
             /CF << /StdCF << /AuthEvent /DocOpen /CFM /AESV3 /Length 32 >> >> /StmF /StdCF /StrF /StdCF >>",
            allowed as i32,
            hex(&u),
            hex(&ue),
            hex(&o),
            hex(&oe),
            hex(&aes.block(rights))
        );
        Some(Secret { key: aes, about })
    }

    pub fn hide(&self, data: &[u8]) -> Vec<u8> {
        let start: [u8; 16] = random().map_or([0; 16], |bytes| bytes[..16].try_into().expect("it has 16 bytes"));
        let fill = 16 - data.len() % 16;
        let mut data = data.to_vec();
        data.extend(std::iter::repeat_n(fill as u8, fill));
        [&start[..], &self.key.chain(start, &data)].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> String {
        hex(bytes).to_lowercase()
    }

    /// From FIPS 180-4 and FIPS 197.
    #[test]
    fn the_examples_of_the_standards_come_out() {
        let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(text(&sha256(b"abc")), "<ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad>");
        assert_eq!(text(&sha256(long)), "<248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1>");
        assert!(text(&sha512(b"abc", START_512, 64)).starts_with("<ddaf35a193617abacc417349ae204131"));
        assert!(text(&sha512(b"abc", START_384, 48)).starts_with("<cb00753f45a35e8bb5a03d699ac65007"));
        let count = |to: u8| (0..to).collect::<Vec<u8>>();
        let plain: [u8; 16] = std::array::from_fn(|index| index as u8 * 0x11);
        assert_eq!(text(&Aes::new(&count(16)).block(plain)), "<69c4e0d86a7b0430d8cdb78070b4c55a>");
        assert_eq!(text(&Aes::new(&count(32)).block(plain)), "<8ea2b7ca516745bfeafc49904b496089>");
    }

    #[test]
    fn two_files_never_share_a_key() {
        assert_ne!(random().unwrap(), random().unwrap());
        let made = || Secret::new("a", "b", Forbidden::default()).unwrap().about;
        assert_ne!(made(), made());
    }
}
