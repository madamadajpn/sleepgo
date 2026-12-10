//! Terminal cell drawing in the manner of Ghostty's sprite font: box drawing, block
//! elements and Powerline separators are drawn as shapes that fill the cell exactly, so
//! frames (e.g. Powerlevel10k's ╭─ ╰─) join across rows and separators match the
//! segment height whatever the font. Also WCAG minimum contrast, as GoLand's terminal
//! "Enforce minimum contrast ratio" (default 4.5).

use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

/// U+2500–U+257F: arm weights up/right/down/left (2 bits each: 0 none, 1 light,
/// 2 heavy, 3 double), arc << 8, dash count << 9, diagonal << 12. Generated from the
/// Unicode character names.
const BOX: [u16; 128] = [
    0x0044, 0x0088, 0x0011, 0x0022, 0x0644, 0x0688, 0x0611, 0x0622, 0x0844, 0x0888, 0x0811, 0x0822, 0x0014, 0x0018, 0x0024, 0x0028, 0x0050, 0x0090, 0x0060,
    0x00a0, 0x0005, 0x0009, 0x0006, 0x000a, 0x0041, 0x0081, 0x0042, 0x0082, 0x0015, 0x0019, 0x0016, 0x0025, 0x0026, 0x001a, 0x0029, 0x002a, 0x0051, 0x0091,
    0x0052, 0x0061, 0x0062, 0x0092, 0x00a1, 0x00a2, 0x0054, 0x0094, 0x0058, 0x0098, 0x0064, 0x00a4, 0x0068, 0x00a8, 0x0045, 0x0085, 0x0049, 0x0089, 0x0046,
    0x0086, 0x004a, 0x008a, 0x0055, 0x0095, 0x0059, 0x0099, 0x0056, 0x0065, 0x0066, 0x0096, 0x005a, 0x00a5, 0x0069, 0x009a, 0x00a9, 0x00a6, 0x006a, 0x00aa,
    0x0444, 0x0488, 0x0411, 0x0422, 0x00cc, 0x0033, 0x001c, 0x0034, 0x003c, 0x00d0, 0x0070, 0x00f0, 0x000d, 0x0007, 0x000f, 0x00c1, 0x0043, 0x00c3, 0x001d,
    0x0037, 0x003f, 0x00d1, 0x0073, 0x00f3, 0x00dc, 0x0074, 0x00fc, 0x00cd, 0x0047, 0x00cf, 0x00dd, 0x0077, 0x00ff, 0x0114, 0x0150, 0x0141, 0x0105, 0x1000,
    0x2000, 0x3000, 0x0040, 0x0001, 0x0004, 0x0010, 0x0080, 0x0002, 0x0008, 0x0020, 0x0048, 0x0021, 0x0084, 0x0012,
];

/// Whether `c` is drawn by [`draw`]: graphics, left out of the minimum contrast.
pub fn is_sprite(c: char) -> bool {
    matches!(c as u32, 0x2500..=0x259F | 0xE0B0..=0xE0BF)
}

struct Cell {
    rect: Rect,
    ppp: f32,
    color: Color32,
}

impl Cell {
    fn snap(&self, v: f32) -> f32 {
        (v * self.ppp).round() / self.ppp
    }
    fn px(&self) -> f32 {
        1.0 / self.ppp
    }
    /// Light line thickness: about an eighth of the cell width, at least one pixel.
    fn light(&self) -> f32 {
        (self.rect.width() * self.ppp / 8.0).round().max(1.0) / self.ppp
    }
    fn fill(&self, p: &Painter, x0: f32, y0: f32, x1: f32, y1: f32) {
        let r = Rect::from_min_max(pos2(self.snap(x0.min(x1)), self.snap(y0.min(y1))), pos2(self.snap(x0.max(x1)), self.snap(y0.max(y1))));
        if r.width() > 0.0 && r.height() > 0.0 {
            p.rect_filled(r, 0.0, self.color);
        }
    }
    fn polygon(&self, p: &Painter, pts: Vec<Pos2>) {
        p.add(Shape::convex_polygon(pts, self.color, Stroke::NONE));
    }
    fn line(&self, p: &Painter, pts: Vec<Pos2>) {
        p.add(Shape::line(pts, Stroke::new(self.light(), self.color)));
    }
}

/// Draws `c` over `rect` (one cell); false when it is not one of the sprite characters.
pub fn draw(p: &Painter, c: char, rect: Rect, color: Color32, ppp: f32) -> bool {
    let cell = Cell { rect, ppp, color };
    match c as u32 {
        cp @ 0x2500..=0x257F => box_char(p, &cell, BOX[(cp - 0x2500) as usize]),
        cp @ 0x2580..=0x259F => block(p, &cell, cp),
        cp @ 0xE0B0..=0xE0BF => powerline(p, &cell, cp),
        _ => return false,
    }
    true
}

fn box_char(p: &Painter, c: &Cell, v: u16) {
    let r = c.rect;
    let (up, right, down, left) = (v & 3, (v >> 2) & 3, (v >> 4) & 3, (v >> 6) & 3);
    let (arc, dash, diag) = ((v >> 8) & 1 == 1, (v >> 9) & 7, (v >> 12) & 3);
    let light = c.light();
    let heavy = 2.0 * light;
    // Line centers on the pixel grid, so a light line is exactly its pixels wide.
    let cx = c.snap(r.center().x - light / 2.0) + light / 2.0;
    let cy = c.snap(r.center().y - light / 2.0) + light / 2.0;
    if diag != 0 {
        if diag & 1 != 0 {
            c.line(p, vec![pos2(r.left(), r.bottom()), pos2(r.right(), r.top())]);
        }
        if diag & 2 != 0 {
            c.line(p, vec![pos2(r.left(), r.top()), pos2(r.right(), r.bottom())]);
        }
        return;
    }
    if arc {
        let rad = (cx - r.left()).min(cy - r.top());
        let (center, from) = match (up != 0, right != 0, down != 0, left != 0) {
            (false, true, true, false) => (pos2(cx + rad, cy + rad), 180.0_f32),
            (false, false, true, true) => (pos2(cx - rad, cy + rad), 270.0),
            (true, false, false, true) => (pos2(cx - rad, cy - rad), 0.0),
            _ => (pos2(cx + rad, cy - rad), 90.0),
        };
        let mut pts: Vec<Pos2> = (0..=16).map(|i| (from + 90.0 * i as f32 / 16.0).to_radians()).map(|a| center + vec2(a.cos(), a.sin()) * rad).collect();
        // Straight ends out to the cell edges.
        let (first, last) = (pts[0], pts[pts.len() - 1]);
        let edge = |q: Pos2| {
            if (q.x - cx).abs() < 0.01 {
                pos2(cx, if q.y > cy { r.bottom() } else { r.top() })
            } else {
                pos2(if q.x > cx { r.right() } else { r.left() }, cy)
            }
        };
        pts.insert(0, edge(first));
        pts.push(edge(last));
        c.line(p, pts);
        return;
    }
    let thick = |w: u16| match w {
        2 => heavy,
        _ => light,
    };
    // How far a single/heavy arm reaches past the center to cover the crossing lines.
    let reach = |a: u16, b: u16, own: f32| match a.max(b) {
        3 => light * 1.5,
        0 => own / 2.0,
        w => thick(w) / 2.0,
    };
    let gap = light; // between the two strokes of a double line
    let d = gap; // offset of each double stroke from the center
                 // Horizontal arms.
    for (w, sign) in [(left, -1.0_f32), (right, 1.0)] {
        if w == 0 {
            continue;
        }
        let edge = if sign < 0.0 { r.left() } else { r.right() };
        if w == 3 {
            // Each stroke stops at the inside or the outside of a double crossing line.
            let start = |perp: u16, other: u16| match perp {
                3 => cx + sign * d,
                1 | 2 => cx - sign * thick(perp) / 2.0,
                _ if other == 3 => cx - sign * d,
                _ if other != 0 => cx - sign * thick(other) / 2.0,
                _ if (if sign < 0.0 { right } else { left }) != 0 => cx,
                _ => cx - sign * d,
            };
            let s0 = start(up, down) - sign * light / 2.0;
            let s1 = start(down, up) - sign * light / 2.0;
            c.fill(p, s0, cy - d - light / 2.0, edge, cy - d + light / 2.0);
            c.fill(p, s1, cy + d - light / 2.0, edge, cy + d + light / 2.0);
        } else {
            let t = thick(w);
            let from = cx - sign * reach(up, down, t);
            dashed(p, c, from, edge, cy, t, dash, true);
        }
    }
    // Vertical arms.
    for (w, sign) in [(up, -1.0_f32), (down, 1.0)] {
        if w == 0 {
            continue;
        }
        let edge = if sign < 0.0 { r.top() } else { r.bottom() };
        if w == 3 {
            let start = |perp: u16, other: u16| match perp {
                3 => cy + sign * d,
                1 | 2 => cy - sign * thick(perp) / 2.0,
                _ if other == 3 => cy - sign * d,
                _ if other != 0 => cy - sign * thick(other) / 2.0,
                _ if (if sign < 0.0 { down } else { up }) != 0 => cy,
                _ => cy - sign * d,
            };
            let s0 = start(left, right) - sign * light / 2.0;
            let s1 = start(right, left) - sign * light / 2.0;
            c.fill(p, cx - d - light / 2.0, s0, cx - d + light / 2.0, edge);
            c.fill(p, cx + d - light / 2.0, s1, cx + d + light / 2.0, edge);
        } else {
            let t = thick(w);
            let from = cy - sign * reach(left, right, t);
            dashed(p, c, from, edge, cx, t, dash, false);
        }
    }
}

/// A line from `a` to `b` along one axis, centered on `at`, split into `dashes` when set.
#[allow(clippy::too_many_arguments)]
fn dashed(p: &Painter, c: &Cell, a: f32, b: f32, at: f32, t: f32, dashes: u16, horizontal: bool) {
    let seg = |x0: f32, x1: f32| {
        if horizontal {
            c.fill(p, x0, at - t / 2.0, x1, at + t / 2.0);
        } else {
            c.fill(p, at - t / 2.0, x0, at + t / 2.0, x1);
        }
    };
    if dashes == 0 {
        seg(a, b);
        return;
    }
    // A dashed line spans the whole cell; each arm draws its half of the dashes.
    let (lo, hi) = if horizontal { (c.rect.left(), c.rect.right()) } else { (c.rect.top(), c.rect.bottom()) };
    let step = (hi - lo) / f32::from(dashes);
    for i in 0..dashes {
        let s = lo + step * f32::from(i) + step * 0.2;
        let e = s + step * 0.6;
        let (s, e) = (s.max(a.min(b)), e.min(a.max(b)));
        if e > s {
            seg(s, e);
        }
    }
}

fn block(p: &Painter, c: &Cell, cp: u32) {
    let r = c.rect;
    let (w, h) = (r.width(), r.height());
    let x = |f: f32| r.left() + w * f;
    let y = |f: f32| r.top() + h * f;
    match cp {
        0x2580 => c.fill(p, r.left(), r.top(), r.right(), y(0.5)),
        0x2581..=0x2588 => c.fill(p, r.left(), y(1.0 - (cp - 0x2580) as f32 / 8.0), r.right(), r.bottom()),
        0x2589..=0x258F => c.fill(p, r.left(), r.top(), x((0x2590 - cp) as f32 / 8.0), r.bottom()),
        0x2590 => c.fill(p, x(0.5), r.top(), r.right(), r.bottom()),
        0x2591..=0x2593 => {
            let alpha = (cp - 0x2590) as f32 * 0.25;
            p.rect_filled(r, 0.0, c.color.gamma_multiply(alpha));
        }
        0x2594 => c.fill(p, r.left(), r.top(), r.right(), y(0.125)),
        0x2595 => c.fill(p, x(0.875), r.top(), r.right(), r.bottom()),
        _ => {
            // Quadrants: upper-left, upper-right, lower-left, lower-right.
            let q = match cp {
                0x2596 => 0b0010,
                0x2597 => 0b0001,
                0x2598 => 0b1000,
                0x2599 => 0b1011,
                0x259A => 0b1001,
                0x259B => 0b1110,
                0x259C => 0b1101,
                0x259D => 0b0100,
                0x259E => 0b0110,
                _ => 0b0111,
            };
            for (bit, (fx, fy)) in [(0b1000, (0.0, 0.0)), (0b0100, (0.5, 0.0)), (0b0010, (0.0, 0.5)), (0b0001, (0.5, 0.5))] {
                if q & bit != 0 {
                    c.fill(p, x(fx), y(fy), x(fx + 0.5), y(fy + 0.5));
                }
            }
        }
    }
}

fn powerline(p: &Painter, c: &Cell, cp: u32) {
    let r = c.rect;
    // Solid shapes reach a pixel into the neighbor so no seam shows next to its background.
    let px = c.px();
    let (l, rt, t, b, cy) = (r.left() - px, r.right() + px, r.top(), r.bottom(), r.center().y);
    let half_ellipse = |cx: f32, from: f32| -> Vec<Pos2> {
        (0..=24).map(|i| (from + 180.0 * i as f32 / 24.0).to_radians()).map(|a| pos2(cx + r.width() * a.cos(), cy + r.height() / 2.0 * a.sin())).collect()
    };
    match cp {
        0xE0B0 => c.polygon(p, vec![pos2(l, t), pos2(r.right(), cy), pos2(l, b)]),
        0xE0B2 => c.polygon(p, vec![pos2(rt, t), pos2(rt, b), pos2(r.left(), cy)]),
        0xE0B1 => c.line(p, vec![pos2(r.left(), t), pos2(r.right(), cy), pos2(r.left(), b)]),
        0xE0B3 => c.line(p, vec![pos2(r.right(), t), pos2(r.left(), cy), pos2(r.right(), b)]),
        0xE0B4 => c.polygon(p, half_ellipse(r.left(), -90.0).into_iter().chain([pos2(l, b), pos2(l, t)]).collect()),
        0xE0B6 => c.polygon(p, half_ellipse(r.right(), 90.0).into_iter().chain([pos2(rt, t), pos2(rt, b)]).collect()),
        0xE0B5 => c.line(p, half_ellipse(r.left(), -90.0)),
        0xE0B7 => c.line(p, half_ellipse(r.right(), 90.0)),
        0xE0B8 => c.polygon(p, vec![pos2(l, t), pos2(rt, b), pos2(l, b)]),
        0xE0BA => c.polygon(p, vec![pos2(rt, t), pos2(rt, b), pos2(l, b)]),
        0xE0BC => c.polygon(p, vec![pos2(l, t), pos2(rt, t), pos2(l, b)]),
        0xE0BE => c.polygon(p, vec![pos2(l, t), pos2(rt, t), pos2(rt, b)]),
        0xE0B9 | 0xE0BF => c.line(p, vec![pos2(r.left(), t), pos2(r.right(), b)]),
        _ => c.line(p, vec![pos2(r.right(), t), pos2(r.left(), b)]),
    }
}

fn luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let s = f32::from(v) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// WCAG 2.0 contrast ratio, 1 to 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// `fg` moved toward white or black (whichever contrasts more with `bg`) just far enough
/// to reach `min`, keeping its hue as long as possible.
pub fn ensure_contrast(fg: Color32, bg: Color32, min: f32) -> Color32 {
    if min <= 1.0 || contrast(fg, bg) >= min {
        return fg;
    }
    let target = if contrast(Color32::WHITE, bg) >= contrast(Color32::BLACK, bg) { Color32::WHITE } else { Color32::BLACK };
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..10 {
        let mid = (lo + hi) / 2.0;
        if contrast(mix(fg, target, mid), bg) >= min {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    mix(fg, target, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_table_from_unicode_names() {
        let arms = |c: char| {
            let v = BOX[c as usize - 0x2500];
            (v & 3, (v >> 2) & 3, (v >> 4) & 3, (v >> 6) & 3, (v >> 8) & 1)
        };
        assert_eq!(arms('─'), (0, 1, 0, 1, 0));
        assert_eq!(arms('┌'), (0, 1, 1, 0, 0));
        assert_eq!(arms('┣'), (2, 2, 2, 0, 0));
        assert_eq!(arms('╔'), (0, 3, 3, 0, 0));
        assert_eq!(arms('╪'), (1, 3, 1, 3, 0));
        assert_eq!(arms('╭'), (0, 1, 1, 0, 1));
        assert_eq!(arms('╰'), (1, 1, 0, 0, 1));
        assert_eq!(arms('╿'), (2, 0, 1, 0, 0));
    }

    #[test]
    fn contrast_is_enforced() {
        let bg = Color32::from_rgb(0x19, 0x1A, 0x1C);
        assert!(contrast(Color32::WHITE, Color32::BLACK) > 20.9);
        let black = ensure_contrast(Color32::BLACK, bg, 4.5);
        assert!(contrast(black, bg) >= 4.5);
        let green = Color32::from_rgb(0x5C, 0x96, 0x2C);
        assert_eq!(ensure_contrast(green, bg, 4.5), green);
        let light = ensure_contrast(Color32::from_rgb(0xC9, 0xC9, 0xC9), Color32::WHITE, 4.5);
        assert!(contrast(light, Color32::WHITE) >= 4.5);
    }
}
