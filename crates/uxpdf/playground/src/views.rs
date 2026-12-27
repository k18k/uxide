//! The elements of `uxpdf!`, built with the same methods as the macro uses.

use std::rc::Rc;

use proc_macro2::{Ident, Span as At};
use uxpdf::{
    Align, BarChart, BarCode, CheckBox, Color, Column, Columns, Contents, EachPage, Fit, Heading, Image, IntoPdfView,
    IntoSpan, Justify, LineChart, List, PageBreak, Pdf, PdfView, Place, QrCode, Row, Rule, Span, Svg, Table, TableHead,
    TableLook, TableRow, Text, TextField, Theme, View,
};

use crate::Problem;
use crate::elements::{Item, Items};
use crate::run::{Done, Program, Scope};
use crate::value::Value;

/// The value of a property, and where it stands.
struct Given<'a> {
    name: &'a Ident,
    value: Value,
    at: At,
}

impl Given<'_> {
    fn wrong<T>(&self, wanted: &str) -> Done<T> {
        Err(Problem::new(self.at, format!("`{}` takes {wanted}, and this is {}", self.name, self.value.kind())))
    }

    fn number(&self) -> Done<f64> {
        match &self.value {
            Value::Int(number) => Ok(*number as f64),
            Value::Float(number) => Ok(*number),
            _ => self.wrong("a number"),
        }
    }

    fn whole(&self) -> Done<usize> {
        match &self.value {
            Value::Int(number) => Ok((*number).max(0) as usize),
            _ => self.wrong("a whole number"),
        }
    }

    fn truth(&self) -> Done<bool> {
        if let Value::Bool(value) = self.value { Ok(value) } else { self.wrong("`true` or `false`") }
    }

    fn text(&self) -> Done<String> {
        if let Value::Text(text) = &self.value { Ok(text.to_string()) } else { self.wrong("a text") }
    }

    fn color(&self) -> Done<Color> {
        if let Value::Color(color) = self.value { Ok(color) } else { self.wrong("a color, such as `Color::ACCENT`") }
    }

    fn one_of<T: Copy>(&self, kind: &str, names: &[(&str, T)]) -> Done<T> {
        let name = match &self.value {
            Value::Name(name) => name.strip_prefix(kind).and_then(|name| name.strip_prefix("::")),
            _ => None,
        };
        let found = name.and_then(|name| names.iter().find(|(known, _)| *known == name));
        match found {
            Some((_, value)) => Ok(*value),
            None => {
                let names: Vec<String> = names.iter().map(|(name, _)| format!("`{kind}::{name}`")).collect();
                Err(Problem::new(self.at, format!("`{}` takes one of {}", self.name, names.join(", "))))
            }
        }
    }

    fn align(&self) -> Done<Align> {
        let names =
            [("Start", Align::Start), ("Center", Align::Center), ("End", Align::End), ("Stretch", Align::Stretch)];
        self.one_of("Align", &names)
    }

    fn justify(&self) -> Done<Justify> {
        let names = [
            ("Start", Justify::Start),
            ("Center", Justify::Center),
            ("End", Justify::End),
            ("SpaceBetween", Justify::SpaceBetween),
        ];
        self.one_of("Justify", &names)
    }

    fn place(&self) -> Done<Place> {
        let names = [
            ("TopLeft", Place::TopLeft),
            ("Top", Place::Top),
            ("TopRight", Place::TopRight),
            ("Left", Place::Left),
            ("Center", Place::Center),
            ("Right", Place::Right),
            ("BottomLeft", Place::BottomLeft),
            ("Bottom", Place::Bottom),
            ("BottomRight", Place::BottomRight),
        ];
        self.one_of("Place", &names)
    }

    fn look(&self) -> Done<TableLook> {
        let names = [
            ("Lines", TableLook::Lines),
            ("Stripes", TableLook::Stripes),
            ("Grid", TableLook::Grid),
            ("Plain", TableLook::Plain),
        ];
        self.one_of("TableLook", &names)
    }

    fn columns(&self) -> Done<Vec<Column>> {
        let Value::List(list) = &self.value else { return self.wrong("a list of columns") };
        let column =
            |value: &Value| if let Value::Column(column) = value { Ok(*column) } else { self.wrong("columns") };
        list.iter().map(column).collect()
    }

    /// Names with values, for a chart.
    fn pairs(&self) -> Done<Vec<(String, f64)>> {
        let Value::List(list) = &self.value else { return self.wrong("a list such as `[(\"May\", 12.0)]`") };
        let pair = |value: &Value| match value {
            Value::Tuple(parts) => match &parts[..] {
                [Value::Text(name), Value::Int(value)] => Ok((name.to_string(), *value as f64)),
                [Value::Text(name), Value::Float(value)] => Ok((name.to_string(), *value)),
                _ => self.wrong("pairs of a text and a number"),
            },
            _ => self.wrong("pairs of a text and a number"),
        };
        list.iter().map(pair).collect()
    }
}

/// The property that somebody may have meant.
fn close(name: &str, known: &[&str]) -> Option<String> {
    let far = |a: &str, b: &str| {
        let b: Vec<char> = b.chars().collect();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, letter) in a.chars().enumerate() {
            let mut corner = row[0];
            row[0] = i + 1;
            for (j, other) in b.iter().enumerate() {
                let next = (corner + usize::from(letter != *other)).min(row[j] + 1).min(row[j + 1] + 1);
                corner = std::mem::replace(&mut row[j + 1], next);
            }
        }
        row[b.len()]
    };
    let best = known.iter().min_by_key(|other| far(name, other))?;
    (far(name, best) <= 2).then(|| format!(", but `{best}`"))
}

const LETTERS: [&str; 9] =
    ["font_size", "line_height", "letter_spacing", "bold", "italic", "underline", "strikethrough", "color", "font"];
const BOXED: [&str; 37] = [
    "width",
    "height",
    "min_height",
    "max_width",
    "grow",
    "padding",
    "padding_x",
    "padding_y",
    "padding_top",
    "padding_bottom",
    "padding_left",
    "padding_right",
    "border",
    "corner_radius",
    "offset_x",
    "offset_y",
    "opacity",
    "rotate",
    "background",
    "border_color",
    "place",
    "keep_together",
    "keep_with_next",
    "clip",
    "link",
    "anchor",
    "bookmark",
    "alt",
    "span",
    "row_span",
    "gap",
    "align",
    "justify",
    "max_lines",
    "data",
    "columns",
    "look",
];

/// Sets the properties of an element: the common ones, and those after them.
macro_rules! set {
    (letters $element:expr, $props:expr, { $($name:literal => |$from:ident, $given:ident| $change:expr,)* }) => {{
        let mut element = $element;
        for given in $props {
            element = match given.name.to_string().as_str() {
                $($name => { let ($from, $given) = (element, &given); $change })*
                "font_size" => element.font_size(given.number()?),
                "line_height" => element.line_height(given.number()?),
                "letter_spacing" => element.letter_spacing(given.number()?),
                "bold" => element.bold(given.truth()?),
                "italic" => element.italic(given.truth()?),
                "underline" => element.underline(given.truth()?),
                "strikethrough" => element.strikethrough(given.truth()?),
                "color" => element.color(given.color()?),
                name => return Err(missing(&given, name, &LETTERS, &[$($name),*])),
            };
        }
        element
    }};
    (boxed $element:expr, $props:expr, { $($name:literal => |$from:ident, $given:ident| $change:expr,)* }) => {{
        let mut element = $element;
        for given in $props {
            element = match given.name.to_string().as_str() {
                $($name => { let ($from, $given) = (element, &given); $change })*
                "width" => element.width(given.number()?),
                "height" => element.height(given.number()?),
                "min_height" => element.min_height(given.number()?),
                "max_width" => element.max_width(given.number()?),
                "grow" => element.grow(given.number()?),
                "padding" => element.padding(given.number()?),
                "padding_x" => element.padding_x(given.number()?),
                "padding_y" => element.padding_y(given.number()?),
                "padding_top" => element.padding_top(given.number()?),
                "padding_bottom" => element.padding_bottom(given.number()?),
                "padding_left" => element.padding_left(given.number()?),
                "padding_right" => element.padding_right(given.number()?),
                "border" => element.border(given.number()?),
                "corner_radius" => element.corner_radius(given.number()?),
                "offset_x" => element.offset_x(given.number()?),
                "offset_y" => element.offset_y(given.number()?),
                "opacity" => element.opacity(given.number()?),
                "rotate" => element.rotate(given.number()?),
                "background" => element.background(given.color()?),
                "border_color" => element.border_color(given.color()?),
                "place" => element.place(given.place()?),
                "keep_together" => element.keep_together(given.truth()?),
                "keep_with_next" => element.keep_with_next(given.truth()?),
                "clip" => element.clip(given.truth()?),
                "link" => element.link(given.text()?),
                "anchor" => element.anchor(given.text()?),
                "bookmark" => element.bookmark(given.text()?),
                "alt" => element.alt(given.text()?),
                "span" => element.span(given.whole()?),
                "row_span" => element.row_span(given.whole()?),
                name => return Err(missing(&given, name, &BOXED, &[$($name),*])),
            };
        }
        element
    }};
    (all $element:expr, $props:expr, { $($name:literal => |$from:ident, $given:ident| $change:expr,)* }) => {
        set!(boxed $element, $props, {
            $($name => |$from, $given| $change,)*
            "font_size" => |element, given| element.font_size(given.number()?),
            "line_height" => |element, given| element.line_height(given.number()?),
            "letter_spacing" => |element, given| element.letter_spacing(given.number()?),
            "bold" => |element, given| element.bold(given.truth()?),
            "italic" => |element, given| element.italic(given.truth()?),
            "underline" => |element, given| element.underline(given.truth()?),
            "strikethrough" => |element, given| element.strikethrough(given.truth()?),
            "color" => |element, given| element.color(given.color()?),
        })
    };
    (holds $element:expr, $props:expr, $children:expr, { $($name:literal => |$from:ident, $given:ident| $change:expr,)* }) => {{
        let element = set!(all $element, $props, {
            $($name => |$from, $given| $change,)*
            "gap" => |element, given| element.gap(given.number()?),
            "align" => |element, given| element.align(given.align()?),
            "justify" => |element, given| element.justify(given.justify()?),
        });
        $children.into_iter().fold(element, |element, child| element.child(child)).into_view()
    }};
}

fn missing(given: &Given, name: &str, common: &[&str], own: &[&str]) -> Problem {
    if name == "font" {
        return Problem::new(
            given.name.span(),
            "the playground has only its own font. In a project, `font` takes any `.ttf`",
        );
    }
    let known: Vec<&str> = own.iter().chain(common).copied().collect();
    let close = close(name, &known).unwrap_or_default();
    Problem::new(given.name.span(), format!("this element has no property `{name}`{close}"))
}

impl Program {
    /// What stands in `uxpdf!`, as one view.
    pub fn elements(&self, items: &Items, scope: &mut Scope) -> Done<PdfView> {
        Ok(self.views(&items.0.iter().collect::<Vec<_>>(), scope)?.into_view())
    }

    /// Goes through `if`, `match` and `for`, and hands over what stands there in the end.
    fn each(
        &self,
        items: &[&Item],
        scope: &mut Scope,
        found: &mut dyn FnMut(&Item, &mut Scope) -> Done<()>,
    ) -> Done<()> {
        for item in items {
            match item {
                Item::Prop(name, _) => {
                    let message = "a property stands directly in an element, like `View { padding: 8 }`, and not in an `if` or a `for`";
                    return Err(Problem::new(name.span(), message));
                }
                Item::If { condition, then, otherwise } => {
                    let mut inner = scope.clone();
                    if self.holds(condition, &mut inner)? {
                        self.each(&then.0.iter().collect::<Vec<_>>(), &mut inner, found)?;
                    } else if let Some(otherwise) = otherwise {
                        self.each(&otherwise.0.iter().collect::<Vec<_>>(), scope, found)?;
                    }
                }
                Item::Match { value, arms } => {
                    let value = self.plain(value, scope)?;
                    for (pattern, guard, body) in arms {
                        let mut inner = scope.clone();
                        if !self.fits(pattern, &value, &mut inner)? {
                            continue;
                        }
                        if let Some(guard) = guard
                            && !self.condition(guard, &mut inner)?
                        {
                            continue;
                        }
                        self.each(&body.0.iter().collect::<Vec<_>>(), &mut inner, found)?;
                        break;
                    }
                }
                Item::For { pattern, list, body } => {
                    for value in self.items(list, scope)?.iter() {
                        let mut inner = scope.clone();
                        self.bind(pattern, value.clone(), &mut inner)?;
                        self.each(&body.0.iter().collect::<Vec<_>>(), &mut inner, found)?;
                    }
                }
                other => found(other, scope)?,
            }
        }
        Ok(())
    }

    fn views(&self, items: &[&Item], scope: &mut Scope) -> Done<Vec<PdfView>> {
        let mut views = Vec::new();
        self.each(items, scope, &mut |item, scope| {
            views.push(match item {
                Item::Text(text) => self.format(&text.value(), text.span(), &[], scope)?.into_view(),
                Item::Element { name, numbers, items } => self.element(name, numbers, items, scope)?,
                Item::Block(block) => {
                    let value = self.block_value(block, scope)?;
                    self.view(value, syn::spanned::Spanned::span(block))?
                }
                _ => return Ok(()),
            });
            Ok(())
        })?;
        Ok(views)
    }

    fn spans(&self, items: &[&Item], scope: &mut Scope) -> Done<Vec<Span>> {
        let mut spans = Vec::new();
        self.each(items, scope, &mut |item, scope| {
            spans.push(match item {
                Item::Text(text) => self.format(&text.value(), text.span(), &[], scope)?.into_span(),
                Item::Block(block) => {
                    let at = syn::spanned::Spanned::span(block);
                    match self.block_value(block, scope)? {
                        Value::Text(text) => (*text).into_span(),
                        other => {
                            return Err(Problem::new(
                                at,
                                format!("{} cannot stand in a text: write `\"{{value}}\"`", other.kind()),
                            ));
                        }
                    }
                }
                Item::Element { name, items, .. } if name == "Span" => {
                    let (props, rest) = self.props(items, scope)?;
                    let span = set!(letters Span::new(), props, {
                        "link" => |span, given| span.link(given.text()?),
                        "superscript" => |span, given| span.superscript(given.truth()?),
                        "subscript" => |span, given| span.subscript(given.truth()?),
                    });
                    self.spans(&rest, scope)?.into_iter().fold(span, Span::child)
                }
                Item::Element { name, .. } => {
                    let message =
                        "a text holds texts and `Span`s only: put elements beside it, into a `View` or a `Row`";
                    return Err(Problem::new(name.span(), message));
                }
                _ => return Ok(()),
            });
            Ok(())
        })?;
        Ok(spans)
    }

    fn props<'a>(&self, items: &'a Items, scope: &mut Scope) -> Done<(Vec<Given<'a>>, Vec<&'a Item>)> {
        let (mut props, mut rest) = (Vec::new(), Vec::new());
        for item in &items.0 {
            match item {
                Item::Prop(name, value) => {
                    let at = syn::spanned::Spanned::span(value);
                    props.push(Given { name, value: self.plain(value, scope)?, at });
                }
                other => rest.push(other),
            }
        }
        Ok((props, rest))
    }

    fn element(&self, name: &Ident, numbers: &[syn::Pat], items: &Rc<Items>, scope: &mut Scope) -> Done<PdfView> {
        let (props, rest) = self.props(items, scope)?;
        let kind = name.to_string();
        let is_leaf = matches!(
            kind.as_str(),
            "Image"
                | "Svg"
                | "QrCode"
                | "BarCode"
                | "BarChart"
                | "LineChart"
                | "Rule"
                | "PageBreak"
                | "Contents"
                | "TextField"
                | "CheckBox"
        );
        if is_leaf && !rest.is_empty() {
            return Err(Problem::new(name.span(), format!("nothing can stand in `{kind}`: put it beside it")));
        }
        // What is nested comes first, and `build` is not on the way there: it needs a
        // lot of room, which would add up with every level.
        match kind.as_str() {
            "BarChart" | "LineChart" => self.chart(&kind, props),
            "EachPage" => self.each_page(numbers, items, props, scope),
            "Span" => {
                let message = "a `Span` stands in a `Text`: `Text { \"a \" Span { bold: true, \"b\" } }`";
                Err(Problem::new(name.span(), message))
            }
            "Text" | "Heading" => {
                let spans = self.spans(&rest, scope)?;
                build(&kind, props, Vec::new(), spans)
            }
            "View" | "Row" | "Columns" | "List" | "Table" | "TableHead" | "TableRow" => {
                let views = self.views(&rest, scope)?;
                build(&kind, props, views, Vec::new())
            }
            _ if is_leaf => build(&kind, props, Vec::new(), Vec::new()),
            _ => self.component(name, props, &rest, scope),
        }
    }

    fn chart(&self, kind: &str, props: Vec<Given>) -> Done<PdfView> {
        macro_rules! chart {
            ($chart:expr) => {{
                let mut chart = $chart;
                for given in props {
                    chart = match given.name.to_string().as_str() {
                        "data" => chart.data(given.pairs()?),
                        "height" => chart.height(given.number()?),
                        "color" => chart.color(given.color()?),
                        "alt" => chart.alt(given.text()?),
                        "show" => {
                            let (program, function, at) = (self.me.clone(), given.value.clone(), given.at);
                            chart.show(move |value| {
                                let Some(program) = program.upgrade() else { return String::new() };
                                match program.apply(&function, vec![Value::Float(value)], at) {
                                    Ok(Value::Text(text)) => text.to_string(),
                                    Ok(other) => {
                                        let message = format!("`show` gives a text, and this is {}", other.kind());
                                        *program.late.borrow_mut() = Some(Problem::new(at, message));
                                        String::new()
                                    }
                                    Err(problem) => {
                                        *program.late.borrow_mut() = Some(problem);
                                        String::new()
                                    }
                                }
                            })
                        }
                        name => return Err(missing(&given, name, &[], &["data", "height", "color", "alt", "show"])),
                    };
                }
                chart.into_view()
            }};
        }
        Ok(if kind == "BarChart" { chart!(BarChart::new()) } else { chart!(LineChart::new()) })
    }

    fn each_page(&self, numbers: &[syn::Pat], items: &Rc<Items>, props: Vec<Given>, scope: &Scope) -> Done<PdfView> {
        let (program, items, scope, numbers) = (self.me.clone(), items.clone(), scope.clone(), numbers.to_vec());
        let mut each = EachPage::new(move |page, total| {
            let Some(program) = program.upgrade() else { return ().into_view() };
            let mut scope = scope.clone();
            let made = (|| {
                for (pattern, number) in numbers.iter().zip([page, total]) {
                    program.bind(pattern, Value::Int(number as i64), &mut scope)?;
                }
                let rest: Vec<&Item> = items.0.iter().filter(|item| !matches!(item, Item::Prop(..))).collect();
                program.views(&rest, &mut scope)
            })();
            match made {
                Ok(views) => views.into_view(),
                Err(problem) => {
                    *program.late.borrow_mut() = Some(problem);
                    ().into_view()
                }
            }
        });
        for given in props {
            each = match given.name.to_string().as_str() {
                "inset" => each.inset(given.number()?),
                "front" => each.front(given.truth()?),
                name => return Err(missing(&given, name, &[], &["inset", "front"])),
            };
        }
        Ok(each.into_view())
    }

    fn component(&self, name: &Ident, mut props: Vec<Given>, rest: &[&Item], scope: &mut Scope) -> Done<PdfView> {
        let kind = name.to_string();
        let Some(function) = self.function(&kind) else {
            let known = [
                "View",
                "Row",
                "Text",
                "Heading",
                "List",
                "Table",
                "TableHead",
                "TableRow",
                "Image",
                "Svg",
                "Rule",
                "Columns",
                "QrCode",
                "BarCode",
                "BarChart",
                "LineChart",
                "PageBreak",
                "Contents",
                "EachPage",
                "TextField",
                "CheckBox",
            ];
            let close = close(&kind, &known).unwrap_or_default();
            return Err(Problem::new(name.span(), format!("there is no element `{kind}`{close}")));
        };
        if !self.components.contains(&kind) {
            return Err(Problem::new(name.span(), format!("`{kind}` is a function: write `#[component]` before it")));
        }
        let mut arguments = Vec::new();
        for input in &function.sig.inputs {
            let syn::FnArg::Typed(input) = input else { continue };
            let syn::Pat::Ident(pattern) = &*input.pat else { continue };
            let wanted = pattern.ident.to_string();
            if let Some(place) = props.iter().position(|given| *given.name == wanted) {
                arguments.push(props.remove(place).value);
            } else if wanted == "children" && !rest.is_empty() {
                arguments.push(Value::view(self.views(rest, scope)?.into_view()));
            } else {
                return Err(Problem::new(name.span(), format!("`{kind}` needs `{wanted}`")));
            }
        }
        if let Some(given) = props.first() {
            return Err(Problem::new(given.name.span(), format!("`{kind}` has no property `{}`", given.name)));
        }
        let value = self.run(&function, arguments, name.span())?;
        self.view(value, name.span())
    }
}

/// Makes an element with its properties and what is in it.
#[inline(never)]
fn build(kind: &str, props: Vec<Given>, views: Vec<PdfView>, spans: Vec<Span>) -> Done<PdfView> {
    Ok(match kind {
            "View" => set!(holds View::new(), props, views, {}),
            "Row" => set!(holds Row::new(), props, views, { "wrap" => |row, given| row.wrap(given.truth()?), }),
            "Columns" => set!(holds Columns::new(), props, views, { "count" => |columns, given| columns.count(given.whole()?), }),
            "List" => set!(holds List::new(), props, views, {
                "numbered" => |list, given| list.numbered(given.truth()?),
                "start" => |list, given| list.start(given.whole()?),
                "marker" => |list, given| list.marker(given.text()?),
            }),
            "Table" => set!(holds Table::new(), props, views, {
                "columns" => |table, given| table.columns(given.columns()?),
                "look" => |table, given| table.look(given.look()?),
                "cell_padding_x" => |table, given| table.cell_padding_x(given.number()?),
                "cell_padding_y" => |table, given| table.cell_padding_y(given.number()?),
            }),
            "TableHead" => set!(holds TableHead::new(), props, views, {}),
            "TableRow" => set!(holds TableRow::new(), props, views, {}),
            "Text" => {
                let text = set!(all Text::new(), props, {
                    "align" => |text, given| text.align(given.align()?),
                    "max_lines" => |text, given| text.max_lines(given.whole()?),
                });
                spans.into_iter().fold(text, Text::child).into_view()
            }
            "Heading" => {
                let heading = set!(all Heading::new(), props, {
                    "align" => |heading, given| heading.align(given.align()?),
                    "max_lines" => |heading, given| heading.max_lines(given.whole()?),
                    "level" => |heading, given| heading.level(given.whole()?.min(6) as u8),
                });
                spans.into_iter().fold(heading, Heading::child).into_view()
            }
            "Image" => set!(boxed Image::new(), props, {
                "data" => |image, given| match &given.value {
                    Value::Bytes(data) => image.data(*data),
                    _ => return given.wrong("the contents of a file: `include_bytes!(\"photo.jpg\")`"),
                },
                "fit" => |image, given| image.fit(given.one_of("Fit", &[("Contain", Fit::Contain), ("Cover", Fit::Cover), ("Fill", Fit::Fill)])?),
            })
            .into_view(),
            "Svg" => set!(all Svg::new(), props, { "data" => |svg, given| svg.data(given.text()?), }).into_view(),
            "QrCode" => set!(all QrCode::new(), props, { "data" => |code, given| code.data(given.text()?), }).into_view(),
            "BarCode" => set!(all BarCode::new(), props, { "data" => |code, given| code.data(given.text()?), }).into_view(),
            "Rule" => set!(boxed Rule::new(), props, {}).into_view(),
            "PageBreak" => PageBreak::new().into_view(),
            "Contents" => set!(all Contents::new(), props, { "level" => |contents, given| contents.level(given.whole()?.min(6) as u8), }).into_view(),
            "TextField" => set!(all TextField::new(), props, {
                "name" => |field, given| field.name(given.text()?),
                "value" => |field, given| field.value(given.text()?),
                "multiline" => |field, given| field.multiline(given.truth()?),
            })
            .into_view(),
            "CheckBox" => set!(all CheckBox::new(), props, {
                "name" => |field, given| field.name(given.text()?),
                "checked" => |field, given| field.checked(given.truth()?),
            })
            .into_view(),
            _ => ().into_view(),
        })
}

pub fn option(pdf: Pdf, name: &Ident, value: Value) -> Done<Pdf> {
    let given = Given { name, value, at: name.span() };
    Ok(match name.to_string().as_str() {
        "size" => match given.value {
            Value::PageSize(size) => pdf.size(size),
            _ => return given.wrong("a `PageSize`"),
        },
        "theme" => match &given.value {
            Value::Theme(theme) => pdf.theme((**theme).clone()),
            _ => return given.wrong("a `Theme`"),
        },
        "landscape" => pdf.landscape(given.truth()?),
        "margin" => pdf.margin(given.number()?),
        "margin_x" => pdf.margin_x(given.number()?),
        "margin_y" => pdf.margin_y(given.number()?),
        "margin_top" => pdf.margin_top(given.number()?),
        "margin_bottom" => pdf.margin_bottom(given.number()?),
        "margin_left" => pdf.margin_left(given.number()?),
        "margin_right" => pdf.margin_right(given.number()?),
        "font_size" => pdf.font_size(given.number()?),
        "color" => pdf.color(given.color()?),
        "title" => pdf.title(given.text()?),
        "author" => pdf.author(given.text()?),
        "subject" => pdf.subject(given.text()?),
        "keywords" => pdf.keywords(given.text()?),
        "language" => pdf.language(given.text()?),
        "password" => pdf.password(given.text()?),
        "owner_password" => pdf.owner_password(given.text()?),
        "forbid_printing" => pdf.forbid_printing(given.truth()?),
        "forbid_copying" => pdf.forbid_copying(given.truth()?),
        "forbid_changing" => pdf.forbid_changing(given.truth()?),
        "tagged" => pdf.tagged(given.truth()?),
        "archive" => pdf.archive(given.truth()?),
        "accessible" => pdf.accessible(given.truth()?),
        other => {
            return Err(Problem::new(name.span(), format!("a document has no option `{other}` in the playground")));
        }
    })
}

pub fn theme(theme: Theme, name: &Ident, value: Value) -> Done<Theme> {
    let given = Given { name, value, at: name.span() };
    Ok(match name.to_string().as_str() {
        "text" => theme.text(given.color()?),
        "muted" => theme.muted(given.color()?),
        "accent" => theme.accent(given.color()?),
        "on_accent" => theme.on_accent(given.color()?),
        "line" => theme.line(given.color()?),
        "surface" => theme.surface(given.color()?),
        "heading_color" => theme.heading_color(given.color()?),
        "font_size" => theme.font_size(given.number()?),
        "line_height" => theme.line_height(given.number()?),
        "table" => theme.table(given.look()?),
        "heading_sizes" => match &given.value {
            Value::List(list) => match list[..] {
                [Value::Float(one), Value::Float(two), Value::Float(three)] => theme.heading_sizes([one, two, three]),
                _ => return given.wrong("three numbers with decimals"),
            },
            _ => return given.wrong("three numbers with decimals"),
        },
        other => return Err(Problem::new(name.span(), format!("a theme has no `{other}` in the playground"))),
    })
}
