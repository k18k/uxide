use crate::prelude::*;
use crate::{Error, Rendered};

/// Lines of 13.5 points.
fn plain() -> Theme {
    Theme::default().font_size(10).line_height(1.35)
}

fn rendered(view: impl IntoPdfView) -> Rendered {
    Pdf::new("test", view).size(PageSize::points(200.0, 200.0)).margin(20).theme(plain()).render().unwrap()
}

/// All lines, page by page.
fn lines(rendered: &Rendered) -> Vec<Vec<&str>> {
    (1..=rendered.pages()).map(|page| rendered.lines(page).iter().map(String::as_str).collect()).collect()
}

/// Where each line of the first page begins, from the top left corner.
fn places(view: impl IntoPdfView) -> Vec<(String, i32, i32)> {
    let pdf = Pdf::new("test", view).size(PageSize::points(200.0, 200.0)).margin(20).theme(plain());
    let layout = crate::Layout::new(&pdf.setup, &pdf.view).unwrap();
    let place = |drawn: &crate::layout::Drawn| match &drawn.mark {
        crate::Mark::Line(line) => {
            let text = line.glyphs.iter().map(|(_, letter, _)| *letter).collect();
            Some((text, line.x.round() as i32, line.y.round() as i32))
        }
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
        "cannot show the picture: only JPEG and PNG can be shown, and SVG with `Svg`"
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
}

/// The objects of a file, unpacked, by their numbers.
fn objects(file: &[u8]) -> Vec<String> {
    // One letter for each byte, so that places in both are the same.
    let text = |bytes: &[u8]| bytes.iter().map(|byte| char::from(*byte & 0x7F)).collect::<String>();
    let all = text(file);
    let start: usize = all.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
    let stream = |at: usize| {
        let begin = at + all[at..].find("stream\n").unwrap() + 7;
        let end = begin + all[begin..].find("\nendstream").unwrap();
        crate::deflate::unpack(&file[begin..end], 1 << 26).unwrap()
    };
    let table = stream(start);
    let rows: Vec<(u8, usize, usize)> = table
        .chunks(7)
        .map(|row| {
            (
                row[0],
                u32::from_be_bytes(row[1..5].try_into().unwrap()) as usize,
                usize::from(row[5]) << 8 | usize::from(row[6]),
            )
        })
        .collect();
    rows.iter()
        .enumerate()
        .map(|(number, (kind, one, two))| match kind {
            0 => String::new(),
            1 => {
                assert!(all[*one..].starts_with(&format!("{number} 0 obj")), "object {number}");
                all[*one..*one + all[*one..].find("endobj").unwrap()].into()
            }
            _ => {
                let packed = text(&stream(rows[*one].1));
                let about = &all[rows[*one].1..];
                let first: usize = about.split("/First ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
                let numbers: Vec<usize> =
                    packed[..first].split_whitespace().map(|number| number.parse().unwrap()).collect();
                assert_eq!(numbers[two * 2], number);
                let end = numbers.get(two * 2 + 3).map_or(packed.len(), |end| first + end);
                packed[first + numbers[two * 2 + 1]..end].trim_end().into()
            }
        })
        .collect()
}

/// The table at the end says where each object is; a wrong place breaks the file.
#[test]
fn every_object_is_where_the_table_says_and_no_reference_leads_nowhere() {
    let pages = rendered(uxpdf! {
        Heading { "Title" }
        View { link: "https://example.com/a (b)?ż", "a link" }
        Table { TableHead { "a" "b" } TableRow { "1" Text { "2 " Span { link: "#x", "here" } } } }
        List { "point" }
        Text { anchor: "x", "there" }
        TextField { name: "city", value: "Łódź" }
        CheckBox { name: "yes" }
    });
    let objects = objects(pages.bytes());
    assert!(objects.len() > 30 && objects[1..].iter().all(|object| !object.is_empty()));
    for object in &objects {
        // Not in streams, which can hold anything.
        for part in object.split("stream\n").next().unwrap().split(" 0 R").collect::<Vec<_>>().split_last().unwrap().1 {
            let number: usize = part.rsplit([' ', '[', '\n']).next().unwrap().parse().unwrap();
            assert!(number > 0 && number < objects.len(), "{number}");
        }
    }
    assert!(objects.concat().contains(r"(https://example.com/a%20\(b\)?%C5%BC)"));
}

#[test]
fn a_table_repeats_its_heading_and_keeps_rows_whole() {
    let rows: Vec<u32> = (1..=20).collect();
    let pages = rendered(uxpdf! {
        Table { columns: [Column::share(1), Column::points(60).end()],
            TableHead { "Name" "Total" }
            for row in &rows { TableRow { "row {row}" "{row}.00" } }
        }
    });
    let lines = lines(&pages);
    assert!(lines.len() >= 3);
    for page in &lines {
        assert_eq!(page[..2], ["Name", "Total"]);
        assert_eq!(page.len() % 2, 0, "a name and a total stand on one page");
    }
    assert_eq!(lines.iter().map(|page| page.len() / 2 - 1).sum::<usize>(), 20);
}

#[test]
fn cells_can_fill_several_columns_and_rows() {
    let found = places(uxpdf! {
        Table { columns: [Column::points(50), Column::points(50), Column::points(60)], cell_padding_x: 0, cell_padding_y: 0,
            TableRow { Text { row_span: 2, "a" } "b" "c" }
            TableRow { "d" "e" }
            TableRow { Text { span: 2, "f" } "g" }
        }
    });
    let at = |name: &str| found.iter().find(|(text, ..)| text == name).map(|(_, x, y)| (*x, *y)).unwrap();
    assert_eq!((at("d").0, at("e").0), (at("b").0, at("c").0), "the first column is taken");
    assert_eq!((at("f").0, at("g").0), (at("a").0, at("c").0));
    assert!(at("a").1 < at("d").1);
}

#[test]
fn numbers_in_a_table_end_below_each_other() {
    let found = places(uxpdf! {
        Table { columns: [Column::fit(), Column::fit().end()], TableRow { "a" "1,000.00" } TableRow { "b" "9.00" } }
    });
    let width = |text: &str| Font::default().face(false, false).width(text, 10.0);
    let end = |index: usize| f64::from(found[index].1) + width(&found[index].0);
    assert!((end(1) - end(3)).abs() < 1.5, "{found:?}");
    assert!((end(1) - 180.0).abs() < 1.5, "at the edge of the table");
}

#[test]
fn a_heading_never_stands_alone_at_the_end_of_a_page() {
    let pages = rendered(uxpdf! {
        View { height: 118 }
        Heading { level: 2, "Next" }
        "content"
    });
    assert_eq!(lines(&pages), [vec![], vec!["Next", "content"]]);
}

#[test]
fn no_line_of_a_paragraph_stands_alone_on_a_page() {
    let five = "one\ntwo\nthree\nfour\nfive";
    let split = |space: f64| {
        let pages = rendered(uxpdf! { View { height: space } "{five}" });
        (1..=pages.pages()).map(|page| pages.lines(page).len()).collect::<Vec<_>>()
    };
    // Room for four lines, then for one.
    assert_eq!(split(160.0 - 4.5 * 13.5), [3, 2]);
    assert_eq!(split(160.0 - 1.5 * 13.5), [0, 5]);
}

#[test]
fn the_contents_know_the_pages_of_the_headings_after_them() {
    let pages = rendered(uxpdf! {
        Contents {}
        PageBreak {}
        Heading { "First" }
        PageBreak {}
        Heading { level: 2, "Second" }
        Heading { level: 3, "Too deep" }
    });
    assert_eq!(pages.lines(1), ["First", "2", "Second", "3"]);
    let file = objects(pages.bytes()).concat();
    assert_eq!(file.matches("/Subtype /Link").count(), 2);
    assert_eq!(file.matches("/Title ").count(), 3, "bookmarks");
}

#[test]
fn a_text_has_parts_with_their_own_look() {
    let is_new = true;
    let pages = rendered(uxpdf! {
        Text { "It is " Span { bold: true, underline: true, "important" } if is_new { " and " Span { color: Color::ACCENT, "new" } } "." }
        Text { "x" Span { superscript: true, "2" } }
        Text { max_lines: 1, "a long text that does not fit into one line of the page" }
    });
    assert_eq!(pages.lines(1)[..2], ["It is important and new.", "x2"]);
    assert!(pages.lines(1)[2].ends_with('…') && pages.lines(1).len() == 3);
}

#[test]
fn texts_look_like_the_element_around_says() {
    let size = |view: PdfView| {
        let pdf = Pdf::new("test", view).theme(plain());
        let layout = crate::Layout::new(&pdf.setup, &pdf.view).unwrap();
        layout.pages[0]
            .iter()
            .find_map(
                |drawn| if let crate::Mark::Line(line) = &drawn.mark { Some((line.size, line.color)) } else { None },
            )
            .unwrap()
    };
    let view = uxpdf! { View { font_size: 7, color: Color::RED, Row { List { "deep" } } } };
    assert_eq!(size(view), (7.0, Color::RED.seen(&plain())));
}

#[test]
fn lines_end_at_hyphens_and_between_chinese_letters_but_not_in_numbers() {
    let pages = |text: &str| rendered(uxpdf! { Text { width: 50, "{text}" } }).lines(1).to_vec();
    assert_eq!(pages("abcdefg-hijklmn"), ["abcdefg-", "hijklmn"]);
    assert_eq!(pages("ab 2026-12"), ["ab", "2026-12"]);
    assert_eq!(pages("extra\u{ad}ordi\u{ad}nary"), ["extraordi-", "nary"]);
    assert_eq!(pages("漢漢漢漢漢漢漢漢漢漢漢漢漢漢漢").len(), 2);
    assert_eq!(pages("a b\u{a0}c"), ["a b\u{a0}c"]);
}

#[test]
fn columns_share_their_content_evenly() {
    let numbers: Vec<u32> = (1..=9).collect();
    let found = places(uxpdf! { Columns { count: 3, for number in &numbers { "n{number}" } } "after" });
    let tops: Vec<i32> = [0, 3, 6].iter().map(|index| found[*index].2).collect();
    assert_eq!(tops, [tops[0]; 3], "each column begins at the top: {found:?}");
    assert!(found[9].2 > found[2].2);
    // More than a page goes on in the columns of the next one.
    let many: Vec<u32> = (1..=50).collect();
    let pages = rendered(uxpdf! { Columns { count: 2, for number in &many { "{number}" } } "after" });
    assert_eq!((pages.pages(), pages.lines(1).len(), pages.lines(3).len()), (3, 22, 7));
}

#[test]
fn a_row_can_wrap_and_a_list_numbers_its_points() {
    let pages = rendered(uxpdf! {
        Row { wrap: true, gap: 10, for _ in 0..5 { View { width: 50, "box" } } }
        List { numbered: true, start: 9, "nine" "ten" }
    });
    assert_eq!(pages.lines(1)[5..], ["9.", "nine", "10.", "ten"]);
}

#[test]
fn a_wrong_option_says_what_is_missing() {
    let why = |pdf: Pdf| pdf.render().err().unwrap().to_string();
    assert!(why(Pdf::new("a", ()).accessible(true)).contains("needs a `title` and a `language`"));
    assert!(why(Pdf::new("a", ()).archive(true).password("x")).contains("cannot have a password"));
    assert!(why(Pdf::new("a", ()).size(PageSize::points(f64::NAN, 10.0))).contains("points on each side"));
    let two = uxpdf! { TextField { name: "a" } TextField { name: "a" } };
    assert!(why(Pdf::new("a", two)).contains("two fields have the name `a`"));
    let warning = rendered(uxpdf! { Text { link: "#nowhere", "a" } });
    assert!(warning.warnings()[0].contains("no element has"));
}

#[test]
fn a_file_with_a_password_shows_nothing_without_it() {
    let bytes = |pdf: Pdf| String::from_utf8_lossy(&pdf.bytes().unwrap()).into_owned();
    let open = bytes(Pdf::new("a", ()).title("Visible"));
    let closed = bytes(Pdf::new("a", ()).title("Visible").password("secret"));
    assert!(open.contains("Visible") && !closed.contains("Visible"));
    assert!(closed.starts_with("%PDF-2.0") && closed.contains("/V 5 /R 6"));
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    let made =
        || rendered(uxpdf! { Heading { "a" } Table { TableRow { "b" "c" } } QrCode { data: "d" } }).bytes().to_vec();
    assert_eq!(made(), made());
}

#[test]
fn a_theme_changes_every_color_that_names_it() {
    let theme = Theme::new(Color::hex(0x112233)).line(Color::ACCENT.tint(0.5));
    assert_eq!(Color::ACCENT.seen(&theme), Color::hex(0x112233).seen(&theme));
    assert_eq!(Color::ON_ACCENT.seen(&theme), [1.0; 3]);
    let [red, ..] = Color::LINE.seen(&theme);
    assert!((red - (1.0 - (1.0 - 0x11 as f64 / 255.0) * 0.5)).abs() < 1e-9);
    assert!(Color::ON_ACCENT.seen(&Theme::new(Color::hex(0xFFE066)))[0] < 0.2, "dark on a light accent");
    assert_eq!(Color::parse("#d40").unwrap(), Color::hex(0xDD4400));
    assert!(Color::parse("red-ish").is_err());
}

#[test]
fn a_theme_can_come_with_the_data() {
    use crate::FromInput;
    let theme =
        Json::<Theme>::from_input(br##"{"accent": "#112233", "font_size": 9, "table": "grid"}"##.to_vec()).unwrap();
    assert_eq!((theme.font_size, theme.table), (9.0, TableLook::Grid));
    let wrong = |text: &str| Json::<Theme>::from_input(text.into()).err().unwrap().to_string();
    assert_eq!(wrong(r#"{"accent": "blue-ish"}"#), "cannot read the input: accent is not of the form #D9480F");
    assert_eq!(wrong(r##"{"acent": "#fff"}"##), "cannot read the input: acent is not known here");
}

#[test]
fn a_theme_can_be_written_and_read_again() {
    use uxv::Uxv;
    let theme = Theme::new(Color::BLUE).line(Color::ACCENT.tint(0.25)).font_size(9).table(TableLook::Grid);
    let text = theme.to_json();
    assert!(text.contains(r##""accent":"#1864AB""##) && text.contains(r#""line":"accent 0.25""#), "{text}");
    let back = Theme::from_json(&text).unwrap();
    assert_eq!((back.line, back.accent, back.table), (theme.line, theme.accent, theme.table));
    assert_eq!(back.to_json(), text);
}

#[test]
fn a_page_can_be_seen_as_an_svg() {
    let pages =
        Pdf::new("a", uxpdf! { Text { "Ża & b" } BarChart { data: [("May", 3)] } PageBreak {} "two" }).svg().unwrap();
    assert_eq!(pages.len(), 2);
    assert!(pages[0].starts_with("<svg") && pages[0].contains("aria-label=\"Ża &amp; b\""));
    assert!(crate::drawing::Drawing::svg(&pages[0]).unwrap().shapes.len() > 5, "it is an SVG that can be read again");
}

/// How long a table with so many rows takes, and its pages.
fn time_of_table(rows: u32) -> (std::time::Duration, usize) {
    let start = std::time::Instant::now();
    let pages = rendered(uxpdf! {
        Table { TableHead { "a" "b" "c" } for row in 0..rows { TableRow { "{row}" "name {row}" "{row}.00" } } }
    });
    (start.elapsed(), pages.pages())
}

/// Ten seconds on a usual computer, and more on a busy one: those of GitHub can be many times slower.
fn patience() -> std::time::Duration {
    static PATIENCE: std::sync::OnceLock<std::time::Duration> = std::sync::OnceLock::new();
    *PATIENCE.get_or_init(|| time_of_table(500).0.mul_f64(100.0).max(std::time::Duration::from_secs(10)))
}

#[test]
fn a_large_table_takes_no_more_than_a_moment() {
    let (time, pages) = time_of_table(5_000);
    assert!(pages > 600);
    // Ten times the rows of the table that `patience` has a hundred times the time of.
    assert!(time < patience(), "{time:?}");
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

#[test]
fn json_that_does_not_fit_says_where() {
    use crate::FromInput;
    #[derive(uxv::Uxv, Debug)]
    #[allow(dead_code)]
    struct Input {
        month: String,
    }
    let read = |text: &str| Json::<Input>::from_input(text.into());
    assert_eq!(read("\u{feff}{\"month\": \"May\"}").unwrap().month, "May");
    let error = read("{\"mont\": 1}").unwrap_err().to_string();
    assert_eq!(error, "cannot read the input: month is missing, mont is not known here");
    let error = read("{").unwrap_err().to_string();
    assert_eq!(error, "cannot read the input: is not JSON: expected a key in quotes at line 1, column 2");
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
    let svg = include_str!("../docs/src/logo.svg").to_string()
        + "<svg><style>.a{fill:red}</style><path class='a' d='M0 0A5 5 0 01 9 9C1 1 2 2 3 3Q1 1 2 2T4 4S1 1 2 2z'/><text x='1'>a<tspan dy='1em'>b</tspan></text></svg>";
    for _ in 0..5_000 {
        let mut file = svg.clone().into_bytes();
        for _ in 0..1 + next() % 4 {
            let at = next() % file.len();
            file[at] = 32 + (next() % 95) as u8;
        }
        file.truncate(file.len() - next() % 60);
        let _ = crate::drawing::Drawing::svg(&String::from_utf8_lossy(&file));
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

/// Documents that nobody would write: random elements in random elements, with
/// sizes that are zero, negative, enormous or no number at all.
#[test]
fn a_random_document_never_panics_and_always_ends() {
    struct Random(u32);
    impl Random {
        fn next(&mut self, below: usize) -> usize {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as usize % below
        }
        fn size(&mut self) -> f64 {
            [0.0, 1.0, 7.5, 30.0, 90.0, 400.0, -5.0, 1e9, f64::NAN, f64::INFINITY][self.next(10)]
        }
        fn text(&mut self) -> String {
            let words = [
                "a",
                "word",
                "zażółć",
                " ",
                "\n",
                "verylongwordwithoutanyspace",
                "漢字",
                "-",
                "12-34",
                "",
                "\t",
                "x\u{ad}y",
            ];
            (0..self.next(12)).map(|_| words[self.next(12)]).collect::<Vec<_>>().join(["", " "][self.next(2)])
        }
        fn view(&mut self, depth: usize) -> PdfView {
            use crate::*;
            macro_rules! style {
                ($element:expr) => {{
                    let mut element = $element;
                    for _ in 0..self.next(4) {
                        let size = self.size();
                        element = match self.next(22) {
                            0 => element.width(size),
                            1 => element.height(size),
                            2 => element.min_height(size),
                            3 => element.max_width(size),
                            4 => element.grow(size),
                            5 => element.padding(size),
                            6 => element.border(size),
                            7 => element.corner_radius(size),
                            8 => element.offset_x(size),
                            9 => element.offset_y(size),
                            10 => element.opacity(size),
                            11 => element.rotate(size),
                            12 => element.background(Color::ACCENT),
                            13 => element.keep_together(true),
                            14 => element.keep_with_next(true),
                            15 => element.clip(true),
                            16 => element.link(["#a", "https://a.b"][self.next(2)]),
                            17 => element.anchor("a"),
                            18 => element.span(self.next(5)),
                            19 => element.row_span(self.next(5)),
                            20 => element.place([Place::Center, Place::BottomRight, Place::Top][self.next(3)]),
                            _ => element.bookmark("b"),
                        };
                    }
                    element
                }};
            }
            macro_rules! filled {
                ($element:expr) => {{
                    let mut element = style!($element).font_size(self.size().min(60.0));
                    for _ in 0..self.next(5) {
                        element = element.child(self.view(depth + 1));
                    }
                    element.into_view()
                }};
            }
            let align = [Align::Start, Align::Center, Align::End, Align::Stretch][self.next(4)];
            let justify = [Justify::Start, Justify::Center, Justify::End, Justify::SpaceBetween][self.next(4)];
            match self.next(if depth > 4 { 6 } else { 14 }) {
                0 | 1 => {
                    style!(Text::new().child(self.text())).align(align).line_height(self.size().min(9.0)).into_view()
                }
                2 => style!(Heading::new().child(self.text())).level(self.next(8) as u8).into_view(),
                3 => style!(QrCode::new().data(self.text())).into_view(),
                4 => LineChart::new().data([("a", self.size()), ("b", 2.0)]).height(self.size()).into_view(),
                5 => PageBreak::new().into_view(),
                6 => filled!(View::new().gap(self.size()).align(align).justify(justify)),
                7 => filled!(Row::new().gap(self.size()).align(align).justify(justify).wrap(self.next(2) == 0)),
                8 => filled!(Columns::new().count(self.next(5)).gap(self.size())),
                9 => filled!(List::new().numbered(self.next(2) == 0)),
                10 | 11 => {
                    let columns = (0..self.next(4)).map(|_| {
                        [Column::fit(), Column::share(self.size()), Column::points(self.size())][self.next(3)]
                    });
                    let mut table =
                        style!(Table::new().columns(columns.collect::<Vec<_>>())).cell_padding_x(self.size());
                    for _ in 0..self.next(6) {
                        table = match self.next(4) {
                            0 => table.child(TableHead::new().child(self.view(depth + 1))),
                            1 => table.child(self.view(depth + 1)),
                            _ => table.child(filled!(TableRow::new())),
                        };
                    }
                    table.look([TableLook::Grid, TableLook::Stripes, TableLook::Lines][self.next(3)]).into_view()
                }
                12 => BarChart::new().data([("a", self.size()), ("b", self.size())]).into_view(),
                _ => Contents::new().into_view(),
            }
        }
    }
    // `UXPDF_RANDOM="7 20000"` begins somewhere else and makes more of them.
    let wanted = std::env::var("UXPDF_RANDOM").unwrap_or("1 300".into());
    let (start, count) = wanted.split_once(' ').unwrap();
    let count: usize = count.parse().unwrap();
    let mut random = Random(start.parse().unwrap());
    let (mut made, mut refused) = (0, 0);
    for number in 0..count {
        let start = std::time::Instant::now();
        let view: Vec<PdfView> = (0..3).map(|_| random.view(0)).collect();
        let pdf = Pdf::new("random", view).size(PageSize::points(300.0, 200.0)).margin(20);
        match pdf.render() {
            Ok(pages) if number % 10 == 0 => assert!(objects(pages.bytes()).len() > 5),
            Ok(_) => made += 1,
            Err(_) => refused += 1,
        }
        assert!(start.elapsed() < patience(), "document {number} took {:?}", start.elapsed());
    }
    assert!(made > count / 2, "{made} made, {refused} refused");
}
