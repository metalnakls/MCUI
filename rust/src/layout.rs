//! Positions in scaled GUI pixels. The two lists have independent focus,
//! scroll and selection, anchored to their folder/address across refreshes.
use std::time::{Duration, Instant};

pub const ROW: f32 = 38.0;
pub const NEW: u8 = 152;
pub const WORLDS: u8 = 153;
pub const ADD: u8 = 155;
pub const SERVERS: u8 = 156;
pub const UPDATE: u8 = 157;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Pane {
    #[default]
    Worlds,
    Servers,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub rows: usize,
    pub width: f32,
    pub panel: f32,
    pub top: f32,
    pub gap: f32,
    pub logo_y: f32,
    pub toolbar_y: f32,
    pub logo_width: f32,
    pub bottom: f32,
}

impl Layout {
    pub fn new(w: f32, h: f32) -> Self {
        let w = w.floor();
        let gap = if w < 446.0 { 6.0 } else { 12.0 };
        let panel = ((w - gap - 16.0) / 2.0).floor().clamp(104.0, 232.0);
        // Keep both lists and the last row usable at the GUI scale floor.
        let content = 2.0 * panel + gap;
        let logo_width = ((content - 20.0) * 0.445).floor().min(200.0);
        let half_logo = (logo_width * 22.0 / 256.0).ceil();
        let header_middle = (h * 0.095).floor().clamp(23.0, 36.0);
        let toolbar_y = header_middle - 10.0;
        let logo_y = header_middle - half_logo;
        let top = header_middle + half_logo + 40.0;
        // Two separate sets of 16 icon slots are available on the HUD atlas.
        let rows = ((h - top - 18.0) / ROW).floor().clamp(1.0, 16.0) as usize;
        let bottom = top + rows as f32 * ROW + 6.0;
        Self {
            rows,
            width: w,
            panel,
            gap,
            top,
            logo_y,
            toolbar_y,
            logo_width,
            bottom,
        }
    }

    pub fn list(self, pane: Pane) -> Rect {
        let x = ((self.width - self.panel * 2.0 - self.gap) / 2.0).floor()
            + if pane == Pane::Servers {
                self.panel + self.gap
            } else {
                0.0
            };
        Rect {
            x,
            y: self.top,
            w: self.panel,
            h: self.bottom - self.top,
        }
    }

    pub fn row(self, pane: Pane, visible: usize, total: usize) -> Rect {
        let list = self.list(pane);
        Rect {
            x: list.x + 3.0,
            y: list.y + 3.0 + visible as f32 * ROW,
            w: list.w - if total > self.rows { 13.0 } else { 6.0 },
            h: ROW - 1.0,
        }
    }

    pub fn buttons(self, update: bool) -> Vec<(u8, Rect)> {
        let mut out = Vec::with_capacity(5);
        let mut add = |id, x, y, w| out.push((id, Rect { x, y, w, h: 20.0 }));
        for (pane, more, new) in [(Pane::Worlds, WORLDS, NEW), (Pane::Servers, SERVERS, ADD)] {
            let right = self.list(pane).x + self.panel;
            add(more, right - 44.0, self.top - 25.0, 20.0);
            add(new, right - 20.0, self.top - 25.0, 20.0);
        }
        if update {
            add(
                UPDATE,
                self.logo_x() + self.logo_width + 10.0,
                self.toolbar_y,
                66.0,
            );
        }
        out
    }

    pub fn logo_x(self) -> f32 {
        ((self.width - self.logo_width) / 2.0).floor()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowAction {
    Edit,
    Delete,
}

/// These are local to the row under the pointer. Neither hitbox intersects
/// the thumbnail or the adjacent row, even at minimum GUI width.
pub fn actions(row: Rect) -> [(RowAction, Rect); 2] {
    let y = row.y + ((row.h - 20.0) / 2.0).floor();
    let x = row.x + row.w - 24.0;
    [
        (
            RowAction::Edit,
            Rect {
                x: x - 23.0,
                y,
                w: 20.0,
                h: 20.0,
            },
        ),
        (
            RowAction::Delete,
            Rect {
                x,
                y,
                w: 20.0,
                h: 20.0,
            },
        ),
    ]
}

#[derive(Default)]
pub struct List {
    pub first: usize,
    pub selected: Option<usize>,
    wheel: f32,
    pressed: Option<(usize, Instant)>,
}

impl List {
    pub fn restore(&mut self, current: Option<usize>, total: usize, rows: usize) {
        self.selected = current
            .filter(|&i| i < total)
            .or_else(|| (total > 0).then_some(0));
        self.first = self.first.min(total.saturating_sub(rows));
        self.pressed = None;
    }

    pub fn scroll(&mut self, delta: f32, total: usize, rows: usize) {
        if !delta.is_finite() {
            return;
        }
        self.wheel += delta;
        let steps = self.wheel.trunc();
        self.wheel -= steps;
        self.first = self
            .first
            .saturating_add_signed((-steps) as isize)
            .min(total.saturating_sub(rows));
        if steps != 0.0 {
            self.pressed = None;
        }
    }

    pub fn arrow(&mut self, delta: isize, total: usize, rows: usize) {
        if total == 0 {
            return;
        }
        let index = self
            .selected
            .unwrap_or(0)
            .saturating_add_signed(delta)
            .min(total - 1);
        self.selected = Some(index);
        self.first = self
            .first
            .clamp((index + 1).saturating_sub(rows), index)
            .min(total.saturating_sub(rows));
        self.pressed = None;
    }

    pub fn press(&mut self, index: usize, icon: bool, now: Instant) -> bool {
        let double = self.pressed.take().is_some_and(|(previous, at)| {
            previous == index && now.saturating_duration_since(at) < Duration::from_millis(300)
        });
        self.selected = Some(index);
        if !(double || icon) {
            self.pressed = Some((index, now));
        }
        double || icon
    }

    pub fn cancel_press(&mut self) {
        self.pressed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fits_gui_sizes_and_matches_preview() {
        for (w, h) in [
            (320., 240.),
            (345., 260.),
            (427., 295.),
            (504., 327.),
            (600., 390.),
            (1300., 800.),
        ] {
            let l = Layout::new(w, h);
            assert!(l.list(Pane::Worlds).x >= 4.);
            assert!(l.list(Pane::Servers).x + l.panel <= w - 4.);
            assert!(l.logo_y + l.logo_width * 44. / 256. + 25. <= l.top);
            assert!(l.bottom <= h - 10.0);
            let toolbar = l.buttons(true);
            assert!((l.logo_x() + l.logo_width / 2.0 - w / 2.0).abs() <= 0.5);
            assert!(toolbar[4].1.x >= l.logo_x() + l.logo_width + 10.0);
            assert!(toolbar[4].1.y + 20.0 < l.top - 25.0);
            for ready in [true, false] {
                let b = l.buttons(ready);
                for (i, (id, r)) in b.iter().enumerate() {
                    assert!(r.x >= 0. && r.y + r.h <= h && r.x + r.w <= w);
                    for (other, t) in &b[..i] {
                        assert_ne!(id, other);
                        assert!(
                            r.x >= t.x + t.w
                                || t.x >= r.x + r.w
                                || r.y >= t.y + t.h
                                || t.y >= r.y + r.h
                        );
                    }
                }
            }
        }
        let l = Layout::new(600., 390.);
        assert_eq!(
            (l.rows, l.list(Pane::Worlds).x, l.top, l.bottom),
            (7, 62., 94., 366.)
        );
    }
    #[test]
    fn separate_wheels_and_keyboard_selection() {
        let mut a = List::default();
        let mut b = List::default();
        a.restore(None, 14, 4);
        b.restore(None, 2, 4);
        for _ in 0..4 {
            a.scroll(-0.25, 14, 4);
        }
        assert_eq!((a.first, b.first), (1, 0));
        a.scroll(-99., 14, 4);
        assert_eq!(a.first, 10);
        a.arrow(1, 14, 4);
        assert_eq!((a.first, a.selected), (1, Some(1)));
        a.restore(None, 0, 4);
        assert_eq!((a.first, a.selected), (0, None));
    }
    #[test]
    fn row_actions_stay_in_the_hovered_row_and_clear_the_icon() {
        for size in [(320., 240.), (600., 390.), (1300., 800.)] {
            let layout = Layout::new(size.0, size.1);
            for pane in [Pane::Worlds, Pane::Servers] {
                let row = layout.row(pane, 0, 20);
                let [(_, edit), (_, delete)] = actions(row);
                assert!(edit.x >= row.x + 35.0 && edit.x + edit.w < delete.x);
                for (_, r) in actions(row) {
                    assert!(
                        row.contains((r.x, r.y)) && row.contains((r.x + r.w - 1., r.y + r.h - 1.))
                    );
                    assert!(!layout.row(pane, 1, 20).contains((r.x, r.y)));
                }
            }
        }
        let layout = Layout::new(600., 390.);
        let ids: Vec<_> = layout.buttons(true).iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [WORLDS, NEW, SERVERS, ADD, UPDATE]);
        assert_eq!(layout.buttons(false), layout.buttons(true)[..4]);
    }
    #[test]
    fn only_a_second_press_on_the_same_row_activates() {
        let now = Instant::now();
        let mut l = List::default();
        assert!(!l.press(0, false, now));
        assert!(!l.press(1, false, now));
        assert!(l.press(1, false, now + Duration::from_millis(180)));
        assert!(!l.press(1, false, now + Duration::from_millis(600)));
        assert!(l.press(3, true, now));
    }
}
