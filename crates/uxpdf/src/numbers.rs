//! Numbers as people write them.

/// How a country writes numbers: `Numbers::POLISH.show(1234.5, 2)` is `1 234,50`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    thousands: char,
    decimal: char,
}

/// A space at which no line ends.
const SPACE: char = '\u{a0}';

impl Numbers {
    /// `1,234.50`
    pub const ENGLISH: Numbers = Numbers::new(',', '.');
    /// `1.234,50`, also in Spain, Italy and the Netherlands
    pub const GERMAN: Numbers = Numbers::new('.', ',');
    /// `1 234,50`, also in France, Czechia and Ukraine
    pub const POLISH: Numbers = Numbers::new(' ', ',');
    /// `1’234.50`
    pub const SWISS: Numbers = Numbers::new('’', '.');

    /// The signs between thousands and before the decimals.
    pub const fn new(thousands: char, decimal: char) -> Numbers {
        Numbers { thousands: if thousands == ' ' { SPACE } else { thousands }, decimal }
    }

    /// A number with this many decimals.
    pub fn show(&self, value: impl Into<f64>, decimals: usize) -> String {
        let value = value.into();
        if !value.is_finite() {
            return "–".into();
        }
        let plain = format!("{:.decimals$}", value.abs());
        let (whole, rest) = plain.split_once('.').unwrap_or((&plain, ""));
        let mut text = String::new();
        // `-0.001` with two decimals is not below zero.
        if value < 0.0 && plain.contains(|digit: char| digit.is_ascii_digit() && digit != '0') {
            text.push('-');
        }
        for (index, digit) in whole.chars().enumerate() {
            if index > 0 && (whole.len() - index) % 3 == 0 {
                text.push(self.thousands);
            }
            text.push(digit);
        }
        if !rest.is_empty() {
            text.push(self.decimal);
            text += rest;
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_stand_apart() {
        assert_eq!(Numbers::ENGLISH.show(1_234_567.891, 2), "1,234,567.89");
        assert_eq!(Numbers::GERMAN.show(-1234, 0), "-1.234");
        assert_eq!(Numbers::POLISH.show(1234.5, 2).replace(SPACE, "_"), "1_234,50");
        assert_eq!(Numbers::ENGLISH.show(-0.001, 2), "0.00");
        assert_eq!(Numbers::ENGLISH.show(999, 1), "999.0");
        assert_eq!(Numbers::ENGLISH.show(f64::NAN, 1), "–");
    }
}
