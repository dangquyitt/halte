//! Lay out usage as a bordered table for a terminal of any width.

use super::{Detail, Grouping, Usage, compact, dollars, exact};
use crate::provider::Provider;
use std::collections::BTreeMap;

/// Usage of one model within a [`Groups`] entry.
pub struct Row {
    /// Provider whose CLI recorded the usage.
    pub provider: Provider,
    /// Model name as recorded.
    pub model: String,
    /// Tokens and cost.
    pub detail: Detail,
}

/// Rows by date, the busiest model of each provider first.
pub type Groups = BTreeMap<String, Vec<Row>>;

/// Combine the usage of several providers by day, week or month.
pub fn groups<'a>(
    usages: impl IntoIterator<Item = (Provider, &'a Usage)>,
    grouping: Grouping,
) -> Groups {
    let mut groups = Groups::new();
    for (provider, usage) in usages {
        let mut rows: Vec<_> = usage.grouped(grouping).into_iter().collect();
        rows.sort_by_key(|(_, detail)| std::cmp::Reverse(detail.tokens()));
        for ((date, model), detail) in rows {
            groups.entry(date).or_default().push(Row {
                provider,
                model,
                detail,
            });
        }
    }
    groups
}

/// Order of the dates in a [`Table`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The latest date ends the table.
    OldestFirst,
    /// The latest date starts the table.
    NewestFirst,
}

/// Role of a piece of text, for choosing its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Border or separator.
    Border,
    /// Column name.
    Heading,
    /// Cell of a subtotal or total.
    Sum,
    /// Cost of a subtotal or total.
    SumCost,
    /// Any other cell.
    Cell,
}

/// One line of text in pieces.
pub type Line = Vec<(Part, String)>;

/// Bordered table. Only the body needs to scroll.
pub struct Table {
    /// Top border and column names.
    pub head: Vec<Line>,
    /// Bottom border and the total.
    pub foot: Vec<Line>,
    /// Empty body line, for filling a fixed height.
    pub blank: Line,
    body: Vec<(Line, String)>,
}

const NAMES: [&str; 9] = [
    "Date",
    "Agent",
    "Model",
    "Input",
    "Output",
    "Cache write",
    "Cache read",
    "Tokens",
    "Cost",
];
const TEXT_COLUMNS: usize = 3;
const COST: usize = 8;
const SHORT_COUNT: usize = 6;
// Columns to show, from the widest terminal to the narrowest.
const LAYOUTS: [&[usize]; 4] = [
    &[0, 1, 2, 3, 4, 5, 6, 7, 8],
    &[0, 1, 2, 3, 4, 7, 8],
    &[0, 1, 2, 7, 8],
    &[0, 2, 7, 8],
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Heading,
    Sum,
    Model,
}

struct Entry {
    kind: Kind,
    cells: [String; NAMES.len()],
}

impl Entry {
    fn new(
        kind: Kind,
        [date, agent, model]: [&str; TEXT_COLUMNS],
        detail: &Detail,
        count: fn(u64) -> String,
    ) -> Self {
        let cells = [
            date.to_owned(),
            agent.to_owned(),
            model.to_owned(),
            count(detail.input),
            count(detail.output),
            count(detail.cache_write),
            count(detail.cache_read),
            count(detail.tokens()),
            detail.cost.map_or_else(|| "unknown".to_owned(), dollars),
        ];
        Self { kind, cells }
    }
}

fn sum<'a>(rows: impl IntoIterator<Item = &'a Row>) -> Detail {
    let mut total = Detail::default();
    for row in rows {
        total.add(&row.detail);
    }
    total
}

// The first section is the heading and the last one is the total.
fn sections(groups: &Groups, order: Order, count: fn(u64) -> String) -> Vec<Vec<Entry>> {
    let mut sections: Vec<_> = groups
        .iter()
        .map(|(date, rows)| {
            let mut section = Vec::new();
            if rows.len() > 1 {
                section.push(Entry::new(Kind::Sum, [date, "all", ""], &sum(rows), count));
            }
            let mut previous = None;
            for row in rows {
                let date = if section.is_empty() { date } else { "" };
                let agent = if previous == Some(row.provider) {
                    ""
                } else {
                    row.provider.as_str()
                };
                previous = Some(row.provider);
                let model = row.model.strip_prefix("claude-").unwrap_or(&row.model);
                let names = [date, agent, model];
                section.push(Entry::new(Kind::Model, names, &row.detail, count));
            }
            section
        })
        .collect();
    if order == Order::NewestFirst {
        sections.reverse();
    }
    let heading = Entry {
        kind: Kind::Heading,
        cells: NAMES.map(str::to_owned),
    };
    sections.insert(0, vec![heading]);
    let total = sum(groups.values().flatten());
    sections.push(vec![Entry::new(
        Kind::Sum,
        ["Total", "", ""],
        &total,
        count,
    )]);
    sections
}

/// Columns of a [`Table`] and their widths.
pub struct Layout {
    columns: &'static [usize],
    widths: [usize; NAMES.len()],
    count: fn(u64) -> String,
}

impl Layout {
    /// Fit any of the groups, or a part of their rows, within `available` columns.
    ///
    /// Tables that share a layout keep the same size. Narrow layouts shorten
    /// their counts first and then leave out columns. The narrowest layout can
    /// still exceed `available`.
    pub fn fitting(tables: &[&Groups], available: usize) -> Self {
        let mut layout = Self::measure(tables, exact);
        if layout.width() > available {
            layout = Self::measure(tables, compact);
            // A smaller count can be longer, such as 999.9M next to 1.47B.
            for width in &mut layout.widths[TEXT_COLUMNS..COST] {
                *width = (*width).max(SHORT_COUNT);
            }
            for columns in LAYOUTS {
                layout.columns = columns;
                if layout.width() <= available {
                    break;
                }
            }
        }
        layout
    }

    fn measure(tables: &[&Groups], count: fn(u64) -> String) -> Self {
        let mut widths = [0; NAMES.len()];
        for groups in tables {
            for entry in sections(groups, Order::OldestFirst, count).iter().flatten() {
                for (width, cell) in widths.iter_mut().zip(&entry.cells) {
                    *width = (*width).max(cell.chars().count());
                }
            }
        }
        Self {
            columns: LAYOUTS[0],
            widths,
            count,
        }
    }

    fn width(&self) -> usize {
        let cells: usize = self.columns.iter().map(|&c| self.widths[c] + 3).sum();
        cells + 1
    }

    fn border(&self, [left, middle, right]: [&str; 3]) -> Line {
        let bars: Vec<_> = self
            .columns
            .iter()
            .map(|&column| "─".repeat(self.widths[column] + 2))
            .collect();
        let text = format!("{left}{}{right}", bars.join(middle));
        vec![(Part::Border, text)]
    }

    fn line(&self, entry: &Entry) -> Line {
        let mut line = vec![(Part::Border, "│".to_owned())];
        for &column in self.columns {
            let (cell, width) = (&entry.cells[column], self.widths[column]);
            let text = if column < TEXT_COLUMNS {
                format!(" {cell:<width$} ")
            } else {
                format!(" {cell:>width$} ")
            };
            let part = match (entry.kind, column) {
                (Kind::Heading, _) => Part::Heading,
                (Kind::Sum, COST) => Part::SumCost,
                (Kind::Sum, _) => Part::Sum,
                (Kind::Model, _) => Part::Cell,
            };
            line.push((part, text));
            line.push((Part::Border, "│".to_owned()));
        }
        line
    }
}

impl Table {
    /// Arrange the groups in a layout that fits them.
    pub fn new(groups: &Groups, order: Order, layout: &Layout) -> Self {
        let entries = sections(groups, order, layout.count);
        let separator = || layout.border(["├", "┼", "┤"]);
        let mut head = vec![layout.border(["┌", "┬", "┐"])];
        let mut body = Vec::new();
        let mut foot = vec![separator()];
        let last = entries.len() - 1;
        for (index, section) in entries.iter().enumerate() {
            let lines = section.iter().map(|entry| layout.line(entry));
            match index {
                0 => {
                    head.extend(lines);
                    head.push(separator());
                }
                _ if index == last => foot.extend(lines),
                _ => {
                    if index > 1 {
                        body.push((separator(), String::new()));
                    }
                    let width = layout.widths[0];
                    let date = format!(" {:<width$} ", section[0].cells[0]);
                    body.extend(lines.map(|line| (line, date.clone())));
                }
            }
        }
        foot.push(layout.border(["└", "┴", "┘"]));
        let empty = Entry {
            kind: Kind::Model,
            cells: Default::default(),
        };
        Self {
            head,
            foot,
            blank: layout.line(&empty),
            body,
        }
    }

    /// Number of lines between [`head`](Self::head) and [`foot`](Self::foot).
    pub fn body_len(&self) -> usize {
        self.body.len()
    }

    /// Body lines from `offset`. The first one names its date even when the
    /// line with the date lies above it.
    pub fn body(&self, offset: usize, height: usize) -> Vec<Line> {
        let mut lines: Vec<_> = self
            .body
            .iter()
            .skip(offset)
            .take(height)
            .map(|(line, _)| line.clone())
            .collect();
        if let (Some(line), Some((_, date))) = (lines.first_mut(), self.body.get(offset))
            && let Some((_, cell)) = line.get_mut(1)
        {
            cell.clone_from(date);
        }
        // A separator at either edge would double the border of the head or foot.
        let last = lines.len().saturating_sub(1);
        for index in [0, last] {
            if let Some([(Part::Border, text)]) = lines.get_mut(index).map(Vec::as_mut_slice) {
                *text = text.replace(['├', '┼', '┤'], "│").replace('─', " ");
            }
        }
        lines
    }

    /// Width of every line.
    pub fn width(&self) -> usize {
        self.head[0]
            .iter()
            .map(|(_, text)| text.chars().count())
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Groups {
        let row = |input, cost| Detail {
            input,
            output: 10,
            cache_write: 2_000,
            cache_read: 1_000_000,
            cost,
        };
        let key = |day: &str, model: &str| (day.to_owned(), model.to_owned());
        let codex = Usage {
            details: [(key("2026-12-15", "future-model"), row(1, None))].into(),
            ..Usage::default()
        };
        let claude = Usage {
            details: [
                (key("2026-12-14", "claude-opus-5-5"), row(900, Some(68.0))),
                (key("2026-12-15", "claude-haiku-5-5"), row(5, Some(0.5))),
                (key("2026-12-15", "claude-opus-5-5"), row(100, Some(5.0))),
            ]
            .into(),
            ..Usage::default()
        };
        groups(
            [(Provider::Codex, &codex), (Provider::Claude, &claude)],
            Grouping::Daily,
        )
    }

    fn table(available: usize) -> Table {
        let groups = sample();
        let layout = Layout::fitting(&[&groups], available);
        Table::new(&groups, Order::OldestFirst, &layout)
    }

    fn text(lines: &[Line]) -> String {
        lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|(_, text)| text.as_str())
                    .collect::<String>()
                    + "\n"
            })
            .collect()
    }

    fn whole(table: &Table) -> String {
        text(&table.head) + &text(&table.body(0, usize::MAX)) + &text(&table.foot)
    }

    #[test]
    fn models_are_grouped_by_date_with_subtotals() {
        let table = table(120);
        assert_eq!(
            whole(&table),
            "\
┌────────────┬────────┬──────────────┬───────┬────────┬─────────────┬────────────┬───────────┬─────────┐
│ Date       │ Agent  │ Model        │ Input │ Output │ Cache write │ Cache read │    Tokens │    Cost │
├────────────┼────────┼──────────────┼───────┼────────┼─────────────┼────────────┼───────────┼─────────┤
│ 2026-12-14 │ claude │ opus-5-5     │   900 │     10 │       2,000 │  1,000,000 │ 1,002,910 │  $68.00 │
├────────────┼────────┼──────────────┼───────┼────────┼─────────────┼────────────┼───────────┼─────────┤
│ 2026-12-15 │ all    │              │   106 │     30 │       6,000 │  3,000,000 │ 3,006,136 │   $5.50 │
│            │ codex  │ future-model │     1 │     10 │       2,000 │  1,000,000 │ 1,002,011 │ unknown │
│            │ claude │ opus-5-5     │   100 │     10 │       2,000 │  1,000,000 │ 1,002,110 │   $5.00 │
│            │        │ haiku-5-5    │     5 │     10 │       2,000 │  1,000,000 │ 1,002,015 │   $0.50 │
├────────────┼────────┼──────────────┼───────┼────────┼─────────────┼────────────┼───────────┼─────────┤
│ Total      │        │              │ 1,006 │     40 │       8,000 │  4,000,000 │ 4,009,046 │  $73.50 │
└────────────┴────────┴──────────────┴───────┴────────┴─────────────┴────────────┴───────────┴─────────┘
"
        );
    }

    #[test]
    fn narrow_tables_shorten_counts_then_drop_columns() {
        let cases = [
            ("exact", 104, "4,009,046", "Cache read"),
            ("short counts", 103, "4.0M", "Cache read"),
            ("no cache", 80, "4.0M", "Output"),
            ("totals only", 62, "4.0M", "Agent"),
            ("no agent", 53, "4.0M", "Model"),
        ];
        for (index, (name, available, total, column)) in cases.into_iter().enumerate() {
            let table = table(available);
            let text = whole(&table);
            assert!(text.contains(total), "{name}\n{text}");
            assert!(text.contains(column), "{name}\n{text}");
            assert!(table.width() <= available, "{name}\n{text}");
            if let Some((_, _, _, dropped)) = cases.get(index.wrapping_sub(1))
                && *dropped != column
            {
                assert!(!text.contains(dropped), "{name}\n{text}");
            }
        }
    }

    #[test]
    fn scrolled_bodies_start_with_their_date() {
        let groups = sample();
        let layout = Layout::fitting(&[&groups], 120);
        let table = Table::new(&groups, Order::NewestFirst, &layout);
        assert_eq!(table.body_len(), 6);
        let cases = [
            (0, "│ 2026-12-15 │ all "),
            (2, "│ 2026-12-15 │ claude │ opus-5-5 "),
            (4, "│            │        │"),
            (5, "│ 2026-12-14 │ claude "),
        ];
        for (offset, expected) in cases {
            let lines = table.body(offset, 2);
            assert!(
                text(&lines).starts_with(expected),
                "{offset}\n{}",
                text(&lines)
            );
        }
        assert!(table.body(6, 2).is_empty());
    }
}
