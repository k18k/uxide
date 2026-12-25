//! The language of the app, and the few words that come from Uxide itself.

use std::cell::RefCell;

use crate::platform::locale;

thread_local! {
    /// The languages the app has texts in; empty when it did not say.
    static OFFERED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static WORDS: RefCell<Option<Words>> = const { RefCell::new(None) };
}

/// Says which languages the app has texts in, the usual one first.
/// `#[uxide::main]` calls it with `languages` from `uxide.toml`.
pub fn set_languages(languages: &[&str]) {
    OFFERED.set(languages.iter().map(|language| language.to_string()).collect());
}

/// The language of a code such as `pl-PL`: `pl`.
fn main_part(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

/// The language for the app's texts, such as `pl`: the user's if the app has it,
/// and otherwise the first one under `languages` in `uxide.toml`. Without that
/// list it is the user's. For numbers and dates see [`locale`](crate::locale).
///
/// ```
/// use uxide::prelude::*;
///
/// # let app = uxide::headless::Headless::mount(|| "");
/// # app.set_locale("pl-PL");
/// let greeting = if language() == "pl" { "Cześć" } else { "Hello" };
/// # assert_eq!(greeting, "Cześć");
/// ```
pub fn language() -> String {
    let wanted = locale();
    OFFERED.with_borrow(|offered| {
        let same = |own: &&String| own.eq_ignore_ascii_case(&wanted);
        let close = |own: &&String| main_part(own).eq_ignore_ascii_case(main_part(&wanted));
        let best = offered.iter().find(same).or_else(|| offered.iter().find(close)).or(offered.first());
        best.cloned().unwrap_or_else(|| main_part(&wanted).to_string())
    })
}

/// The position of [`language`] among those of an app, for `t!`.
#[doc(hidden)]
pub fn chosen_language(languages: &[&str]) -> usize {
    let own = language();
    languages.iter().position(|language| *language == own).unwrap_or(0)
}

/// Whether the texts run from right to left. Uxide mirrors the layout itself;
/// this is for pictures that point somewhere.
pub fn right_to_left() -> bool {
    let language = language();
    ["ar", "ckb", "dv", "fa", "he", "ps", "sd", "ug", "ur", "yi"].contains(&main_part(&language))
}

/// The form that a word has after a number, such as "2 faktury" and "5 faktur" in
/// Polish. `t!` uses it; without files of texts it helps too:
///
/// ```
/// use uxide::prelude::*;
///
/// fn invoices(count: usize) -> String {
///     let word = match Plural::of("pl", count) {
///         Plural::One => "faktura",
///         Plural::Few => "faktury",
///         _ => "faktur",
///     };
///     format!("{count} {word}")
/// }
/// assert_eq!([1, 3, 5, 12, 22].map(invoices).join(", "), "1 faktura, 3 faktury, 5 faktur, 12 faktur, 22 faktury");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plural {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

/// A whole number that can be counted with.
pub trait Count {
    fn count(self) -> u64;
}

macro_rules! counts {
    ($($number:ty)*) => {
        $(impl Count for $number {
            #[allow(unused_comparisons, clippy::cast_lossless)]
            fn count(self) -> u64 {
                // Two degrees below zero are two degrees.
                if self < 0 { (self as i128).unsigned_abs() as u64 } else { self as u64 }
            }
        })*
    };
}

counts!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize);

impl Plural {
    /// The form for a whole number in a language, after the rules of Unicode.
    pub fn of(language: &str, count: impl Count) -> Plural {
        let count = count.count();
        let (ten, hundred) = (count % 10, count % 100);
        let few = (2..=4).contains(&ten) && !(12..=14).contains(&hundred);
        let pick =
            |rules: &[(bool, Plural)]| rules.iter().find(|(fits, _)| *fits).map_or(Plural::Other, |(_, form)| *form);
        use Plural::{Few, Many, One, Other, Two, Zero};
        match main_part(language) {
            "ar" => pick(&[
                (count == 0, Zero),
                (count == 1, One),
                (count == 2, Two),
                ((3..=10).contains(&hundred), Few),
                (hundred >= 11, Many),
            ]),
            "be" | "ru" | "uk" => pick(&[(ten == 1 && hundred != 11, One), (few, Few), (true, Many)]),
            "bs" | "hr" | "sr" => pick(&[(ten == 1 && hundred != 11, One), (few, Few)]),
            "cs" | "sk" => pick(&[(count == 1, One), ((2..=4).contains(&count), Few)]),
            "fr" | "hi" | "fa" | "pt" => pick(&[(count <= 1, One)]),
            "he" => pick(&[(count == 1, One), (count == 2, Two)]),
            "id" | "ja" | "ko" | "ms" | "th" | "vi" | "zh" => Other,
            "lt" => {
                let teens = (11..=19).contains(&hundred);
                pick(&[(ten == 1 && !teens, One), (ten >= 2 && !teens, Few)])
            }
            "lv" => pick(&[(ten == 0 || (11..=19).contains(&hundred), Zero), (ten == 1, One)]),
            "pl" => pick(&[(count == 1, One), (few, Few), (true, Many)]),
            "ro" => pick(&[(count == 1, One), (count == 0 || (1..=19).contains(&hundred), Few)]),
            "sl" => pick(&[(hundred == 1, One), (hundred == 2, Two), (hundred == 3 || hundred == 4, Few)]),
            _ => pick(&[(count == 1, One)]),
        }
    }
}

/// Whether the app said which languages it has.
#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
pub(crate) fn is_known() -> bool {
    OFFERED.with_borrow(|offered| !offered.is_empty())
}

/// The words Uxide shows by itself, where the system has none of its own.
/// They follow [`language`]; `set_words` replaces them.
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    /// On the way back from a pushed screen, on Android and the web.
    pub back: String,
    /// In dialogs without a label for it.
    pub cancel: String,
    pub ok: String,
}

const KNOWN: [(&str, &str, &str); 26] = [
    ("ar", "رجوع", "إلغاء"),
    ("bg", "Назад", "Отказ"),
    ("cs", "Zpět", "Zrušit"),
    ("da", "Tilbage", "Annuller"),
    ("de", "Zurück", "Abbrechen"),
    ("el", "Πίσω", "Άκυρο"),
    ("es", "Atrás", "Cancelar"),
    ("fi", "Takaisin", "Kumoa"),
    ("fr", "Retour", "Annuler"),
    ("he", "חזרה", "ביטול"),
    ("hr", "Natrag", "Odustani"),
    ("hu", "Vissza", "Mégse"),
    ("it", "Indietro", "Annulla"),
    ("ja", "戻る", "キャンセル"),
    ("ko", "뒤로", "취소"),
    ("nb", "Tilbake", "Avbryt"),
    ("nl", "Terug", "Annuleer"),
    ("pl", "Wróć", "Anuluj"),
    ("pt", "Voltar", "Cancelar"),
    ("ro", "Înapoi", "Anulează"),
    ("ru", "Назад", "Отмена"),
    ("sk", "Späť", "Zrušiť"),
    ("sv", "Tillbaka", "Avbryt"),
    ("tr", "Geri", "Vazgeç"),
    ("uk", "Назад", "Скасувати"),
    ("zh", "返回", "取消"),
];

/// Replaces the words that come from Uxide, for a language it does not know or
/// for others that fit the app better.
pub fn set_words(words: Words) {
    WORDS.set(Some(words));
}

pub(crate) fn words() -> Words {
    if let Some(own) = WORDS.with_borrow(Clone::clone) {
        return own;
    }
    let language = language();
    let known = KNOWN.iter().find(|(code, ..)| *code == main_part(&language));
    let (back, cancel) = known.map_or(("Back", "Cancel"), |(_, back, cancel)| (back, cancel));
    Words { back: back.to_string(), cancel: cancel.to_string(), ok: "OK".to_string() }
}
