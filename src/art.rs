//! Dessin des cartes, des dos et des tables, entièrement en tracés vectoriels.
//! Une carte est dessinée dans un repère de 100 × 140.
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Point, RadialGradient,
    Rect, SpreadMode, Stroke, Transform,
};

pub const CARD_W: f32 = 100.0;
pub const RADIUS: f32 = 7.0;
pub const SERIF: &[u8] = include_bytes!("../assets/fonts/YoungSerif-Regular.ttf");

const PAPER: u32 = 0xFCFAF5;
const GOLD: u32 = 0xE0A93B;
const GOLD_D: u32 = 0xA8701C;
const SKIN: u32 = 0xF3CFAE;
const INK: u32 = 0x23202B;

pub fn rgb(c: u32) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255)
}

/// Lit un tracé « M L C Q Z » en coordonnées absolues.
pub fn path(d: &str) -> Path {
    let mut b = PathBuilder::new();
    let mut nums: Vec<f32> = Vec::new();
    let mut cmd = ' ';
    let flush = |b: &mut PathBuilder, cmd: char, n: &mut Vec<f32>| {
        match cmd {
            'M' => b.move_to(n[0], n[1]),
            'L' => n.chunks(2).for_each(|p| b.line_to(p[0], p[1])),
            'Q' => n.chunks(4).for_each(|p| b.quad_to(p[0], p[1], p[2], p[3])),
            'C' => n.chunks(6).for_each(|p| b.cubic_to(p[0], p[1], p[2], p[3], p[4], p[5])),
            'Z' => b.close(),
            _ => {}
        }
        n.clear();
    };
    for tok in d.split_whitespace() {
        let c = tok.chars().next().unwrap();
        if c.is_ascii_uppercase() {
            flush(&mut b, cmd, &mut nums);
            cmd = c;
            if tok.len() > 1 {
                nums.push(tok[1..].parse().unwrap());
            }
        } else {
            nums.push(tok.parse().unwrap());
        }
    }
    flush(&mut b, cmd, &mut nums);
    b.finish().unwrap()
}

pub struct Canvas {
    pub pm: Pixmap,
    pub t: Transform,
    pub mask: Option<Mask>,
}

impl Canvas {
    pub fn new(w: u32, h: u32, scale: f32) -> Self {
        Canvas { pm: Pixmap::new(w.max(1), h.max(1)).unwrap(), t: Transform::from_scale(scale, scale), mask: None }
    }
    pub fn fill_c(&mut self, p: &Path, c: Color) {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color(c);
        self.pm.fill_path(p, &paint, FillRule::Winding, self.t, self.mask.as_ref());
    }
    pub fn fill(&mut self, p: &Path, c: u32) {
        self.fill_c(p, rgb(c));
    }
    pub fn stroke_a(&mut self, p: &Path, c: u32, w: f32, a: f32) {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        let mut col = rgb(c);
        col.set_alpha(a);
        paint.set_color(col);
        let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.pm.stroke_path(p, &paint, &s, self.t, self.mask.as_ref());
    }
    pub fn stroke(&mut self, p: &Path, c: u32, w: f32) {
        self.stroke_a(p, c, w, 1.0);
    }
    pub fn d(&mut self, d: &str, c: u32) {
        self.fill(&path(d), c);
    }
    pub fn dl(&mut self, d: &str, c: u32, w: f32) {
        self.stroke(&path(d), c, w);
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, c: u32) {
        self.fill(&PathBuilder::from_circle(x, y, r).unwrap(), c);
    }
    pub fn oval(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: u32) {
        self.fill(&PathBuilder::from_oval(Rect::from_ltrb(x - rx, y - ry, x + rx, y + ry).unwrap()).unwrap(), c);
    }
    pub fn with(&mut self, t: Transform, f: impl FnOnce(&mut Canvas)) {
        let old = self.t;
        self.t = old.pre_concat(t);
        f(self);
        self.t = old;
    }
    pub fn clip(&mut self, p: &Path) {
        let mut m = Mask::new(self.pm.width(), self.pm.height()).unwrap();
        m.fill_path(p, FillRule::Winding, true, self.t);
        self.mask = Some(m);
    }
    pub fn suit(&mut self, s: u8, x: f32, y: f32, size: f32, c: u32) {
        self.with(Transform::from_translate(x, y).pre_scale(size, size), |k| k.fill(&suit_path(s), c));
    }
    /// Texte centré sur `x`, posé sur la ligne `y` ; `sx` resserre les lettres.
    pub fn text(&mut self, s: &str, x: f32, y: f32, size: f32, sx: f32, c: u32) {
        let (p, w) = glyphs(s);
        if let Some(p) = p {
            let t = Transform::from_translate(x - w * size * sx / 2.0, y).pre_scale(size * sx, -size);
            self.with(t, |k| k.fill(&p, c));
        }
    }
}

struct Outline(PathBuilder, f32, f32);
impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x * self.2 + self.1, y * self.2);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x * self.2 + self.1, y * self.2);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let s = self.2;
        self.0.quad_to(a * s + self.1, b * s, x * s + self.1, y * s);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let s = self.2;
        self.0.cubic_to(a * s + self.1, b * s, c * s + self.1, d * s, x * s + self.1, y * s);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// Contours d'un texte (corps de 1) et sa largeur.
fn glyphs(s: &str) -> (Option<Path>, f32) {
    let face = ttf_parser::Face::parse(SERIF, 0).unwrap();
    let k = 1.0 / face.units_per_em() as f32;
    let mut o = Outline(PathBuilder::new(), 0.0, k);
    for ch in s.chars() {
        // Chiffres alignés, tous de la même hauteur.
        let lining = ch.to_digit(10).and_then(|d| {
            let n = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"][d as usize];
            face.glyph_index_by_name(&format!("{n}.lf"))
        });
        if let Some(g) = lining.or_else(|| face.glyph_index(ch)) {
            face.outline_glyph(g, &mut o);
            o.1 += face.glyph_hor_advance(g).unwrap_or(0) as f32 * k;
        }
    }
    (o.0.finish(), o.1)
}

pub fn suit_path(s: u8) -> Path {
    match s {
        0 => path(
            "M0 -.5 C.1 -.3 .47 -.1 .47 .15 C.47 .3 .36 .37 .25 .37 C.15 .37 .07 .32 .035 .24 C.045 .36 .09 .44 .18 .5 L-.18 .5 C-.09 .44 -.045 .36 -.035 .24 C-.07 .32 -.15 .37 -.25 .37 C-.36 .37 -.47 .3 -.47 .15 C-.47 -.1 -.1 -.3 0 -.5 Z",
        ),
        1 => path(
            "M0 .47 C-.12 .28 -.48 .08 -.48 -.2 C-.48 -.37 -.37 -.46 -.25 -.46 C-.13 -.46 -.04 -.38 0 -.27 C.04 -.38 .13 -.46 .25 -.46 C.37 -.46 .48 -.37 .48 -.2 C.48 .08 .12 .28 0 .47 Z",
        ),
        2 => {
            let mut b = PathBuilder::new();
            b.push_circle(0.0, -0.255, 0.235);
            b.push_circle(-0.255, 0.1, 0.235);
            b.push_circle(0.255, 0.1, 0.235);
            b.push_circle(0.0, 0.0, 0.15);
            b.push_path(&path("M.035 .05 C.045 .32 .09 .43 .18 .5 L-.18 .5 C-.09 .43 -.045 .32 -.035 .05 Z"));
            b.finish().unwrap()
        }
        _ => path(
            "M0 -.5 C.1 -.32 .25 -.13 .4 0 C.25 .13 .1 .32 0 .5 C-.1 .32 -.25 .13 -.4 0 C-.25 -.13 -.1 -.32 0 -.5 Z",
        ),
    }
}

pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let k = r * 0.4477;
    let (x2, y2) = (x + w, y + h);
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x2 - r, y);
    b.cubic_to(x2 - k, y, x2, y + k, x2, y + r);
    b.line_to(x2, y2 - r);
    b.cubic_to(x2, y2 - k, x2 - k, y2, x2 - r, y2);
    b.line_to(x + r, y2);
    b.cubic_to(x + k, y2, x, y2 - k, x, y2 - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + k, x + k, y, x + r, y);
    b.close();
    b.finish().unwrap()
}

pub fn suit_color(suit: u8, four: bool) -> u32 {
    match (suit, four) {
        (1, _) | (3, false) => 0xC4242E,
        (3, true) => 0x1F6FBF,
        (2, true) => 0x1E7B45,
        _ => INK,
    }
}

pub fn rank_label(r: u8) -> &'static str {
    ["", "A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "V", "D", "R"][r as usize]
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// Grands signes au centre au lieu des dessins traditionnels.
    pub simple: bool,
    /// Une teinte différente pour chacune des quatre couleurs.
    pub four: bool,
    pub back: u8,
}

pub fn card_face(suit: u8, rank: u8, w: u32, h: u32, look: Look) -> Pixmap {
    let mut k = Canvas::new(w, h, w as f32 / CARD_W);
    let body = rrect(0.4, 0.4, 99.2, 139.2, RADIUS);
    k.fill(&body, PAPER);
    k.stroke_a(&body, 0x3A2F25, 0.8, 0.35);
    let col = suit_color(suit, look.four);
    let half = |k: &mut Canvas| {
        let sx = if rank == 10 { 0.74 } else { 0.95 };
        k.text(rank_label(rank), 14.5, 27.0, 27.0, sx, col);
        k.suit(suit, 34.0, 17.2, 14.5, col);
    };
    half(&mut k);
    k.with(Transform::from_rotate_at(180.0, 50.0, 70.0), half);
    if look.simple {
        k.suit(suit, 50.0, 72.0, 50.0, col);
        return k.pm;
    }
    match rank {
        1 => {
            k.suit(suit, 50.0, 70.0, 46.0, col);
            if suit == 0 {
                k.suit(0, 50.0, 71.0, 27.0, PAPER);
                k.suit(0, 50.0, 71.5, 18.0, GOLD);
            }
        }
        2..=10 => {
            for &(x, y) in pips(rank) {
                let (px, py) = (50.0 + x * 18.5, 70.0 + y * 28.5);
                let rot = if y > 0.01 { 180.0 } else { 0.0 };
                k.with(Transform::from_translate(px, py).pre_rotate(rot), |k| k.suit(suit, 0.0, 0.0, 15.5, col));
            }
        }
        _ => court(&mut k, suit, rank, col),
    }
    k.pm
}

fn pips(r: u8) -> &'static [(f32, f32)] {
    const T: f32 = 0.34;
    match r {
        2 => &[(0., -1.), (0., 1.)],
        3 => &[(0., -1.), (0., 0.), (0., 1.)],
        4 => &[(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)],
        5 => &[(-1., -1.), (1., -1.), (0., 0.), (-1., 1.), (1., 1.)],
        6 => &[(-1., -1.), (1., -1.), (-1., 0.), (1., 0.), (-1., 1.), (1., 1.)],
        7 => &[(-1., -1.), (1., -1.), (0., -0.5), (-1., 0.), (1., 0.), (-1., 1.), (1., 1.)],
        8 => &[(-1., -1.), (1., -1.), (0., -0.5), (-1., 0.), (1., 0.), (0., 0.5), (-1., 1.), (1., 1.)],
        9 => &[(-1., -1.), (1., -1.), (-1., -T), (1., -T), (0., 0.), (-1., T), (1., T), (-1., 1.), (1., 1.)],
        _ => &[
            (-1., -1.),
            (1., -1.),
            (0., -0.67),
            (-1., -T),
            (1., -T),
            (-1., T),
            (1., T),
            (0., 0.67),
            (-1., 1.),
            (1., 1.),
        ],
    }
}

/// Figures : une demi-figure dessinée au-dessus de la ligne médiane, puis
/// répétée tête-bêche comme sur un jeu traditionnel.
fn court(k: &mut Canvas, suit: u8, rank: u8, col: u32) {
    let (robe, robe_d, second, bg) = match suit {
        0 => (0x2B4A7F, 0x1C3258, 0xB9343A, 0xEDF0F2),
        1 => (0xBE2F38, 0x8A1C28, 0x2B4A7F, 0xF9EDE4),
        2 => (0x2F6B55, 0x1D4739, 0xB9343A, 0xECF2EA),
        _ => (0xC96A24, 0x94450F, 0x2F5B7A, 0xFAF0DD),
    };
    let frame = rrect(15.0, 33.0, 70.0, 74.0, 3.0);
    k.fill(&frame, bg);
    let mask = k.mask.take();
    k.clip(&frame);
    for rot in [0.0, 180.0] {
        let t = Transform::from_translate(50.0, 70.0).pre_rotate(rot);
        // Chaque moitié s'arrête à la ligne médiane.
        k.with(t, |k| half_figure(k, suit, rank, robe, robe_d, second, col));
    }
    // Écharpe qui cache la jonction des deux moitiés.
    k.d("M15 74.5 L85 59.5 L85 65.5 L15 80.5 Z", GOLD_D);
    k.d("M15 75.3 L85 60.3 L85 64.7 L15 79.7 Z", GOLD);
    for i in 0..9 {
        let x = 18.0 + i as f32 * 8.0;
        k.suit(3, x, 77.5 - (x - 15.0) * 15.0 / 70.0, 3.6, robe_d);
    }
    k.mask = mask;
    k.stroke(&frame, GOLD_D, 0.9);
}

fn half_figure(k: &mut Canvas, suit: u8, rank: u8, robe: u32, robe_d: u32, second: u32, col: u32) {
    let hair = match suit {
        0 => 0x3B2A20,
        1 => 0xC78A3A,
        2 => 0x5A3A22,
        _ => 0x8C4A1E,
    };
    let line = 0x3A2A22;
    // Chevelure derrière la tête.
    match rank {
        13 => k.d("M-9 -26 C-13 -20 -12 -13 -14 -8 L14 -8 C12 -13 13 -20 9 -26 Z", hair),
        12 => k.d("M-8.5 -28 C-15 -23 -13 -15 -17 -8 C-14 -5 -9 -6 -7 -9 L7 -9 C9 -6 14 -5 17 -8 C13 -15 15 -23 8.5 -28 Z", hair),
        _ => k.d("M-8 -27 C-13 -24 -13 -17 -12 -13 C-10 -11.5 -8 -12 -7 -14 L7 -14 C8 -12 10 -11.5 12 -13 C13 -17 13 -24 8 -27 Z", hair),
    }
    // Buste.
    k.d("M-37 10 L-35 -2 C-30 -10 -16 -12 -7 -13 L7 -13 C16 -12 30 -10 35 -2 L37 10 Z", robe);
    k.d("M-37 10 L-35 -2 C-32 -6.5 -27 -8.8 -21.5 -10.4 L-15 10 Z", robe_d);
    k.d("M37 10 L35 -2 C32 -6.5 27 -8.8 21.5 -10.4 L15 10 Z", robe_d);
    k.dl("M-21.5 -10.4 L-15 10", GOLD, 1.3);
    k.dl("M21.5 -10.4 L15 10", GOLD, 1.3);
    for (x, y) in [(-26.5, -3.0), (26.5, -3.0)] {
        k.circle(x, y, 1.9, GOLD);
        k.circle(x, y, 0.9, second);
    }
    // Plastron.
    k.d("M-10 -12.8 L0 9 L10 -12.8 Z", second);
    k.dl("M-10 -12.8 L0 9 L10 -12.8", GOLD, 1.2);
    // Cou.
    k.d("M-3.4 -16 L-3.6 -11 C-2 -8.6 2 -8.6 3.6 -11 L3.4 -16 Z", 0xDDB08B);
    if rank == 13 {
        // Col d'hermine.
        k.d("M-15 -11.8 C-9 -15.5 9 -15.5 15 -11.8 C13 -7.4 6 -5.2 0 -5.2 C-6 -5.2 -13 -7.4 -15 -11.8 Z", 0xFFFDF6);
        k.dl("M-15 -11.8 C-13 -7.4 -6 -5.2 0 -5.2 C6 -5.2 13 -7.4 15 -11.8", line, 0.5);
        for (x, y) in [(-10.5, -10.0), (-5.5, -8.0), (5.5, -8.0), (10.5, -10.0)] {
            k.d(&format!("M{x} {} L{} {} L{} {} Z", y - 1.2, x + 0.8, y + 1.2, x - 0.8, y + 1.2), line);
        }
    } else if rank == 12 {
        // Collier.
        k.dl("M-6.5 -11.5 C-3 -7.2 3 -7.2 6.5 -11.5", GOLD, 1.3);
        k.circle(0.0, -7.2, 1.7, second);
        k.circle(0.0, -7.2, 0.8, 0xFFFFFF);
    } else {
        // Col plissé.
        for i in -3..=3 {
            k.circle(i as f32 * 2.7, -11.4 + (i as f32).abs() * -0.35, 2.0, 0xFFFDF6);
        }
        k.dl("M-9 -10.6 C-4 -8.8 4 -8.8 9 -10.6", line, 0.4);
    }
    // Visage.
    k.oval(0.0, -21.5, 6.9, 8.4, SKIN);
    k.with(Transform::from_translate(0.0, 0.0), |k| {
        for s in [-1.0, 1.0] {
            k.circle(s * 4.2, -18.6, 1.3, 0xEBB394);
            k.oval(s * 2.7, -21.9, 0.85, 0.95, line);
            k.stroke(&path(&format!("M{} -24 Q{} -25 {} -24", s * 1.4, s * 2.8, s * 4.3)), hair, 0.75);
        }
    });
    k.dl("M0 -21.6 L-0.8 -18.9 L0.4 -18.8", 0xB98560, 0.55);
    match rank {
        13 => {
            // Barbe et moustache.
            k.d("M-6.9 -21 C-7.4 -13 -4 -9.4 0 -9.2 C4 -9.4 7.4 -13 6.9 -21 C5.6 -18.4 3 -18 0 -18 C-3 -18 -5.6 -18.4 -6.9 -21 Z", hair);
            k.dl("M-2 -15.6 Q0 -14.6 2 -15.6", 0xD98A78, 1.0);
            k.dl("M-4 -16.4 C-2.6 -18 -1 -18 0 -17.2 C1 -18 2.6 -18 4 -16.4", hair, 1.5);
            // Couronne.
            k.d("M-9 -27 L-11 -36.5 L-5.6 -32 L0 -38 L5.6 -32 L11 -36.5 L9 -27 Z", GOLD);
            k.dl("M-9 -27 L-11 -36.5 L-5.6 -32 L0 -38 L5.6 -32 L11 -36.5 L9 -27", GOLD_D, 0.6);
            k.d("M-9.2 -29 C-4 -30.4 4 -30.4 9.2 -29 L8.8 -26 C4 -27.4 -4 -27.4 -8.8 -26 Z", GOLD_D);
            for (x, y) in [(-5.0, -28.2), (0.0, -28.6), (5.0, -28.2)] {
                k.circle(x, y, 1.0, second);
            }
        }
        12 => {
            k.d("M-1.9 -16.5 C-0.9 -17.4 0.9 -17.4 1.9 -16.5 C1 -15.1 -1 -15.1 -1.9 -16.5 Z", 0xC23B45);
            // Raie au milieu.
            k.d("M0 -29.6 C-6 -30 -9 -25.5 -7.2 -19.5 C-6 -24 -3 -26 0 -27 C3 -26 6 -24 7.2 -19.5 C9 -25.5 6 -30 0 -29.6 Z", hair);
            // Diadème.
            k.d("M-8 -28.2 C-7 -32 -6.4 -33 -6 -34 C-5 -32.6 -4 -32 -3 -31.8 C-2 -33.6 -1 -35.4 0 -37 C1 -35.4 2 -33.6 3 -31.8 C4 -32 5 -32.6 6 -34 C6.4 -33 7 -32 8 -28.2 C4 -29.8 -4 -29.8 -8 -28.2 Z", GOLD);
            for (x, y, r) in [(0.0, -32.4, 1.2), (-5.4, -30.8, 0.8), (5.4, -30.8, 0.8)] {
                k.circle(x, y, r, second);
            }
            for s in [-1.0, 1.0] {
                k.circle(s * 7.4, -16.6, 0.9, GOLD);
            }
            // Fleur tenue à droite.
            k.dl("M22 -8 C21 -13 22 -17 24 -21", 0x3E7A4C, 1.0);
            for a in 0..5 {
                let (s, c) = (a as f32 * 1.2566).sin_cos();
                k.circle(24.0 + c * 2.7, -23.0 + s * 2.7, 1.9, second);
            }
            k.circle(24.0, -23.0, 1.7, GOLD);
        }
        _ => {
            k.dl("M-1.9 -16.4 Q0 -15.2 1.9 -16.4", 0xC2604F, 0.9);
            // Béret et plume.
            k.d("M-9.5 -26 C-13 -31 -8 -36 0 -35 C9 -36 13 -31 9.5 -26 C5 -28.4 -5 -28.4 -9.5 -26 Z", second);
            k.d("M-9.7 -27.6 C-5 -29.8 5 -29.8 9.7 -27.6 L9.2 -25 C5 -27 -5 -27 -9.2 -25 Z", GOLD);
            k.d("M6 -30 C10 -37 18 -38 22 -34 C18 -33.4 14 -30 8 -28.6 Z", 0xFFFDF6);
            k.dl("M7 -29.4 C11 -33 16 -35 20.6 -34.4", line, 0.45);
            // Hallebarde.
            k.dl("M25.5 2 L25.5 -28", 0x7A5230, 1.4);
            k.d("M25.5 -36 L27.4 -28 L23.6 -28 Z", 0xAAB4BD);
            k.d("M26 -27 C31 -28 32 -22 30 -19 C29 -21.6 27.6 -22 26 -22 Z", 0xAAB4BD);
        }
    }
    k.suit(suit, -24.0, -26.5, 13.0, col);
}

pub struct Back {
    pub name: &'static str,
    pub level: u32,
    base: u32,
    a: u32,
    b: u32,
}
pub const BACKS: [Back; 8] = [
    Back { name: "Losanges", level: 1, base: 0x9E2B36, a: 0xC4505A, b: 0xF0C98A },
    Back { name: "Éventails", level: 1, base: 0x1F4C73, a: 0x3C76A6, b: 0xBFD9EA },
    Back { name: "Tissage", level: 3, base: 0x2D6A4F, a: 0x4B9470, b: 0xCDE6C9 },
    Back { name: "Étoiles", level: 5, base: 0x262A56, a: 0x4A4F8C, b: 0xF2D16B },
    Back { name: "Vagues", level: 8, base: 0x0F6C74, a: 0x2FA0A0, b: 0xE9F3E6 },
    Back { name: "Soleil", level: 12, base: 0xC9601E, a: 0xE58B35, b: 0xFCE3A6 },
    Back { name: "Mosaïque", level: 16, base: 0x5B2C5E, a: 0x8C4C8A, b: 0xF0C3D0 },
    Back { name: "Or noir", level: 22, base: 0x1D1B20, a: 0x3A3535, b: 0xE0B252 },
];

pub fn card_back(id: u8, w: u32, h: u32) -> Pixmap {
    let bk = &BACKS[id as usize % BACKS.len()];
    let mut k = Canvas::new(w, h, w as f32 / CARD_W);
    let body = rrect(0.4, 0.4, 99.2, 139.2, RADIUS);
    k.fill(&body, PAPER);
    k.stroke_a(&body, 0x3A2F25, 0.8, 0.35);
    let inner = rrect(5.0, 5.0, 90.0, 130.0, 4.0);
    k.fill(&inner, bk.base);
    k.clip(&inner);
    match id % 8 {
        0 => {
            for r in 0..12 {
                for c in 0..8 {
                    let (x, y) = (5.0 + c as f32 * 12.86 + (r % 2) as f32 * 6.43, 5.0 + r as f32 * 11.82);
                    k.d(&format!("M{x} {} L{} {y} L{x} {} L{} {y} Z", y - 9.5, x + 5.2, y + 9.5, x - 5.2), bk.a);
                    k.suit(3, x, y, 4.6, bk.b);
                }
            }
        }
        1 => {
            for r in 0..13 {
                for c in -1..8 {
                    let (x, y) = (12.5 + c as f32 * 15.0 + (r % 2) as f32 * 7.5, 10.0 + r as f32 * 11.0);
                    for (i, q) in [7.5f32, 5.4, 3.3, 1.2].iter().enumerate() {
                        let p = PathBuilder::from_circle(x, y, q * 1.35).unwrap();
                        k.fill(&p, if i == 0 { bk.b } else if i % 2 == 1 { bk.base } else { bk.a });
                    }
                }
            }
        }
        2 => {
            for r in 0..12 {
                for c in 0..8 {
                    let (x, y) = (5.0 + c as f32 * 12.0, 5.0 + r as f32 * 12.0);
                    let hz = (r + c) % 2 == 0;
                    for i in 0..3 {
                        let o = 2.0 + i as f32 * 4.0;
                        let col = if i == 1 { bk.b } else { bk.a };
                        let p = if hz {
                            format!("M{} {} L{} {}", x + 0.8, y + o, x + 11.2, y + o)
                        } else {
                            format!("M{} {} L{} {}", x + o, y + 0.8, x + o, y + 11.2)
                        };
                        k.dl(&p, col, if i == 1 { 1.2 } else { 2.0 });
                    }
                }
            }
        }
        3 => {
            let mut rng = crate::cards::Rng(77);
            for r in 0..9 {
                for c in 0..7 {
                    let x = 11.0 + c as f32 * 13.0 + (r % 2) as f32 * 6.5;
                    let y = 13.0 + r as f32 * 14.5;
                    star(&mut k, x, y, 2.2 + rng.f32() * 3.0, bk.b);
                    k.circle(x + 6.5, y + rng.f32() * 3.0, 0.7, bk.a);
                }
            }
        }
        4 => {
            for r in 0..18 {
                let y = 2.0 + r as f32 * 8.0;
                let mut d = format!("M-10 {y}");
                for i in 0..6 {
                    let x = -10.0 + i as f32 * 20.0;
                    d += &format!(" Q{} {} {} {y} Q{} {} {} {y}", x + 5.0, y - 7.0, x + 10.0, x + 15.0, y + 7.0, x + 20.0);
                }
                k.dl(&d, if r % 3 == 0 { bk.b } else { bk.a }, if r % 3 == 0 { 1.4 } else { 2.6 });
            }
        }
        5 => {
            for i in 0..32 {
                let (s0, c0) = (i as f32 * std::f32::consts::TAU / 32.0).sin_cos();
                let (s1, c1) = ((i as f32 + 0.5) * std::f32::consts::TAU / 32.0).sin_cos();
                k.d(&format!("M50 70 L{} {} L{} {} Z", 50. + c0 * 99., 70. + s0 * 99., 50. + c1 * 99., 70. + s1 * 99.), bk.a);
            }
            for (r, c) in [(25.0, bk.base), (22.0, bk.b), (18.0, bk.base), (15.5, bk.a), (8.0, bk.b)] {
                k.circle(50.0, 70.0, r, c);
            }
        }
        6 => {
            for r in 0..10 {
                for c in 0..7 {
                    let (x, y) = (5.0 + c as f32 * 12.86, 5.0 + r as f32 * 13.0);
                    let col = if (r + c) % 2 == 0 { bk.a } else { bk.b };
                    let (q, s) = (x + 12.86, y + 13.0);
                    if (r * 3 + c) % 4 < 2 {
                        k.d(&format!("M{x} {y} Q{q} {y} {q} {s} L{x} {s} Z"), col);
                    } else {
                        k.d(&format!("M{q} {y} Q{x} {y} {x} {s} L{q} {s} Z"), col);
                    }
                }
            }
        }
        _ => {
            for i in 0..7 {
                let o = i as f32 * 6.0;
                let p = rrect(9.0 + o, 9.0 + o * 1.5, 82.0 - 2.0 * o, 122.0 - 3.0 * o, 3.0);
                k.stroke(&p, if i % 2 == 0 { bk.b } else { bk.a }, if i % 2 == 0 { 0.8 } else { 1.8 });
            }
            star(&mut k, 50.0, 70.0, 8.0, bk.b);
        }
    }
    k.stroke(&rrect(8.0, 8.0, 84.0, 124.0, 2.6), bk.b, 0.9);
    k.mask = None;
    k.pm
}

fn star(k: &mut Canvas, x: f32, y: f32, r: f32, c: u32) {
    let q = r * 0.16;
    k.d(
        &format!(
            "M{x} {} Q{} {} {} {y} Q{} {} {x} {} Q{} {} {} {y} Q{} {} {x} {} Z",
            y - r, x + q, y - q, x + r, x + q, y + q, y + r, x - q, y + q, x - r, x - q, y - q, y - r
        ),
        c,
    );
}

pub struct Table {
    pub name: &'static str,
    pub level: u32,
    pub mid: u32,
    pub edge: u32,
}
pub const TABLES: [Table; 7] = [
    Table { name: "Feutre vert", level: 1, mid: 0x2C7A55, edge: 0x0F3B2A },
    Table { name: "Bleu nuit", level: 1, mid: 0x2D5E8C, edge: 0x10253F },
    Table { name: "Lagune", level: 2, mid: 0x23808A, edge: 0x0B3440 },
    Table { name: "Bordeaux", level: 4, mid: 0x8A2F41, edge: 0x35101C },
    Table { name: "Ardoise", level: 7, mid: 0x5A6470, edge: 0x22272E },
    Table { name: "Aubergine", level: 10, mid: 0x6A3F77, edge: 0x271430 },
    Table { name: "Cuivre", level: 15, mid: 0xA65D34, edge: 0x401D10 },
];

/// Fond de table : lumière au centre et grain de feutre très léger, qui évite
/// aussi les bandes dans le dégradé.
pub fn table(id: u8, w: u32, h: u32) -> Pixmap {
    let tb = &TABLES[id as usize % TABLES.len()];
    let mut pm = Pixmap::new(w, h).unwrap();
    let r = (w as f32).hypot(h as f32) * 0.62;
    let c = Point::from_xy(w as f32 * 0.5, h as f32 * 0.36);
    let stops = vec![GradientStop::new(0.0, rgb(tb.mid)), GradientStop::new(1.0, rgb(tb.edge))];
    if let Some(shader) = RadialGradient::new(c, 0.0, c, r, stops, SpreadMode::Pad, Transform::identity()) {
        let paint = Paint { shader, ..Default::default() };
        pm.fill_rect(Rect::from_xywh(0.0, 0.0, w as f32, h as f32).unwrap(), &paint, Transform::identity(), None);
    }
    let mut rng = crate::cards::Rng(9);
    for px in pm.data_mut().chunks_exact_mut(4) {
        let n = (rng.next() % 7) as i32 - 3;
        for v in &mut px[..3] {
            *v = (*v as i32 + n).clamp(0, 255) as u8;
        }
    }
    pm
}

/// Planche de contrôle : toutes les cartes et tous les dos sur une image.
/// L'icône : une carte à jouer dont la figure est une salicoque.
#[cfg(not(target_arch = "wasm32"))]
pub fn icon(size: u32) -> Pixmap {
    // En tout petit : carte plus grande, sans les cœurs ni les détails.
    let small = size <= 32;
    let mut k = Canvas::new(size, size, size as f32 / 100.0);
    let (white, red, dark) = (0xFFFBF3, 0xE2553F, 0xB83E2C);
    k.fill(&rrect(3.0, 3.0, 94.0, 94.0, 22.0), 0x1F6B4C);
    let (turn, zoom) = if small { (0.0, 1.05) } else { (7.0, 1.0) };
    let t = Transform::from_translate(50.0, 50.0).pre_rotate(turn).pre_scale(zoom, zoom).pre_translate(-50.0, -50.0);
    k.with(t, |k| {
        let (x, w) = if small { (16.0, 68.0) } else { (21.0, 58.0) };
        if !small {
            k.fill_c(&rrect(x + 1.5, 13.5, w, 78.0, 7.0), Color::from_rgba8(12, 59, 41, 90));
        }
        k.fill(&rrect(x, 11.0, w, 78.0, 7.0), white);
        if small {
            let t = Transform::from_translate(50.0, 50.0).pre_scale(1.3, 1.3).pre_translate(-50.5, -52.5);
            k.with(t, |k| shrimp(k, white, red, dark, true));
        } else {
            k.suit(1, 30.0, 20.5, 10.0, red);
            k.with(Transform::from_rotate_at(180.0, 50.0, 50.0), |k| k.suit(1, 30.0, 20.5, 10.0, red));
            shrimp(k, white, red, dark, false);
        }
    });
    k.pm
}

/// Une crevette enroulée, coupée d'anneaux de la couleur du fond.
#[cfg(not(target_arch = "wasm32"))]
fn shrimp(k: &mut Canvas, ground: u32, body: u32, dark: u32, small: bool) {
    // Ligne du dos : une spirale qui se resserre, de la tête (0) à la queue (1).
    let mid = |t: f32| {
        let a = (190.0 + 248.0 * t).to_radians();
        let r = 19.0 - 3.0 * t;
        (51.0 + r * a.cos(), 53.0 + r * a.sin())
    };
    let way = |t: f32| {
        let ((x0, y0), (x1, y1)) = (mid(t - 0.002), mid(t + 0.002));
        (y1 - y0).atan2(x1 - x0)
    };
    let half = |t: f32| {
        if t < 0.2 { 9.0 * (0.12 + 0.88 * (t / 0.2 * 1.5708).sin()) } else { 9.0 - 6.2 * ((t - 0.2) / 0.8).powf(1.15) }
    };
    // Point au travers du corps : 1 sur le dos, -1 sur le ventre.
    let side = |t: f32, k: f32| {
        let ((x, y), a) = (mid(t), way(t));
        (x + a.sin() * half(t) * k, y - a.cos() * half(t) * k)
    };
    let (tx, ty) = mid(1.0);
    for (turn, len, c) in [(-34.0, 10.6, dark), (34.0, 10.6, dark), (0.0, 12.0, body)] {
        k.with(Transform::from_translate(tx, ty).pre_rotate(way(1.0).to_degrees() + turn), |k| {
            let (a, b) = (len * 0.4, len * 0.85);
            k.d(&format!("M-2 0 C{a} -4.2 {b} -3.8 {len} 0 C{b} 3.8 {a} 4.2 -2 0 Z"), c);
        });
    }
    let mut b = PathBuilder::new();
    let n = 90;
    let back = (0..=n).map(|i| side(i as f32 / n as f32, 1.0));
    let belly = (0..=n).rev().map(|i| side(i as f32 / n as f32, -1.0));
    for (i, (x, y)) in back.chain(belly).enumerate() {
        if i == 0 { b.move_to(x, y) } else { b.line_to(x, y) }
    }
    b.close();
    k.fill(&b.finish().unwrap(), body);
    for t in if small { vec![0.38, 0.62] } else { vec![0.34, 0.48, 0.62, 0.76] } {
        let (a, c, m) = (side(t, 1.15), side(t, -1.15), side(t + 0.045, 0.0));
        let mut b = PathBuilder::new();
        b.move_to(a.0, a.1);
        b.quad_to(m.0 * 2.0 - (a.0 + c.0) / 2.0, m.1 * 2.0 - (a.1 + c.1) / 2.0, c.0, c.1);
        k.stroke(&b.finish().unwrap(), ground, if small { 3.0 } else { 1.7 });
    }
    let (x, y) = side(0.03, 0.4);
    let at = |dx: f32, dy: f32| format!("{} {}", x + dx, y + dy);
    k.dl(&format!("M{x} {y} C{} {} {}", at(-4.0, 10.0), at(-1.0, 18.0), at(7.0, 23.0)), body, if small { 2.6 } else { 1.5 });
    if !small {
        k.dl(&format!("M{x} {y} C{} {} {}", at(1.5, 7.0), at(4.0, 12.0), at(9.0, 15.0)), body, 1.5);
    }
    let (ex, ey) = side(0.13, 0.12);
    k.circle(ex, ey, if small { 2.6 } else { 2.0 }, ground);
}

/// Enregistre l'icône pour Linux et le web (PNG) et pour Windows (ICO).
#[cfg(not(target_arch = "wasm32"))]
pub fn save_icons(dir: &str) {
    icon(256).save_png(format!("{dir}/icone.png")).unwrap();
    let sizes = [16u32, 24, 32, 48, 64, 256];
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|&s| icon(s).encode_png().unwrap()).collect();
    let mut out = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut at = 6 + 16 * sizes.len();
    for (s, p) in sizes.iter().zip(&pngs) {
        out.extend([*s as u8, *s as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((p.len() as u32).to_le_bytes());
        out.extend((at as u32).to_le_bytes());
        at += p.len();
    }
    pngs.iter().for_each(|p| out.extend(p));
    std::fs::write(format!("{dir}/icone.ico"), out).unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
pub fn sheet(file: &str) {
    let (w, h) = (150u32, 210u32);
    let mut pm = Pixmap::new(13 * (w + 8) + 8, 6 * (h + 8) + 8).unwrap();
    pm.fill(rgb(0x2C7A55));
    let look = Look { simple: false, four: false, back: 0 };
    let mut put = |c: u32, r: u32, p: Pixmap| {
        let t = Transform::from_translate((8 + c * (w + 8)) as f32, (8 + r * (h + 8)) as f32);
        pm.draw_pixmap(0, 0, p.as_ref(), &Default::default(), t, None);
    };
    for s in 0..4 {
        for r in 0..13 {
            put(r, s, card_face(s as u8, r as u8 + 1, w, h, look));
        }
    }
    for b in 0..8 {
        put(b, 4, card_back(b as u8, w, h));
    }
    for (i, (s, r)) in [(0, 13), (3, 10), (2, 7), (1, 12)].into_iter().enumerate() {
        put(8 + i as u32, 4, card_face(s, r, w, h, Look { simple: true, four: true, back: 0 }));
    }
    for b in 0..TABLES.len() as u32 {
        put(b, 5, table(b as u8, w, h));
    }
    pm.save_png(file).unwrap();
}
