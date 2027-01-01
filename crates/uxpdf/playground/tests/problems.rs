//! What the playground says about code that is wrong.

fn problem(code: &str, data: &str) -> (String, usize) {
    let problem = uxpdf_playground::make(code, data).err().expect("it is wrong");
    (problem.message, problem.line)
}

fn inside(view: &str) -> (String, usize) {
    problem(
        &format!(
            "#[component]\nfn Card(title: &str) {{ uxpdf! {{ \"{{title}}\" }} }}\n#[pdf]\nfn A() {{ uxpdf! {{\n{view}\n}} }}"
        ),
        "",
    )
}

#[test]
fn a_mistake_has_its_line_and_what_was_meant() {
    assert_eq!(inside("View { paddin: 8 }"), ("this element has no property `paddin`, but `padding`".into(), 5));
    assert_eq!(inside("Vieew {}"), ("there is no element `Vieew`, but `View`".into(), 5));
    assert_eq!(inside("\"{total}\""), ("there is no `total` here".into(), 5));
    assert_eq!(inside("Card {}"), ("`Card` needs `title`".into(), 5));
    assert_eq!(inside("View { width: \"8\" }").0, "`width` takes a number, and this is a text");
    assert!(inside("Text { View {} }").0.contains("a text holds texts"));
    assert!(inside("View { { 1.5 * 2 } }").0.contains("Rust does not calculate with"));
}

#[test]
fn data_that_does_not_fit_is_told_like_in_a_project() {
    let code = "#[derive(Uxv)] struct Input { days: Vec<Day> }\n#[derive(Uxv)] struct Day { total: f64 }\n\
                #[pdf] fn A(input: Json<Input>) { uxpdf! { for day in &input.days { \"{day.total:.1}\" } } }";
    assert!(uxpdf_playground::make(code, r#"{"days": [{"total": 2}]}"#).is_ok());
    assert_eq!(problem(code, r#"{"days": [{}]}"#).0, "cannot read the input: days[0].total is missing");
    assert!(problem(code, "{").0.starts_with("cannot read the input: is not JSON: expected a key"));
    let strange = problem(code, r#"{"days": [], "dayz": 1}"#).0;
    assert_eq!(strange, "cannot read the input: dayz is not known here");
    let with_rule =
        "#[derive(Uxv)] struct A { #[uxv(min = 1)] a: String } #[pdf] fn B(input: Json<A>) { uxpdf! { \"a\" } }";
    assert!(problem(with_rule, r#"{"a": "b"}"#).0.starts_with("the playground does not know this in"));
}

#[test]
fn code_without_an_end_ends() {
    assert!(inside("{ let mut n = 0; while true { n += 1; } \"a\" }").0.contains("takes too long"));
    let around = "#[component]\nfn B() { uxpdf! { B {} } }\n#[pdf]\nfn A() { uxpdf! { B {} } }";
    assert!(problem(around, "").0.contains("without an end"));
}

#[test]
fn a_mistake_on_a_page_number_is_found_too() {
    assert_eq!(inside("EachPage(page, total) { \"{pag}\" }"), ("there is no `pag` here".into(), 5));
}
