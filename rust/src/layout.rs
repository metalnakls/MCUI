//! The grid, keyboard focus and pointer tests use the same scaled GUI pixels.
use std::time::Instant;
pub const NEW_CARD: usize = 0;
pub const FIRST_ENTRY: usize = 1;
const TITLE_Y: f32 = 0.4;
const ROW_Y: f32 = 0.6;
pub const UPDATE: u8 = 157;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// Both the server icon slot and the unknown-server sprite are square.
    pub fn square_fit(self) -> Self {
        let side = self.w.min(self.h);
        Self {
            x: self.x + (self.w - side) * 0.5,
            y: self.y + (self.h - side) * 0.5,
            w: side,
            h: side,
        }
    }

    pub fn contains(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

// The title sprite occupies the first 176 rows of a 1024-wide texture.
// Balance its silhouette (512, 87) and bright letter faces (500, 69).
const LOGO_HEIGHT: f32 = 176. / 1024.;
const LOGO_CENTER_X: f32 = 506. / 1024.;
const LOGO_CENTER_Y: f32 = 78. / 1024.;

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
        let logo_width = (width - 150.).clamp(80., 272.);
        let logo_height = logo_width * LOGO_HEIGHT;
        let logo_y = h * TITLE_Y - logo_width * LOGO_CENTER_Y;
        let top = (h * ROW_Y).max(logo_y + logo_height + 8.);
        let usable = (width - 32.).min(940.);
        let bottom = h.floor() - 12.;
        let height = bottom - top;
        let cols = (((usable + gap) / 115.).round() as usize).clamp(3, 8);
        let card = (((usable + gap) / cols as f32 - gap).min(height))
            .floor()
            .clamp(60., 128.);
        // The size cap is for individual cards. Use all available columns
        // on wide displays and in short windows where height limits the size.
        let cols = (((width - 4. + gap) / (card + gap)).floor() as usize).max(1);
        let grid_width = (card + gap) * cols as f32 - gap;
        let area = Rect {
            x: ((width - grid_width) * 0.5).floor(),
            y: top,
            w: grid_width,
            h: card,
        };
        let toolbar_y = h * TITLE_Y - 10.;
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
    fn origin(self, total: usize, position: f32) -> f32 {
        let stride = self.card + self.gap;
        let span = total as f32 * stride - self.gap;
        if total <= self.cols {
            ((self.width - span) * 0.5).floor()
        } else {
            self.area.x - position * stride
        }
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
    pub fn logo_bounds(self, pixels: [u32; 2], scale: f32) -> [f32; 4] {
        let cx = pixels[0] as f32 * 0.5 / scale;
        let cy = pixels[1] as f32 * TITLE_Y / scale;
        let w = self.logo_width;
        [
            cx - w * LOGO_CENTER_X,
            cy - w * LOGO_CENTER_Y,
            w,
            w * LOGO_HEIGHT,
        ]
    }
    pub fn logo_x(self) -> f32 {
        self.width * 0.5 - self.logo_width * LOGO_CENTER_X
    }
    pub fn buttons(self, update: bool) -> Vec<(u8, Rect)> {
        let mut buttons = vec![];
        if update {
            buttons.push((
                UPDATE,
                Rect {
                    x: self.logo_x() + self.logo_width + 8.,
                    y: self.toolbar_y,
                    w: (self.width - self.logo_x() - self.logo_width - 12.).clamp(60., 120.),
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Creation {
    #[default]
    World,
    Server,
}

/// One square with two controls. Use the same staircase for pixels and clicks.
#[derive(Default)]
pub struct Split {
    pub choice: Creation,
    pub server_locked: bool,
    pub reveal: f32,
    keyboard: bool,
    last_cursor: Option<(f32, f32)>,
}

impl Split {
    pub const STEP: usize = 4;

    pub fn edge(&self, size: f32, y: f32) -> f32 {
        let step = Self::STEP as f32;
        let row = (y / step).floor() * step;
        let middle = (row + (row + step).min(size)) * 0.5;
        (size * (1. + self.reveal * 0.5) - middle).round().clamp(0., size)
    }

    pub fn at(&self, rect: Rect, (x, y): (f32, f32)) -> Creation {
        if x - rect.x < self.edge(rect.w, y - rect.y) {
            Creation::World
        } else {
            Creation::Server
        }
    }

    fn enabled(&self, side: Creation) -> bool {
        side == Creation::World || !self.server_locked
    }

    fn advance(&mut self, dt: f32, rect: Rect, cursor: (f32, f32), selected: bool) {
        if self.last_cursor.replace(cursor).is_some_and(|p| p != cursor) {
            self.keyboard = false;
        }
        let active = if self.keyboard {
            selected.then_some(self.choice)
        } else if rect.contains(cursor) {
            Some(self.at(rect, cursor))
        } else {
            None
        };
        // Stop short of the opposite corner so it stays visible and clickable.
        let target = match active.filter(|&s| self.enabled(s)) {
            Some(Creation::World) => 1.,
            Some(Creation::Server) => -1.,
            None => 0.,
        };
        let tau = if target == 0. { 0.030 } else { 0.048 };
        self.reveal = target + (self.reveal - target) * (-dt / tau).exp();
        if (self.reveal - target).abs() < 0.002 {
            self.reveal = target;
        }
    }
}

#[derive(Default)]
pub struct Grid {
    pub split: Split,
    position: f32,
    target: f32,
    pub selected: Option<usize>,
    last_frame: Option<Instant>,
    columns: usize,
}
impl Grid {
    pub fn open_home(&mut self, selected: Option<usize>, total: usize, layout: Layout) {
        let first = if total > FIRST_ENTRY {
            FIRST_ENTRY
        } else {
            NEW_CARD
        };
        self.target = first as f32;
        self.restore(selected.or(Some(first)), total, layout);
        if let Some(i) = self.selected {
            self.target = self
                .target
                .clamp((i + 1).saturating_sub(layout.cols) as f32, i as f32);
            self.position = self.target;
        }
    }

    pub fn restore(&mut self, selected: Option<usize>, total: usize, layout: Layout) {
        self.selected = selected
            .filter(|&i| i < total)
            .or_else(|| (total > 0).then_some(0));
        self.align(layout, total);
        self.position = self.target;
        self.last_frame = None;
        self.split = Split { server_locked: self.split.server_locked, ..Default::default() };
    }
    pub fn align(&mut self, layout: Layout, total: usize) {
        let end = layout.max_first(total) as f32;
        if self.columns != layout.cols {
            let first = self.target.round() as usize;
            if let Some(i) = self
                .selected
                .filter(|&i| i >= first && i < first + self.columns)
            {
                self.target = self.target.max((i + 1).saturating_sub(layout.cols) as f32);
            }
            self.columns = layout.cols;
        }
        self.target = self.target.min(end);
        self.position = self.position.min(end);
    }
    // Positions are measured in card strides, so resizing preserves the item
    // under the pointer. Only a presented frame advances hit testing.
    pub fn advance(&mut self, now: Instant, layout: Layout, total: usize, cursor: (f32, f32)) {
        let last = self.last_frame.replace(now).unwrap_or(now);
        let elapsed = now.saturating_duration_since(last).as_secs_f32();
        let remaining = self.target - self.position;
        self.position = if remaining.abs() < 0.0005 {
            self.target
        } else {
            self.target - remaining * (-elapsed / 0.046).exp()
        };
        let mut rect = layout.tile(NEW_CARD);
        rect.x = layout.origin(total, self.position);
        self.split.advance(elapsed, rect, cursor, self.selected == Some(NEW_CARD));
    }
    pub fn cards(
        &self,
        layout: Layout,
        total: usize,
    ) -> impl Iterator<Item = (usize, Rect)> + use<> {
        let stride = layout.card + layout.gap;
        let origin = layout.origin(total, self.position);
        // Include partial cards beyond the logical safe rectangle. The GPU
        // clips the outer edges at the actual framebuffer boundary.
        let bleed = layout.width * 0.04 + 3.;
        let start = ((-bleed - origin) / stride).floor().max(0.) as usize;
        let stop = (((layout.width + bleed - origin) / stride).ceil() as usize).min(total);
        (start..stop).map(move |index| {
            let mut rect = layout.tile(0);
            rect.x = origin + index as f32 * stride;
            (index, rect)
        })
    }
    pub fn scroll(&mut self, delta: f32, total: usize, layout: Layout) {
        if !delta.is_finite() || total == 0 || delta == 0. {
            return;
        }
        self.align(layout, total);
        self.split.keyboard = false;
        self.target = (self.target - delta).clamp(0., layout.max_first(total) as f32);
        let first = self.target.round() as usize;
        self.selected = Some(
            self.selected
                .unwrap_or(first)
                .clamp(first, (first + layout.cols).min(total) - 1),
        );
    }
    pub fn arrow(&mut self, delta: isize, total: usize, layout: Layout) {
        if total == 0 {
            return;
        }
        self.align(layout, total);
        self.split.keyboard = true;
        if self.selected == Some(NEW_CARD) && !self.split.server_locked {
            match (delta, self.split.choice) {
                (1, Creation::World) => {
                    self.split.choice = Creation::Server;
                    return;
                }
                (-1, Creation::Server) => {
                    self.split.choice = Creation::World;
                    return;
                }
                _ => {}
            }
        }
        let index = self
            .selected
            .unwrap_or(0)
            .saturating_add_signed(delta)
            .min(total - 1);
        if index == NEW_CARD && self.selected != Some(NEW_CARD) {
            self.split.choice = if delta == -1 && !self.split.server_locked {
                Creation::Server
            } else {
                Creation::World
            };
        }
        self.selected = Some(index);
        self.target = self
            .target
            .round()
            .clamp((index + 1).saturating_sub(layout.cols) as f32, index as f32)
            .min(layout.max_first(total) as f32);
    }
    pub fn click(
        &mut self,
        cursor: (f32, f32),
        layout: Layout,
        total: usize,
    ) -> Option<(usize, Option<RowAction>)> {
        self.align(layout, total);
        let (index, rect) = self
            .cards(layout, total)
            .find(|(_, r)| r.contains(cursor))?;
        self.split.keyboard = false;
        let action = if index == NEW_CARD {
            let choice = self.split.at(rect, cursor);
            if !self.split.enabled(choice) {
                return None;
            }
            self.split.choice = choice;
            None
        } else {
            actions(rect)
                .into_iter()
                .find(|(_, r)| r.contains(cursor))
                .map(|(a, _)| a)
        };
        self.selected = Some(index);
        Some((index, action))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn server_preview_fits_without_crop() {
        for (w, h) in [(52., 28.), (120., 96.), (72., 72.), (60., 86.)] {
            let frame = Rect { x: 10., y: 8., w, h };
            let icon = frame.square_fit();
            assert_eq!(icon.w, icon.h);
            assert_eq!(icon.w, w.min(h));
            assert_eq!(icon.x - frame.x, frame.x + w - icon.x - icon.w);
            assert_eq!(icon.y - frame.y, frame.y + h - icon.y - icon.h);
        }
    }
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
            assert_eq!(l.area.y, h * 0.6);
            let lh = l.logo_width * LOGO_HEIGHT;
            assert!(l.logo_y >= 6. && l.logo_y + lh + 8. <= l.area.y);
            if w >= 422. {
                assert_eq!(l.logo_width, 272.);
            }
            let buttons = l.buttons(true);
            let update = buttons[0].1;
            assert_eq!(update.y + 10., h * 0.4);
            assert!(update.y + update.h <= l.area.y);
            assert!((l.logo_y + l.logo_width * LOGO_CENTER_Y - h * 0.4).abs() < 0.001);
            assert_eq!(l.logo_x() + l.logo_width * LOGO_CENTER_X, w * 0.5);
            assert!(l.tile(l.capacity() - 1).x + l.card <= w - 8.);
            assert!(update.x + update.w <= w);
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
    fn optical_logo_center() {
        for (pixels, scale) in [([3024, 1964], 5_f32), ([1536, 960], 3.), ([1513, 983], 2.)] {
            let [w, h] = pixels.map(|px| (px as f32 / scale).ceil());
            let [x, y, lw, lh] = Layout::new(w, h).logo_bounds(pixels, scale);
            assert_eq!(lh, lw * LOGO_HEIGHT);
            let center = [x + lw * LOGO_CENTER_X, y + lw * LOGO_CENTER_Y];
            assert!((center[0] * scale - pixels[0] as f32 * 0.5).abs() < 0.001);
            assert!((center[1] * scale - pixels[1] as f32 * 0.4).abs() < 0.001);
        }
    }
    #[test]
    fn smooth_edges() {
        let l = Layout::new(512., 320.);
        let mut g = Grid::default();
        g.restore(None, 12, l);
        let t = Instant::now();
        g.advance(t, l, 12, (-1., -1.));
        g.scroll(-0.5, 12, l);
        g.advance(t + Duration::from_millis(32), l, 12, (-1., -1.));
        assert!(g.position > 0. && g.position < 0.5);
        let cards = g.cards(l, 12).collect::<Vec<_>>();
        assert!(cards[0].1.x < 0. && cards[0].1.contains((0., l.area.y)));
        assert!(cards.last().unwrap().1.contains((511., l.area.y)));
        let mut fast = Grid::default();
        fast.restore(None, 12, l);
        fast.advance(t, l, 12, (-1., -1.));
        fast.scroll(-0.5, 12, l);
        for i in 1..=4 {
            fast.advance(t + Duration::from_millis(8 * i), l, 12, (-1., -1.));
        }
        assert!((g.position - fast.position).abs() < 0.00001);
        g.scroll(10., 12, l);
        g.advance(t + Duration::from_millis(600), l, 12, (-1., -1.));
        assert!(g.position < 0.001);
        g.scroll(-100., 12, l);
        g.advance(t + Duration::from_millis(1200), l, 12, (-1., -1.));
        assert_eq!(g.cards(l, 12).last().unwrap().0, 11);
        g.restore(None, 2, l);
        assert_eq!(g.position, 0.);
    }
    #[test]
    fn horizontal() {
        let l = Layout::new(512., 320.);
        let mut g = Grid::default();
        g.restore(None, 8, l);
        assert_eq!(g.selected, Some(0));
        g.scroll(-50., 8, l);
        assert_eq!((g.target, g.selected), (4., Some(4)));
        g.arrow(-1, 8, l);
        assert_eq!((g.target, g.selected), (3., Some(3)));
        g.scroll(50., 8, l);
        assert_eq!(g.target, 0.);
        g.align(Layout::new(320., 240.), 8);
        assert_eq!(g.target, 1.);
        g.restore(None, 2, l);
        assert_eq!(g.target, 0.);
    }
    #[test]
    fn short_rows_center_one_shared_action_and_keep_the_latest_selected() {
        for (w, h) in [(320., 240.), (604., 392.), (1120., 300.), (1920., 1080.)] {
            let l = Layout::new(w, h);
            for total in 1..=l.capacity() {
                let mut g = Grid::default();
                g.open_home(None, total, l);
                assert_eq!(g.selected, Some(if total > 1 { FIRST_ENTRY } else { NEW_CARD }));
                g.scroll(-50., total, l);
                assert_eq!(g.target, 0.);
                let cards: Vec<_> = g.cards(l, total).collect();
                assert_eq!(cards.len(), total);
                let first = cards[0].1;
                let last = cards.last().unwrap().1;
                assert!((w - first.x - last.x - last.w).abs() <= 1.);
            }
            let mut g = Grid::default();
            g.open_home(None, 32, l);
            assert_eq!(g.cards(l, 32).find(|(i, _)| *i == FIRST_ENTRY).unwrap().1.x, l.area.x);
            g.arrow(-1, 32, l);
            assert_eq!((g.selected, g.split.choice, g.target), (Some(NEW_CARD), Creation::Server, 0.));
            g.arrow(-1, 32, l);
            assert_eq!(g.split.choice, Creation::World);
            g.arrow(1, 32, l);
            assert_eq!(g.split.choice, Creation::Server);
            g.arrow(1, 32, l);
            assert_eq!(g.selected, Some(FIRST_ENTRY));
        }
    }

    #[test]
    fn both_corners_stay_clickable_as_the_diagonal_moves() {
        let l = Layout::new(604., 392.);
        let mut g = Grid::default();
        g.open_home(None, 1, l);
        let (_, r) = g.cards(l, 1).next().unwrap();
        let world = (r.x + r.w * 0.15, r.y + r.h * 0.15);
        let server = (r.x + r.w * 0.85, r.y + r.h * 0.85);
        let t = Instant::now();
        g.advance(t, l, 1, world);
        g.advance(t + Duration::from_millis(176), l, 1, world);
        assert!(g.split.reveal > 0.95);
        assert_eq!(g.click(server, l, 1), Some((NEW_CARD, None)));
        assert_eq!(g.split.choice, Creation::Server);
        g.advance(t + Duration::from_millis(400), l, 1, server);
        assert!(g.split.reveal < -0.95);
        assert_eq!(g.click(world, l, 1), Some((NEW_CARD, None)));
        assert_eq!(g.split.choice, Creation::World);
        g.advance(t + Duration::from_millis(700), l, 1, (-1., -1.));
        assert_eq!(g.split.reveal, 0.);
        g.arrow(1, 1, l);
        g.arrow(1, 1, l);
        assert_eq!(g.split.choice, Creation::Server);
        g.arrow(-1, 1, l);
        g.split.server_locked = true;
        assert_eq!(g.click(server, l, 1), None);
        g.arrow(1, 2, l);
        assert_eq!(g.selected, Some(FIRST_ENTRY));
    }
    #[test]
    fn single_click_and_management_are_distinct() {
        let l = Layout::new(604., 392.);
        let mut g = Grid::default();
        g.open_home(None, 8, l);
        let (i, r) = g.cards(l, 8).find(|(i, _)| *i == FIRST_ENTRY + 1).unwrap();
        let center = |r: Rect| (r.x + r.w / 2., r.y + r.h / 2.);
        assert_ne!(g.selected, Some(i));
        assert_eq!(g.click(center(r), l, 8), Some((i, None)));
        assert_eq!(g.selected, Some(i));
        for (action, hit) in actions(r) {
            assert_eq!(g.click(center(hit), l, 8), Some((i, Some(action))));
        }
        assert_eq!(g.click((0., 0.), l, 8), None);
    }
    #[test]
    fn navigation() {
        let l = Layout::new(512., 320.);
        let mut grid = Grid::default();
        grid.restore(None, 13, l);
        for _ in 0..4 {
            grid.scroll(-0.25, 13, l);
        }
        assert_eq!(grid.target, 1.);
        grid.arrow(l.cols as isize, 13, l);
        assert_eq!(grid.selected, Some(1 + l.cols));
        grid.arrow(20, 13, l);
        assert_eq!(grid.target, l.max_first(13) as f32);
        grid.restore(None, 0, l);
        assert_eq!((grid.target, grid.selected), (0., None));
    }
}

/// Keep the latest save first and new discoveries together ahead of older saves.
pub fn lan_slot(total: usize, discovered: usize) -> usize {
    discovered + usize::from(total > discovered)
}

#[test]
fn discovery_order() {
    assert_eq!(lan_slot(0,0),0);
    assert_eq!(lan_slot(1,1),1);
    assert_eq!(lan_slot(20,0),1);
    assert_eq!(lan_slot(21,1),2);
}
