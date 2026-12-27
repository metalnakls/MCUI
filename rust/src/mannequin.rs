//! Player preview in GUI coordinates. The title can appear before a level
//! exists, so it draws directly from the same player texture as the game.
use crate::layout::{Layout, Rect};

pub fn bounds(layout: Layout, height: f32) -> Rect {
    let margin = (layout.logo_x() - 12.).max(30.);
    let h = (height * 0.36)
        .min(138.)
        .min(margin * 1.36)
        .min(layout.area.y - 14.)
        .floor()
        .max(26.);
    let w = (h * 0.69).ceil();
    let center = (layout.logo_x() * 0.50).max(w * 0.5 + 4.);
    Rect {
        x: (center - w * 0.5).round(),
        y: (layout.area.y - h - 9.).floor(),
        w,
        h,
    }
}

pub struct Face {
    pub xy: [[f32; 2]; 4],
    pub uv: [[f32; 2]; 4],
    pub light: u8,
    depth: f32,
}

struct Pose {
    x: f32,
    y: f32,
    scale: f32,
    yaw: f32,
    pitch: f32,
    roll: f32,
}
impl Pose {
    fn rotate(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (s, c) = self.roll.sin_cos();
        let (x, y) = (x * c - y * s, y * c + x * s);
        let (s, c) = self.yaw.sin_cos();
        let (x, z) = (x * c + z * s, z * c - x * s);
        let (s, c) = self.pitch.sin_cos();
        [x, y * c + z * s, z * c - y * s]
    }
    fn project(&self, v: [f32; 3]) -> [f32; 2] {
        [self.x + self.scale * v[0], self.y + self.scale * v[1]]
    }
    fn part(
        &self,
        out: &mut Vec<Face>,
        at: [f32; 3],
        size: [f32; 3],
        base: [f32; 2],
        coat: [f32; 2],
        yaw: f32,
        roll: f32,
    ) {
        let [w, h, d] = size;
        let origin = self.rotate(at);
        let pose = Self {
            yaw: self.yaw + yaw,
            roll,
            ..*self
        };
        for (texture, pad) in [
            (base, 0.),
            (coat, if w == 8. && h == 8. { 0.5 } else { 0.25 }),
        ] {
            let [u, v] = texture;
            let (l, t, n) = (w * 0.5 + pad, h * 0.5 + pad, d * 0.5 + pad);
            for (normal, corners, uv, light) in [
                // Front, right arm side, left arm side, top, bottom.
                (
                    [0., 0., 1.],
                    [[-l, -t, n], [l, -t, n], [l, t, n], [-l, t, n]],
                    [u + d, v + d, w, h],
                    255,
                ),
                (
                    [-1., 0., 0.],
                    [[-l, -t, -n], [-l, -t, n], [-l, t, n], [-l, t, -n]],
                    [u, v + d, d, h],
                    203,
                ),
                (
                    [1., 0., 0.],
                    [[l, -t, n], [l, -t, -n], [l, t, -n], [l, t, n]],
                    [u + d + w, v + d, d, h],
                    215,
                ),
                (
                    [0., -1., 0.],
                    [[-l, -t, -n], [l, -t, -n], [l, -t, n], [-l, -t, n]],
                    [u + d, v, w, d],
                    239,
                ),
                (
                    [0., 1., 0.],
                    [[-l, t, n], [l, t, n], [l, t, -n], [-l, t, -n]],
                    [u + d + w, v + d, w, -d],
                    182,
                ),
            ] {
                if pose.rotate(normal)[2] <= 0.001 {
                    continue;
                }
                let [a, b, c, d] = uv;
                let uv = [[a, b], [a + c, b], [a + c, b + d], [a, b + d]];
                let mut depth = origin[2];
                let xy = corners.map(|p| {
                    let q = pose.rotate(p);
                    depth += q[2] * 0.25;
                    self.project([origin[0] + q[0], origin[1] + q[1], 0.])
                });
                out.push(Face {
                    xy,
                    uv,
                    light,
                    depth,
                });
            }
        }
    }
}
pub fn faces(rect: Rect, cursor: (f32, f32), slim: bool, seconds: f32) -> Vec<Face> {
    let scale = rect.h / 34.5;
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.49;
    let dx = ((cursor.0 - cx) / (scale * 22.)).clamp(-1., 1.);
    let dy = ((cursor.1 - (cy - 12. * scale)) / (scale * 26.)).clamp(-1., 1.);
    let mut out = Vec::with_capacity(36);
    let body = Pose {
        x: cx,
        y: cy,
        scale,
        yaw: 0.29 + 0.13 * dx,
        pitch: 0.13,
        roll: 0.,
    };
    let arm = if slim { 3. } else { 4. };
    let spread = 0.076 + 0.026 * (seconds * 1.6).sin();
    let mut head = Pose {
        pitch: body.pitch + dy * 0.23,
        ..body
    };
    head.y += 12. * scale * (head.pitch.cos() - body.pitch.cos());
    body.part(
        &mut out,
        [0., -2., 0.],
        [8., 12., 4.],
        [16., 16.],
        [16., 32.],
        0.,
        0.,
    );
    body.part(
        &mut out,
        [-2., 10., 0.],
        [4., 12., 4.],
        [0., 16.],
        [0., 32.],
        0.,
        0.,
    );
    body.part(
        &mut out,
        [2., 10., 0.],
        [4., 12., 4.],
        [16., 48.],
        [0., 48.],
        0.,
        0.,
    );
    let offset = 4. + arm / 2. + 6. * spread.sin();
    body.part(
        &mut out,
        [-offset, -2., 0.],
        [arm, 12., 4.],
        [40., 16.],
        [40., 32.],
        0.,
        spread,
    );
    body.part(
        &mut out,
        [offset, -2., 0.],
        [arm, 12., 4.],
        [32., 48.],
        [48., 48.],
        0.,
        -spread,
    );
    head.part(
        &mut out,
        [0., -12., 0.],
        [8., 8., 8.],
        [0., 0.],
        [32., 0.],
        dx * 0.39 - 0.21,
        0.,
    );
    out.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn player_stays_clear_of_logo_and_cards() {
        for (w, h) in [
            (320., 180.),
            (360., 210.),
            (430., 253.),
            (480., 292.),
            (625., 310.),
            (980., 678.),
        ] {
            let layout = Layout::new(w, h);
            let hit = bounds(layout, h);
            assert!(
                hit.x > 0.
                    && hit.y >= 0.
                    && hit.y + hit.h < layout.area.y
                    && hit.x + hit.w < layout.logo_x()
            );
            for pointer in [(0., 0.), (w, h)] {
                for face in faces(hit, pointer, false, 0.) {
                    assert!(face.xy.iter().all(|&[x, y]| x >= 0.
                        && x < layout.logo_x()
                        && y >= 0.
                        && y < layout.area.y));
                    assert!(face.uv.iter().flatten().all(|c| (0.0..=64.0).contains(c)));
                }
            }
        }
    }
}
