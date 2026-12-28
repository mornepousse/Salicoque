//! Couleurs, polices, textures et petits composants communs aux écrans.
use crate::art::{self, Look};
use crate::cards::Card;
use eframe::egui::*;
use std::collections::HashMap;

pub const CREAM: Color32 = Color32::from_rgb(0xF8, 0xF3, 0xE6);
pub const GOLD: Color32 = Color32::from_rgb(0xF2, 0xC1, 0x5A);
pub const INK: Color32 = Color32::from_rgb(0x23, 0x20, 0x2B);

/// Teintes des cinq difficultés : bronze, argent, or, diamant, améthyste.
pub const TIERS: [u32; 5] = [0xDB9560, 0xCBD5DF, 0xF2C15A, 0x83E2F4, 0xC39BFF];

/// Teinte d'une difficulté ; blanc cassé pour « Au hasard ».
pub fn tier(diff: usize) -> Color32 {
    TIERS.get(diff).map_or(CREAM, |&c| hex(c))
}

pub fn dim() -> Color32 {
    CREAM.gamma_multiply(0.72)
}
pub fn panel() -> Color32 {
    Color32::from_black_alpha(70)
}
pub fn line() -> Color32 {
    Color32::from_white_alpha(26)
}
pub fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn txt(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("gras".into()))
}
pub fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("titre".into()))
}

pub fn setup(ctx: &Context) {
    let mut f = FontDefinitions::empty();
    let hanken = include_bytes!("../assets/fonts/HankenGrotesk.ttf");
    let weight = |w: f32| FontTweak { coords: epaint::text::VariationCoords::new([(b"wght", w)]), ..Default::default() };
    f.font_data.insert("texte".into(), std::sync::Arc::new(FontData::from_static(hanken).tweak(weight(460.0))));
    f.font_data.insert("gras".into(), std::sync::Arc::new(FontData::from_static(hanken).tweak(weight(680.0))));
    f.font_data.insert("titre".into(), std::sync::Arc::new(FontData::from_static(art::SERIF)));
    f.families.insert(FontFamily::Proportional, vec!["texte".into()]);
    f.families.insert(FontFamily::Monospace, vec!["texte".into()]);
    f.families.insert(FontFamily::Name("gras".into()), vec!["gras".into()]);
    f.families.insert(FontFamily::Name("titre".into()), vec!["titre".into(), "texte".into()]);
    ctx.set_fonts(f);
    ctx.set_theme(Theme::Dark);
    ctx.global_style_mut(|s| {
        s.visuals.override_text_color = Some(CREAM);
        s.visuals.popup_shadow = Shadow::NONE;
        s.visuals.window_fill = Color32::from_rgb(30, 28, 34);
        s.visuals.panel_fill = Color32::TRANSPARENT;
        s.interaction.selectable_labels = false;
        s.spacing.scroll = style::ScrollStyle::floating();
    });
}

/// 12345 → « 12 345 »
pub fn num(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::from(if n < 0 { "−" } else { "" });
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{A0}');
        }
        out.push(c);
    }
    out
}
pub fn clock(s: u32) -> String {
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
/// Accorde un nom : « 1 partie », « 12 parties ».
pub fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{} {}", num(n as i64), if n < 2 { one } else { many })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tex {
    Face(u8, u8),
    Back(u8),
    Suit(u8),
    Icon(Icon),
    Medal(u8),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Star,
    Check,
    Lock,
    Back,
    Redo,
    Flame,
}

/// Textures dessinées à la taille exacte d'affichage, puis gardées en mémoire.
pub struct Deck {
    tex: HashMap<(Tex, u32), TextureHandle>,
    sizes: Vec<u32>,
    pub look: Look,
}

impl Deck {
    pub fn new(look: Look) -> Self {
        Deck { tex: HashMap::new(), sizes: vec![], look }
    }
    pub fn set_look(&mut self, look: Look) {
        if look != self.look {
            self.look = look;
            self.tex.retain(|k, _| !matches!(k.0, Tex::Face(..)));
        }
    }
    fn get(&mut self, ctx: &Context, t: Tex, w: f32) -> TextureId {
        let px = (w * ctx.pixels_per_point()).round().max(4.0) as u32;
        // On oublie les tailles qui ne servent plus après un redimensionnement.
        if self.sizes.last() != Some(&px) {
            self.sizes.retain(|s| *s != px);
            self.sizes.push(px);
            if self.sizes.len() > 14 {
                let old = self.sizes.remove(0);
                self.tex.retain(|k, _| k.1 != old);
            }
        }
        let look = self.look;
        self.tex
            .entry((t, px))
            .or_insert_with(|| {
                let h = (px as f32 * 1.4).round() as u32;
                let pm = match t {
                    Tex::Face(s, r) => art::card_face(s, r, px, h, look),
                    Tex::Back(b) => art::card_back(b, px, h),
                    Tex::Suit(s) => {
                        let mut k = art::Canvas::new(px, px, px as f32);
                        k.suit(s, 0.5, 0.5, 0.96, 0xFFFFFF);
                        k.pm
                    }
                    Tex::Icon(i) => icon(i, px),
                    Tex::Medal(i) => medal(i, px),
                };
                let img = ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data());
                ctx.load_texture("dessin", img, TextureOptions::LINEAR)
            })
            .id()
    }
    /// Dessine une carte ; `turn` va de 0 (dos) à 1 (face).
    pub fn card(&mut self, p: &Painter, rect: Rect, c: Card, turn: f32) {
        let t = if turn >= 0.5 { Tex::Face(c.suit(), c.rank()) } else { Tex::Back(self.look.back) };
        let id = self.get(p.ctx(), t, rect.width());
        let squash = ((turn - 0.5).abs() * 2.0).max(0.04);
        let r = Rect::from_center_size(rect.center(), vec2(rect.width() * squash, rect.height()));
        p.image(id, r, uv(), Color32::WHITE);
    }
    pub fn back(&mut self, p: &Painter, rect: Rect, back: u8) {
        let id = self.get(p.ctx(), Tex::Back(back), rect.width());
        p.image(id, rect, uv(), Color32::WHITE);
    }
    pub fn face(&mut self, p: &Painter, rect: Rect, suit: u8, rank: u8) {
        self.card(p, rect, Card::new(suit, rank, 0).face_up(), 1.0);
    }
    pub fn face_id(&mut self, ctx: &Context, c: Card, w: f32) -> TextureId {
        self.get(ctx, Tex::Face(c.suit(), c.rank()), w)
    }
    pub fn suit(&mut self, p: &Painter, center: Pos2, size: f32, suit: u8, col: Color32) {
        let id = self.get(p.ctx(), Tex::Suit(suit), size);
        p.image(id, Rect::from_center_size(center, Vec2::splat(size)), uv(), col);
    }
    pub fn icon(&mut self, p: &Painter, center: Pos2, size: f32, i: Icon, col: Color32) {
        let id = self.get(p.ctx(), Tex::Icon(i), size);
        p.image(id, Rect::from_center_size(center, Vec2::splat(size)), uv(), col);
    }
    /// Médaille d'une difficulté ; rien pour « Au hasard ».
    pub fn medal(&mut self, p: &Painter, center: Pos2, size: f32, diff: usize) {
        if diff < TIERS.len() {
            let id = self.get(p.ctx(), Tex::Medal(diff as u8), size);
            p.image(id, Rect::from_center_size(center, Vec2::splat(size)), uv(), Color32::WHITE);
        }
    }
}

pub fn uv() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

fn icon(i: Icon, px: u32) -> tiny_skia::Pixmap {
    let mut k = art::Canvas::new(px, px, px as f32 / 24.0);
    const W: u32 = 0xFFFFFF;
    match i {
        Icon::Star => {
            let mut d = String::new();
            for j in 0..10 {
                let (s, c) = (j as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2).sin_cos();
                let r = if j % 2 == 0 { 10.6 } else { 4.9 };
                d += &format!("{}{} {} ", if j == 0 { "M" } else { "L" }, 12.0 + c * r, 12.9 + s * r);
            }
            let p = art::path(&(d + "Z"));
            k.fill(&p, W);
            k.stroke(&p, W, 1.4);
        }
        Icon::Check => k.dl("M4.5 12.8 L10 18.2 L19.8 6.4", W, 3.2),
        Icon::Lock => {
            k.dl("M8 11 L8 8 C8 2.8 16 2.8 16 8 L16 11", W, 2.2);
            k.fill(&art::rrect(5.0, 10.5, 14.0, 10.5, 2.2), W);
        }
        Icon::Back => k.dl("M14.5 5 L7.5 12 L14.5 19", W, 2.6),
        Icon::Redo => {
            k.dl("M18.5 8.5 C15 3.4 6.4 4.4 5 11 C3.8 18 11 21.4 16 18.6 C17.6 17.7 18.8 16.4 19.4 14.6", W, 2.2);
            k.d("M20.6 3.6 L20.6 11 L13.4 9.8 Z", W);
        }
        Icon::Flame => k.d(
            "M12.6 1.6 C13.6 6.4 19.6 9 19.6 15 C19.6 19.6 16.2 22.4 12 22.4 C7.8 22.4 4.4 19.4 4.4 15.2 C4.4 11.8 6.4 9.8 7.6 7.6 C8.6 9 9 10 9.2 11.4 C11.6 9 13 5.6 12.6 1.6 Z",
            W,
        ),
    }
    k.pm
}

/// Pièce frappée d'une étoile pour les trois métaux, pierre taillée ensuite :
/// la forme aide autant que la couleur.
fn medal(i: u8, px: u32) -> tiny_skia::Pixmap {
    let mut k = art::Canvas::new(px, px, px as f32 / 24.0);
    // Contour, ombre et reflet de chaque matière.
    let (edge, low, high) = [
        (0x6E3A17, 0xB06A38, 0xF6C79C),
        (0x55616D, 0x9BA8B5, 0xFFFFFF),
        (0x80540F, 0xCB912A, 0xFFE9AE),
        (0x14606F, 0x3FB4CC, 0xE4FBFF),
        (0x46218A, 0x8A5BDB, 0xEBDDFF),
    ][i as usize];
    let main = TIERS[i as usize];
    match i {
        0..=2 => {
            k.circle(12.0, 12.0, 11.4, edge);
            k.circle(12.0, 12.0, 10.0, high);
            k.circle(12.4, 12.6, 9.4, low);
            k.circle(12.0, 12.0, 7.9, main);
            let mut d = String::new();
            for j in 0..10 {
                let (s, c) = (j as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2).sin_cos();
                let r = if j % 2 == 0 { 6.2 } else { 2.8 };
                d += &format!("{}{} {} ", if j == 0 { "M" } else { "L" }, 12.0 + c * r, 12.4 + s * r);
            }
            k.d(&(d + "Z"), edge);
        }
        3 => {
            let out = "M6.4 3.2 L17.6 3.2 L22.6 9.6 L12 21.8 L1.4 9.6 Z";
            k.d(out, main);
            k.d("M6.4 3.2 L12 3.2 L8 9.6 L1.4 9.6 Z", high);
            k.d("M17.6 3.2 L22.6 9.6 L16 9.6 Z", low);
            k.d("M16 9.6 L22.6 9.6 L12 21.8 Z", low);
            k.d("M1.4 9.6 L8 9.6 L12 21.8 Z", 0xB9F1FB);
            k.dl(out, edge, 1.3);
        }
        _ => {
            let out = "M12 1.4 L20.8 6.8 L20.8 17.2 L12 22.6 L3.2 17.2 L3.2 6.8 Z";
            k.d(out, low);
            k.d("M12 1.4 L12 7 L7.6 9.6 L3.2 6.8 Z", high);
            k.d("M3.2 6.8 L7.6 9.6 L7.6 14.4 L3.2 17.2 Z", 0xD9C0FF);
            k.d("M12 1.4 L20.8 6.8 L16.4 9.6 L12 7 Z", 0xD0B0FF);
            k.d("M12 7 L16.4 9.6 L16.4 14.4 L12 17 L7.6 14.4 L7.6 9.6 Z", main);
            k.d("M20.8 17.2 L12 22.6 L12 17 L16.4 14.4 Z", 0x6C3DBF);
            k.dl(out, edge, 1.3);
        }
    }
    k.pm
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Plain,
    Quiet,
    /// Choix retenu dans une liste.
    On,
}

pub fn text_w(p: &Painter, s: &str, f: FontId) -> f32 {
    p.layout_no_wrap(s.into(), f, CREAM).size().x
}

/// Texte réduit au besoin pour tenir dans la largeur donnée.
pub fn text_in(p: &Painter, pos: Pos2, al: Align2, s: &str, mut f: FontId, c: Color32, max: f32) -> Rect {
    let w = text_w(p, s, f.clone());
    if w > max && w > 0.0 {
        f.size = (f.size * max / w).max(9.0);
    }
    p.text(pos, al, s, f, c)
}

pub fn wrapped(p: &Painter, pos: Pos2, s: &str, f: FontId, c: Color32, w: f32) -> f32 {
    let g = p.layout(s.into(), f, c, w);
    let h = g.size().y;
    p.galley(pos, g, c);
    h
}

pub fn button_at(ui: &Ui, rect: Rect, label: &str, kind: Kind, on: bool) -> Response {
    button(ui, rect, label, kind, on, None).0
}

/// Bouton aux couleurs d'une difficulté, avec sa médaille devant le nom.
pub fn tier_button(ui: &Ui, d: &mut Deck, rect: Rect, label: &str, kind: Kind, diff: usize) -> Response {
    let (r, t) = button(ui, rect, label, kind, true, Some(diff));
    d.medal(ui.painter(), pos2(t.left() - 5.0 - MEDAL / 2.0, t.center().y), MEDAL, diff);
    r
}
const MEDAL: f32 = 17.0;

fn button(ui: &Ui, rect: Rect, label: &str, kind: Kind, on: bool, diff: Option<usize>) -> (Response, Rect) {
    let sense = if on { Sense::click() } else { Sense::hover() };
    let r = ui.interact(rect, ui.scope_id().with(("bouton", label, rect.min.x as i32, rect.min.y as i32)), sense);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, on, label));
    let p = ui.painter();
    let hot = on && r.hovered();
    let down = on && r.is_pointer_button_down_on();
    let (fill, col) = match kind {
        Kind::Primary | Kind::On => {
            let c = diff.map_or(GOLD, tier);
            (if hot { c.lerp_to_gamma(Color32::WHITE, 0.25) } else { c }, INK)
        }
        Kind::Plain if diff.is_some_and(|d| d < TIERS.len()) => (tier(diff.unwrap()).gamma_multiply(if hot { 0.34 } else { 0.18 }), CREAM),
        Kind::Plain => (Color32::from_white_alpha(if hot { 46 } else { 24 }), CREAM),
        Kind::Quiet => (if hot { Color32::from_white_alpha(26) } else { Color32::TRANSPARENT }, CREAM),
    };
    let a = if on { 1.0 } else { 0.38 };
    let rr = if down { rect.translate(vec2(0.0, 1.0)) } else { rect };
    p.rect_filled(rr, 8.0, fill.gamma_multiply(a));
    if r.has_focus() {
        p.rect_stroke(rr.expand(2.0), 10.0, Stroke::new(2.0, CREAM), StrokeKind::Outside);
    }
    let size = (rect.height() * 0.44).clamp(12.0, 17.0).min(rect.width() * 0.24).max(11.0);
    let lead = if diff.is_some_and(|d| d < TIERS.len()) { MEDAL + 5.0 } else { 0.0 };
    let t = text_in(p, rr.center() + vec2(lead / 2.0, 0.0), Align2::CENTER_CENTER, label, bold(size), col.gamma_multiply(a), rect.width() - 10.0 - lead);
    (if hot { r.on_hover_cursor(CursorIcon::PointingHand) } else { r }, t)
}

/// Zone cliquable sans dessin (tuiles, cases du calendrier…).
pub fn zone(ui: &Ui, rect: Rect, name: &str) -> Response {
    let r = ui.interact(rect, ui.scope_id().with(("zone", name)), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), 11.0, Stroke::new(2.0, CREAM), StrokeKind::Outside);
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn bar(p: &Painter, rect: Rect, f: f32) {
    bar_in(p, rect, f, GOLD);
}
pub fn bar_in(p: &Painter, rect: Rect, f: f32, col: Color32) {
    let r = rect.height() / 2.0;
    p.rect_filled(rect, r, Color32::from_black_alpha(90));
    if f > 0.0 {
        let w = (rect.width() * f.min(1.0)).max(rect.height());
        p.rect_filled(Rect::from_min_size(rect.min, vec2(w, rect.height())), r, col);
    }
}

pub fn stars(d: &mut Deck, p: &Painter, center: Pos2, size: f32, bits: u8, on: Color32, off: Color32) {
    for i in 0..3 {
        let c = center + vec2((i as f32 - 1.0) * size * 1.12, 0.0);
        d.icon(p, c, size, Icon::Star, if bits >> i & 1 == 1 { on } else { off });
    }
}

pub fn shadow(p: &Painter, rect: Rect, lift: f32) {
    let s = Shadow {
        offset: [0, (1.0 + lift * 7.0) as i8],
        blur: (3.0 + lift * 14.0) as u8,
        spread: 0,
        color: Color32::from_black_alpha(66),
    };
    p.add(s.as_shape(rect, rect.width() * 0.07));
}
