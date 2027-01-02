//! Rules that look around, from the deepest to the simplest. The numbers are those of the list of cases in
//! <https://github.com/k18k/uxide/issues/263>.

use std::collections::BTreeMap;

use uxv::{Data, Issue, Place, Uxv};

fn said<T: Data>(text: &str) -> Vec<String> {
    T::from_json(text)
        .err()
        .map(|errors| errors.0.iter().map(|issue| path(issue) + ": " + &issue.code).collect())
        .unwrap_or_default()
}

fn path(issue: &Issue) -> String {
    let whole = issue.to_string();
    whole.split(' ').next().unwrap_or_default().to_string()
}

mod insurance {
    use super::*;

    /// 10.1: children need a guardian from the same list, the shares are 100 together, and the kind of the cover
    /// decides what has to be there.
    #[derive(Uxv)]
    pub struct Application {
        #[uxv(min = 1, rule = is_shared_out)]
        people: Vec<Person>,
        cover: Cover,
    }

    #[derive(Uxv)]
    #[uxv(in = Application)]
    struct Person {
        name: String,
        #[uxv(max = 120)]
        age: u8,
        share: u32,
        #[uxv(rule = is_a_grown_up_here(age))]
        guardian: Option<String>,
        #[uxv(default)]
        claims: Vec<Claim>,
    }

    #[derive(Uxv)]
    #[uxv(in = Application)]
    struct Claim {
        #[uxv(rule = is_covered)]
        kind: String,
    }

    #[derive(Uxv)]
    #[uxv(tag = "kind", in = Application)]
    enum Cover {
        Basic,
        Full {
            #[uxv(min = 1)]
            extras: Vec<String>,
            #[uxv(rule = is_one_of_them)]
            payer: String,
        },
    }

    fn is_shared_out(people: &[Person]) -> bool {
        people.iter().map(|person| person.share).sum::<u32>() == 100
    }

    fn is_a_grown_up_here(guardian: &Option<String>, age: &u8, whole: &Application) -> bool {
        let Some(guardian) = guardian else { return *age >= 18 };
        whole.people.iter().any(|person| person.name == *guardian && person.age >= 18)
    }

    fn is_covered(kind: &str, whole: &Application) -> bool {
        match &whole.cover {
            Cover::Basic => kind != "dental",
            Cover::Full { extras, .. } => kind != "dental" || extras.iter().any(|extra| extra == "dental"),
        }
    }

    fn is_one_of_them(payer: &str, whole: &Application) -> bool {
        whole.people.iter().any(|person| person.name == payer)
    }

    #[test]
    fn an_application_with_people_who_depend_on_each_other() {
        let good = r#"{ "people": [{ "name": "Ada", "age": 40, "share": 60, "claims": [{ "kind": "dental" }] },
            { "name": "Bo", "age": 9, "share": 40, "guardian": "Ada" }], "cover": { "kind": "Full", "extras": ["dental"], "payer": "Ada" } }"#;
        assert!(said::<Application>(good).is_empty());
        let bad = r#"{ "people": [{ "name": "Ada", "age": 40, "share": 60, "claims": [{ "kind": "home" }, { "kind": "dental" }] },
            { "name": "Bo", "age": 9, "share": 30, "guardian": "Cy" }, { "name": "Cy", "age": 8, "share": 5 }],
            "cover": { "kind": "Full", "extras": ["car"], "payer": "Eve" } }"#;
        assert_eq!(
            said::<Application>(bad),
            [
                "people: is_shared_out",
                "people[0].claims[1].kind: is_covered",
                "people[1].guardian: is_a_grown_up_here",
                "people[2].guardian: is_a_grown_up_here",
                "cover.payer: is_one_of_them",
            ]
        );
    }
}

mod invoice {
    use super::*;

    /// 6.1, 6.4, 6.6 and 4.5: four lists deep, a look into another branch, and at the one before.
    #[derive(Uxv)]
    pub struct Invoice {
        #[uxv(rule = is_the_sum(parties))]
        total: f64,
        currencies: Vec<String>,
        parties: Vec<Party>,
    }

    #[derive(Uxv)]
    #[uxv(in = Invoice)]
    struct Party {
        orders: Vec<Order>,
    }

    #[derive(Uxv)]
    #[uxv(in = Invoice)]
    struct Order {
        lines: Vec<Line>,
    }

    #[derive(Uxv)]
    #[uxv(in = Invoice)]
    struct Line {
        #[uxv(rule = not_twice_in_a_row)]
        product: u32,
        #[uxv(min = 0.0)]
        amount: f64,
        prices: Vec<Price>,
    }

    #[derive(Uxv)]
    #[uxv(in = Invoice)]
    struct Price {
        #[uxv(rule = is_known)]
        currency: String,
    }

    fn is_known(currency: &str, invoice: &Invoice) -> bool {
        invoice.currencies.iter().any(|own| own == currency)
    }

    fn not_twice_in_a_row(product: &u32, invoice: &Invoice, place: &Place) -> bool {
        let [party, order, line] = place.indexes()[..] else { return false };
        line == 0 || invoice.parties[party].orders[order].lines[line - 1].product != *product
    }

    fn is_the_sum(total: &f64, parties: &[Party]) -> bool {
        let lines = parties.iter().flat_map(|party| &party.orders).flat_map(|order| &order.lines);
        (lines.map(|line| line.amount).sum::<f64>() - total).abs() < 0.005
    }

    fn text(total: f64, amount: f64) -> String {
        format!(
            r#"{{ "total": {total}, "currencies": ["PLN", "EUR"], "parties": [{{ "orders": [] }}, {{ "orders": [{{ "lines": [] }}, {{ "lines": [
                {{ "product": 1, "amount": {amount}, "prices": [{{ "currency": "PLN" }}] }},
                {{ "product": 2, "amount": 10, "prices": [{{ "currency": "EUR" }}, {{ "currency": "PLN" }}, {{ "currency": "USD" }}] }},
                {{ "product": 2, "amount": 5, "prices": [] }}] }}] }}] }}"#
        )
    }

    #[test]
    fn four_lists_deep_a_rule_knows_where_it_is_and_sees_everything() {
        let around = [
            "parties[1].orders[1].lines[1].prices[2].currency: is_known",
            "parties[1].orders[1].lines[2].product: not_twice_in_a_row",
        ];
        assert_eq!(said::<Invoice>(&text(45.0, 30.0)), around);
        assert_eq!(said::<Invoice>(&text(46.0, 30.0)), [&["total: is_the_sum"], &around[..]].concat());
    }

    /// 7.4: the sum waits for the lines that it names.
    #[test]
    fn a_rule_waits_until_the_fields_that_it_names_are_right() {
        let said = said::<Invoice>(&text(99.0, -1.0));
        assert_eq!(said[0], "parties[1].orders[1].lines[0].amount: minimum");
        assert!(!said.iter().any(|said| said.contains("is_the_sum")), "{said:?}");
    }

    /// 6.7, and one that is a part of nothing: a list of wholes and a whole in something else.
    #[test]
    fn a_whole_stands_in_a_list_and_in_others() {
        #[derive(Uxv)]
        struct Archive {
            years: BTreeMap<String, Vec<Invoice>>,
            last: Option<Box<Invoice>>,
        }
        let one = text(45.0, 30.0);
        assert_eq!(
            said::<Vec<Invoice>>(&format!("[{one}]"))[0],
            "[0].parties[1].orders[1].lines[1].prices[2].currency: is_known"
        );
        let all = format!(r#"{{ "years": {{ "2026": [{one}] }}, "last": {one} }}"#);
        let said = said::<Archive>(&all);
        assert_eq!(
            (said.len(), said[3].as_str()),
            (4, "last.parties[1].orders[1].lines[2].product: not_twice_in_a_row")
        );
        assert!(said[0].starts_with("years.2026[0].parties[1]"));
    }
}

/// 10.2: nobody is at two places at once.
#[test]
fn a_timetable_without_a_teacher_in_two_rooms() {
    #[derive(Uxv)]
    struct Timetable {
        days: Vec<Vec<Lesson>>,
    }
    #[derive(Uxv)]
    #[uxv(in = Timetable)]
    struct Lesson {
        hour: u8,
        #[uxv(rule = is_free(hour))]
        teacher: String,
    }
    fn is_free(teacher: &str, hour: &u8, all: &Timetable, place: &Place) -> bool {
        let [day, lesson] = place.indexes()[..] else { return false };
        !all.days[day][..lesson].iter().any(|other| other.teacher == teacher && other.hour == *hour)
    }
    let text = r#"{ "days": [[{ "hour": 8, "teacher": "A" }], [{ "hour": 8, "teacher": "A" }, { "hour": 8, "teacher": "B" }, { "hour": 8, "teacher": "A" }]] }"#;
    assert_eq!(said::<Timetable>(text), ["days[1][2].teacher: is_free"]);
}

/// 7.1, 7.2 and 7.6: country, postcode, courier.
#[test]
fn one_mistake_at_the_beginning_of_a_chain_is_one_error() {
    #[derive(Uxv)]
    struct Parcel {
        #[uxv(rule = can_go(postcode))]
        courier: String,
        #[uxv(rule = fits(country))]
        postcode: String,
        #[uxv(rule = is_country)]
        country: String,
        #[uxv(email)]
        email: String,
    }
    fn is_country(country: &str) -> bool {
        ["PL", "DE"].contains(&country)
    }
    fn fits(postcode: &str, country: &str) -> bool {
        postcode.len() == if country == "PL" { 6 } else { 5 }
    }
    fn can_go(courier: &str, postcode: &str) -> bool {
        courier != "bike" || postcode.starts_with("00")
    }
    let parcel = |country: &str, postcode: &str, email: &str| {
        said::<Parcel>(&format!(
            r#"{{ "courier": "bike", "postcode": "{postcode}", "country": "{country}", "email": "{email}" }}"#
        ))
    };
    assert_eq!(parcel("XX", "1", "a@b.pl"), ["country: is_country"]);
    assert_eq!(parcel("PL", "1", "a@b.pl"), ["postcode: fits"]);
    assert_eq!(parcel("PL", "30-001", "a@b.pl"), ["courier: can_go"]);
    assert_eq!(parcel("XX", "1", "ada"), ["country: is_country", "email: format"]);
    assert!(parcel("PL", "00-001", "a@b.pl").is_empty());
}

/// 6.2, 6.3 and 2.2.
#[test]
fn the_same_struct_twice_and_a_rule_for_only_one_of_them() {
    #[derive(Uxv)]
    struct Order {
        #[uxv(rule = is_near)]
        delivery: Address,
        invoice: Option<Address>,
    }
    #[derive(Uxv)]
    struct Address {
        #[uxv(min = 1)]
        city: String,
    }
    #[derive(Uxv)]
    struct Profile {
        home: Address,
    }
    fn is_near(address: &Address) -> bool {
        address.city == "Kraków"
    }
    let far = r#"{ "city": "Oslo" }"#;
    assert_eq!(said::<Order>(&format!(r#"{{ "delivery": {far}, "invoice": {far} }}"#)), ["delivery: is_near"]);
    assert!(said::<Profile>(&format!(r#"{{ "home": {far} }}"#)).is_empty());
}

/// 6.5 and 5.5.
#[test]
fn a_folder_is_not_inside_itself() {
    #[derive(Uxv)]
    struct Folders {
        all: Vec<Folder>,
    }
    #[derive(Uxv)]
    #[uxv(in = Folders)]
    struct Folder {
        id: u32,
        #[uxv(rule = ends)]
        parent: Option<u32>,
    }
    fn ends(parent: &u32, folders: &Folders) -> bool {
        let up = |id: u32| folders.all.iter().find(|folder| folder.id == id).and_then(|folder| folder.parent);
        let (mut at, mut steps) = (Some(*parent), 0);
        while let Some(id) = at {
            steps += 1;
            if steps > folders.all.len() {
                return false;
            }
            at = up(id);
        }
        true
    }
    let text =
        r#"{ "all": [{ "id": 1 }, { "id": 2, "parent": 1 }, { "id": 3, "parent": 4 }, { "id": 4, "parent": 3 }] }"#;
    assert_eq!(said::<Folders>(text), ["all[2].parent: ends", "all[3].parent: ends"]);

    /// It contains itself, and each is a whole for its own names.
    #[derive(Uxv)]
    struct Tree {
        name: String,
        #[uxv(default)]
        #[uxv(rule = differ)]
        children: Vec<Tree>,
    }
    fn differ(children: &[Tree], parent: &Tree) -> bool {
        children.iter().all(|child| child.name != parent.name)
    }
    let text = r#"{ "name": "a", "children": [{ "name": "b", "children": [{ "name": "b" }] }] }"#;
    assert_eq!(said::<Tree>(text), ["children[0].children: differ"]);
}

/// 5.6: two that contain each other, and the whole is always the nearest one.
#[test]
fn comments_and_replies_contain_each_other() {
    #[derive(Uxv)]
    struct Comment {
        text: String,
        #[uxv(default)]
        replies: Vec<Reply>,
    }
    #[derive(Uxv)]
    #[uxv(in = Comment)]
    struct Reply {
        #[uxv(rule = is_new)]
        text: String,
        #[uxv(default)]
        comments: Vec<Comment>,
    }
    fn is_new(text: &str, comment: &Comment) -> bool {
        text != comment.text
    }
    let text = r#"{ "text": "a", "replies": [{ "text": "b", "comments": [{ "text": "c", "replies": [{ "text": "c" }, { "text": "a" }] }] }] }"#;
    assert_eq!(said::<Comment>(text), ["replies[0].comments[0].replies[0].text: is_new"]);
}

/// 3.4, 4.2 and 4.4: rules of a whole struct, and rules for a list that point into it.
#[test]
fn a_rule_of_a_struct_and_a_rule_that_points_at_an_item() {
    #[derive(Uxv)]
    #[uxv(rule = can_be_reached)]
    struct Contact {
        phone: Option<String>,
        #[uxv(email)]
        email: Option<String>,
    }
    fn can_be_reached(contact: &Contact) -> bool {
        contact.phone.is_some() || contact.email.is_some()
    }
    #[derive(Uxv)]
    struct Team {
        #[uxv(rule = one_leads)]
        people: Vec<Contact>,
    }
    fn one_leads(people: &[Contact], place: &Place) -> Result<(), Issue> {
        match people.iter().skip(1).position(|person| person.phone == people[0].phone) {
            Some(at) => Err(place.item(at + 1).then(Contact::PHONE).issue("twice")),
            None => Ok(()),
        }
    }
    assert_eq!(Contact::from_json("{}").err().unwrap().0[0].path, []);
    assert_eq!(Contact::from_json("{}").err().unwrap().0[0].code, "can_be_reached");
    // It waits until its fields are right.
    assert_eq!(said::<Contact>(r#"{ "email": "ada" }"#), ["email: format"]);
    let text = r#"{ "people": [{ "phone": "1" }, { "phone": "2" }, { "phone": "1" }, {}] }"#;
    assert_eq!(said::<Team>(text), ["people[2].phone: twice", "people[3]: can_be_reached"]);
}

/// 5.1 and 5.4, with and without a tag.
#[test]
fn rules_look_into_enums_and_out_of_them() {
    #[derive(Uxv)]
    struct Sale {
        #[uxv(rule = is_allowed(pay))]
        amount: u32,
        pay: Pay,
        other: Option<Plain>,
    }
    #[derive(Uxv)]
    #[uxv(tag = "kind", in = Sale)]
    enum Pay {
        Cash,
        Card {
            #[uxv(rule = is_needed)]
            pin: Option<String>,
        },
    }
    #[derive(Uxv)]
    #[uxv(in = Sale)]
    enum Plain {
        Points(#[uxv(rule = is_enough)] u32),
    }
    fn is_allowed(amount: &u32, pay: &Pay) -> bool {
        *amount <= 1000 || !matches!(pay, Pay::Cash)
    }
    fn is_needed(pin: &Option<String>, sale: &Sale) -> bool {
        pin.is_some() || sale.amount < 100
    }
    fn is_enough(points: &u32, sale: &Sale) -> bool {
        *points >= sale.amount
    }
    assert_eq!(said::<Sale>(r#"{ "amount": 2000, "pay": { "kind": "Cash" } }"#), ["amount: is_allowed"]);
    let text = r#"{ "amount": 200, "pay": { "kind": "Card" }, "other": { "Points": 5 } }"#;
    assert_eq!(said::<Sale>(text), ["pay.pin: is_needed", "other.Points: is_enough"]);
}

/// Every way to write the arguments.
#[test]
#[allow(clippy::ptr_arg)]
fn a_rule_gets_what_it_asks_for() {
    #[derive(Uxv)]
    struct All {
        #[uxv(rule = a, rule = b, rule = c(number, name), rule = d(name), rule = e(number))]
        text: Option<String>,
        number: u8,
        name: String,
        #[uxv(rule = f, each(rule = g, rule = h))]
        list: Vec<String>,
        inside: Vec<u8>,
    }
    fn a(_: &Option<String>) -> bool {
        false
    }
    fn b(_: &String) -> bool {
        false
    }
    fn c(_: &str, _: &u8, _: &str) -> bool {
        false
    }
    fn d(_: &str, name: &String, all: &All, place: &Place) -> bool {
        all.name != *name || !place.indexes().is_empty()
    }
    fn e(_: &Option<String>, _: &u8, place: &Place) -> bool {
        place.steps().len() != 1
    }
    fn f(list: &Vec<String>, _: &Place) -> bool {
        list.is_empty()
    }
    fn g(item: &str) -> bool {
        item != "x"
    }
    fn h(item: &str, place: &Place) -> bool {
        item != "y" || place.index() != 1
    }
    let text = r#"{ "text": "t", "number": 1, "name": "n", "list": ["x", "y"], "inside": [1] }"#;
    let none = text.replace(r#""text": "t", "#, "");
    assert_eq!(said::<All>(text), ["text: a", "text: b", "text: c", "text: e", "list: f", "list[0]: g", "list[1]: h"]);
    // Without a text only those run that take the `Option`.
    assert_eq!(said::<All>(&none), ["text: a", "text: e", "list: f", "list[0]: g", "list[1]: h"]);
}

/// A value that the program has made itself follows the same rules.
#[test]
fn check_runs_every_rule_too() {
    #[derive(Uxv)]
    struct Pair {
        #[uxv(min = 2, rule = differs)]
        a: u8,
        b: u8,
    }
    fn differs(a: &u8, pair: &Pair) -> bool {
        *a != pair.b
    }
    let codes = |a, b| {
        Pair { a, b }.check().err().map(|errors| errors.0.into_iter().map(|issue| issue.code).collect::<Vec<_>>())
    };
    assert_eq!(
        (codes(3, 4), codes(3, 3), codes(1, 1)),
        (None, Some(vec!["differs".into()]), Some(vec!["minimum".into()]))
    );
}

/// Generic wholes, and one part of several wholes that have something in common.
#[test]
fn a_part_of_a_generic_whole_and_of_several_wholes() {
    #[derive(Uxv)]
    struct Page<T> {
        title: String,
        rows: Vec<Row<T>>,
        foot: Foot,
    }
    #[derive(Uxv)]
    #[uxv(in = Page<T>)]
    struct Row<T> {
        #[uxv(rule = is_no_title)]
        name: String,
        value: T,
    }
    /// It has no `T` of its own.
    #[derive(Uxv)]
    #[uxv(in = for<T> Page<T>)]
    struct Foot {
        #[uxv(rule = is_no_title)]
        text: String,
    }
    fn is_no_title<T: Uxv>(name: &str, page: &Page<T>) -> bool {
        page.title != name
    }
    let text = r#"{ "title": "a", "rows": [{ "name": "b", "value": 1 }, { "name": "a", "value": 2 }], "foot": { "text": "a" } }"#;
    assert_eq!(said::<Page<u32>>(text), ["rows[1].name: is_no_title", "foot.text: is_no_title"]);

    trait Shop {
        fn products(&self) -> &[u32];
    }
    #[derive(Uxv)]
    struct Order {
        products: Vec<u32>,
        lines: Vec<Line>,
    }
    #[derive(Uxv)]
    struct Offer {
        on_sale: Vec<u32>,
        best: Line,
    }
    impl Shop for Order {
        fn products(&self) -> &[u32] {
            &self.products
        }
    }
    impl Shop for Offer {
        fn products(&self) -> &[u32] {
            &self.on_sale
        }
    }
    #[derive(Uxv)]
    #[uxv(in = for<W: Shop> W)]
    struct Line {
        #[uxv(rule = is_there::<W>)]
        product: u32,
    }
    fn is_there<W: Shop>(product: &u32, whole: &W) -> bool {
        whole.products().contains(product)
    }
    assert_eq!(
        said::<Order>(r#"{ "products": [1], "lines": [{ "product": 1 }, { "product": 2 }] }"#),
        ["lines[1].product: is_there"]
    );
    assert_eq!(said::<Offer>(r#"{ "on_sale": [1], "best": { "product": 3 } }"#), ["best.product: is_there"]);
}

/// A part without its whole: its own rules run, and those that read the whole do not.
#[test]
fn a_part_can_be_checked_alone() {
    #[derive(Uxv)]
    struct Order {
        country: String,
        address: Address,
    }
    #[derive(Uxv)]
    #[uxv(in = Order, rule = is_somewhere, rule = is_in_the_country)]
    struct Address {
        #[uxv(min = 1)]
        city: String,
        #[uxv(rule = has_digits, rule = fits)]
        postcode: String,
        people: Vec<Person>,
    }
    #[derive(Uxv)]
    #[uxv(in = Order)]
    struct Person {
        #[uxv(min = 1, rule = fits)]
        name: String,
        /// A whole of its own, whose rules run everywhere.
        pair: Pair,
    }
    #[derive(Uxv)]
    struct Pair {
        #[uxv(rule = differs)]
        a: u8,
        b: u8,
    }
    fn has_digits(text: &str) -> bool {
        text.contains(|letter: char| letter.is_ascii_digit())
    }
    fn fits(_: &str, order: &Order) -> bool {
        order.country == "PL"
    }
    fn is_somewhere(address: &Address) -> bool {
        address.city != "Nowhere"
    }
    fn is_in_the_country(_: &Address, order: &Order) -> bool {
        order.country == "PL"
    }
    fn differs(a: &u8, pair: &Pair) -> bool {
        *a != pair.b
    }
    let address = |city: &str, postcode: &str, a: u8| {
        format!(
            r#"{{ "city": "{city}", "postcode": "{postcode}", "people": [{{ "name": "Ada", "pair": {{ "a": {a}, "b": 2 }} }}] }}"#
        )
    };
    let good = address("Oslo", "0150", 1);
    assert!(said::<Address>(&good).is_empty());
    assert_eq!(
        said::<Order>(&format!(r#"{{ "country": "NO", "address": {good} }}"#)),
        ["address.people[0].name: fits", "address.postcode: fits"]
    );
    assert_eq!(said::<Address>(&address("", "x", 1)), ["city: minLength", "postcode: has_digits"]);
    assert_eq!(said::<Address>(&address("Oslo", "1", 2)), ["people[0].pair.a: differs"]);
    let alone = Address::from_json(&address("Nowhere", "1", 1)).err().unwrap();
    assert_eq!((alone.0.len(), alone.0[0].code.as_ref()), (1, "is_somewhere"));
    // In a list, in a map, and made by the program.
    assert_eq!(
        said::<Vec<Option<Address>>>(&format!("[null, {}]", address("Oslo", "x", 1))),
        ["[1].postcode: has_digits"]
    );
    assert!(Address { city: "Oslo".into(), postcode: "1".into(), people: vec![] }.check().is_ok());
}

/// Generic structs that hold parts, wholes and each other.
#[test]
fn a_generic_struct_holds_whatever_fits() {
    #[derive(Uxv)]
    struct Envelope<T> {
        #[uxv(min = 1)]
        to: String,
        content: T,
        more: Vec<Envelope<T>>,
    }
    #[derive(Uxv)]
    struct Order {
        max: u32,
        lines: Vec<Line>,
    }
    #[derive(Uxv)]
    #[uxv(in = Order)]
    struct Line {
        #[uxv(rule = is_enough)]
        count: u32,
    }
    fn is_enough(count: &u32, order: &Order) -> bool {
        *count <= order.max
    }
    let order = r#"{ "max": 1, "lines": [{ "count": 2 }] }"#;
    let text =
        format!(r#"{{ "to": "", "content": {order}, "more": [{{ "to": "a", "content": {order}, "more": [] }}] }}"#);
    assert_eq!(
        said::<Envelope<Order>>(&text),
        ["to: minLength", "content.lines[0].count: is_enough", "more[0].content.lines[0].count: is_enough"]
    );
}

/// Any mixture of what a field is and what it points to, and up to five of them.
#[test]
fn a_rule_takes_texts_lists_and_numbers_beside_each_other() {
    #[derive(Uxv)]
    struct All {
        a: String,
        b: u32,
        c: Vec<u32>,
        d: Option<String>,
        e: String,
        #[uxv(rule = fits(a, b, c, d, e))]
        f: String,
    }

    fn fits(f: &str, a: &str, b: &u32, c: &[u32], d: &Option<String>, e: &str) -> bool {
        f.len() == a.len() + c.len() + e.len() + *b as usize + d.iter().count()
    }

    assert_eq!(said::<All>(r#"{ "a": "1", "b": 1, "c": [1], "d": "1", "e": "1", "f": "12345" }"#), [""; 0]);
    assert_eq!(said::<All>(r#"{ "a": "1", "b": 1, "c": [1], "e": "1", "f": "12345" }"#), ["f: fits"]);
}
