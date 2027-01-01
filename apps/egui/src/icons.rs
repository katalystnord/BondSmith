//! The icons of BondSmith's desktop program (`apps/desktop/src/components/Icons.tsx`), drawn by egui.
//!
//! An icon is the size of its view box, the width of its lines, and a path as in SVG, with spaces
//! between all numbers. Three commands are added: `O x y r` a circle, `@ x y r` a filled one, and
//! `R x y w h r` a rectangle. `F` closes the path and fills it.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Icon(f32, f32, &'static str);

pub const SELECT: Icon = Icon(20.0, 1.5, "M 4.5 3.5 L 15.5 9.8 L 10.4 11.1 L 8.4 16.2 Z");
pub const BOND: Icon = Icon(20.0, 1.5, "M 4.5 15.5 L 15.5 4.5 @ 4.5 15.5 1.3 @ 15.5 4.5 1.3");
pub const WEDGE: Icon = Icon(20.0, 1.5, "M 4 15.5 L 15.2 3.6 L 16.6 5.1 F");
pub const RINGS: Icon = Icon(
    20.0,
    1.5,
    "M 10 2.8 L 16 6.3 L 16 13.7 L 10 17.2 L 4 13.7 L 4 6.3 Z M 10 5.2 L 14 7.5 M 14 12.5 L 10 14.8 M 6 7.5 L 6 12.5",
);
pub const CHAIN: Icon = Icon(20.0, 1.5, "M 2.8 13 L 6.4 7 L 10 13 L 13.6 7 L 17.2 13");
pub const TEXT: Icon = Icon(20.0, 1.5, "M 4.5 5 H 15.5 M 10 5 V 15.5 M 7.5 15.5 H 12.5");
pub const ARROW: Icon = Icon(20.0, 1.5, "M 3 10 H 16.5 M 12.5 6.2 L 16.5 10 L 12.5 13.8");
pub const BRACKETS: Icon = Icon(20.0, 1.5, "M 7 4 H 4.5 V 16 H 7 M 13 4 H 15.5 V 16 H 13");
pub const ERASER: Icon =
    Icon(20.0, 1.5, "M 3.5 13.2 L 10.8 5.9 L 16 11.1 L 11.1 16 H 6.3 Z M 11.5 16 H 16.8");
pub const STAMP: Icon =
    Icon(20.0, 1.5, "O 10 10 5.6 M 10 2.2 V 4 M 10 16 V 17.8 M 2.2 10 H 4 M 16 10 H 17.8 @ 10 10 1.4");
pub const CLEANUP: Icon = Icon(
    20.0,
    1.5,
    "M 10 3.2 L 11.4 7.2 L 15.4 8.6 L 11.4 10 L 10 14 L 8.6 10 L 4.6 8.6 L 8.6 7.2 Z M 4 15.5 L 7 12.5",
);
pub const CHAIR: Icon =
    Icon(20.0, 1.5, "M 3.2 11.6 L 7.8 8.2 L 12.6 9.8 L 16.8 6.8 L 12.2 13.6 L 7.4 12.2 Z");
pub const FLIP: Icon = Icon(
    20.0,
    1.5,
    "M 4.2 8.2 C 6.2 5.4 10.6 4.8 13.8 6.8 M 11.6 4.8 L 14.2 6.9 L 11.4 8.6 \
     M 15.8 11.8 C 13.8 14.6 9.4 15.2 6.2 13.2 M 8.4 15.2 L 5.8 13.1 L 8.6 11.4",
);
pub const SIDEBAR: Icon = Icon(20.0, 1.5, "R 2.8 3.5 14.4 13 2 M 7.4 3.5 V 16.5");
pub const INSPECTOR: Icon = Icon(20.0, 1.5, "R 2.8 3.5 14.4 13 2 M 12.6 3.5 V 16.5");
pub const SUN: Icon = Icon(
    20.0,
    1.5,
    "O 10 10 3.4 M 10 2.6 V 4.4 M 10 15.6 V 17.4 M 2.6 10 H 4.4 M 15.6 10 H 17.4 M 4.8 4.8 L 6 6 \
     M 14 14 L 15.2 15.2 M 4.8 15.2 L 6 14 M 14 6 L 15.2 4.8",
);
pub const MOON: Icon = Icon(
    20.0,
    1.5,
    "M 15.8 11.8 C 11.2 13.4 6.8 9 8.3 4.2 C 2.4 6.2 2.4 14.6 8.4 16.2 C 11.8 17.1 14.8 15 15.8 11.8 Z",
);
pub const PLUS: Icon = Icon(20.0, 1.5, "M 10 4 V 16 M 4 10 H 16");
pub const TRASH: Icon = Icon(20.0, 1.5, "M 4.5 6 H 15.5 M 8 6 V 4 H 12 V 6 M 6 6 L 6.8 16 H 13.2 L 14 6");
pub const DUPLICATE: Icon = Icon(20.0, 1.5, "R 7 7 9 9 1.5 M 13 7 V 4.5 H 4 V 13.5 H 7");
pub const CLEAR: Icon = Icon(20.0, 1.5, "R 3.5 3.5 13 13 2 M 7.5 7.5 L 12.5 12.5 M 12.5 7.5 L 7.5 12.5");
pub const EXPORT: Icon =
    Icon(20.0, 1.5, "M 10 12.5 V 3.5 M 6.5 7 L 10 3.5 L 13.5 7 M 4 11.5 V 16.5 H 16 V 11.5");
pub const CLOSE: Icon = Icon(20.0, 1.8, "M 5.5 5.5 L 14.5 14.5 M 14.5 5.5 L 5.5 14.5");

pub const HOME: Icon =
    Icon(16.0, 1.6, "M 2.5 7.5 L 8 2.8 L 13.5 7.5 V 13.5 H 9.7 V 9.8 H 6.3 V 13.5 H 2.5 Z");
pub const GRID: Icon =
    Icon(16.0, 1.6, "R 2.2 2.5 4.8 4.8 1 R 9 2.5 4.8 4.8 1 R 2.2 9 4.8 4.8 1 R 9 9 4.8 4.8 1");
pub const PLAY: Icon = Icon(16.0, 1.6, "M 5 3.2 L 13 8 L 5 12.8 Z");
pub const SEARCH: Icon = Icon(16.0, 1.6, "O 7.2 7.2 4.4 M 10.5 10.5 L 14 14");
pub const SPARK: Icon =
    Icon(16.0, 1.6, "M 8 2.2 L 9.4 6 L 13.2 7.4 L 9.4 8.8 L 8 12.6 L 6.6 8.8 L 2.8 7.4 L 6.6 6 Z");
pub const BOOK: Icon = Icon(
    16.0,
    1.6,
    "M 3 2.8 H 7.2 C 8.2 2.8 9 3.4 9 4.4 V 13.5 C 9 12.7 8.3 12.1 7.4 12.1 H 3 Z \
     M 13 2.8 H 8.8 C 7.8 2.8 7 3.4 7 4.4 V 13.5 C 7 12.7 7.7 12.1 8.6 12.1 H 13 Z",
);

pub const CARD_DRAW: Icon = Icon(
    24.0,
    1.8,
    "M 12 3 L 20 7.5 V 16.5 L 12 21 L 4 16.5 V 7.5 Z M 12 7 L 16.5 9.6 M 7.5 9.6 V 14.4 M 12 17 L 16.5 14.4",
);
pub const CARD_SPECTRA: Icon =
    Icon(24.0, 1.8, "M 2 18 H 6 L 8 9 L 10 18 L 12 5 L 14 18 L 16 12 L 18 18 H 22");
pub const CARD_LOOKUP: Icon =
    Icon(24.0, 1.8, "O 10.5 10.5 6.5 M 15.5 15.5 L 21 21 M 8.5 10.5 H 12.5 M 10.5 8.5 V 12.5");
pub const CARD_ASSIGN: Icon = Icon(
    24.0,
    1.8,
    "O 6.5 6.5 3 O 17.5 17.5 3 M 9.5 6.5 H 13.5 C 15.7 6.5 17.5 8.3 17.5 10.5 V 14.5 \
     M 14.5 17.5 H 10.5 C 8.3 17.5 6.5 15.7 6.5 13.5 V 9.5",
);
pub const CARD_REPORT: Icon =
    Icon(24.0, 1.8, "M 6 3 H 14 L 19 8 V 21 H 6 Z M 14 3 V 8 H 19 M 9 14 L 11 16 L 15 12");
pub const CARD_AI: Icon =
    Icon(24.0, 1.8, "M 12 3 L 14.3 9.7 L 21 12 L 14.3 14.3 L 12 21 L 9.7 14.3 L 3 12 L 9.7 9.7 Z");
pub const LOGO: Icon = Icon(
    28.0,
    2.0,
    "M 14 3 L 23.5 8.5 V 19.5 L 14 25 L 4.5 19.5 V 8.5 Z \
     M 14 7.5 L 19.6 10.7 V 17.3 L 14 20.5 L 8.4 17.3 V 10.7 Z @ 14 14 2.2",
);

impl Icon {
    /// Draw it as large as fits in this square.
    pub fn paint(self, p: &Painter, rect: Rect, color: Color32) {
        let zoom = rect.width().min(rect.height()) / self.0;
        let corner = rect.center() - vec2(self.0, self.0) * zoom / 2.0;
        let at = |x: f32, y: f32| corner + vec2(x, y) * zoom;
        let stroke = Stroke::new((self.1 * zoom).max(1.0), color);
        let mut words = self.2.split_ascii_whitespace().peekable();
        let mut line: Vec<Pos2> = Vec::new();
        let (mut x, mut y) = (0.0, 0.0);
        let finish = |line: &mut Vec<Pos2>, closed: bool| {
            let points = std::mem::take(line);
            // Piece by piece with round joints, as the original icons have; sharp corners would
            // grow spikes.
            for pair in points.windows(2) {
                p.line_segment([pair[0], pair[1]], stroke);
            }
            if let ([first, .., last], true) = (points.as_slice(), closed) {
                p.line_segment([*last, *first], stroke);
            }
            if points.len() > 1 {
                for c in &points {
                    p.circle_filled(*c, stroke.width / 2.0, color);
                }
            }
        };
        while let Some(command) = words.next() {
            let mut number = || words.next().and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
            match command {
                "M" => {
                    finish(&mut line, false);
                    (x, y) = (number(), number());
                    line.push(at(x, y));
                }
                "L" => {
                    (x, y) = (number(), number());
                    line.push(at(x, y));
                }
                "H" => {
                    x = number();
                    line.push(at(x, y));
                }
                "V" => {
                    y = number();
                    line.push(at(x, y));
                }
                "C" => {
                    let points = [at(x, y), at(number(), number()), at(number(), number())];
                    (x, y) = (number(), number());
                    let end = at(x, y);
                    for i in 1..=10_u8 {
                        let t = f32::from(i) / 10.0;
                        let u = 1.0 - t;
                        let [a, b, c] = points.map(Pos2::to_vec2);
                        let v = a * (u * u * u)
                            + b * (3.0 * u * u * t)
                            + c * (3.0 * u * t * t)
                            + end.to_vec2() * (t * t * t);
                        line.push(v.to_pos2());
                    }
                }
                "Z" => finish(&mut line, true),
                "F" => {
                    p.add(Shape::convex_polygon(line.clone(), color, Stroke::NONE));
                    finish(&mut line, true);
                }
                "O" | "@" => {
                    finish(&mut line, false);
                    let (middle, r) = (at(number(), number()), number() * zoom);
                    if command == "@" {
                        p.circle_filled(middle, r, color);
                    } else {
                        p.circle_stroke(middle, r, stroke);
                    }
                }
                "R" => {
                    finish(&mut line, false);
                    let min = at(number(), number());
                    let size = vec2(number(), number()) * zoom;
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let radius = CornerRadius::same((number() * zoom).round() as u8);
                    p.rect_stroke(Rect::from_min_size(min, size), radius, stroke, StrokeKind::Middle);
                }
                other => debug_assert!(false, "unknown command {other}"),
            }
        }
        finish(&mut line, false);
    }
}

/// The picture at the right of Home: a molecule above a spectrum.
pub fn hero(p: &Painter, rect: Rect, ink: Color32, accent: Color32) {
    let lines = Icon(
        210.0,
        1.5,
        "M 56 36 L 78 49 V 75 L 56 88 L 34 75 V 49 Z M 40 53 V 71 M 56 42 L 72 51 M 56 82 L 72 73 \
         M 78 62 H 104 M 126 36 L 148 49 V 75 L 126 88 L 104 75 V 49 Z M 148 49 L 170 36",
    );
    let trace = Icon(
        210.0,
        1.9,
        "M 14 128 H 48 L 52 124 L 56 128 H 76 L 80 96 L 83 128 L 87 104 L 91 128 H 118 L 122 86 \
         L 126 128 H 144 L 148 111 L 152 128 H 196 @ 170 36 4",
    );
    // The view box is wider than it is high.
    let square = Rect::from_min_size(pos2(rect.left(), rect.top()), vec2(rect.width(), rect.width()));
    lines.paint(p, square, ink);
    trace.paint(p, square, accent);
}
