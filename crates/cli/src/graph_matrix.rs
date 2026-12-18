//! Terminal viewport for the directed graph, indexed by the current node order.

use std::fmt::Write as _;
use std::ops::Range;

use crossterm::event::KeyCode;
use igneous_core::graph::Graph;
use igneous_core::index::Document;

const PAGE_STEP: isize = 8;
const MAX_ZOOM: usize = 4;
const MAX_COLUMNS: u16 = 240;
const MAX_ROWS: u16 = 80;
const FOOTERS: [&str; 2] = [
    "x link  . none  [ ] selected",
    "hjkl/arrows move  HJKL/PgUp/PgDn x8  +/- zoom",
];

pub(crate) struct Matrix {
    source: usize,
    target: usize,
    zoom: usize,
}

impl Matrix {
    /// Start at the selected note on both axes.
    pub(crate) fn new(selected: usize) -> Self {
        Self {
            source: selected,
            target: selected,
            zoom: 1,
        }
    }

    pub(crate) fn input(&mut self, key: KeyCode, len: usize) {
        let (row_step, col_step) = match key {
            KeyCode::Left | KeyCode::Char('h') => (0, -1),
            KeyCode::Down | KeyCode::Char('j') => (1, 0),
            KeyCode::Up | KeyCode::Char('k') => (-1, 0),
            KeyCode::Right | KeyCode::Char('l') => (0, 1),
            KeyCode::Char('H') => (0, -PAGE_STEP),
            KeyCode::Char('J') | KeyCode::PageDown => (PAGE_STEP, 0),
            KeyCode::Char('K') | KeyCode::PageUp => (-PAGE_STEP, 0),
            KeyCode::Char('L') => (0, PAGE_STEP),
            KeyCode::Char('+') => {
                self.zoom = (self.zoom + 1).min(MAX_ZOOM);
                (0, 0)
            }
            KeyCode::Char('-') => {
                self.zoom = self.zoom.saturating_sub(1);
                (0, 0)
            }
            _ => return,
        };
        let last = len.saturating_sub(1);
        self.source = self
            .source
            .min(last)
            .saturating_add_signed(row_step)
            .min(last);
        self.target = self
            .target
            .min(last)
            .saturating_add_signed(col_step)
            .min(last);
    }

    /// Zero-based `(source row, target column)` in the caller's node order.
    pub(crate) fn selection(&self) -> (usize, usize) {
        (self.source, self.target)
    }

    /// Draw the visible part of the graph. The caller must sanitize every row
    /// before writing it to a terminal, including the raw endpoint paths.
    pub(crate) fn draw(
        &self,
        graph: &Graph<'_>,
        ordered_nodes: &[&Document],
        size: (u16, u16),
    ) -> Vec<String> {
        let width = usize::from(size.0.min(MAX_COLUMNS).saturating_sub(1));
        let height = usize::from(size.1.min(MAX_ROWS));
        if width == 0 || height == 0 {
            return Vec::new();
        }

        let len = ordered_nodes.len();
        let mut lines = vec![text("Matrix", &format!(" ({len} notes)"), width)];
        if height == 1 {
            return lines;
        }
        if len == 0 {
            lines.push(text("(no notes)", "", width));
            return lines;
        }

        let source = self.source.min(len - 1);
        let target = self.target.min(len - 1);
        let from = ordered_nodes[source].path.as_str();
        let to = ordered_nodes[target].path.as_str();
        let linked = if has_edge(graph, from, to) {
            "yes"
        } else {
            "no"
        };
        lines.extend(
            [("From: ", from), ("To: ", to), ("Link: ", linked)]
                .into_iter()
                .take(height - 1)
                .map(|(prefix, value)| text(prefix, value, width)),
        );

        let remaining = height - lines.len();
        let digits = len.ilog10() as usize + 1;
        let prefix_width = digits + 2;
        let inner_width = digits + self.zoom;
        let visible_cols = width.saturating_sub(prefix_width) / (inner_width + 2);
        if remaining < 2 || visible_cols == 0 {
            if remaining > 0 {
                lines.push(text("Terminal too small for cells", "", width));
            }
            return lines;
        }

        let footer_rows = FOOTERS.len().min(remaining - 2);
        let rows = visible_range(source, remaining - 1 - footer_rows, len);
        let cols = visible_range(target, visible_cols, len);

        let mut heading = " ".repeat(prefix_width);
        for col in cols.clone() {
            let (left, right) = brackets(col == target);
            let _ = write!(heading, "{left}{:>inner_width$}{right}", col + 1);
        }
        lines.push(heading);
        for row in rows {
            let marker = if row == source { '>' } else { ' ' };
            let mut line = format!("{marker}{:>digits$} ", row + 1);
            let from = ordered_nodes[row].path.as_str();
            for col in cols.clone() {
                let to = ordered_nodes[col].path.as_str();
                let cell = if has_edge(graph, from, to) { 'x' } else { '.' };
                let (left, right) = brackets(row == source && col == target);
                let _ = write!(line, "{left}{cell:>inner_width$}{right}");
            }
            lines.push(line);
        }
        lines.extend(
            FOOTERS
                .into_iter()
                .take(footer_rows)
                .map(|footer| text(footer, "", width)),
        );
        lines
    }
}

fn has_edge(graph: &Graph<'_>, from: &str, to: &str) -> bool {
    graph
        .edges
        .binary_search_by(|edge| (edge.from, edge.to).cmp(&(from, to)))
        .is_ok()
}

fn visible_range(selected: usize, capacity: usize, len: usize) -> Range<usize> {
    let count = capacity.min(len);
    let start = selected.saturating_sub(count / 2).min(len - count);
    start..start + count
}

fn brackets(selected: bool) -> (char, char) {
    if selected {
        ('[', ']')
    } else {
        (' ', ' ')
    }
}

fn text(prefix: &str, value: &str, width: usize) -> String {
    prefix.chars().chain(value.chars()).take(width).collect()
}

#[cfg(test)]
mod tests {
    use super::{Matrix, MAX_COLUMNS, MAX_ROWS};
    use crossterm::event::KeyCode;
    use igneous_core::graph::{Edge, Graph};
    use igneous_core::index::Document;

    fn note(path: impl Into<String>) -> Document {
        Document {
            path: path.into(),
            title: String::new(),
            tags: Vec::new(),
            metadata: None,
        }
    }

    fn cell(rows: &[String], row: usize, col: usize) -> &str {
        let start = 3 + 4 * col;
        rows[5 + row][start..start + 4].trim()
    }

    #[test]
    fn directed_cells_follow_supplied_order_and_include_self_links() {
        let a = note("a.md");
        let b = note("b.md");
        let c = note("c.md");
        let graph = Graph {
            nodes: vec![&a, &b, &c],
            edges: vec![
                Edge {
                    from: &a.path,
                    to: &b.path,
                },
                Edge {
                    from: &b.path,
                    to: &b.path,
                },
            ],
        };
        let order = [&b, &a, &c];
        let mut matrix = Matrix::new(1);
        matrix.input(KeyCode::Left, order.len());
        let rows = matrix.draw(&graph, &order, (80, 12));
        assert!(rows[0].starts_with("Matrix"));
        assert_eq!(&rows[1..4], ["From: a.md", "To: b.md", "Link: yes"]);
        assert_eq!(cell(&rows, 1, 0), "[ x]");
        assert_eq!(cell(&rows, 0, 1), ".");
        assert_eq!(cell(&rows, 0, 0), "x");
        assert_eq!(cell(&rows, 2, 2), ".");
        assert!(rows[8].contains("x link"));

        matrix.input(KeyCode::Char('k'), order.len());
        matrix.input(KeyCode::Char('l'), order.len());
        let rows = matrix.draw(&graph, &order, (80, 12));
        assert_eq!(&rows[1..4], ["From: b.md", "To: a.md", "Link: no"]);
        assert_eq!(cell(&rows, 0, 1), "[ .]");
    }

    #[test]
    fn selection_moves_independently_and_clamps() {
        let mut matrix = Matrix::new(2);
        assert_eq!(matrix.selection(), (2, 2));
        matrix.input(KeyCode::Down, 4);
        matrix.input(KeyCode::Char('h'), 4);
        assert_eq!(matrix.selection(), (3, 1));
        matrix.input(KeyCode::Char('j'), 4);
        matrix.input(KeyCode::Right, 4);
        assert_eq!(matrix.selection(), (3, 2));
        matrix.input(KeyCode::Char('z'), 1);
        assert_eq!(matrix.selection(), (3, 2));
        matrix.input(KeyCode::Up, 2);
        assert_eq!(matrix.selection(), (0, 1));
        matrix.input(KeyCode::Char('h'), 0);
        assert_eq!(matrix.selection(), (0, 0));
    }

    #[test]
    fn page_motion_and_zoom_keep_the_selected_sparse_cell_visible() {
        let documents: Vec<_> = (0..10_000)
            .map(|index| note(format!("{index:04}.md")))
            .collect();
        let graph = Graph {
            nodes: documents.iter().collect(),
            edges: vec![Edge {
                from: &documents[16].path,
                to: &documents[8].path,
            }],
        };
        let mut matrix = Matrix::new(0);
        matrix.input(KeyCode::PageDown, graph.nodes.len());
        matrix.input(KeyCode::Char('J'), graph.nodes.len());
        matrix.input(KeyCode::Char('L'), graph.nodes.len());
        assert_eq!(matrix.selection(), (16, 8));

        let size = (49, 10);
        let draw = |matrix: &Matrix| matrix.draw(&graph, &graph.nodes, size);
        let rows = draw(&matrix);
        assert_eq!(&rows[1..4], ["From: 0016.md", "To: 0008.md", "Link: yes"]);
        assert!(rows[5..8].iter().any(|row| row.contains("[     x]")));

        let columns = |rows: &[String]| rows[4].matches(|ch: char| ch.is_ascii_digit()).count();
        matrix.input(KeyCode::Char('+'), graph.nodes.len());
        let zoomed = draw(&matrix);
        assert!(columns(&zoomed) < columns(&rows));
        assert!(zoomed[5..8].iter().any(|row| row.contains("[      x]")));
        matrix.input(KeyCode::Char('-'), graph.nodes.len());
        assert_eq!(draw(&matrix), rows);

        let oversized = matrix.draw(&graph, &graph.nodes, (u16::MAX, u16::MAX));
        assert_eq!(oversized.len(), usize::from(MAX_ROWS));
        assert!(oversized
            .iter()
            .all(|row| row.len() < usize::from(MAX_COLUMNS)));

        matrix.input(KeyCode::PageUp, graph.nodes.len());
        matrix.input(KeyCode::Char('K'), graph.nodes.len());
        matrix.input(KeyCode::Char('H'), graph.nodes.len());
        assert_eq!(matrix.selection(), (0, 0));
    }

    #[test]
    fn empty_and_tiny_viewports_and_stale_selection_are_safe() {
        let document = note("界-long-file-name.md");
        let graph = Graph {
            nodes: vec![&document],
            edges: Vec::new(),
        };
        let matrix = Matrix::new(usize::MAX);
        for width in 0u16..24 {
            for height in 0u16..10 {
                let rows = matrix.draw(&graph, &graph.nodes, (width, height));
                assert!(rows.len() <= usize::from(height));
                assert!(rows
                    .iter()
                    .all(|row| { row.chars().count() <= usize::from(width.saturating_sub(1)) }));
            }
        }
        let rows = matrix.draw(&graph, &graph.nodes, (80, 8));
        assert_eq!(rows[1], "From: 界-long-file-name.md");
        assert_eq!(cell(&rows, 0, 0), "[ .]");
        assert_eq!(matrix.selection(), (usize::MAX, usize::MAX));

        let rows = matrix.draw(&Graph::default(), &[], (80, 10));
        assert!(rows[0].starts_with("Matrix"));
        assert_eq!(rows[1], "(no notes)");
    }
}
