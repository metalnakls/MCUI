//! The grid, keyboard focus and pointer tests use the same scaled GUI pixels.
use std::time::{Duration, Instant};
pub const NEW: u8 = 152;
pub const WORLDS: u8 = 153;
pub const ADD: u8 = 155;
pub const SERVERS: u8 = 156;
pub const UPDATE: u8 = 157;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub cols: usize,
    pub rows: usize,
    pub area: Rect,
    pub card: f32,
    pub gap: f32,
    pub logo_width: f32,
    pub logo_y: f32,
    pub toolbar_y: f32,
    width: f32,
}

impl Layout {
    pub fn new(w: f32, h: f32) -> Self {
        let width = w.floor();
        let gap = if width < 430. { 7. } else { 10. };
        let logo_width = (width - 164.).clamp(80., 200.);
        let logo_y = (h * 0.035).floor().clamp(5., 16.);
        let toolbar_y = logo_y + (logo_width * 22. / 256.).floor() - 10.;
        let top = logo_y + (logo_width * 44. / 256.).ceil() + 35.;
        let usable = (width - 32.).min(940.);
        let height = h.floor() - top - 11.;
        let cols = (((usable + gap) / 115.).round() as usize).clamp(3, 8);
        let rows = (((height + gap) / 111.).round() as usize).clamp(2, 32 / cols);
        let card = (((usable + gap) / cols as f32).min((height + gap) / rows as f32) - gap)
            .floor()
            .clamp(60., 128.);
        let grid_width = (card + gap) * cols as f32 - gap;
        let area = Rect {
            x: ((width - grid_width) * 0.5).floor(),
            y: top,
            w: grid_width,
            h: (card + gap) * rows as f32 - gap,
        };
        Self {
            cols,
            rows,
            area,
            card,
            gap,
            logo_width,
            logo_y,
            toolbar_y,
            width,
        }
    }
    pub fn capacity(self) -> usize {
        self.cols * self.rows
    }
    pub fn last_row(self, total: usize) -> usize {
        total.div_ceil(self.cols).saturating_sub(self.rows)
    }
    pub fn tile(self, slot: usize) -> Rect {
        let stride = self.card + self.gap;
        Rect {
            x: self.area.x + (slot % self.cols) as f32 * stride,
            y: self.area.y + (slot / self.cols) as f32 * stride,
            w: self.card,
            h: self.card,
        }
    }
    pub fn logo_x(self) -> f32 {
        ((self.width - self.logo_width) * 0.5).floor()
    }
    pub fn buttons(self, update: bool) -> Vec<(u8, Rect)> {
        let mut buttons = vec![];
        for (anchor, more, new) in [
            (self.area.x + 96., WORLDS, NEW),
            (self.area.x + self.area.w, SERVERS, ADD),
        ] {
            for (id, dx) in [(more, 44.), (new, 20.)] {
                buttons.push((
                    id,
                    Rect {
                        x: anchor - dx,
                        y: self.area.y - 28.,
                        w: 20.,
                        h: 20.,
                    },
                ));
            }
        }
        if update {
            buttons.push((
                UPDATE,
                Rect {
                    x: self.logo_x() + self.logo_width + 8.,
                    y: self.toolbar_y,
                    w: 66.,
                    h: 20.,
                },
            ));
        }
        buttons
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    Edit,
    Delete,
}

pub fn actions(card: Rect) -> [(RowAction, Rect); 2] {
    let button = |dx| Rect {
        x: card.x + card.w - dx,
        y: card.y + 6.,
        w: 20.,
        h: 20.,
    };
    [
        (RowAction::Edit, button(48.)),
        (RowAction::Delete, button(26.)),
    ]
}

#[derive(Default)]
pub struct Grid {
    pub first_row: usize,
    pub selected: Option<usize>,
    wheel: f32,
    pressed: Option<(usize, Instant)>,
    columns: usize,
}
impl Grid {
    pub fn restore(&mut self, selected: Option<usize>, total: usize, layout: Layout) {
        self.selected = selected
            .filter(|&i| i < total)
            .or_else(|| (total > 0).then_some(0));
        self.pressed = None;
        self.first_row = self.first_row.min(layout.last_row(total));
        self.align(layout, total);
    }
    pub fn align(&mut self, layout: Layout, total: usize) {
        if self.columns != layout.cols {
            self.first_row =
                (self.first_row * self.columns / layout.cols).min(layout.last_row(total));
            self.columns = layout.cols;
            self.pressed = None;
        }
        self.first_row = self.first_row.min(layout.last_row(total));
    }
    pub fn scroll(&mut self, delta: f32, total: usize, layout: Layout) {
        if !delta.is_finite() {
            return;
        }
        self.wheel += delta;
        let steps = self.wheel.trunc();
        self.wheel -= steps;
        self.first_row = self
            .first_row
            .saturating_add_signed((-steps) as isize)
            .min(layout.last_row(total));
        if steps != 0. {
            self.pressed = None;
        }
    }
    pub fn arrow(&mut self, delta: isize, total: usize, layout: Layout) {
        if total == 0 {
            return;
        }
        let index = self
            .selected
            .unwrap_or(0)
            .saturating_add_signed(delta)
            .min(total - 1);
        self.selected = Some(index);
        let row = index / layout.cols;
        self.first_row = self
            .first_row
            .clamp((row + 1).saturating_sub(layout.rows), row)
            .min(layout.last_row(total));
        self.pressed = None;
    }
    pub fn press(&mut self, index: usize, now: Instant) -> bool {
        let double = self.pressed.take().is_some_and(|(previous, t)| {
            index == previous && now.saturating_duration_since(t) < Duration::from_millis(300)
        });
        self.selected = Some(index);
        if !double {
            self.pressed = Some((index, now));
        }
        double
    }
    pub fn cancel_press(&mut self) {
        self.pressed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fits() {
        for (w, h) in [
            (320., 240.),
            (366., 246.),
            (512., 320.),
            (604., 392.),
            (920., 294.),
            (1920., 1080.),
        ] {
            let l = Layout::new(w, h);
            assert!(l.capacity() <= 32 && l.area.x >= 9. && l.area.y + l.area.h <= h - 4.);
            assert!(l.tile(l.capacity() - 1).x + l.card <= w - 8.);
            assert!(l.buttons(true)[4].1.x + 66. <= w);
            for i in 0..l.capacity() {
                let c = l.tile(i);
                assert_eq!(c.w, c.h);
                for (_, btn) in actions(c) {
                    assert!(c.contains((btn.x, btn.y)) && c.contains((btn.x + 19., btn.y + 19.)));
                }
            }
        }
    }
    #[test]
    fn navigation() {
        let l = Layout::new(512., 320.);
        let mut grid = Grid::default();
        grid.restore(None, 13, l);
        for _ in 0..4 {
            grid.scroll(-0.25, 13, l);
        }
        assert_eq!(grid.first_row, 1);
        grid.arrow(l.cols as isize, 13, l);
        assert_eq!(grid.selected, Some(l.cols));
        grid.arrow(20, 13, l);
        assert_eq!(grid.first_row, l.last_row(13));
        let t = Instant::now();
        assert!(!grid.press(1, t));
        assert!(!grid.press(2, t));
        assert!(grid.press(2, t));
        grid.restore(None, 0, l);
        assert_eq!((grid.first_row, grid.selected), (0, None));
    }
}
