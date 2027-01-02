use asciiwm::config::DecorationConfig;
use asciiwm::text;

use crate::decorations::blend;

struct Shape {
    face: char,
    wide: i32,
    rows: [u8; 7],
}

const fn shape(face: char, wide: i32, rows: [u8; 7]) -> Shape {
    Shape { face, wide, rows }
}

#[rustfmt::skip]
const SHAPES: &[Shape] = &[
    shape(' ', 2, [0; 7]),
    shape('A', 5, [14, 17, 17, 31, 17, 17, 17]),
    shape('B', 5, [30, 17, 17, 30, 17, 17, 30]),
    shape('C', 5, [14, 17, 16, 16, 16, 17, 14]),
    shape('D', 5, [30, 17, 17, 17, 17, 17, 30]),
    shape('E', 5, [31, 16, 16, 30, 16, 16, 31]),
    shape('F', 5, [31, 16, 16, 30, 16, 16, 16]),
    shape('G', 5, [14, 17, 16, 23, 17, 17, 14]),
    shape('H', 5, [17, 17, 17, 31, 17, 17, 17]),
    shape('I', 3, [7, 2, 2, 2, 2, 2, 7]),
    shape('J', 5, [7, 2, 2, 2, 2, 18, 12]),
    shape('K', 5, [17, 18, 20, 24, 20, 18, 17]),
    shape('L', 5, [16, 16, 16, 16, 16, 16, 31]),
    shape('M', 5, [17, 27, 21, 21, 17, 17, 17]),
    shape('N', 5, [17, 25, 21, 19, 17, 17, 17]),
    shape('O', 5, [14, 17, 17, 17, 17, 17, 14]),
    shape('P', 5, [30, 17, 17, 30, 16, 16, 16]),
    shape('Q', 5, [14, 17, 17, 17, 21, 18, 13]),
    shape('R', 5, [30, 17, 17, 30, 20, 18, 17]),
    shape('S', 5, [15, 16, 16, 14, 1, 1, 30]),
    shape('T', 5, [31, 4, 4, 4, 4, 4, 4]),
    shape('U', 5, [17, 17, 17, 17, 17, 17, 14]),
    shape('V', 5, [17, 17, 17, 17, 17, 10, 4]),
    shape('W', 5, [17, 17, 17, 21, 21, 21, 10]),
    shape('X', 5, [17, 17, 10, 4, 10, 17, 17]),
    shape('Y', 5, [17, 17, 10, 4, 4, 4, 4]),
    shape('Z', 5, [31, 1, 2, 4, 8, 16, 31]),
    shape('0', 4, [6, 9, 9, 9, 9, 9, 6]),
    shape('1', 3, [2, 6, 2, 2, 2, 2, 7]),
    shape('2', 4, [6, 9, 1, 2, 4, 8, 15]),
    shape('3', 4, [6, 9, 1, 6, 1, 9, 6]),
    shape('4', 4, [9, 9, 9, 15, 1, 1, 1]),
    shape('5', 4, [15, 8, 8, 14, 1, 9, 6]),
    shape('6', 4, [6, 9, 8, 14, 9, 9, 6]),
    shape('7', 4, [15, 1, 1, 2, 2, 4, 4]),
    shape('8', 4, [6, 9, 9, 6, 9, 9, 6]),
    shape('9', 4, [6, 9, 9, 7, 1, 9, 6]),
    shape('.', 1, [0, 0, 0, 0, 0, 0, 1]),
    shape(',', 2, [0, 0, 0, 0, 0, 1, 2]),
    shape(':', 1, [0, 0, 1, 0, 0, 1, 0]),
    shape(';', 2, [0, 0, 1, 0, 0, 1, 2]),
    shape('!', 1, [1, 1, 1, 1, 1, 0, 1]),
    shape('?', 4, [6, 9, 1, 2, 2, 0, 2]),
    shape('-', 3, [0, 0, 0, 7, 0, 0, 0]),
    shape('_', 4, [0, 0, 0, 0, 0, 0, 15]),
    shape('+', 3, [0, 0, 2, 7, 2, 0, 0]),
    shape('=', 3, [0, 0, 7, 0, 7, 0, 0]),
    shape('/', 4, [1, 1, 2, 2, 4, 8, 8]),
    shape('\\', 4, [8, 8, 4, 4, 2, 1, 1]),
    shape('|', 1, [1; 7]),
    shape('(', 2, [1, 2, 2, 2, 2, 2, 1]),
    shape(')', 2, [2, 1, 1, 1, 1, 1, 2]),
    shape('[', 2, [3, 2, 2, 2, 2, 2, 3]),
    shape(']', 2, [3, 1, 1, 1, 1, 1, 3]),
    shape('{', 3, [1, 2, 2, 4, 2, 2, 1]),
    shape('}', 3, [4, 2, 2, 1, 2, 2, 4]),
    shape('<', 3, [0, 1, 2, 4, 2, 1, 0]),
    shape('>', 3, [0, 4, 2, 1, 2, 4, 0]),
    shape('\'', 1, [1, 1, 0, 0, 0, 0, 0]),
    shape('"', 3, [5, 5, 0, 0, 0, 0, 0]),
    shape('`', 2, [2, 1, 0, 0, 0, 0, 0]),
    shape('^', 3, [2, 5, 0, 0, 0, 0, 0]),
    shape('~', 5, [0, 0, 8, 21, 2, 0, 0]),
    shape('*', 3, [0, 5, 2, 7, 2, 5, 0]),
    shape('#', 5, [10, 10, 31, 10, 31, 10, 10]),
    shape('%', 5, [24, 25, 2, 4, 8, 19, 3]),
    shape('&', 5, [12, 18, 20, 8, 21, 18, 13]),
    shape('@', 5, [14, 17, 23, 21, 23, 16, 14]),
    shape('$', 5, [4, 15, 20, 14, 5, 30, 4]),
    shape('\u{b7}', 1, [0, 0, 0, 1, 0, 0, 0]),
];

const INKS: [char; 5] = ['#', '%', '&', '8', '@'];
const MOST: usize = 1024;
const WORD_PT: f32 = 18.0;

#[derive(Clone, Copy)]
struct Dot {
    x: f32,
    y: f32,
    gap: f32,
    size: f32,
}

const DOTS: [Dot; 2] = [
    Dot {
        x: 2.8,
        y: 3.2,
        gap: 2.6,
        size: 7.0,
    },
    Dot {
        x: 2.4,
        y: 3.1,
        gap: 2.2,
        size: 6.2,
    },
];

impl Dot {
    fn tall(self) -> f32 {
        6.0 * self.y + self.size
    }
}

pub(crate) struct Letters {
    pub w: i32,
    pub ink: Vec<u8>,
}

impl Letters {
    pub fn paint(&self, pixels: &mut [u8], stride: i32, x: i32, color: [u8; 4]) {
        for (n, &ink) in self.ink.iter().enumerate() {
            let (n, across) = (n as i32, x + n as i32 % self.w);
            if (0..stride).contains(&across) {
                let at = ((n / self.w * stride + across) * 4) as usize;
                blend(&mut pixels[at..][..4], color, ink);
            }
        }
    }
}

enum Piece {
    Letter(&'static Shape),
    Word(String),
}

fn plain(c: char) -> char {
    match c {
        '\u{c0}'..='\u{c5}' | '\u{100}' | '\u{102}' | '\u{104}' => 'A',
        '\u{c7}' | '\u{106}' | '\u{108}' | '\u{10a}' | '\u{10c}' => 'C',
        '\u{10e}' | '\u{110}' => 'D',
        '\u{c8}'..='\u{cb}' | '\u{112}' | '\u{114}' | '\u{116}' | '\u{118}' | '\u{11a}' => 'E',
        '\u{11c}' | '\u{11e}' | '\u{120}' | '\u{122}' => 'G',
        '\u{cc}'..='\u{cf}' | '\u{128}' | '\u{12a}' | '\u{12e}' | '\u{130}' => 'I',
        '\u{139}' | '\u{13b}' | '\u{13d}' | '\u{141}' => 'L',
        '\u{d1}' | '\u{143}' | '\u{145}' | '\u{147}' => 'N',
        '\u{d2}'..='\u{d6}' | '\u{d8}' | '\u{14c}' | '\u{150}' => 'O',
        '\u{154}' | '\u{158}' => 'R',
        '\u{15a}' | '\u{15e}' | '\u{160}' | '\u{218}' => 'S',
        '\u{162}' | '\u{164}' | '\u{21a}' => 'T',
        '\u{d9}'..='\u{dc}' | '\u{16a}' | '\u{16e}' | '\u{170}' | '\u{172}' => 'U',
        '\u{dd}' | '\u{178}' => 'Y',
        '\u{179}' | '\u{17b}' | '\u{17d}' => 'Z',
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        '\u{2018}' | '\u{2019}' | '\u{2032}' => '\'',
        '\u{201c}' | '\u{201d}' | '\u{2033}' => '"',
        '\u{2022}' | '\u{2219}' | '\u{22c5}' => '\u{b7}',
        c if c.is_whitespace() => ' ',
        c => c,
    }
}

fn shapes_of(c: char) -> Option<Vec<&'static Shape>> {
    if c == '\u{2026}' {
        return Some(vec![find('.')?; 3]);
    }
    c.to_uppercase().map(|c| find(plain(c))).collect()
}

fn find(c: char) -> Option<&'static Shape> {
    SHAPES.iter().find(|s| s.face == c)
}

fn pieces(title: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut spaces = 0;
    for c in title.trim().chars().take(MOST) {
        match shapes_of(c) {
            Some(shapes) => {
                spaces = if c.is_whitespace() { spaces + 1 } else { 0 };
                out.extend(shapes.into_iter().map(Piece::Letter));
            }
            None => {
                let before = out.len() - spaces;
                if let Some(Piece::Word(word)) = before.checked_sub(1).and_then(|n| out.get_mut(n))
                {
                    word.extend(std::iter::repeat_n(' ', spaces));
                    word.push(c);
                    out.truncate(before);
                } else {
                    out.push(Piece::Word(c.to_string()));
                }
                spaces = 0;
            }
        }
    }
    out
}

struct Pen<'a> {
    dot: Dot,
    s: f32,
    h: i32,
    config: &'a DecorationConfig,
}

impl Pen<'_> {
    fn word_px(&self) -> f32 {
        WORD_PT * self.s
    }

    fn width(&self, piece: &Piece) -> f32 {
        let gap = self.dot.gap * self.s;
        match piece {
            Piece::Letter(shape) => shape.wide as f32 * self.dot.x * self.s + gap,
            Piece::Word(word) => {
                let config = self.config;
                text::measure(word, &config.font, self.word_px(), config.font_weight) as f32 + gap
            }
        }
    }

    fn cut(&self, all: Vec<Piece>, room: f32) -> Vec<Piece> {
        let Some(end) = find('.') else {
            return Vec::new();
        };
        let room = room - 3.0 * self.width(&Piece::Letter(end));
        let (mut kept, mut used) = (Vec::new(), 0.0);
        for piece in all {
            let w = self.width(&piece);
            if used + w <= room {
                used += w;
                kept.push(piece);
                continue;
            }
            if let Piece::Word(word) = piece {
                let config = self.config;
                let left = (room - used - self.dot.gap * self.s) as i32;
                let (word, _) = text::fit_text(
                    &word,
                    &config.font,
                    self.word_px(),
                    config.font_weight,
                    left,
                );
                let word = word.trim_end_matches('\u{2026}');
                if !word.is_empty() {
                    kept.push(Piece::Word(word.to_owned()));
                }
            }
            break;
        }
        while matches!(kept.last(), Some(Piece::Letter(shape)) if shape.face == ' ') {
            kept.pop();
        }
        if !kept.is_empty() {
            kept.extend((0..3).map(|_| Piece::Letter(end)));
        }
        kept
    }

    fn mask(&self, word: &str, w: i32, h: i32, px: f32, x: i32) -> Vec<u8> {
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let config = self.config;
        text::rasterize_into(
            &mut pixels,
            w,
            h,
            word,
            &config.font,
            px,
            config.font_weight,
            [255; 4],
            x,
        );
        pixels.chunks_exact(4).map(|p| p[3]).collect()
    }

    fn stamps(&self) -> (i32, Vec<Vec<u8>>) {
        let px = self.dot.size * self.s;
        let side = (px * 1.5).ceil() as i32 | 1;
        let stamps = INKS.map(|c| {
            let from = self.mask(c.encode_utf8(&mut [0; 4]), side, side, px, side / 4);
            let mut to = vec![0u8; from.len()];
            let inked = || (0..side * side).filter(|&i| from[i as usize] > 0);
            let middle = |at: fn(i32, i32) -> i32| {
                let (lo, hi) = inked().fold((side, 0), |(lo, hi), i| {
                    (lo.min(at(i, side)), hi.max(at(i, side)))
                });
                side / 2 - (lo + hi) / 2
            };
            let (dx, dy) = (middle(|i, n| i % n), middle(|i, n| i / n));
            for i in inked() {
                let (x, y) = (i % side + dx, i / side + dy);
                if (0..side).contains(&x) && (0..side).contains(&y) {
                    let ink = u16::from(from[i as usize]) * 7 / 5;
                    to[(y * side + x) as usize] = ink.min(255) as u8;
                }
            }
            to
        });
        (side, stamps.into())
    }

    fn draw(&self, pieces: &[Piece]) -> Letters {
        let gap = self.dot.gap * self.s;
        let widths: Vec<f32> = pieces.iter().map(|p| self.width(p)).collect();
        let w = (widths.iter().sum::<f32>() - gap + 2.0 * self.s).ceil() as i32;
        let (step_x, step_y) = (self.dot.x * self.s, self.dot.y * self.s);
        let (side, stamps) = self.stamps();
        let mut ink = vec![0u8; (w * self.h) as usize];
        let stamp = |ink: &mut [u8], cx: f32, cy: f32, n: usize, over: Option<&[u8]>| {
            let (x0, y0) = (cx.round() as i32 - side / 2, cy.round() as i32 - side / 2);
            for j in 0.max(-y0)..side.min(self.h - y0) {
                for i in 0.max(-x0)..side.min(w - x0) {
                    let at = ((y0 + j) * w + x0 + i) as usize;
                    let v = u16::from(stamps[n % stamps.len()][(j * side + i) as usize]);
                    let v = over.map_or(v, |mask| v * u16::from(mask[at]) / 255) as u8;
                    ink[at] = ink[at].max(v);
                }
            }
        };
        let top = self.h as f32 / 2.0 - 3.0 * step_y;
        let mut x = self.s;
        for (n, (piece, wide)) in pieces.iter().zip(&widths).enumerate() {
            match piece {
                Piece::Letter(shape) => {
                    for (r, row) in shape.rows.iter().enumerate() {
                        for c in (0..shape.wide).filter(|c| row >> (shape.wide - 1 - c) & 1 == 1) {
                            let cx = x + (c as f32 + 0.5) * step_x;
                            let kind = r * 3 + c as usize * 2 + n;
                            stamp(&mut ink, cx, top + r as f32 * step_y, kind, None);
                        }
                    }
                }
                Piece::Word(word) => {
                    let mask = self.mask(word, w, self.h, self.word_px(), x as i32);
                    for (v, m) in ink.iter_mut().zip(&mask) {
                        *v = (*v).max((u16::from(*m) * 9 / 20) as u8);
                    }
                    let (rows, cols) = (self.h as f32 / step_y, wide / step_x);
                    for r in 0..rows as usize + 1 {
                        for c in 0..cols as usize + 1 {
                            let (cx, cy) = (x + c as f32 * step_x, r as f32 * step_y);
                            stamp(&mut ink, cx, cy, r * 3 + c * 2, Some(&mask));
                        }
                    }
                }
            }
            x += wide;
        }
        Letters { w, ink }
    }
}

pub(crate) fn write(
    title: &str,
    room: i32,
    h: i32,
    s: i32,
    config: &DecorationConfig,
) -> Option<Letters> {
    let all = pieces(title);
    if all.is_empty() {
        return None;
    }
    let s = s as f32;
    let room = room as f32 - 2.0 * s;
    let pens = DOTS.map(|dot| Pen { dot, s, h, config });
    let mut fits = pens.iter().filter(|p| p.dot.tall() * s <= h as f32);
    let small = fits.clone().next_back()?;
    let fitting = fits.find(|p| all.iter().map(|a| p.width(a)).sum::<f32>() <= room);
    if let Some(pen) = fitting {
        return Some(pen.draw(&all));
    }
    let some = small.cut(all, room);
    (!some.is_empty()).then(|| small.draw(&some))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> DecorationConfig {
        let (loaded, scanned) = std::sync::mpsc::channel();
        text::warm_fonts(move || {
            let _ = loaded.send(());
        });
        scanned
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the font scan finishes");
        DecorationConfig {
            font: "monospace".into(),
            ..DecorationConfig::default()
        }
    }

    fn spelled(title: &str) -> String {
        (pieces(title).iter())
            .map(|p| match p {
                Piece::Letter(shape) => shape.face.to_string(),
                Piece::Word(word) => format!("<{word}>"),
            })
            .collect()
    }

    #[test]
    fn every_shape_fits_its_width_and_is_there_once() {
        for (n, shape) in SHAPES.iter().enumerate() {
            assert!(
                shape.rows.iter().all(|r| r >> shape.wide == 0),
                "{}",
                shape.face
            );
            assert!(
                SHAPES[n + 1..].iter().all(|s| s.face != shape.face),
                "{}",
                shape.face
            );
        }
        assert!((' '..='~').all(|c| shapes_of(c).is_some()));
    }

    #[test]
    fn accents_and_dashes_become_plain_and_other_scripts_stay_whole() {
        assert_eq!(
            spelled(" Caf\u{e9} \u{2014} stra\u{df}e\u{2026} "),
            "CAFE - STRASSE..."
        );
        assert_eq!(
            spelled("a \u{65e5}\u{672c} \u{8a9e} b"),
            "A <\u{65e5}\u{672c} \u{8a9e}> B"
        );
        assert_eq!(spelled("\u{661f}"), "<\u{661f}>");
        assert_eq!(spelled(" \t "), "");
    }

    #[test]
    fn a_title_never_leaves_its_room() {
        let config = config();
        let long = "Volatility 90 Index \u{65e5}\u{672c}\u{8a9e} ".repeat(6);
        for title in [
            "i",
            "~: hermes - hermes",
            long.as_str(),
            "\u{65e5}\u{672c}\u{8a9e}\u{65e5}\u{672c}\u{8a9e}",
        ] {
            for s in 1..4 {
                for room in [0, 5, 40, 90, 333, 900] {
                    if let Some(got) = write(title, room * s, 30 * s, s, &config) {
                        assert!(got.w <= room * s, "{title} {room} {s}: {}", got.w);
                        assert_eq!(got.ink.len(), (got.w * 30 * s) as usize);
                    }
                }
            }
        }
        assert!(write("hermes", 900, 16, 1, &config).is_none());
        assert!(write("", 900, 30, 1, &config).is_none());
    }

    #[test]
    fn letters_are_inked() {
        let config = config();
        let got = write("hermes", 900, 30, 1, &config).expect("it fits");
        if text::measure("#", &config.font, 7.4, config.font_weight) > 0 {
            assert!(got.ink.iter().filter(|&&v| v > 120).count() > 300);
        }
    }
}
