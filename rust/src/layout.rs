//! The grid, keyboard focus and pointer tests use the same scaled GUI pixels.
use std::time::{Duration, Instant};
pub const PLUS: u8 = 158;
pub const MORE: u8 = 159;
pub const WORLD_TAB: u8 = 160;
pub const SERVER_TAB: u8 = 161;
pub const CANCEL: u8 = 162;
#[derive(Clone, Copy)]
pub struct Dialog {
    pub manage: bool,
    pub server: bool,
}
impl Dialog {
    pub fn action(self) -> u8 {
        match (self.manage, self.server) {
            (false, false) => NEW,
            (false, true) => ADD,
            (true, false) => WORLDS,
            (true, true) => SERVERS,
        }
    }
    pub fn panel(w: f32, h: f32) -> Rect {
        Rect {
            x: (w * 0.5).floor() - 110.,
            y: (h * 0.5).floor() - 42.,
            w: 220.,
            h: 84.,
        }
    }
    pub fn buttons(self, w: f32, h: f32) -> Vec<(u8, Rect)> {
        let p = Self::panel(w, h);
        [
            (WORLD_TAB, 8., 8.),
            (SERVER_TAB, 112., 8.),
            (CANCEL, 8., 56.),
            (self.action(), 112., 56.),
        ]
        .into_iter()
        .map(|(id, x, y)| {
            (
                id,
                Rect {
                    x: p.x + x,
                    y: p.y + y,
                    w: 100.,
                    h: 20.,
                },
            )
        })
        .collect()
    }
}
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
        let logo_height = (logo_width * 44. / 256.).ceil();
        let top = 6. + logo_height + 35.;
        let usable = (width - 32.).min(940.);
        let bottom = h.floor() - 19.; // Scroll indicator and bottom inset
        let height = bottom - top;
        let cols = (((usable + gap) / 115.).round() as usize).clamp(3, 8);
        let card = (((usable + gap) / cols as f32 - gap).min(height))
            .floor()
            .clamp(60., 128.);
        let grid_width = (card + gap) * cols as f32 - gap;
        let area = Rect {
            x: ((width - grid_width) * 0.5).floor(),
            y: bottom - card,
            w: grid_width,
            h: card,
        };
        // Center on the viewport independently of the optional update button.
        // Leave clearance for the controls on compact windows.
        let compact = (width + logo_width) * 0.5 + 68. > area.x + area.w - 48.;
        let clearance = if compact { 35. } else { 8. };
        let logo_y = ((h - logo_height) * 0.5)
            .floor()
            .min(area.y - clearance - logo_height);
        let toolbar_y = logo_y + (logo_height * 0.5).floor() - 10.;
        Self {
            cols,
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
        self.cols
    }
    pub fn max_first(self, total: usize) -> usize {
        total.saturating_sub(self.cols)
    }
    pub fn tile(self, slot: usize) -> Rect {
        let stride = self.card + self.gap;
        Rect {
            x: self.area.x + slot as f32 * stride,
            y: self.area.y,
            w: self.card,
            h: self.card,
        }
    }
    pub fn logo_x(self) -> f32 {
        ((self.width - self.logo_width) * 0.5).floor()
    }
    pub fn buttons(self, update: bool) -> Vec<(u8, Rect)> {
        let mut buttons = vec![];
        for (id, dx) in [(MORE, 44.), (PLUS, 20.)] {
            buttons.push((
                id,
                Rect {
                    x: self.area.x + self.area.w - dx,
                    y: self.area.y - 28.,
                    w: 20.,
                    h: 20.,
                },
            ));
        }
        if update {
            buttons.push((
                UPDATE,
                Rect {
                    x: self.logo_x() + self.logo_width + 8.,
                    y: self.toolbar_y,
                    w: 60.,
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
    pub first: usize,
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
        self.first = self.first.min(layout.max_first(total));
        self.align(layout, total);
    }
    pub fn align(&mut self, layout: Layout, total: usize) {
        if self.columns != layout.cols {
            if let Some(i) = self
                .selected
                .filter(|&i| i >= self.first && i < self.first + self.columns)
            {
                self.first = self.first.max((i + 1).saturating_sub(layout.cols));
            }
            self.columns = layout.cols;
            self.pressed = None;
        }
        self.first = self.first.min(layout.max_first(total));
    }
    pub fn scroll(&mut self, delta: f32, total: usize, layout: Layout) {
        if !delta.is_finite() {
            return;
        }
        self.wheel += delta;
        let steps = self.wheel.trunc();
        self.wheel -= steps;
        self.first = self
            .first
            .saturating_add_signed((-steps) as isize)
            .min(layout.max_first(total));
        if steps != 0. && total > 0 {
            self.selected = Some(
                self.selected
                    .unwrap_or(self.first)
                    .clamp(self.first, (self.first + layout.cols).min(total) - 1),
            );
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
        self.wheel = 0.;
        self.first = self
            .first
            .clamp((index + 1).saturating_sub(layout.cols), index)
            .min(layout.max_first(total));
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
            assert_eq!(l.area.y + l.card, h - 19.);
            let lh = (l.logo_width * 44. / 256.).ceil();
            assert!(l.logo_y >= 6. && l.logo_y + lh + 8. <= l.area.y);
            assert!((l.logo_x() + l.logo_width / 2. - w / 2.).abs() <= 0.5);
            let buttons = l.buttons(true);
            let update = buttons[2].1;
            assert!(update.x + update.w <= buttons[0].1.x || update.y + update.h <= buttons[0].1.y);
            if w == 512. || w == 604. || w == 1920. {
                assert!((l.logo_y + lh / 2. - h / 2.).abs() <= 0.5);
            }
            assert!(l.tile(l.capacity() - 1).x + l.card <= w - 8.);
            assert!(l.buttons(true)[2].1.x + 60. <= w);
            for i in 0..l.capacity() {
                let c = l.tile(i);
                assert_eq!(c.w, c.h);
                assert_eq!(c.y, l.area.y);
                for (_, btn) in actions(c) {
                    assert!(c.contains((btn.x, btn.y)) && c.contains((btn.x + 19., btn.y + 19.)));
                }
            }
        }
    }
    #[test]
    fn horizontal() {
        let l = Layout::new(512., 320.);
        let mut g = Grid::default();
        g.restore(None, 8, l);
        assert!(!g.press(0, Instant::now()));
        g.scroll(-50., 8, l);
        assert_eq!((g.first, g.selected), (4, Some(4)));
        assert!(!g.press(4, Instant::now()));
        g.arrow(-1, 8, l);
        assert_eq!((g.first, g.selected), (3, Some(3)));
        g.scroll(50., 8, l);
        assert_eq!(g.first, 0);
        g.align(Layout::new(320., 240.), 8);
        assert_eq!(g.first, 1);
        g.restore(None, 2, l);
        assert_eq!(g.first, 0);
    }
    #[test]
    fn dialogs() {
        let l = Layout::new(320., 240.);
        assert_eq!(l.buttons(false).len(), 2);
        for (manage, server, id) in [
            (true, true, SERVERS),
            (true, false, WORLDS),
            (false, false, NEW),
            (false, true, ADD),
        ] {
            let d = Dialog { manage, server };
            let b = d.buttons(320., 240.);
            assert_eq!(b[3].0, id);
            assert_eq!(b.len(), 4);
            for (_, r) in b {
                assert!(Dialog::panel(320., 240.).contains((r.x + r.w - 1., r.y + r.h - 1.)));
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
        assert_eq!(grid.first, 1);
        grid.arrow(l.cols as isize, 13, l);
        assert_eq!(grid.selected, Some(1 + l.cols));
        grid.arrow(20, 13, l);
        assert_eq!(grid.first, l.max_first(13));
        let t = Instant::now();
        assert!(!grid.press(1, t));
        assert!(!grid.press(2, t));
        assert!(grid.press(2, t));
        grid.restore(None, 0, l);
        assert_eq!((grid.first, grid.selected), (0, None));
    }
}
