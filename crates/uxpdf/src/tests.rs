use crate::prelude::*;
use crate::{Error, Rendered};

fn rendered(view: impl IntoPdfView) -> Rendered {
    Pdf::new("test", view).size(PageSize::points(200.0, 200.0)).margin(20).font_size(10).render().unwrap()
}

/// All lines, page by page.
fn lines(rendered: &Rendered) -> Vec<Vec<&str>> {
    (1..=rendered.pages()).map(|page| rendered.lines(page).iter().map(String::as_str).collect()).collect()
}

/// Where each line of the first page begins, from the top left corner.
fn places(view: impl IntoPdfView) -> Vec<(String, i32, i32)> {
    let pdf = Pdf::new("test", view).size(PageSize::points(200.0, 200.0)).margin(20).font_size(10);
    let layout = crate::Layout::new(&pdf.setup, &pdf.view).unwrap();
    let place = |mark: &crate::Mark| match mark {
        crate::Mark::Line { x, y, text, .. } => Some((text.clone(), x.round() as i32, y.round() as i32)),
        _ => None,
    };
    layout.pages[0].iter().filter_map(place).collect()
}

#[test]
fn a_document_flows_over_as_many_pages_as_it_needs() {
    // 160 points of a page hold 11 lines of 13.5 points.
    let numbers: Vec<u32> = (1..=25).collect();
    let pages = rendered(uxpdf! { for number in &numbers { "line {number}" } });
    assert_eq!(pages.pages(), 3);
    assert_eq!((pages.lines(1).len(), pages.lines(2).len(), pages.lines(3).len()), (11, 11, 3));
    assert_eq!(pages.lines(2)[0], "line 12");
    assert!(pages.lines(0).is_empty() && pages.lines(4).is_empty());
}

#[test]
fn each_page_knows_its_number_and_how_many_there_are() {
    let title = String::from("Report");
    let pages = rendered(uxpdf! {
        EachPage(page, total) { Text { place: Place::BottomRight, "{title}: {page} / {total}" } }
        "{title}"
        PageBreak {}
        "second"
    });
    assert_eq!(lines(&pages), [["Report: 1 / 2", "Report"], ["Report: 2 / 2", "second"]]);
}

#[test]
fn a_place_is_a_corner_a_side_or_the_middle_and_moves_nothing() {
    let found = places(uxpdf! {
        View { height: 100,
            Text { place: Place::TopLeft, "a" }
            Text { place: Place::BottomRight, offset_x: -5, "b" }
            "c"
        }
    });
    let at = |name: &str| found.iter().find(|(text, ..)| text == name).map(|(_, x, y)| (*x, *y)).unwrap();
    assert_eq!(at("a"), at("c"), "the text stands as if the other was not there");
    // A line is 13.5 points high.
    assert!((86..=87).contains(&(at("b").1 - at("a").1)));
    assert!((168..172).contains(&at("b").0));
}

#[test]
fn a_row_shares_its_width() {
    let found = places(uxpdf! {
        Row { gap: 10,
            Text { width: 30, "a" }
            Text { grow: 1, "b" }
            Text { grow: 2, "c" }
        }
    });
    let across: Vec<i32> = found.iter().map(|(_, x, _)| *x).collect();
    // 160 - 30 - 20 = 110 for the two that grow.
    assert_eq!(across, [20, 60, 107]);
    let found =
        places(uxpdf! { Row { justify: Justify::SpaceBetween, Text { width: 40, "a" } Text { width: 40, "b" } } });
    assert_eq!(found[1].1, 140);
}

#[test]
fn text_breaks_between_words_and_inside_of_long_ones() {
    let pages = rendered(uxpdf! {
        View { width: 60, "one two three four" Text { "WWWWWWWWWWWW" } Text { "a\n\nb" } }
    });
    let lines = pages.lines(1);
    assert_eq!(lines[..2], ["one two", "three four"]);
    assert_eq!(lines[2..lines.len() - 2].concat(), "WWWWWWWWWWWW");
    assert!(lines.len() > 5);
}

#[test]
fn a_row_and_what_is_kept_together_move_to_the_next_page_as_a_whole() {
    let view = |keep: bool| {
        uxpdf! {
            View { height: 130 }
            View { keep_together: keep, "a" "b" "c" }
        }
    };
    assert_eq!(lines(&rendered(view(false))), [vec!["a", "b"], vec!["c"]]);
    assert_eq!(lines(&rendered(view(true))), [vec![], vec!["a", "b", "c"]]);
    let row = rendered(uxpdf! { View { height: 130 } Row { View { "a" "b" "c" } "d" } });
    assert_eq!(lines(&row), [vec![], vec!["a", "b", "c", "d"]]);
}

#[test]
fn what_is_higher_than_a_page_goes_on_and_ends() {
    let long = "word ".repeat(400);
    let kept = rendered(uxpdf! { View { keep_together: true, "{long}" } "end" });
    assert!(kept.pages() > 2);
    assert_eq!(kept.lines(kept.pages()).last().unwrap(), "end");
    let row = rendered(uxpdf! { Row { Text { width: 80, "{long}" } Text { width: 80, "side" } } "end" });
    assert!(row.pages() > 4);
    assert!(row.lines(1).contains(&"side".to_string()));
    assert_eq!(row.lines(row.pages()).last().unwrap(), "end");
}

#[component]
fn Card<T: std::fmt::Display>(title: &str, value: T, children: Children) -> impl IntoPdfView {
    uxpdf! { View { padding: 4, Text { bold: true, "{title}: {value}" } { children } } }
}

#[component]
fn Line() {
    uxpdf! { "a line" }
}

struct Order {
    name: String,
    price: Option<f64>,
}

#[test]
fn components_conditions_and_loops_stand_beside_elements() {
    let orders = [Order { name: "tea".into(), price: Some(2.5) }, Order { name: "cake".into(), price: None }];
    let view = uxpdf! {
        Card { title: "Orders", value: orders.len(),
            for Order { name, price } in &orders {
                if let Some(price) = price { "{name} {price:.2}" } else { "{name} is free" }
            }
        }
        for order in &orders {
            match order.price { Some(_) if order.name == "tea" => "{order.name}", _ => { "{{other}}" } }
        }
        Line {}
        { orders[0].name.as_str() }
        { None::<PdfView> }
    };
    assert_eq!(lines(&rendered(view)), [["Orders: 2", "tea 2.50", "cake is free", "tea", "{other}", "a line", "tea"]]);
}

#[test]
fn a_letter_that_the_font_does_not_have_is_a_warning() {
    let pages = rendered(uxpdf! { "zażółć 漢" });
    assert_eq!(pages.warnings(), ["the font has no `漢` (U+6F22)"]);
}

#[test]
fn an_error_says_what_is_wrong() {
    let why = |view: PdfView| Pdf::new("test", view).render().err().unwrap().to_string();
    assert_eq!(
        why(uxpdf! { Image { data: &b"GIF89a"[..] } }),
        "cannot show the picture: only JPEG and PNG can be shown"
    );
    let small = Pdf::new("test", ()).margin(400).render();
    assert!(matches!(small, Err(Error::Layout(_))));
}

#[test]
fn a_picture_is_in_the_file_once() {
    let picture: &[u8] = Box::leak(crate::image::tests::made(2, 1, 0, &[], &[0, 0, 255]).into_boxed_slice());
    let pages = rendered(uxpdf! { for _ in 0..3 { Image { data: picture, width: 40 } } });
    let file = String::from_utf8_lossy(pages.bytes()).into_owned();
    assert_eq!(file.matches("/Subtype /Image").count(), 1);
    assert_eq!(file.matches("/I0 ").count(), 1);
}

/// The table at the end says where each object is; a wrong place breaks the file.
#[test]
fn every_object_is_where_the_table_says() {
    let pages = rendered(uxpdf! { View { link: "https://example.com/a (b)?ż", "a link" } });
    let file = pages.bytes();
    let text = String::from_utf8_lossy(file).into_owned();
    let start = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse::<usize>().unwrap();
    let table = String::from_utf8_lossy(&file[start..]).into_owned();
    let places: Vec<usize> = table.lines().filter_map(|line| line.strip_suffix(" 00000 n ")?.parse().ok()).collect();
    assert!(places.len() > 8);
    for (index, place) in places.iter().enumerate() {
        assert!(file[*place..].starts_with(format!("{} 0 obj", index + 1).as_bytes()), "object {}", index + 1);
    }
    assert!(text.contains(r"(https://example.com/a%20\(b\)?%C5%BC)"));
}

#[pdf(margin = 20, title = format!("About {input}"))]
fn AboutPeople(input: String) {
    uxpdf! { "Hello, {input}" }
}

#[pdf(name = "empty-page")]
fn Empty() -> impl IntoPdfView {}

#[test]
fn a_function_becomes_a_document_with_a_name() {
    assert_eq!((AboutPeople("Ada".into()).name(), Empty().name()), ("about_people", "empty-page"));
    let made = crate::Generator::new(AboutPeople::NAME, AboutPeople);
    assert!(made.takes_input && !crate::Generator::new(Empty::NAME, Empty).takes_input);
    assert_eq!((made.make)(b"Ada".to_vec()).unwrap().render().unwrap().lines(1), ["Hello, Ada"]);
    let error = (made.make)(vec![0xFF]).err().unwrap();
    assert_eq!(error.to_string(), "cannot read the input: it is not text in UTF-8");
}

#[cfg(feature = "json")]
#[test]
fn json_that_does_not_fit_says_where() {
    use crate::FromInput;
    #[derive(serde::Deserialize, Debug)]
    #[allow(dead_code)]
    struct Input {
        month: String,
    }
    let read = |text: &str| Json::<Input>::from_input(text.into());
    assert_eq!(read("\u{feff}{\"month\": \"May\"}").unwrap().month, "May");
    let error = read("{\"mont\": 1}").unwrap_err().to_string();
    assert_eq!(error, "cannot read the input: JSON: missing field `month` at line 1 column 11");
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_is_read_too() {
    use crate::FromInput;
    let days = Yaml::<Vec<String>>::from_input(b"- Monday\n- Tuesday\n".to_vec()).unwrap();
    assert_eq!(*days, ["Monday", "Tuesday"]);
    let error = Yaml::<Vec<u32>>::from_input(b"- Monday\n".to_vec()).unwrap_err().to_string();
    assert!(error.starts_with("cannot read the input: YAML: "), "{error}");
}

/// Pictures often come from the people who use a program.
#[test]
fn a_damaged_file_is_an_error_and_never_a_panic() {
    let mut random = 7_u32;
    let mut next = move || {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (random >> 8) as usize
    };
    let png = crate::image::tests::made(2, 2, 6, &[], &[4; 18]);
    let indexed = crate::image::tests::made(3, 1, 3, &[(b"PLTE", &[1; 9]), (b"tRNS", &[0])], &[0, 0, 1, 2]);
    let jpeg = b"\xFF\xD8\xFF\xE0\0\x04ab\xFF\xC0\0\x0B\x08\0\x02\0\x02\x01\x01\x11\0\xFF\xD9".to_vec();
    for file in [png, indexed, jpeg] {
        assert!(crate::image::Picture::read(&file).is_ok());
        for _ in 0..3_000 {
            let mut file = file.clone();
            for _ in 0..1 + next() % 3 {
                let at = next() % file.len();
                file[at] = next() as u8;
            }
            file.truncate(file.len() - next() % 4 * (next() % 5));
            let _ = crate::image::Picture::read(&file);
        }
    }
    let font = include_bytes!("../fonts/Roboto-Bold.ttf");
    for _ in 0..150 {
        let mut file = font.to_vec();
        for _ in 0..3 {
            // Most of the damage goes to the tables at the front.
            let at = next() % if next() % 2 == 0 { 300 } else { file.len() };
            file[at] = next() as u8;
        }
        if let Ok(font) = Font::new(file) {
            let _ = Pdf::new("test", uxpdf! { "Zażółć gęślą jaźń" }).font(font).render();
        }
    }
}
