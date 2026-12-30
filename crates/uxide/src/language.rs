//! The language of the app, and the few words that come from Uxide itself.

use std::cell::RefCell;

use crate::platform::locale;

thread_local! {
    /// The languages the app has texts in; empty when it did not say.
    static OFFERED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static WORDS: RefCell<Option<Words>> = const { RefCell::new(None) };
}

/// Those that the app has said.
pub(crate) fn offered() -> Vec<String> {
    OFFERED.with_borrow(Clone::clone)
}

/// Says which languages the app has texts in, the usual one first.
/// `#[uxide::main]` calls it with `languages` from `uxide.toml`.
pub fn set_languages(languages: &[&str]) {
    let all: Vec<String> = languages.iter().map(|language| language.to_string()).collect();
    offer(all.clone());
    crate::patches::inside::tell(|| crate::patches::inside::News::Languages(all));
}

pub(crate) fn offer(languages: Vec<String>) {
    OFFERED.set(languages);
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
#[cfg(any(
    all(target_arch = "wasm32", not(target_os = "wasi")),
    target_os = "ios",
    target_os = "android",
    all(uxide_desktop, any(target_os = "linux", target_os = "windows"))
))]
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
    /// What a screen reader on Android offers for a row that can be moved.
    pub move_up: String,
    pub move_down: String,
}

/// The words for the language of the app.
impl Default for Words {
    fn default() -> Self {
        let language = language();
        let known = KNOWN.iter().find(|(code, _)| *code == main_part(&language));
        let [back, cancel, move_up, move_down] =
            known.map_or(["Back", "Cancel", "Move up", "Move down"], |(_, words)| *words).map(str::to_string);
        Words { back, cancel, ok: "OK".to_string(), move_up, move_down }
    }
}

/// Each language with "Back", "Cancel", "Move up" and "Move down".
const KNOWN: [(&str, [&str; 4]); 26] = [
    ("ar", ["رجوع", "إلغاء", "نقل لأعلى", "نقل لأسفل"]),
    ("bg", ["Назад", "Отказ", "Преместване нагоре", "Преместване надолу"]),
    ("cs", ["Zpět", "Zrušit", "Posunout nahoru", "Posunout dolů"]),
    ("da", ["Tilbage", "Annuller", "Flyt op", "Flyt ned"]),
    ("de", ["Zurück", "Abbrechen", "Nach oben", "Nach unten"]),
    ("el", ["Πίσω", "Άκυρο", "Μετακίνηση πάνω", "Μετακίνηση κάτω"]),
    ("es", ["Atrás", "Cancelar", "Subir", "Bajar"]),
    ("fi", ["Takaisin", "Kumoa", "Siirrä ylös", "Siirrä alas"]),
    ("fr", ["Retour", "Annuler", "Monter", "Descendre"]),
    ("he", ["חזרה", "ביטול", "העבר למעלה", "העבר למטה"]),
    ("hr", ["Natrag", "Odustani", "Pomakni gore", "Pomakni dolje"]),
    ("hu", ["Vissza", "Mégse", "Mozgatás felfelé", "Mozgatás lefelé"]),
    ("it", ["Indietro", "Annulla", "Sposta su", "Sposta giù"]),
    ("ja", ["戻る", "キャンセル", "上へ移動", "下へ移動"]),
    ("ko", ["뒤로", "취소", "위로 이동", "아래로 이동"]),
    ("nb", ["Tilbake", "Avbryt", "Flytt opp", "Flytt ned"]),
    ("nl", ["Terug", "Annuleer", "Omhoog", "Omlaag"]),
    ("pl", ["Wróć", "Anuluj", "Przenieś wyżej", "Przenieś niżej"]),
    ("pt", ["Voltar", "Cancelar", "Mover para cima", "Mover para baixo"]),
    ("ro", ["Înapoi", "Anulează", "Mută în sus", "Mută în jos"]),
    ("ru", ["Назад", "Отмена", "Переместить вверх", "Переместить вниз"]),
    ("sk", ["Späť", "Zrušiť", "Posunúť nahor", "Posunúť nadol"]),
    ("sv", ["Tillbaka", "Avbryt", "Flytta upp", "Flytta ned"]),
    ("tr", ["Geri", "Vazgeç", "Yukarı taşı", "Aşağı taşı"]),
    ("uk", ["Назад", "Скасувати", "Перемістити вгору", "Перемістити вниз"]),
    ("zh", ["返回", "取消", "上移", "下移"]),
];

/// Replaces the words that come from Uxide, for a language it does not know or
/// for others that fit the app better:
/// `set_words(Words { cancel: "Never mind".into(), ..Words::default() })`.
pub fn set_words(words: Words) {
    hear_words(words.clone());
    crate::patches::inside::tell(|| crate::patches::inside::News::Words(crate::patches::inside::texts(words)));
}

pub(crate) fn hear_words(words: Words) {
    WORDS.set(Some(words));
}

/// Those that the app has chosen.
pub(crate) fn own_words() -> Option<Words> {
    WORDS.with_borrow(Clone::clone)
}

pub(crate) fn words() -> Words {
    WORDS.with_borrow(Clone::clone).unwrap_or_default()
}
