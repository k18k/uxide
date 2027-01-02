//! An invoice by the European standard EN 16931, as the largest test of rules: its fields, and some forty of the
//! rules that its official validator has in Schematron. Each has the number that it has there, `BR-CO-10` as
//! `br_co_10`, so it can be looked up. The words are ours. It shows what an app would write, so it uses only what the
//! README has.

use std::collections::BTreeSet;

use uxv::{Check, Issue, Json, Place, Schemas, Uxv, plain};

/// An amount, a quantity or a percentage, exactly: no cent gets lost in a `f64`. In JSON it is a text, `"12.50"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Decimal(i128);

const ONE: i128 = 10_000;

impl Decimal {
    /// To whole cents, half away from zero.
    fn cents(self) -> Decimal {
        let half = if self.0 < 0 { -50 } else { 50 };
        Decimal((self.0 + half) / 100 * 100)
    }

    fn times(self, other: Decimal) -> Decimal {
        Decimal(self.0 * other.0 / ONE)
    }

    fn percent(self, rate: Decimal) -> Decimal {
        Decimal(self.0 * rate.0 / ONE / 100)
    }

    fn parse(text: &str) -> Option<Decimal> {
        let (whole, part) = text.split_once('.').unwrap_or((text, ""));
        let digits = whole.strip_prefix('-').unwrap_or(whole);
        let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        if digits.is_empty() || !is_number(digits) || !is_number(part) || part.len() > 4 || text.ends_with('.') {
            return None;
        }
        let size = digits.parse::<i128>().ok()? * ONE + format!("{part:0<4}").parse::<i128>().ok()?;
        Some(Decimal(if whole.starts_with('-') { -size } else { size }))
    }
}

impl std::iter::Sum for Decimal {
    fn sum<I: Iterator<Item = Decimal>>(all: I) -> Decimal {
        Decimal(all.map(|one| one.0).sum())
    }
}

impl Uxv for Decimal {
    fn read(json: Json<'_>, at: &mut Check) -> Option<Decimal> {
        let read = json.as_text().and_then(Decimal::parse);
        if read.is_none() {
            at.issue("decimal", None);
        }
        read
    }

    fn write(&self, out: &mut String) {
        let (sign, size) = (if self.0 < 0 { "-" } else { "" }, self.0.abs());
        format!("{sign}{}.{:02}", size / ONE, size % ONE / 100).write(out);
    }

    fn schema(schemas: &mut Schemas) -> Json<'static> {
        String::schema(schemas)
    }
}

plain!(Decimal);

/// The whole. What is required is not an `Option`: that is a third of the rules of the standard already.
#[derive(Uxv)]
#[uxv(rename_all = "camelCase")]
struct Invoice {
    #[uxv(min = 1)]
    number: String,
    #[uxv(date)]
    issued: String,
    #[uxv(rule = br_cl_01)]
    kind: u16,
    #[uxv(rule = br_cl_04)]
    currency: String,
    /// The currency in which the seller accounts for the VAT, if it is another.
    #[uxv(rule = br_cl_04)]
    vat_currency: Option<String>,
    #[uxv(date)]
    vat_point: Option<String>,
    #[uxv(rule = br_co_03(vat_point))]
    vat_point_code: Option<String>,
    #[uxv(date, rule = br_co_25(terms, totals))]
    due: Option<String>,
    terms: Option<String>,
    period: Option<Period>,
    seller: Seller,
    buyer: Buyer,
    payment: Option<Payment>,
    #[uxv(default)]
    allowances: Vec<Allowance>,
    #[uxv(default)]
    charges: Vec<Charge>,
    totals: Totals,
    #[uxv(min = 1, rule = no_category_twice)]
    vat: Vec<Vat>,
    #[uxv(min = 1)]
    lines: Vec<Line>,
}

fn br_cl_01(kind: &u16) -> bool {
    [326, 380, 381, 384, 389, 751, 875, 876, 877].contains(kind)
}

fn br_cl_04(currency: &str) -> bool {
    ["CHF", "CZK", "DKK", "EUR", "GBP", "HUF", "NOK", "PLN", "RON", "SEK", "USD"].contains(&currency)
}

/// Either the day on which the VAT is due, or the code that says how to find it.
fn br_co_03(_code: &str, day: &Option<String>) -> bool {
    day.is_none()
}

/// Who has to pay something has to know until when.
fn br_co_25(due: &Option<String>, terms: &Option<String>, totals: &Totals) -> bool {
    due.is_some() || terms.is_some() || totals.payable <= Decimal(0)
}

fn no_category_twice(all: &[Vat]) -> bool {
    let different: BTreeSet<_> = all.iter().map(|vat| (vat.category.code(), vat.rate)).collect();
    different.len() == all.len()
}

#[derive(Uxv)]
#[uxv(rule = br_co_19)]
struct Period {
    #[uxv(date)]
    start: Option<String>,
    #[uxv(date, rule = br_29(start))]
    end: Option<String>,
}

fn br_co_19(period: &Period) -> bool {
    period.start.is_some() || period.end.is_some()
}

fn br_29(end: &str, start: &Option<String>) -> bool {
    start.as_deref().is_none_or(|start| start <= end)
}

#[derive(Uxv)]
#[uxv(rename_all = "camelCase", rule = br_co_26)]
struct Seller {
    #[uxv(min = 1)]
    name: String,
    address: Address,
    id: Option<String>,
    register: Option<String>,
    #[uxv(rule = br_co_09)]
    vat_id: Option<String>,
    tax_id: Option<String>,
}

fn br_co_26(seller: &Seller) -> bool {
    seller.id.is_some() || seller.register.is_some() || seller.vat_id.is_some()
}

fn br_co_09(id: &str) -> bool {
    id.get(..2).is_some_and(|country| country == "EL" || br_cl_14(country))
}

#[derive(Uxv)]
#[uxv(rename_all = "camelCase")]
struct Buyer {
    #[uxv(min = 1)]
    name: String,
    address: Address,
    #[uxv(rule = br_co_09)]
    vat_id: Option<String>,
}

#[derive(Uxv)]
struct Address {
    street: Option<String>,
    city: Option<String>,
    zip: Option<String>,
    #[uxv(rule = br_cl_14)]
    country: String,
}

fn br_cl_14(country: &str) -> bool {
    let known = "AT BE BG CH CY CZ DE DK EE ES FI FR GB GR HR HU IE IT LT LU LV MT NL NO PL PT RO SE SI SK US";
    known.split(' ').any(|one| one == country)
}

/// What a way of paying needs depends on the way, so it is an enum: `BR-50`, `BR-51` and `BR-61` are its fields.
#[derive(Uxv)]
#[uxv(tag = "by", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Payment {
    Transfer {
        #[uxv(rule = is_iban)]
        iban: String,
        bic: Option<String>,
    },
    Card {
        #[uxv(min = 4, max = 6, rule = is_digits)]
        last_digits: String,
    },
    Cash,
}

fn is_iban(iban: &str) -> bool {
    if !(15..=34).contains(&iban.len()) || !iban.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
    {
        return false;
    }
    let turned = iban[4..].chars().chain(iban[..4].chars());
    let rest = turned.fold(0, |rest, one| {
        let digit = one.to_digit(36).unwrap_or(0);
        (rest * if digit > 9 { 100 } else { 10 } + digit) % 97
    });
    rest == 1
}

fn is_digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Why VAT is added, or why not.
#[derive(Uxv, Clone, Copy, PartialEq, Debug)]
enum Category {
    #[uxv(rename = "S")]
    Standard,
    #[uxv(rename = "Z")]
    ZeroRated,
    #[uxv(rename = "E")]
    Exempt,
    #[uxv(rename = "AE")]
    ReverseCharge,
    #[uxv(rename = "K")]
    WithinTheUnion,
    #[uxv(rename = "G")]
    Export,
    #[uxv(rename = "O")]
    NotSubject,
}

impl Category {
    fn code(self) -> u8 {
        self as u8
    }

    fn has_rate(self, rate: Decimal) -> bool {
        (self == Category::Standard) == (rate > Decimal(0))
    }
}

/// Taken off the whole invoice, or off a line.
#[derive(Uxv)]
#[uxv(in = Invoice, rename_all = "camelCase", rule = br_33)]
struct Allowance {
    #[uxv(rule = br_dec)]
    amount: Decimal,
    reason: Option<String>,
    reason_code: Option<String>,
    category: Category,
    #[uxv(rule = rate_of_an_allowance(category), rule = has_a_vat_allowance(category))]
    rate: Decimal,
}

/// With a reason, or the code of one.
fn br_33(allowance: &Allowance) -> bool {
    allowance.reason.is_some() || allowance.reason_code.is_some()
}

/// `BR-S-06`, `BR-Z-06`, `BR-E-06` and so on are one rule here.
fn rate_of_an_allowance(rate: &Decimal, category: &Category) -> bool {
    category.has_rate(*rate)
}

fn has_a_vat_allowance(rate: &Decimal, category: &Category, invoice: &Invoice) -> bool {
    invoice.has_vat(*category, *rate)
}

#[derive(Uxv)]
#[uxv(in = Invoice)]
struct Charge {
    #[uxv(rule = br_dec)]
    amount: Decimal,
    #[uxv(min = 1)]
    reason: String,
    category: Category,
    #[uxv(rule = rate_of_an_allowance(category), rule = has_a_vat_allowance(category))]
    rate: Decimal,
}

/// At most two digits behind the point: `BR-DEC-01` to `BR-DEC-28`.
fn br_dec(amount: &Decimal) -> bool {
    amount.0 % 100 == 0
}

#[derive(Uxv)]
#[uxv(in = Invoice, rename_all = "camelCase")]
struct Totals {
    #[uxv(rule = br_dec, rule = br_co_10)]
    lines: Decimal,
    #[uxv(default, rule = br_dec, rule = br_co_11)]
    allowances: Decimal,
    #[uxv(default, rule = br_dec, rule = br_co_12)]
    charges: Decimal,
    #[uxv(rule = br_dec, rule = br_co_13(lines, allowances, charges))]
    without_vat: Decimal,
    #[uxv(rule = br_dec, rule = br_co_14)]
    vat: Decimal,
    #[uxv(rule = br_dec, rule = br_53)]
    vat_in_vat_currency: Option<Decimal>,
    #[uxv(rule = br_dec, rule = br_co_15(without_vat, vat))]
    with_vat: Decimal,
    #[uxv(default, rule = br_dec)]
    paid: Decimal,
    #[uxv(default, rule = br_dec)]
    rounding: Decimal,
    #[uxv(rule = br_dec, rule = br_co_16(with_vat, paid, rounding))]
    payable: Decimal,
}

fn br_co_10(lines: &Decimal, invoice: &Invoice) -> bool {
    *lines == invoice.lines.iter().map(|line| line.net).sum()
}

fn br_co_11(allowances: &Decimal, invoice: &Invoice) -> bool {
    *allowances == invoice.allowances.iter().map(|one| one.amount).sum()
}

fn br_co_12(charges: &Decimal, invoice: &Invoice) -> bool {
    *charges == invoice.charges.iter().map(|one| one.amount).sum()
}

fn br_co_13(without: &Decimal, lines: &Decimal, allowances: &Decimal, charges: &Decimal) -> bool {
    without.0 == lines.0 - allowances.0 + charges.0
}

fn br_co_14(vat: &Decimal, invoice: &Invoice) -> bool {
    *vat == invoice.vat.iter().map(|one| one.amount).sum()
}

/// Who accounts in another currency says the VAT in it too.
fn br_53(amount: &Option<Decimal>, invoice: &Invoice) -> bool {
    amount.is_some() == invoice.vat_currency.is_some()
}

fn br_co_15(with: &Decimal, without: &Decimal, vat: &Decimal) -> bool {
    with.0 == without.0 + vat.0
}

fn br_co_16(payable: &Decimal, with: &Decimal, paid: &Decimal, rounding: &Decimal) -> bool {
    payable.0 == with.0 - paid.0 + rounding.0
}

/// The VAT of one category and rate.
#[derive(Uxv)]
#[uxv(in = Invoice)]
struct Vat {
    #[uxv(rule = needs_ids)]
    category: Category,
    #[uxv(rule = rate_of_a_category(category))]
    rate: Decimal,
    #[uxv(rule = br_dec, rule = br_s_08(category, rate))]
    base: Decimal,
    #[uxv(rule = br_dec, rule = br_co_17(base, rate))]
    amount: Decimal,
    #[uxv(rule = br_e_10(category))]
    reason: Option<String>,
}

/// `BR-S-02`, `BR-AE-02` and `BR-IC-02`: who has to be known to the tax office.
fn needs_ids(category: &Category, invoice: &Invoice) -> Result<(), Issue> {
    let (seller, buyer) = (&invoice.seller, &invoice.buyer);
    let has_seller = seller.vat_id.is_some() || seller.tax_id.is_some();
    match category {
        Category::Standard | Category::ZeroRated | Category::Exempt if !has_seller => Err(Issue::new("br_s_02", None)),
        Category::ReverseCharge if !has_seller || buyer.vat_id.is_none() => Err(Issue::new("br_ae_02", None)),
        Category::WithinTheUnion if seller.vat_id.is_none() || buyer.vat_id.is_none() => {
            Err(Issue::new("br_ic_02", None))
        }
        Category::NotSubject if seller.vat_id.is_some() => Err(Issue::new("br_o_02", None)),
        _ => Ok(()),
    }
}

fn rate_of_a_category(rate: &Decimal, category: &Category) -> bool {
    category.has_rate(*rate)
}

/// The base is what all lines, allowances and charges with this category and rate make together.
fn br_s_08(base: &Decimal, category: &Category, rate: &Decimal, invoice: &Invoice) -> bool {
    let fits = |one: Category, other: Decimal| one == *category && other == *rate;
    let lines = invoice.lines.iter().filter(|one| fits(one.category, one.rate)).map(|one| one.net.0);
    let charges = invoice.charges.iter().filter(|one| fits(one.category, one.rate)).map(|one| one.amount.0);
    let allowances = invoice.allowances.iter().filter(|one| fits(one.category, one.rate)).map(|one| -one.amount.0);
    base.0 == lines.chain(charges).chain(allowances).sum::<i128>()
}

fn br_co_17(amount: &Decimal, base: &Decimal, rate: &Decimal) -> bool {
    *amount == base.percent(*rate).cents()
}

/// Who adds no VAT says why, and who adds some does not.
fn br_e_10(reason: &Option<String>, category: &Category) -> bool {
    reason.is_some() != matches!(category, Category::Standard | Category::ZeroRated)
}

impl Invoice {
    fn has_vat(&self, category: Category, rate: Decimal) -> bool {
        self.vat.iter().any(|vat| vat.category == category && vat.rate == rate)
    }
}

#[derive(Uxv)]
#[uxv(in = Invoice, rename_all = "camelCase")]
struct Line {
    #[uxv(min = 1, rule = no_id_twice)]
    id: String,
    #[uxv(min = 1)]
    name: String,
    quantity: Decimal,
    #[uxv(rule = br_cl_23)]
    unit: String,
    #[uxv(rule = br_27)]
    price: Decimal,
    /// The quantity that the price is for.
    #[uxv(rule = is_positive)]
    price_for: Option<Decimal>,
    #[uxv(default)]
    allowances: Vec<LineAllowance>,
    #[uxv(rule = br_dec, rule = is_the_net_of_the_line(quantity, price, price_for, allowances))]
    net: Decimal,
    category: Category,
    #[uxv(rule = rate_of_a_category(category), rule = br_s_01(category))]
    rate: Decimal,
    period: Option<LinePeriod>,
}

#[derive(Uxv)]
struct LineAllowance {
    #[uxv(rule = br_dec)]
    amount: Decimal,
    #[uxv(min = 1)]
    reason: String,
}

#[derive(Uxv)]
#[uxv(in = Invoice)]
struct LinePeriod {
    #[uxv(date)]
    start: String,
    #[uxv(date, rule = br_30(start), rule = is_in_the_period_of_the_invoice)]
    end: String,
}

fn br_30(end: &str, start: &str) -> bool {
    start <= end
}

fn is_in_the_period_of_the_invoice(end: &str, invoice: &Invoice) -> bool {
    let last = invoice.period.as_ref().and_then(|period| period.end.as_deref());
    last.is_none_or(|last| end <= last)
}

fn no_id_twice(id: &str, invoice: &Invoice, place: &Place) -> bool {
    !invoice.lines[..place.index()].iter().any(|line| line.id == id)
}

/// Some of the units of UN/ECE Recommendation 20.
fn br_cl_23(unit: &str) -> bool {
    ["C62", "DAY", "HUR", "KGM", "KMT", "LTR", "MTR", "MON", "XPP"].contains(&unit)
}

fn br_27(price: &Decimal) -> bool {
    *price >= Decimal(0)
}

fn is_positive(amount: &Decimal) -> bool {
    *amount > Decimal(0)
}

fn is_the_net_of_the_line(
    net: &Decimal,
    quantity: &Decimal,
    price: &Decimal,
    price_for: &Option<Decimal>,
    allowances: &[LineAllowance],
) -> bool {
    let whole = quantity.times(*price).0 * ONE / price_for.map_or(ONE, |one| one.0);
    let off: Decimal = allowances.iter().map(|one| one.amount).sum();
    *net == Decimal(whole - off.0).cents()
}

fn br_s_01(rate: &Decimal, category: &Category, invoice: &Invoice) -> bool {
    invoice.has_vat(*category, *rate)
}

/// Two rates of VAT, an allowance on a line and one on the whole, freight, and a part that is paid already.
const RIGHT: &str = r#"{
    "number": "2027-0001", "issued": "2027-01-02", "kind": 380, "currency": "EUR", "due": "2027-02-01",
    "period": { "start": "2026-12-01", "end": "2026-12-31" },
    "seller": {
        "name": "Ada GmbH", "vatId": "DE123456789",
        "address": { "street": "Hauptstr. 1", "city": "Bonn", "zip": "53111", "country": "DE" }
    },
    "buyer": { "name": "Kowalski", "address": { "city": "Kraków", "country": "PL" } },
    "payment": { "by": "transfer", "iban": "DE89370400440532013000" },
    "allowances": [{ "amount": "10.00", "reason": "Loyal", "category": "S", "rate": "19.00" }],
    "charges": [{ "amount": "5.00", "reason": "Freight", "category": "S", "rate": "19.00" }],
    "lines": [
        {
            "id": "1", "name": "Consulting", "quantity": "7.5", "unit": "HUR", "price": "90.00", "net": "655.00",
            "allowances": [{ "amount": "20.00", "reason": "First order" }], "category": "S", "rate": "19.00",
            "period": { "start": "2026-12-01", "end": "2026-12-15" }
        },
        {
            "id": "2", "name": "Paper", "quantity": "250", "unit": "C62", "price": "4.99", "priceFor": "100",
            "net": "12.48", "category": "S", "rate": "7.00"
        }
    ],
    "vat": [
        { "category": "S", "rate": "19.00", "base": "650.00", "amount": "123.50" },
        { "category": "S", "rate": "7.00", "base": "12.48", "amount": "0.87" }
    ],
    "totals": {
        "lines": "667.48", "allowances": "10.00", "charges": "5.00", "withoutVat": "662.48", "vat": "124.37",
        "withVat": "786.85", "paid": "100.00", "payable": "686.85"
    }
}"#;

fn said(text: &str) -> Vec<String> {
    let errors = Invoice::from_json(text).err().map(|errors| errors.0).unwrap_or_default();
    let path = |issue: &Issue| issue.to_string().split(' ').next().unwrap_or_default().to_string();
    errors.iter().map(|issue| format!("{}: {}", path(issue), issue.code)).collect()
}

#[test]
fn a_right_invoice_is_right_and_stays_the_same() {
    assert_eq!(said(RIGHT), [""; 0]);
    let invoice = Invoice::from_json(RIGHT).unwrap();
    let written = invoice.to_json();
    assert_eq!(Invoice::from_json(&written).unwrap().to_json(), written);
}

/// One thing is changed, and the answer says exactly that, at the right place.
#[test]
fn each_rule_finds_its_own_mistake_and_no_other_does() {
    let cases: &[(&str, &str, &[&str])] = &[
        (r#""number": "2027-0001", "#, "", &["number: required"]),
        (r#""issued": "2027-01-02""#, r#""issued": "2027-02-30""#, &["issued: format"]),
        (r#""kind": 380"#, r#""kind": 1"#, &["kind: br_cl_01"]),
        (r#""currency": "EUR""#, r#""currency": "Euro""#, &["currency: br_cl_04"]),
        (r#""due": "2027-02-01","#, "", &["due: br_co_25"]),
        (r#""due": "2027-02-01","#, r#""terms": "30 days","#, &[]),
        (r#""due""#, r#""vatPoint": "2027-01-02", "vatPointCode": "35", "due""#, &["vatPointCode: br_co_03"]),
        (r#"{ "start": "2026-12-01", "end": "2026-12-31" }"#, "{}", &["period: br_co_19"]),
        (
            r#""start": "2026-12-01", "end": "2026-12-31""#,
            r#""start": "2027-01-01", "end": "2026-12-31""#,
            &["period.end: br_29"],
        ),
        (r#""end": "2026-12-15""#, r#""end": "2026-11-15""#, &["lines[0].period.end: br_30"]),
        (r#""end": "2026-12-15""#, r#""end": "2027-01-15""#, &["lines[0].period.end: is_in_the_period_of_the_invoice"]),
        (r#""vatId": "DE123456789""#, r#""vatId": "123456789""#, &["seller.vatId: br_co_09"]),
        (r#", "vatId": "DE123456789""#, r#", "taxId": "12/345""#, &["seller: br_co_26"]),
        (
            r#", "vatId": "DE123456789""#,
            r#", "register": "HRB 1""#,
            &["vat[0].category: br_s_02", "vat[1].category: br_s_02"],
        ),
        (r#""country": "PL""#, r#""country": "Poland""#, &["buyer.address.country: br_cl_14"]),
        ("DE89370400440532013000", "DE89370400440532013001", &["payment.iban: is_iban"]),
        (r#""by": "transfer", "iban": "DE89370400440532013000""#, r#""by": "transfer""#, &["payment.iban: required"]),
        (
            r#""by": "transfer", "iban": "DE89370400440532013000""#,
            r#""by": "card", "lastDigits": "12""#,
            &["payment.lastDigits: minLength"],
        ),
        (r#""reason": "Loyal", "#, "", &["allowances[0]: br_33"]),
        (r#""price": "90.00""#, r#""price": "-90.00""#, &["lines[0].price: br_27"]),
        (r#""price": "90.00""#, r#""price": "91.00""#, &["lines[0].net: is_the_net_of_the_line"]),
        (r#""unit": "HUR""#, r#""unit": "hours""#, &["lines[0].unit: br_cl_23"]),
        (r#""id": "2""#, r#""id": "1""#, &["lines[1].id: no_id_twice"]),
        (r#""lines": "667.48""#, r#""lines": "667.485""#, &["totals.lines: br_dec"]),
        (r#""amount": "123.50""#, r#""amount": "ninety""#, &["vat[0].amount: decimal"]),
        (r#""vat": "124.37""#, r#""vat": "124.38""#, &["totals.vat: br_co_14", "totals.withVat: br_co_15"]),
        (r#""payable": "686.85""#, r#""payable": "786.85""#, &["totals.payable: br_co_16"]),
        (r#""withoutVat": "662.48""#, r#""withoutVat": "662.00""#, &["totals.withoutVat: br_co_13"]),
        (r#""amount": "0.87""#, r#""amount": "0.88""#, &["vat[1].amount: br_co_17", "totals.vat: br_co_14"]),
        (r#""due""#, r#""vatCurrency": "PLN", "due""#, &["totals.vatInVatCurrency: br_53"]),
        (
            r#""category": "S", "rate": "7.00", "base""#,
            r#""category": "E", "rate": "0.00", "base""#,
            &["vat[1].amount: br_co_17", "vat[1].reason: br_e_10", "vat[1].base: br_s_08", "lines[1].rate: br_s_01"],
        ),
    ];
    for (from, to, expected) in cases {
        assert_eq!(RIGHT.matches(from).count(), 1, "{from}");
        let mut found = said(&RIGHT.replace(from, to));
        let mut expected: Vec<String> = expected.iter().map(|one| one.to_string()).collect();
        found.sort();
        expected.sort();
        assert_eq!(found, expected, "after {from} became {to}");
    }
}

/// What an app does with an item that is not in an invoice yet.
#[test]
fn a_line_can_be_checked_before_it_is_in_an_invoice() {
    let line = r#"{ "id": "1", "name": "", "quantity": "2", "unit": "HUR", "price": "9.00", "net": "17.00",
        "category": "S", "rate": "19.00" }"#;
    let errors = Line::from_json(line).err().unwrap();
    assert_eq!(errors.to_string(), "name is empty, net is refused by the rule `is_the_net_of_the_line`");
}
