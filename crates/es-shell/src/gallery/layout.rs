use super::model::{self, ART_PAD, GRID_PADDING, GRID_SPACING_X, GRID_SPACING_Y, Item, ViewMode};
use chrono::TimeZone;
use gpui::{Bounds, Pixels, Point, Size, point, px, size};
use std::ops::Range;
use std::rc::Rc;
use time::{Date, OffsetDateTime, UtcOffset};

pub const HEADER_HEIGHT: f32 = 34.;
pub const LIST_ROW: f32 = 30.;
pub const LIST_PADDING: f32 = 8.;
/// The date, size, dimensions and kind columns at the right of a list row, gaps included.
pub const LIST_META: f32 = 420.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Today,
    Yesterday,
    PastWeek,
    Month(i32, time::Month),
}

pub fn local(t: OffsetDateTime) -> OffsetDateTime {
    let offset = chrono::Local
        .timestamp_opt(t.unix_timestamp(), 0)
        .single()
        .and_then(|d| UtcOffset::from_whole_seconds(d.offset().local_minus_utc()).ok())
        .unwrap_or(UtcOffset::UTC);
    t.to_offset(offset)
}

fn group_of(day: Date, today: Date) -> Group {
    match (today - day).whole_days() {
        ..=0 => Group::Today,
        1 => Group::Yesterday,
        2..=7 => Group::PastWeek,
        _ => Group::Month(day.year(), day.month()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Header(Group),
    Items(Range<usize>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spec {
    pub view: ViewMode,
    pub size: u32,
    pub width: f32,
    /// Today's date when the items are grouped by day.
    pub today: Option<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

/// Where every row and item sits, in the scrolled content's own coordinates.
pub struct Layout {
    pub spec: Spec,
    pub rows: Vec<Row>,
    pub columns: usize,
    pub sizes: Rc<Vec<Size<Pixels>>>,
    tops: Vec<f32>,
    len: usize,
    height: f32,
}

impl Layout {
    pub fn new(items: &[Item], spec: Spec) -> Self {
        let (columns, row_height, padding) = match spec.view {
            ViewMode::Icons => (
                model::columns_for(spec.width, spec.size),
                model::row_height(spec.size),
                GRID_PADDING,
            ),
            ViewMode::List => (1, LIST_ROW, 0.),
        };
        let mut rows = Vec::new();
        let mut start = 0;
        while start < items.len() {
            let mut end = items.len();
            if let Some(today) = spec.today {
                let group = |i: &Item| group_of(local(i.created_at).date(), today);
                let first = group(&items[start]);
                end = items[start..]
                    .iter()
                    .position(|i| group(i) != first)
                    .map_or(end, |n| start + n);
                rows.push(Row::Header(first));
            }
            rows.extend(
                (start..end)
                    .step_by(columns)
                    .map(|at| Row::Items(at..(at + columns).min(end))),
            );
            start = end;
        }
        let height_of = |row: &Row| match row {
            Row::Header(_) => HEADER_HEIGHT,
            Row::Items(_) => row_height,
        };
        let mut top = padding;
        let tops = rows
            .iter()
            .map(|row| {
                let at = top;
                top += height_of(row);
                at
            })
            .collect();
        let sizes = rows
            .iter()
            .map(|row| size(px(0.), px(height_of(row))))
            .collect();
        Self {
            spec,
            rows,
            columns,
            sizes: Rc::new(sizes),
            tops,
            len: items.len(),
            height: top + padding,
        }
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    /// The row holding item `index`.
    pub fn row_of(&self, index: usize) -> Option<usize> {
        if index >= self.len {
            return None;
        }
        let row = self
            .rows
            .iter()
            .position(|r| matches!(r, Row::Items(items) if items.contains(&index)))?;
        Some(row)
    }

    /// The items in a range of rows.
    pub fn items_in(&self, rows: Range<usize>) -> Range<usize> {
        let mut items = self.rows[rows.start.min(self.rows.len())..rows.end.min(self.rows.len())]
            .iter()
            .filter_map(|r| match r {
                Row::Items(items) => Some(items.clone()),
                Row::Header(_) => None,
            });
        let Some(first) = items.next() else {
            return 0..0;
        };
        first.start..items.next_back().map_or(first.end, |last| last.end)
    }

    /// The width of one icon-view cell.
    pub fn cell_width(&self) -> f32 {
        let inner = self.spec.width - 2. * GRID_PADDING;
        let gaps = (self.columns - 1) as f32 * GRID_SPACING_X;
        (inner - gaps) / self.columns as f32
    }

    fn cell(&self, row: usize, column: usize) -> Bounds<Pixels> {
        let top = px(self.tops[row]);
        match self.spec.view {
            ViewMode::Icons => {
                let width = self.cell_width();
                let left = GRID_PADDING + column as f32 * (width + GRID_SPACING_X);
                let height = model::row_height(self.spec.size) - GRID_SPACING_Y;
                Bounds::new(point(px(left), top), size(px(width), px(height)))
            }
            ViewMode::List => Bounds::new(
                point(px(LIST_PADDING), top),
                size(px(self.spec.width - 2. * LIST_PADDING), px(LIST_ROW)),
            ),
        }
    }

    /// What a drag box has to touch to pick the item: the preview and name, not the empty sides of a cell.
    fn body(&self, row: usize, column: usize) -> Bounds<Pixels> {
        let cell = self.cell(row, column);
        if self.spec.view == ViewMode::List {
            return cell;
        }
        let width = px(self.spec.size as f32 + 2. * ART_PAD).min(cell.size.width);
        let left = cell.origin.x + (cell.size.width - width) / 2.;
        Bounds::new(point(left, cell.origin.y), size(width, cell.size.height))
    }

    fn found(
        &self,
        at: Point<Pixels>,
        area: impl Fn(&Self, usize, usize) -> Bounds<Pixels>,
    ) -> Option<usize> {
        let row = self
            .tops
            .partition_point(|top| px(*top) <= at.y)
            .checked_sub(1)?;
        let Row::Items(items) = &self.rows[row] else {
            return None;
        };
        (0..items.len())
            .find(|column| area(self, row, *column).contains(&at))
            .map(|column| items.start + column)
    }

    pub fn item_at(&self, at: Point<Pixels>) -> Option<usize> {
        self.found(at, Self::cell)
    }

    /// The item whose picture (or name, in the list) is under `at`: dragging from there drags the file out.
    pub fn handle_at(&self, at: Point<Pixels>) -> Option<usize> {
        self.found(at, |this, row, column| {
            let mut body = this.body(row, column);
            match this.spec.view {
                ViewMode::Icons => body.size.height = body.size.width,
                ViewMode::List => body.size.width -= px(LIST_META).min(body.size.width / 2.),
            }
            body
        })
    }

    pub fn within(&self, area: Bounds<Pixels>) -> Vec<usize> {
        let first = self
            .tops
            .partition_point(|top| px(*top) <= area.top())
            .saturating_sub(1);
        let mut hit = Vec::new();
        for row in first..self.rows.len() {
            if px(self.tops[row]) > area.bottom() {
                break;
            }
            if let Row::Items(items) = &self.rows[row] {
                hit.extend(
                    items
                        .clone()
                        .enumerate()
                        .filter(|(column, _)| self.body(row, *column).intersects(&area))
                        .map(|(_, index)| index),
                );
            }
        }
        hit
    }

    /// The item a key press lands on; `page` is the visible height.
    pub fn step(&self, at: usize, step: Step, page: f32) -> usize {
        let last = self.len.saturating_sub(1);
        let at = at.min(last);
        match step {
            Step::Left => at.saturating_sub(1),
            Step::Right => (at + 1).min(last),
            Step::First => 0,
            Step::Last => last,
            Step::Up | Step::Down | Step::PageUp | Step::PageDown => {
                let Some(row) = self.row_of(at) else {
                    return at;
                };
                let Row::Items(here) = &self.rows[row] else {
                    return at;
                };
                let rows = match step {
                    Step::PageUp | Step::PageDown => {
                        let height = self.sizes[row].height.as_f32();
                        ((page / height).floor() as usize).max(1)
                    }
                    _ => 1,
                };
                let items = |r: &Row| match r {
                    Row::Items(items) => Some(items.clone()),
                    Row::Header(_) => None,
                };
                let target = if matches!(step, Step::Up | Step::PageUp) {
                    self.rows[..row]
                        .iter()
                        .rev()
                        .filter_map(items)
                        .take(rows)
                        .last()
                } else {
                    self.rows[row + 1..]
                        .iter()
                        .filter_map(items)
                        .take(rows)
                        .last()
                };
                target.map_or(at, |to| (to.start + at - here.start).min(to.end - 1))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gallery::model::MediaKind;
    use time::Duration;
    use uuid::Uuid;

    fn item(days_ago: i64) -> Item {
        Item {
            id: Uuid::new_v4(),
            name: String::new(),
            file: Default::default(),
            created_at: noon() - Duration::days(days_ago),
            kind: MediaKind::Screenshot,
            duration_secs: None,
            bytes: 0,
            pixel_size: None,
            project: None,
            share: None,
            local: true,
        }
    }

    fn noon() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_793_793_600).unwrap()
    }

    fn layout(ages: &[i64], view: ViewMode, grouped: bool) -> Layout {
        let items: Vec<Item> = ages.iter().map(|a| item(*a)).collect();
        let spec = Spec {
            view,
            size: 64,
            width: 48. + 112. * 4. + 16. * 3.,
            today: grouped.then(|| local(noon()).date()),
        };
        Layout::new(&items, spec)
    }

    #[test]
    fn down_from_a_short_last_row_stays_and_down_into_it_lands_on_the_last_item() {
        let l = layout(&[0; 6], ViewMode::Icons, false);
        assert_eq!(l.columns, 4);
        assert_eq!(l.step(1, Step::Down, 0.), 5);
        assert_eq!(l.step(3, Step::Down, 0.), 5);
        assert_eq!(l.step(5, Step::Down, 0.), 5);
        assert_eq!(l.step(1, Step::Up, 0.), 1);
        assert_eq!(l.step(5, Step::Up, 0.), 1);
    }

    #[test]
    fn days_become_groups_and_the_arrows_cross_their_headers() {
        let l = layout(&[0, 0, 1, 3, 40, 40], ViewMode::Icons, true);
        let groups: Vec<Group> = l
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Header(g) => Some(*g),
                Row::Items(_) => None,
            })
            .collect();
        assert_eq!(
            groups[..3],
            [Group::Today, Group::Yesterday, Group::PastWeek]
        );
        assert!(matches!(groups[3], Group::Month(..)) && groups.len() == 4);
        assert_eq!(
            l.step(1, Step::Down, 0.),
            2,
            "a shorter group has no second column"
        );
        assert_eq!(l.step(3, Step::Down, 0.), 4);
        assert_eq!(l.step(5, Step::Up, 0.), 3);
        assert_eq!(l.items_in(0..4), 0..3);
    }

    #[test]
    fn a_drag_box_picks_what_it_touches_and_not_the_gaps() {
        let l = layout(&[0; 8], ViewMode::Icons, false);
        let all = Bounds::new(point(px(0.), px(0.)), size(px(9999.), px(9999.)));
        assert_eq!(l.within(all).len(), 8);
        let gap = Bounds::new(point(px(0.), px(0.)), size(px(20.), px(9999.)));
        assert!(l.within(gap).is_empty(), "the margin holds no item");
        let first_row = Bounds::new(point(px(0.), px(30.)), size(px(9999.), px(10.)));
        assert_eq!(l.within(first_row), [0, 1, 2, 3]);
    }

    #[test]
    fn a_point_finds_the_item_drawn_there() {
        let l = layout(&[0, 1], ViewMode::List, true);
        let at = |y: f32| l.item_at(point(px(20.), px(y)));
        assert_eq!(at(10.), None, "a date header");
        assert_eq!(at(HEADER_HEIGHT + 5.), Some(0));
        assert_eq!(at(2. * HEADER_HEIGHT + LIST_ROW + 5.), Some(1));
        assert_eq!(at(900.), None);
    }

    #[test]
    fn a_page_moves_by_the_rows_that_fit() {
        let l = layout(&[0; 100], ViewMode::List, false);
        assert_eq!(l.step(0, Step::PageDown, 10. * LIST_ROW), 10);
        assert_eq!(l.step(95, Step::PageDown, 10. * LIST_ROW), 99);
        assert_eq!(l.step(4, Step::PageUp, 10. * LIST_ROW), 0);
    }
}
