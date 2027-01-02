//! The macro, with everything that it takes.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;

use uxv::{Errors, Json, Uxv};

/// What is wrong, one line for each thing.
fn wrong<T: uxv::Data + std::fmt::Debug>(text: &str) -> Vec<String> {
    T::from_json(text).unwrap_err().0.iter().map(ToString::to_string).collect()
}

fn back<T: uxv::Data + PartialEq + std::fmt::Debug>(text: &str) -> T {
    let value = T::from_json(text).unwrap_or_else(|errors| panic!("{errors}"));
    assert_eq!(T::from_json(&value.to_json()).unwrap(), value, "{}", value.to_json());
    assert_eq!(value.check(), Ok(()));
    value
}

fn accepted(terms: &bool) -> bool {
    *terms
}

#[derive(Debug, PartialEq, Uxv)]
struct SignUp {
    #[uxv(email, label = "E-mail")]
    email: String,
    #[uxv(password, min = 8)]
    password: String,
    #[uxv(same_as = password)]
    again: String,
    #[uxv(min = 18)]
    age: Option<u8>,
    #[uxv(rule = accepted)]
    terms: bool,
}

#[test]
fn a_struct_is_read_and_written() {
    let text = r#"{"email":"ada@example.com","password":"12345678","again":"12345678","age":36,"terms":true}"#;
    let data: SignUp = back(text);
    assert_eq!(data.age, Some(36));
    assert_eq!(data.to_json(), text);
}

#[test]
fn everything_that_is_wrong_comes_at_once_with_its_place() {
    let text = r#"{ "email": "ada@gmail", "password": "żółć", "again": "x", "age": 17, "terms": false, "debug": 1 }"#;
    assert_eq!(
        wrong::<SignUp>(text),
        [
            "email is not of the form email",
            "password has fewer than 8 characters",
            "age is less than 18",
            "terms is refused by the rule `accepted`",
            "debug is not known here",
        ]
    );
    assert_eq!(
        wrong::<SignUp>(r#"{ "email": 1, "age": 300, "terms": null, "terms": true }"#),
        [
            "email is not of the type string",
            "password is missing",
            "again is missing",
            "age is more than 255",
            "terms is not of the type boolean",
            "has the same key twice",
        ]
    );
    assert_eq!(wrong::<SignUp>("[]"), ["is not of the type object"]);
}

#[test]
fn a_value_made_by_the_program_can_be_checked_too() {
    let data =
        SignUp { email: "a@b.pl".into(), password: "12345678".into(), again: "2".into(), age: None, terms: true };
    let errors = data.check().unwrap_err();
    assert_eq!(errors.to_string(), "again is not the same as password");
    assert_eq!(errors.of("again").count(), 1);
}

#[test]
fn errors_travel_as_json() {
    let errors = SignUp::from_json(r#"{ "age": 3 }"#).unwrap_err();
    assert_eq!(Errors::from_json(&errors.to_json()).unwrap(), errors);
    assert!(errors.to_json().starts_with(r#"[{"path":["email"],"code":"required"},"#), "{}", errors.to_json());
}

fn after(end: &u32, start: &u32) -> bool {
    end > start
}

#[derive(Debug, PartialEq, Uxv)]
struct Range {
    name: String,
    start: u32,
    #[uxv(rule = after(start))]
    end: u32,
}

#[test]
fn a_rule_about_two_fields_runs_while_others_are_wrong() {
    assert_eq!(
        wrong::<Range>(r#"{ "start": 5, "end": 4 }"#),
        ["name is missing", "end is refused by the rule `after`"]
    );
    assert_eq!(wrong::<Range>(r#"{ "name": "", "end": 4 }"#), ["start is missing"]);
}

mod upper {
    use uxv::{Check, Json, Schemas, Uxv, of_type};

    pub fn read(json: Json<'_>, at: &mut Check) -> Option<String> {
        String::read(json, at).map(|text| text.to_uppercase())
    }

    pub fn write(value: &str, out: &mut String) {
        value.to_lowercase().write(out);
    }

    pub fn schema(_: &mut Schemas) -> Json<'static> {
        of_type("string")
    }
}

fn four() -> u32 {
    4
}

#[derive(Debug, PartialEq, Uxv)]
#[uxv(rename_all = "camelCase", loose)]
struct Many {
    first_name: String,
    #[uxv(rename = "type", alias = "kind")]
    sort: String,
    #[uxv(default = 5)]
    count: u32,
    #[uxv(default = four() + 1)]
    more: u32,
    #[uxv(default)]
    tags: Vec<String>,
    #[uxv(skip)]
    cache: HashMap<String, u8>,
    #[uxv(text)]
    address: IpAddr,
    #[uxv(with = upper)]
    code: String,
    #[uxv(null)]
    note: Option<String>,
    change: Option<Option<u8>>,
    r#move: Option<bool>,
    #[uxv(each(min = 1, max = 3))]
    words: Option<Vec<String>>,
}

#[test]
fn fields_take_their_attributes() {
    let text =
        r#"{ "firstName": "Ada", "kind": "a", "address": "127.0.0.1", "code": "ab", "change": null, "new": [1] }"#;
    let data: Many = back(text);
    assert_eq!((data.count, data.more, data.sort.as_str(), data.code.as_str()), (5, 5, "a", "AB"));
    assert_eq!((data.change, data.r#move), (Some(None), None));
    assert_eq!(
        data.to_json(),
        r#"{"firstName":"Ada","type":"a","count":5,"more":5,"tags":[],"address":"127.0.0.1","code":"ab","note":null,"change":null}"#
    );
    let text = r#"{ "firstName": "Ada", "type": "a", "address": "x", "code": "ab", "words": ["", "four"] }"#;
    assert_eq!(
        wrong::<Many>(text),
        ["address is not of the type IpAddr", "words[0] is empty", "words[1] has more than 3 characters"]
    );
}

#[derive(Debug, PartialEq, Uxv)]
#[uxv(default)]
struct Settings {
    theme: String,
    size: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { theme: "dark".into(), size: 1.5 }
    }
}

#[test]
fn a_struct_may_have_defaults_for_all_of_its_fields() {
    assert_eq!(back::<Settings>("{}"), Settings::default());
    assert_eq!(back::<Settings>(r#"{ "size": 2 }"#), Settings { size: 2.0, ..Settings::default() });
}

#[derive(Debug, PartialEq, Uxv)]
struct Page<T> {
    items: Vec<T>,
    #[uxv(flatten)]
    place: Place,
    #[uxv(flatten)]
    others: BTreeMap<String, u8>,
}

#[derive(Debug, PartialEq, Uxv)]
struct Place {
    #[uxv(min = 1)]
    page: u32,
    next: Option<u32>,
}

#[test]
fn flattened_fields_stand_among_the_others() {
    let data: Page<String> = back(r#"{ "page": 2, "items": ["a"], "x": 1, "y": 2 }"#);
    assert_eq!((data.place.page, data.others["y"]), (2, 2));
    assert_eq!(data.to_json(), r#"{"items":["a"],"page":2,"x":1,"y":2}"#);
    assert_eq!(
        wrong::<Page<bool>>(r#"{ "items": [true, 1, 2], "page": 0, "x": 999 }"#),
        [
            "items[1] is not of the type boolean",
            "items[2] is not of the type boolean",
            "page is less than 1",
            "x is more than 255"
        ]
    );
}

#[derive(Debug, PartialEq, Uxv)]
#[uxv(rename_all = "kebab-case")]
enum Shape {
    Empty,
    #[uxv(alias = "round")]
    Circle(#[uxv(min = 0.5)] f64),
    Line(i32, i32),
    TwoWords {
        #[uxv(min = 1)]
        wide: u32,
        high: Option<u32>,
    },
}

#[test]
fn an_enum_is_a_name_or_an_object_with_one_key() {
    assert_eq!(back::<Shape>(r#""empty""#), Shape::Empty);
    assert_eq!(back::<Shape>(r#"{ "round": 2 }"#).to_json(), r#"{"circle":2.0}"#);
    assert_eq!(back::<Shape>(r#"{ "line": [1, -2] }"#), Shape::Line(1, -2));
    assert_eq!(back::<Shape>(r#"{ "two-words": { "wide": 3 } }"#), Shape::TwoWords { wide: 3, high: None });
    assert_eq!(wrong::<Shape>(r#""square""#), ["is none of empty, circle, line, two-words"]);
    assert_eq!(wrong::<Shape>(r#""circle""#), ["circle is missing"]);
    assert_eq!(wrong::<Shape>(r#"{ "circle": 0.1 }"#), ["circle is less than 0.5"]);
    assert_eq!(wrong::<Shape>(r#"{ "line": [1] }"#), ["line has fewer than 2 items"]);
    assert_eq!(
        wrong::<Shape>(r#"{ "two-words": { "wide": 0, "x": 1 } }"#),
        ["two-words.wide is less than 1", "two-words.x is not known here"]
    );
    assert_eq!(Shape::Circle(0.0).check().unwrap_err().to_string(), "circle is less than 0.5");
}

#[derive(Debug, PartialEq, Uxv)]
#[uxv(tag = "kind")]
enum Event {
    Opened,
    Paid {
        amount: u32,
    },
    Moved(Place),
    #[uxv(other)]
    Unknown,
}

#[derive(Debug, PartialEq, Uxv)]
#[uxv(tag = "kind")]
enum Strict {
    One { a: u8 },
}

#[test]
fn an_enum_may_have_its_name_among_the_fields() {
    assert_eq!(back::<Event>(r#"{ "kind": "Opened" }"#), Event::Opened);
    assert_eq!(back::<Event>(r#"{ "amount": 3, "kind": "Paid" }"#), Event::Paid { amount: 3 });
    let moved: Event = back(r#"{ "kind": "Moved", "page": 3 }"#);
    assert_eq!(moved.to_json(), r#"{"kind":"Moved","page":3}"#);
    assert_eq!(Event::from_json(r#"{ "kind": "New", "x": 1 }"#).unwrap(), Event::Unknown);
    assert_eq!(wrong::<Event>(r#"{ "kind": "Paid", "x": 1 }"#), ["amount is missing", "x is not known here"]);
    assert_eq!(wrong::<Event>("{}"), ["kind is missing"]);
    assert_eq!(wrong::<Strict>(r#"{ "kind": "Two" }"#), ["kind is none of One"]);
}

#[derive(Debug, PartialEq, Uxv)]
#[uxv(untagged)]
enum Entry {
    Nothing,
    Range { from: String, to: String },
    Amount { minutes: u32 },
    Name(String),
}

#[test]
fn without_a_tag_the_closest_variant_says_what_it_lacks() {
    assert_eq!(back::<Entry>("null"), Entry::Nothing);
    assert_eq!(back::<Entry>(r#"{ "minutes": 5 }"#), Entry::Amount { minutes: 5 });
    assert_eq!(back::<Entry>(r#""a""#), Entry::Name("a".into()));
    assert_eq!(wrong::<Entry>(r#"{ "minutes": -5 }"#), ["fits none of the variants", "minutes is less than 0"]);
    assert_eq!(wrong::<Entry>("true"), ["fits none of the variants"]);
}

#[derive(Debug, PartialEq, Uxv)]
struct Id(#[uxv(uuid)] String);

#[derive(Debug, PartialEq, Uxv)]
struct Point(f32, f32);

#[derive(Debug, PartialEq, Uxv)]
struct Nick(Option<String>);

#[derive(Debug, PartialEq, Uxv)]
struct Marker;

#[derive(Debug, PartialEq, Uxv)]
struct Small {
    id: Id,
    at: Point,
    nick: Nick,
    marker: Option<Marker>,
    name: Cow<'static, str>,
}

#[test]
fn a_struct_with_one_value_is_that_value() {
    let text = r#"{"id":"123e4567-e89b-12d3-a456-426614174000","at":[0.1,2.0],"name":"a"}"#;
    assert_eq!(back::<Small>(text).to_json(), text);
    assert_eq!(
        wrong::<Small>(r#"{ "id": "1", "at": [1, "2"], "name": "a" }"#),
        ["id is not of the form uuid", "at[1] is not of the type number"]
    );
}

/// A folder.
#[derive(Debug, PartialEq, Uxv)]
struct Folder {
    /// What people see.
    #[uxv(min = 1, max = 80, label = "Name")]
    name: String,
    folders: Vec<Folder>,
    owner: Option<Place>,
}

#[test]
fn a_schema_says_what_the_json_looks_like() {
    assert_eq!(
        Place::json_schema().to_string(),
        r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","properties":{"page":{"type":"integer","minimum":0,"minimum":1,"maximum":4294967295},"next":{"anyOf":[{"type":"integer","minimum":0,"maximum":4294967295},{"type":"null"}]}},"required":["page"],"additionalProperties":false}"#
            .replace(r#""minimum":0,"minimum":1"#, r#""minimum":1"#)
    );
    let schema = Folder::json_schema();
    assert_eq!(schema.get("$ref").and_then(Json::as_text), Some("#/$defs/Folder"));
    let folder = schema.get("$defs").and_then(|all| all.get("Folder")).unwrap();
    assert_eq!(folder.get("description").and_then(Json::as_text), Some("A folder."));
    let name = folder.get("properties").and_then(|all| all.get("name")).unwrap();
    assert_eq!(
        name.to_string(),
        r#"{"type":"string","title":"Name","minLength":1,"maxLength":80,"description":"What people see."}"#
    );
    let words = Many::json_schema().get("properties").and_then(|all| all.get("words")).unwrap().to_string();
    assert_eq!(
        words,
        r#"{"anyOf":[{"type":"array","items":{"type":"string","minLength":1,"maxLength":3}},{"type":"null"}]}"#
    );
}

#[test]
fn data_of_other_formats_goes_through_the_same_rules() {
    let json = Json::Object(Vec::new()).with("name", "").with("start", 1).with("end", 0);
    assert_eq!(Range::from_value(json).unwrap_err().to_string(), "end is refused by the rule `after`");
}

pub mod shapes {
    use uxv::Uxv;

    /// What may stand around a field and a type.
    #[derive(Debug, PartialEq, Uxv)]
    pub(crate) struct Around<T: Clone, const COUNT: usize = 2>
    where
        T: std::fmt::Debug,
    {
        #[allow(dead_code)]
        pub(crate) all: [T; COUNT],
        pub pairs: std::collections::HashMap<String, (T, Option<Box<T>>)>,
        pub(in crate::shapes) deep: Vec<Vec<Vec<T>>>,
    }

    #[derive(Debug, PartialEq, Clone, Copy, Uxv)]
    #[repr(u8)]
    pub enum Level {
        Low = 1,
        #[uxv(rename = "HIGH")]
        High = 1 + 2,
    }

    #[derive(Debug, PartialEq, Uxv)]
    pub struct Wrapped<T>(pub T)
    where
        T: PartialEq;

    #[derive(Debug, Uxv)]
    pub enum Never {}
}

#[test]
fn types_of_every_shape_take_the_macro() {
    use shapes::{Around, Level, Never, Wrapped};
    let text = r#"{"all":["Low","HIGH"],"pairs":{"a":["Low",null]},"deep":[[["HIGH"]]]}"#;
    assert_eq!(back::<Around<Level, 2>>(text).to_json(), text);
    assert_eq!(back::<Wrapped<Option<u8>>>("null"), Wrapped(None));
    assert_eq!(wrong::<Never>(r#""a""#), ["is none of "]);
    assert_eq!(
        wrong::<Around<Level, 2>>(r#"{ "all": ["Low"], "pairs": {}, "deep": [[["x"]]] }"#),
        ["all has fewer than 2 items", "deep[0][0][0] is none of Low, HIGH"]
    );
}

#[test]
fn somebody_who_sends_many_mistakes_gets_a_hundred_of_them() {
    let text = format!("[{}1]", "1,".repeat(50_000));
    assert_eq!(wrong::<Vec<bool>>(&text).len(), 100);
    assert_eq!(wrong::<BTreeMap<String, u8>>(r#"{ "a": 1, "a": 2 }"#), ["has the same key twice"]);
}

#[test]
fn json_is_written_as_it_looks_and_read_by_its_keys() {
    #[derive(Uxv)]
    struct Point {
        x: f64,
    }
    let (key, none, point, own, words) = ("made", None::<u8>, Point { x: 1.0 }, String::from("b"), ["a", "b"]);
    let json = uxv::json!({
        "list": [null, [], {}, [1, [2]], "text".len() + 1, Some("a"), none],
        (key): point,
        "text": format!("{key}!"),
        "never": f64::NAN,
        "nested": { "a": { "b": -1.5, "c": [true, false,], }, },
    });
    let text = concat!(
        r#"{"list":[null,[],{},[1,[2]],5,"a",null],"made":{"x":1.0},"text":"made!","never":null,"#,
        r#""nested":{"a":{"b":-1.5,"c":[true,false]}}}"#
    );
    assert_eq!(json.to_string(), text);
    assert_eq!(Json::parse(text).unwrap(), json);
    assert!(json["nested"]["a"]["b"] == -1.5 && json["nested"]["a"]["c"][0] == true && json["list"][3][1][0] == 2u64);
    assert!(json["text"] == "made!" && json["text"] != "made" && json["list"][4] != "5");
    assert!(json["no"][7]["way"].is_null());
    // It only looks at the values.
    let (reference, slice) = (&point, &words[..]);
    let json = uxv::json!([reference, &reference, own, &own, own.as_str(), slice, &slice[0], Some(&own), vec![&*own]]);
    assert_eq!(json.to_string(), r#"[{"x":1.0},{"x":1.0},"b","b","b",["a","b"],"a","b",["b"]]"#);
    assert_eq!((point.x, own.as_str()), (1.0, "b"));
    assert_eq!((uxv::json!([]).to_string(), uxv::json!("a").to_string()), ("[]".into(), r#""a""#.into()));
}

#[test]
fn rename_all_fields_is_about_the_fields_in_the_variants() {
    #[derive(Debug, PartialEq, Uxv)]
    #[uxv(rename_all_fields = "camelCase")]
    enum Paid {
        ByCard {
            last_digits: String,
            #[uxv(rename = "type")]
            card_type: String,
        },
        InCash(u32),
    }

    let card = Paid::ByCard { last_digits: "1234".into(), card_type: "debit".into() };
    assert_eq!(card.to_json(), r#"{"ByCard":{"lastDigits":"1234","type":"debit"}}"#);
    assert_eq!(back::<Paid>(&card.to_json()), card);
    assert_eq!(back::<Paid>(r#"{ "InCash": 5 }"#), Paid::InCash(5));
    assert_eq!(wrong::<Paid>(r#"{ "ByCard": { "type": "debit" } }"#), ["ByCard.lastDigits is missing"]);
}

#[test]
fn a_struct_can_contain_itself_but_not_without_end() {
    #[derive(Debug, PartialEq, Uxv)]
    struct Part {
        parts: Vec<Part>,
    }

    let nested = |levels: usize| r#"{"parts":["#.repeat(levels) + &"]}".repeat(levels);
    assert_eq!(back::<Part>(&nested(64)).parts.len(), 1);
    assert!(wrong::<Part>(&nested(1_000_000))[0].contains("expected fewer levels"));
    assert!(Part::json_schema().to_string().len() < 400);
}
