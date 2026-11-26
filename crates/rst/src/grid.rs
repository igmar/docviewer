//! Grid table parsing, following the docutils `GridTableParser` algorithm:
//! cells are discovered by walking from each top-left corner clockwise
//! (right, down, left, up) along the borders, so row and column spans fall
//! out naturally.

use std::collections::BTreeSet;

/// A cell rectangle in table-character coordinates (border rows/columns).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCell {
    pub top: usize,
    pub left: usize,
    pub bottom: usize,
    pub right: usize,
    /// Cell content, dedented, one entry per text line.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawTable {
    /// Row boundary line indices (sorted), including first and last border.
    pub row_bounds: Vec<usize>,
    /// Column boundary char indices (sorted), including outer borders.
    pub col_bounds: Vec<usize>,
    /// Index into `row_bounds` of the `+===+` head/body separator, if any.
    pub head_sep: Option<usize>,
    pub cells: Vec<RawCell>,
}

/// Returns true if `line` (already trimmed of trailing whitespace) looks like
/// a grid table border: `+---+` / `+===+` with at least one segment.
pub fn is_border(line: &str) -> bool {
    let t = line.trim_start();
    t.len() >= 3
        && t.starts_with('+')
        && t.ends_with('+')
        && t.chars().all(|c| matches!(c, '+' | '-' | '='))
        && t.contains(['-', '='])
}

/// Parse failure; `line` is 0-based relative to the first table line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridError {
    pub line: usize,
    pub message: String,
}

fn err<T>(line: usize, message: impl Into<String>) -> Result<T, GridError> {
    Err(GridError { line, message: message.into() })
}

pub fn parse(lines: &[&str]) -> Result<RawTable, GridError> {
    if lines.len() < 3 {
        return err(0, "table needs at least three lines");
    }
    let mut grid: Vec<Vec<char>> = lines.iter().map(|l| l.trim_end().chars().collect()).collect();
    let width = grid.iter().map(Vec::len).max().unwrap_or(0);
    for row in &mut grid {
        row.resize(width, ' ');
    }
    let height = grid.len();

    if !is_border(lines[0]) || !is_border(lines[height - 1]) {
        return err(0, "table must start and end with a border line");
    }

    // Locate the optional head/body separator and normalise it to '-'.
    let mut head_line = None;
    for (i, row) in grid.iter_mut().enumerate().skip(1).take(height - 2) {
        if row.contains(&'=') && row.iter().all(|c| matches!(c, '+' | '=' | ' ')) {
            if head_line.is_some() {
                return err(i, "multiple head/body row separators (only one allowed)");
            }
            head_line = Some(i);
            for c in row.iter_mut() {
                if *c == '=' {
                    *c = '-';
                }
            }
        }
    }
    if grid[height - 1].contains(&'=') {
        return err(height - 1, "table bottom border must use '-'");
    }

    let g = Grid { cells: &grid, width, height };
    let mut cells = Vec::new();
    // done[col] = last content row already covered in that column (-1: none).
    let mut done: Vec<isize> = vec![-1; width];
    // Process corners top-to-bottom, left-to-right, so a spanning cell
    // claims its area before corners inside it are visited.
    let mut corners: BTreeSet<(usize, usize)> = BTreeSet::from([(0, 0)]);
    while let Some((top, left)) = corners.pop_first() {
        if top >= height - 1 || left >= width - 1 || top as isize <= done[left] {
            continue;
        }
        if g.at(top, left) != '+' {
            return err(top, format!("malformed table: expected '+' at column {}", left + 1));
        }
        let Some((bottom, right)) = g.scan_cell(top, left) else {
            return err(top, format!("malformed table: cell starting at column {} is not closed", left + 1));
        };
        for d in &mut done[left..right] {
            if *d != top as isize - 1 {
                return err(top, "malformed table: overlapping cells");
            }
            *d = bottom as isize - 1;
        }
        corners.insert((top, right));
        corners.insert((bottom, left));
        cells.push(RawCell { top, left, bottom, right, lines: g.content(top, left, bottom, right) });
    }

    let area: usize = cells.iter().map(|c| (c.bottom - c.top) * (c.right - c.left)).sum();
    if area != (height - 1) * (width - 1) {
        return err(0, "malformed table: cells do not cover the whole table");
    }

    let row_bounds: BTreeSet<usize> = cells.iter().flat_map(|c| [c.top, c.bottom]).collect();
    let col_bounds: BTreeSet<usize> = cells.iter().flat_map(|c| [c.left, c.right]).collect();
    let row_bounds: Vec<usize> = row_bounds.into_iter().collect();
    let head_sep = match head_line {
        Some(l) => Some(
            row_bounds
                .iter()
                .position(|&b| b == l)
                .ok_or_else(|| GridError { line: l, message: "head/body separator does not split all columns".into() })?,
        ),
        None => None,
    };
    if let Some(h) = head_sep {
        if cells.iter().any(|c| c.top < head_line.unwrap() && c.bottom > head_line.unwrap()) {
            return err(head_line.unwrap(), "a cell spans the head/body separator");
        }
        if h == 0 {
            return err(0, "head/body separator cannot be the first line");
        }
    }
    cells.sort_by_key(|c| (c.top, c.left));
    Ok(RawTable { row_bounds, col_bounds: col_bounds.into_iter().collect(), head_sep, cells })
}

struct Grid<'a> {
    cells: &'a [Vec<char>],
    width: usize,
    height: usize,
}

impl Grid<'_> {
    fn at(&self, row: usize, col: usize) -> char {
        self.cells[row][col]
    }

    /// Walk right along the top edge; at each '+', try to close the cell.
    fn scan_cell(&self, top: usize, left: usize) -> Option<(usize, usize)> {
        for right in left + 1..self.width {
            match self.at(top, right) {
                '+' => {
                    if let Some(bottom) = self.scan_down(top, left, right) {
                        return Some((bottom, right));
                    }
                }
                '-' => {}
                _ => return None,
            }
        }
        None
    }

    fn scan_down(&self, top: usize, left: usize, right: usize) -> Option<usize> {
        for bottom in top + 1..self.height {
            match self.at(bottom, right) {
                '+' => {
                    if self.scan_left(top, left, bottom, right) {
                        return Some(bottom);
                    }
                }
                '|' => {}
                _ => return None,
            }
        }
        None
    }

    fn scan_left(&self, top: usize, left: usize, bottom: usize, right: usize) -> bool {
        for col in (left + 1..right).rev() {
            if !matches!(self.at(bottom, col), '-' | '+') {
                return false;
            }
        }
        self.at(bottom, left) == '+' && self.scan_up(top, left, bottom)
    }

    fn scan_up(&self, top: usize, left: usize, bottom: usize) -> bool {
        (top + 1..bottom).all(|row| matches!(self.at(row, left), '|' | '+'))
    }

    fn content(&self, top: usize, left: usize, bottom: usize, right: usize) -> Vec<String> {
        let mut lines: Vec<String> = (top + 1..bottom)
            .map(|r| self.cells[r][left + 1..right].iter().collect::<String>().trim_end().to_string())
            .collect();
        let indent = lines
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| l.len() - l.trim_start().len())
            .min()
            .unwrap_or(0);
        for l in &mut lines {
            if !l.is_empty() {
                *l = l.chars().skip(indent).collect();
            }
        }
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        while lines.first().is_some_and(String::is_empty) {
            lines.remove(0);
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_two_by_two() {
        let t = parse(&["+---+---+", "| a | b |", "+===+===+", "| c | d |", "+---+---+"]).unwrap();
        assert_eq!(t.cells.len(), 4);
        assert_eq!(t.head_sep, Some(1));
        assert_eq!(t.cells[0].lines, vec!["a"]);
        assert_eq!(t.cells[3].lines, vec!["d"]);
    }

    #[test]
    fn spans() {
        let t = parse(&[
            "+-----+-----+",
            "| wide      |",
            "+-----+-----+",
            "| a   | b   |",
            "+     +-----+",
            "|     | c   |",
            "+-----+-----+",
        ])
        .unwrap();
        assert_eq!(t.cells.len(), 4);
        let wide = &t.cells[0];
        assert_eq!((wide.left, wide.right), (0, 12));
        let a = t.cells.iter().find(|c| c.lines == ["a"]).unwrap();
        assert_eq!((a.top, a.bottom), (2, 6));
    }

    #[test]
    fn unclosed_cell_is_error() {
        assert!(parse(&["+---+---+", "| a   b |", "+---+---+", "| c | d", "+---+---+"]).is_err());
    }
}
