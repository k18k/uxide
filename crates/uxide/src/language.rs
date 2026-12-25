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

/// Whether the app said which languages it has.
#[cfg(target_arch = "wasm32")]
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
