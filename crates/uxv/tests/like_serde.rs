//! uxv and `serde_json` have to agree: on what is JSON, on what it says, and on what is written.

use std::collections::BTreeMap;

use uxv::{Json, Uxv};

/// Numbers that look random and are the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }

    fn text(&mut self) -> String {
        const SIGNS: [&str; 16] = [
            "a", "Z", "ż", "漢", "😀", "\"", "\\", "/", "\n", "\t", "\r", "\u{0}", "\u{1f}", "\u{7f}", "\u{2028}", " ",
        ];
        (0..self.roll(6)).map(|_| SIGNS[self.roll(SIGNS.len())]).collect()
    }

    fn value(&mut self, depth: usize) -> serde_json::Value {
        match self.roll(if depth == 0 { 6 } else { 8 }) {
            0 => serde_json::Value::Null,
            1 => (self.roll(2) == 0).into(),
            2 => (self.roll(1 << 40) as i64 - (1 << 39)).into(),
            3 => f64::from_bits(self.0).into(),
            4 | 5 => self.text().into(),
            6 => (0..self.roll(5)).map(|_| self.value(depth - 1)).collect(),
            _ => (0..self.roll(5))
                .map(|_| (self.text(), self.value(depth - 1)))
                .collect::<serde_json::Map<_, _>>()
                .into(),
        }
    }
}

/// The same value, as far as `serde_json` can see it.
fn seen(json: &Json<'_>) -> serde_json::Value {
    serde_json::from_str(&json.to_string()).unwrap()
}

#[test]
fn random_values_are_read_and_written_alike() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    for _ in 0..20_000 {
        let value = dice.value(4);
        for text in [value.to_string(), serde_json::to_string_pretty(&value).unwrap()] {
            let own = Json::parse(&text).unwrap_or_else(|errors| panic!("{errors}: {text}"));
            assert_eq!(seen(&own), serde_json::from_str::<serde_json::Value>(&text).unwrap(), "{text}");
        }
    }
}

#[test]
fn broken_text_is_refused_by_both() {
    let mut dice = Dice(42);
    let (mut good, mut bad) = (0, 0);
    for _ in 0..40_000 {
        let mut text: Vec<char> = dice.value(3).to_string().chars().collect();
        for _ in 0..=dice.roll(2) {
            const SIGNS: [char; 22] = [
                '{', '}', '[', ']', ',', ':', '"', '\\', 'u', 'd', '8', '0', '1', '-', '+', '.', 'e', 't', 'n', ' ',
                '\n', 'x',
            ];
            let at = dice.roll(text.len() + 1);
            match dice.roll(3) {
                0 => text.insert(at, SIGNS[dice.roll(SIGNS.len())]),
                1 if at < text.len() => text[at] = SIGNS[dice.roll(SIGNS.len())],
                _ => text.truncate(at),
            }
        }
        let text: String = text.into_iter().collect();
        let (own, theirs) = (Json::parse(&text), serde_json::from_str::<serde_json::Value>(&text));
        match (&own, &theirs) {
            (Ok(own), Ok(theirs)) => assert_eq!(seen(own), *theirs, "{text}"),
            // A number beyond all others is JSON. Whether it fits is seen when it becomes an `f64`.
            (Ok(_), Err(error)) if error.to_string().starts_with("number out of range") => {}
            (Err(_), Err(_)) => {}
            _ => panic!("uxv says {own:?} and serde_json {theirs:?}: {text:?}"),
        }
        if own.is_ok() { good += 1 } else { bad += 1 }
    }
    assert!(good > 2_000 && bad > 10_000, "{good} good ones and {bad} bad ones show too little");
}

#[test]
fn numbers_keep_every_digit() {
    let mut dice = Dice(7);
    for _ in 0..50_000 {
        dice.roll(2);
        let number = f64::from_bits(dice.0);
        if number.is_finite() {
            assert_eq!(f64::from_json(&number.to_json()).unwrap().to_bits(), number.to_bits());
            // `serde_json` may be off by the last digit here, so Rust itself is asked.
            assert_eq!(number.to_json().parse::<f64>().unwrap().to_bits(), number.to_bits());
        }
        let small = f32::from_bits(dice.0 as u32);
        if small.is_finite() {
            assert_eq!(f32::from_json(&small.to_json()).unwrap().to_bits(), small.to_bits());
        }
    }
    for text in [i128::MIN.to_string(), u128::MAX.to_string(), u64::MAX.to_string()] {
        assert_eq!(Json::parse(&text).unwrap().to_string(), text);
    }
    assert_eq!(
        (i128::from_json(&i128::MIN.to_string()), u128::from_json(&u128::MAX.to_string())),
        (Ok(i128::MIN), Ok(u128::MAX))
    );
    assert_eq!((f64::NAN.to_json(), f32::INFINITY.to_json()), ("null".to_string(), "null".to_string()));
}

#[derive(Debug, PartialEq, Clone, Uxv, serde::Serialize, serde::Deserialize)]
struct Order {
    id: u64,
    name: String,
    price: f64,
    paid: bool,
    state: State,
    lines: Vec<(String, i32)>,
    extra: BTreeMap<String, Option<Vec<u8>>>,
}

#[derive(Debug, PartialEq, Clone, Uxv, serde::Serialize, serde::Deserialize)]
enum State {
    New,
    Sent(u8),
    Returned { why: String, back: bool },
}

#[test]
fn structs_look_the_same_in_json() {
    let mut dice = Dice(99);
    for _ in 0..5_000 {
        let order = Order {
            id: dice.0,
            name: dice.text(),
            price: dice.roll(100_000) as f64 / 100.0,
            paid: dice.roll(2) == 0,
            state: match dice.roll(3) {
                0 => State::New,
                1 => State::Sent(dice.roll(256) as u8),
                _ => State::Returned { why: dice.text(), back: true },
            },
            lines: (0..dice.roll(4)).map(|_| (dice.text(), dice.roll(9) as i32 - 4)).collect(),
            extra: (0..dice.roll(4)).map(|_| (dice.text(), (dice.roll(2) == 0).then(|| vec![1, 2]))).collect(),
        };
        let (own, theirs) = (order.to_json(), serde_json::to_string(&order).unwrap());
        assert_eq!(own, theirs);
        assert_eq!(Order::from_json(&theirs).unwrap(), order);
    }
}

#[test]
fn a_mistake_in_the_text_has_a_line_and_a_column() {
    let errors = Json::parse("{\n  \"a\": 1,\n  \"ż\" 2\n}").unwrap_err();
    assert_eq!(errors.to_string(), "is not JSON: expected `:` at line 3, column 7");
    let deep = "[".repeat(200_000);
    assert_eq!(Json::parse(&deep).unwrap_err().to_string(), "is not JSON: expected fewer levels at line 1, column 129");
    for bad in [
        "",
        " ",
        "1 2",
        "01",
        "1.",
        "-",
        "\"\u{1}\"",
        r#""\ud800""#,
        r#""\udc00""#,
        "tru",
        "[1,]",
        "{\"a\":1,}",
        "\u{feff}1",
    ] {
        assert!(Json::parse(bad).is_err(), "{bad:?}");
    }
}
