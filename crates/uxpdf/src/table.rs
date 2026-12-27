//! Tables: how wide the columns are, how high the rows, and where they go.

use std::rc::Rc;

use crate::layout::{Area, DECORATION, Layout, Mark, NEARLY, Spot, shown};
use crate::text::Look;
use crate::view::{Align, Column, ColumnSize, Element, Kind, Letters};
use crate::{Color, Error, TableLook};

pub(crate) struct Plan {
    widths: Vec<f64>,
    pub rows: Vec<PlannedRow>,
    /// How many rows at the beginning are there again on each page.
    heads: usize,
}

pub(crate) struct PlannedRow {
    /// The number of its element among those of the table.
    element: usize,
    pub height: f64,
    cells: Vec<Cell>,
    is_head: bool,
    /// A cell above reaches into it, so it stays on the page of the row before.
    is_tied: bool,
}

struct Cell {
    /// The number of its element in the row. `None` is the whole element of a row without cells.
    element: Option<usize>,
    column: usize,
    span: usize,
    rows: usize,
}

impl Plan {
    /// The rows that have to stand together at the beginning.
    pub fn first_block(&self) -> usize {
        let mut end = (self.heads + 1).min(self.rows.len());
        while self.rows.get(end).is_some_and(|row| row.is_tied) {
            end += 1;
        }
        end
    }

    fn width(&self, column: usize, span: usize) -> f64 {
        self.widths[column..column + span].iter().sum()
    }
}

struct Parts<'e> {
    rows: Vec<&'e Element>,
    columns: Vec<Column>,
    look: TableLook,
    cell: (f64, f64),
}

impl<'e> Parts<'e> {
    fn cells(&self, row: usize) -> Vec<&'e Element> {
        match &self.rows[row].kind {
            Kind::TableRow(cells, _) => shown(cells).collect(),
            _ => vec![self.rows[row]],
        }
    }

    /// Space inside a cell to the left and to the right. Without anything around
    /// them, texts begin and end where those outside of the table do.
    fn sides(&self, column: usize, span: usize) -> (f64, f64) {
        let is_open = matches!(self.look, TableLook::Lines | TableLook::Plain);
        let left = if is_open && column == 0 { 0.0 } else { self.cell.0 };
        let right = if is_open && column + span >= self.columns.len() { 0.0 } else { self.cell.0 };
        (left, right)
    }
}

impl Layout<'_> {
    fn parts<'e>(&self, element: &'e Element) -> Parts<'e> {
        let Kind::Table { children, columns, look, cell } = &element.kind else { unreachable!("only for tables") };
        let rows: Vec<&Element> = shown(children).collect();
        let count = rows
            .iter()
            .map(|row| match &row.kind {
                Kind::TableRow(cells, _) => shown(cells).map(|cell| cell.style.span.min(1000)).sum(),
                _ => 1,
            })
            .max()
            .unwrap_or(1)
            .max(1);
        let columns = if columns.is_empty() { vec![Column::share(1); count] } else { columns.clone() };
        let look = look.unwrap_or(self.setup.theme.table);
        Parts { rows, columns, look, cell: (cell.0.unwrap_or(7.0), cell.1.unwrap_or(5.0)) }
    }

    /// The look of the texts in a row.
    fn row_look(&self, row: &Element, table: TableLook, around: &Rc<Look>) -> Rc<Look> {
        let is_head = matches!(row.kind, Kind::TableRow(_, true));
        let color =
            (is_head && table == TableLook::Stripes && row.style.background.is_none()).then_some(Color::ON_ACCENT);
        let head = around.with(&Letters { bold: is_head.then_some(true), color, ..Letters::default() });
        let is_row = matches!(row.kind, Kind::TableRow(..));
        // Another element has its own look when it is drawn.
        Rc::new(if is_row { head.with(&row.style.letters) } else { head })
    }

    fn cell_look(&self, look: &Rc<Look>, column: &Column) -> Rc<Look> {
        Rc::new(look.with(&Letters { align: Some(column.align), ..Letters::default() }))
    }

    /// Which cell stands in which column, with those from above that reach down.
    fn grid(&mut self, parts: &Parts) -> Vec<(Vec<Cell>, bool)> {
        let count = parts.columns.len();
        let mut taken = vec![0_usize; count];
        let mut grid = Vec::new();
        for row in 0..parts.rows.len() {
            let is_tied = taken.iter().any(|rows| *rows > 0);
            let is_row = matches!(parts.rows[row].kind, Kind::TableRow(..));
            let mut cells = Vec::new();
            let mut column = 0;
            let mut next = taken.iter().map(|rows| rows.saturating_sub(1)).collect::<Vec<_>>();
            for (index, cell) in parts.cells(row).into_iter().enumerate() {
                while column < count && taken[column] > 0 {
                    column += 1;
                }
                if column >= count {
                    self.warnings.insert(format!("a row of a table has more cells than the {count} columns"));
                    break;
                }
                // Not into a column that a cell from above still fills.
                let free = taken[column..].iter().take_while(|rows| **rows == 0).count();
                let span = if is_row { cell.style.span.min(free) } else { free };
                let rows = if is_row { cell.style.row_span.min(parts.rows.len() - row) } else { 1 };
                next[column..column + span].fill(rows - 1);
                cells.push(Cell { element: is_row.then_some(index), column, span, rows });
                column += span;
            }
            taken = next;
            grid.push((cells, is_tied));
        }
        grid
    }

    /// The width of each column if nothing limits it.
    pub fn column_widths(&mut self, element: &Element, look: &Rc<Look>) -> Result<Vec<f64>, Error> {
        let parts = self.parts(element);
        let mut widths = vec![0.0_f64; parts.columns.len()];
        for (row, (cells, _)) in self.grid(&parts).into_iter().enumerate() {
            let row_look = self.row_look(parts.rows[row], parts.look, look);
            let elements = parts.cells(row);
            for cell in cells {
                if let (Some(index), 1) = (cell.element, cell.span) {
                    let (left, right) = parts.sides(cell.column, 1);
                    let look = self.cell_look(&row_look, &parts.columns[cell.column]);
                    let width = self.natural_width(elements[index], &look)? + left + right;
                    widths[cell.column] = widths[cell.column].max(width);
                }
            }
        }
        for (width, column) in widths.iter_mut().zip(&parts.columns) {
            if let ColumnSize::Points(points) = column.size {
                *width = points;
            }
        }
        Ok(widths)
    }

    pub fn plan(&mut self, element: &Element, look: &Rc<Look>, width: f64) -> Result<Rc<Plan>, Error> {
        let key = (std::ptr::from_ref(element), width.to_bits());
        if let Some(known) = self.plans.get(&key) {
            return Ok(known.clone());
        }
        let parts = self.parts(element);
        let mut widths = self.column_widths(element, look)?;
        let sum = |widths: &[f64], wanted: fn(&ColumnSize) -> bool| -> f64 {
            widths.iter().zip(&parts.columns).filter(|(_, column)| wanted(&column.size)).map(|(width, _)| width).sum()
        };
        let fixed = sum(&widths, |size| matches!(size, ColumnSize::Points(_)));
        let fit = sum(&widths, |size| matches!(size, ColumnSize::Fit));
        let shares: f64 = parts
            .columns
            .iter()
            .map(|column| if let ColumnSize::Share(share) = column.size { share } else { 0.0 })
            .sum();
        // Shared columns keep a part of the room, however long the other cells are.
        let room = (width - fixed).max(0.0);
        let most = if shares > 0.0 { room * 0.75 } else { room };
        let shrink = if fit > most && fit > 0.0 { most / fit } else { 1.0 };
        let free = (room - fit * shrink).max(0.0);
        for (width, column) in widths.iter_mut().zip(&parts.columns) {
            match column.size {
                ColumnSize::Share(share) => *width = free * share / shares,
                ColumnSize::Fit => {
                    // Without a column that shares, these fill the table.
                    *width = *width * shrink + if shares == 0.0 && fit > 0.0 { free * *width / fit } else { 0.0 };
                }
                ColumnSize::Points(_) => {}
            }
        }

        let grid = self.grid(&parts);
        let mut plan = Plan { widths, rows: Vec::new(), heads: 0 };
        let mut tall = Vec::new();
        for (row, (cells, is_tied)) in grid.into_iter().enumerate() {
            let is_row = matches!(parts.rows[row].kind, Kind::TableRow(..));
            let row_look = self.row_look(parts.rows[row], parts.look, look);
            let elements = parts.cells(row);
            let mut height: f64 = if is_row { parts.rows[row].style.min_height } else { 0.0 };
            for cell in &cells {
                let (left, right) = if is_row { parts.sides(cell.column, cell.span) } else { (0.0, 0.0) };
                let room = (plan.width(cell.column, cell.span) - left - right).max(1.0);
                let look = self.cell_look(&row_look, &parts.columns[cell.column]);
                let child = elements[cell.element.unwrap_or(0)];
                let own = self.across(child, None, &look, room)?;
                let needs = self.height(child, &look, own)? + if is_row { parts.cell.1 * 2.0 } else { 0.0 };
                if cell.rows == 1 {
                    height = height.max(needs);
                } else {
                    tall.push((row, cell.rows, needs));
                }
            }
            if is_row {
                height = parts.rows[row].style.height.unwrap_or(height);
            }
            let is_head = matches!(parts.rows[row].kind, Kind::TableRow(_, true));
            plan.rows.push(PlannedRow { element: row, height, cells, is_head, is_tied });
        }
        for (row, rows, needs) in tall {
            let there: f64 = plan.rows[row..row + rows].iter().map(|row| row.height).sum();
            plan.rows[row + rows - 1].height += (needs - there).max(0.0);
        }
        plan.heads = plan.rows.iter().take_while(|row| row.is_head).count();
        // A heading that fills the page would leave no room for the rows.
        let head: f64 = plan.rows[..plan.heads].iter().map(|row| row.height).sum();
        if head > (self.bottom(1) - self.top(1)) / 2.0 {
            plan.heads = 0;
        }
        let plan = Rc::new(plan);
        self.plans.insert(key, plan.clone());
        Ok(plan)
    }

    pub fn table(&mut self, element: &Element, look: &Rc<Look>, area: Area, mut at: Spot) -> Result<Spot, Error> {
        let parts = self.parts(element);
        let plan = self.plan(element, look, area.width)?;
        let around = self.part("Table");
        let (mut row, mut stripe) = (0, 0);
        while row < plan.rows.len() {
            let mut end = if row == 0 { plan.first_block() } else { row + 1 };
            while plan.rows.get(end).is_some_and(|row| row.is_tied) {
                end += 1;
            }
            // A line that belongs to the next row stays with it.
            while end < plan.rows.len() && parts.rows[plan.rows[end - 1].element].style.keep_with_next {
                end += 1;
            }
            let height: f64 = plan.rows[row..end].iter().map(|row| row.height).sum();
            if at.y + height > self.bottom(at.page) + NEARLY && !self.is_fresh(at) {
                at = self.next_page(at);
                if row >= plan.heads {
                    let table = std::mem::replace(&mut self.node, DECORATION);
                    for head in 0..plan.heads {
                        at = self.table_row(element, &parts, &plan, head, look, area.x, at, false)?;
                    }
                    self.node = table;
                }
            }
            for index in row..end {
                let is_striped = stripe % 2 == 1;
                stripe = if plan.rows[index].is_head { 0 } else { stripe + 1 };
                at = self.table_row(element, &parts, &plan, index, look, area.x, at, is_striped)?;
            }
            row = end;
        }
        self.node = around;
        Ok(at)
    }

    #[allow(clippy::too_many_arguments)]
    fn table_row(
        &mut self,
        table: &Element,
        parts: &Parts,
        plan: &Plan,
        index: usize,
        look: &Rc<Look>,
        x: f64,
        at: Spot,
        is_striped: bool,
    ) -> Result<Spot, Error> {
        let row = &plan.rows[index];
        let element = parts.rows[row.element];
        let is_row = matches!(element.kind, Kind::TableRow(..));
        let row_look = self.row_look(element, parts.look, look);
        let elements = parts.cells(row.element);
        let whole: f64 = plan.widths.iter().sum();
        let is_too_high = at.y + row.height > self.bottom(at.page) + NEARLY;
        let mut end = Spot { page: at.page, y: at.y + if is_too_high { 0.0 } else { row.height } };

        let fill = element.style.background.filter(|_| is_row).or(match parts.look {
            TableLook::Stripes if row.is_head => Some(Color::ACCENT),
            TableLook::Stripes if is_striped => Some(Color::SURFACE),
            _ => None,
        });
        if let Some(color) = fill.filter(|_| !is_too_high) {
            let fill = Some(self.seen(color));
            let mark = Mark::Box { x, y: at.y, width: whole, height: row.height, radius: 0.0, fill, line: None };
            self.draw(at.page, DECORATION, mark);
        }
        let around = self.part("TR");
        for cell in &row.cells {
            let child = elements[cell.element.unwrap_or(0)];
            let left = x + plan.width(0, cell.column);
            let width = plan.width(cell.column, cell.span);
            let height: f64 = plan.rows[index..index + cell.rows].iter().map(|row| row.height).sum();
            if let Some(color) = child.style.background.filter(|_| is_row && !is_too_high) {
                let fill = Some(self.seen(color));
                self.draw(
                    at.page,
                    DECORATION,
                    Mark::Box { x: left, y: at.y, width, height, radius: 0.0, fill, line: None },
                );
            }
            let before = self.part(if row.is_head { "TH" } else { "TD" });
            if self.node != DECORATION {
                let scope = if row.is_head { " /Scope /Column" } else { "" };
                self.nodes[self.node].about =
                    format!("/A << /O /Table{scope} /ColSpan {} /RowSpan {} >>", cell.span, cell.rows);
            }
            let sides = if is_row { parts.sides(cell.column, cell.span) } else { (0.0, 0.0) };
            let padding = if is_row { parts.cell.1 } else { 0.0 };
            let room = (width - sides.0 - sides.1).max(1.0);
            let column = &parts.columns[cell.column];
            let cell_look = self.cell_look(&row_look, column);
            let own = self.across(child, None, &cell_look, room)?;
            let right = match child.style.letters.align.unwrap_or(column.align) {
                Align::Center => (room - own) / 2.0,
                Align::End => room - own,
                _ => 0.0,
            };
            let free = height - padding * 2.0 - self.height(child, &cell_look, own)?;
            let down = match element.style.align.filter(|_| is_row).or(table.style.align) {
                Some(Align::Center) => free / 2.0,
                Some(Align::End) => free,
                _ => 0.0,
            };
            let down = if is_too_high { 0.0 } else { down.max(0.0) };
            let place = Spot { page: at.page, y: at.y + padding + down };
            let done = self.flow(child, &cell_look, left + sides.0 + right, own, place, 0.0)?;
            if is_too_high && (done.page, done.y + padding) > (end.page, end.y) {
                end = Spot { page: done.page, y: (done.y + padding).min(self.bottom(done.page).max(done.y)) };
            }
            if parts.look == TableLook::Grid && !is_too_high {
                let line = Some((0.75, self.seen(Color::LINE)));
                self.draw(
                    at.page,
                    DECORATION,
                    Mark::Box {
                        // Half of the line stands outside, so that two cells share one.
                        x: left - 0.375,
                        y: at.y - 0.375,
                        width: width + 0.75,
                        height: height + 0.75,
                        radius: 0.0,
                        fill: None,
                        line,
                    },
                );
            }
            self.node = before;
        }
        self.node = around;
        if parts.look == TableLook::Lines {
            // Not through a cell that goes on in the next row.
            let next = plan.rows.get(index + 1).filter(|next| next.is_tied);
            let starts: Vec<(usize, usize)> = match next {
                Some(next) => next.cells.iter().map(|cell| (cell.column, cell.span)).collect(),
                None => vec![(0, plan.widths.len())],
            };
            let (color, thick) = if row.is_head { (Color::TEXT, 1.0) } else { (Color::LINE, 0.75) };
            for (column, span) in starts {
                let (x, width) = (x + plan.width(0, column), plan.width(column, span));
                let fill = Some(self.seen(color));
                let mark = Mark::Box { x, y: end.y - thick, width, height: thick, radius: 0.0, fill, line: None };
                self.draw(end.page, DECORATION, mark);
            }
        }
        Ok(end)
    }
}
