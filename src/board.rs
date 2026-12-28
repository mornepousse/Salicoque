//! La table : place des cartes, animations, clics et glisser-déposer.
use crate::cards::*;
use crate::rules::*;
use crate::ui::*;
use eframe::egui::*;
use std::collections::HashMap;

/// Une carte posée quelque part à l'écran.
#[derive(Clone, Copy)]
pub struct Spot {
    pub card: Card,
    pub pile: usize,
    pub idx: usize,
    pub pos: Pos2,
}

pub struct Geo {
    pub w: f32,
    pub h: f32,
    /// Emplacement de chaque pile.
    pub base: Vec<Pos2>,
    pub spots: Vec<Spot>,
    pub draw_btn: Option<Rect>,
    /// Écart entre deux cartes visibles d'une colonne.
    pub fan: f32,
}

impl Geo {
    pub fn size(&self) -> Vec2 {
        vec2(self.w, self.h)
    }
    pub fn rect(&self, p: Pos2) -> Rect {
        Rect::from_min_size(p, self.size())
    }
}

pub fn layout(st: &State, area: Rect) -> Geo {
    let m = st.mode;
    let (aw, ah) = (area.width(), area.height());
    // Largeurs et hauteurs totales comptées en largeurs de carte.
    let (cols, tall) = match m {
        Mode::Klondike => (7.0 + 6.0 * 0.16, 4.75),
        Mode::FreeCell => (8.0 + 7.0 * 0.14, 4.9),
        Mode::Spider => (10.0 + 9.0 * 0.1, 4.9),
        Mode::Pyramid => (7.0 * 1.1 + 2.7, 5.25),
        Mode::TriPeaks => (10.0 * 1.06, 5.2),
    };
    let mut fit = (aw / cols).min(ah / tall);
    // Fenêtre haute : la pioche de Pyramid passe sous la pyramide.
    let under = (aw / 7.75).min((ah - 62.0) / 6.6);
    let below = m == Mode::Pyramid && under > fit;
    if below {
        fit = under;
    }
    let w = fit.clamp(30.0, 168.0).floor();
    // Quand la hauteur ne manque pas, les colonnes respirent davantage.
    let fan = w * if ah > w * 7.0 { 0.42 } else { 0.34 };
    let h = (w * 1.4).round();
    let mut base = vec![pos2(0.0, 0.0); st.piles.len()];
    let mut spots = Vec::with_capacity(104);
    let mut draw_btn = None;
    let (x0, y0) = (area.left(), area.top());
    let rnd = |p: Pos2| pos2(p.x.round(), p.y.round());
    match m {
        Mode::Klondike | Mode::FreeCell | Mode::Spider => {
            let t = tableau(m);
            let n = t.len() as f32;
            // L'espace en trop élargit les intervalles, jusqu'à un point.
            let gap = ((aw - n * w) / (n - 1.0)).min(w * if m == Mode::Spider { 0.24 } else { 0.42 }).max(1.0);
            let left = x0 + (aw - n * w - (n - 1.0) * gap) / 2.0;
            let col = |i: usize| left + i as f32 * (w + gap);
            match m {
                Mode::Klondike => {
                    base[STOCK] = pos2(col(0), y0);
                    base[WASTE] = pos2(col(1), y0);
                    // Ordre d'affichage alterné noir / rouge.
                    for (i, f) in [2, 3, 4, 5].into_iter().enumerate() {
                        base[f] = pos2(col(3 + i), y0);
                    }
                }
                Mode::FreeCell => {
                    for i in 0..8 {
                        let shift = if i < 4 { -gap * 0.15 } else { gap * 0.15 };
                        base[i] = pos2(col(i) + shift, y0);
                    }
                }
                _ => {
                    base[STOCK] = pos2(col(9), y0);
                    for i in 0..8 {
                        base[1 + i] = pos2(col(0) + i as f32 * w * 0.42, y0);
                    }
                }
            }
            let ty = y0 + h + w * 0.2;
            for (i, p) in t.clone().enumerate() {
                base[p] = pos2(col(i), ty);
            }
            for p in 0..t.start {
                let len = st.piles[p].len();
                for (i, &card) in st.piles[p].iter().enumerate() {
                    let mut pos = base[p];
                    if m == Mode::Klondike && p == WASTE && st.variant == 3 {
                        // Ce qui reste du dernier tirage est en éventail.
                        let k = (i + st.fan as usize).saturating_sub(len);
                        pos.x += k as f32 * (w + gap).min(w * 1.2) * 0.38;
                    }
                    if p == STOCK {
                        let lay = if m == Mode::Spider { (i / 10) as f32 * w * -0.13 } else { (i / 8) as f32 * 1.2 };
                        pos += vec2(lay, if m == Mode::Spider { 0.0 } else { -lay * 0.6 });
                    }
                    spots.push(Spot { card, pile: p, idx: i, pos: rnd(pos) });
                }
            }
            let room = area.bottom() - ty - h;
            for p in t {
                let v = &st.piles[p];
                let step = |c: Card| if c.up() { fan } else { w * 0.15 };
                let sum = |up: bool| -> f32 {
                    v.iter().take(v.len().saturating_sub(1)).filter(|c| c.up() == up).map(|&c| step(c)).sum()
                };
                // Trop long : on tasse d'abord les cartes cachées, puis les autres.
                let (hid, vis) = (sum(false), sum(true));
                let kh = ((room - vis) / hid.max(1.0)).clamp(0.3, 1.0);
                let kv = ((room - hid * kh) / vis.max(1.0)).min(1.0);
                let mut y = ty;
                for (i, &card) in v.iter().enumerate() {
                    spots.push(Spot { card, pile: p, idx: i, pos: rnd(pos2(base[p].x, y)) });
                    y += step(card) * if card.up() { kv } else { kh };
                }
            }
        }
        Mode::Pyramid => {
            let cx = area.center().x;
            let stepy = ((ah - h) / 6.0).min(h * 0.5);
            let stepx = w * 1.1;
            for i in 0..28 {
                let (r, c) = pyr_pos(i);
                base[3 + i] = pos2(cx + (c as f32 - r as f32 / 2.0) * stepx - w / 2.0, y0 + r as f32 * stepy);
            }
            let note = 16.0;
            let bh = (w * 0.36).clamp(24.0, 38.0);
            let used = 6.0 * stepy + h + if below { w * 0.2 + h + 6.0 + bh + note } else { 0.0 };
            let y0 = y0 + (ah - used).max(0.0) * 0.35;
            let bottom = y0 + used;
            let side = ((aw - 7.7 * w) / 2.0).max(w * 1.3);
            let lx = cx - 3.85 * w - (side + w) / 2.0;
            base[STOCK] = pos2(lx, bottom - note - bh - 6.0 - h);
            base[WASTE] = pos2(lx, bottom - note - bh - 6.0 - h * 2.0 - w * 0.12);
            base[2] = pos2(cx + 3.85 * w + (side - w) / 2.0, bottom - h);
            draw_btn = Some(Rect::from_min_size(pos2(lx - 4.0, bottom - note - bh), vec2(w + 8.0, bh)));
            if below {
                let y = bottom - note - bh - 6.0 - h;
                base[STOCK] = pos2(cx - 1.9 * w, y);
                base[WASTE] = pos2(cx - 0.75 * w, y);
                base[2] = pos2(cx + 1.0 * w, y);
                draw_btn = Some(Rect::from_min_size(pos2(cx - 1.9 * w, y + h + 6.0), vec2(w * 2.15, bh)));
            }
            for p in [STOCK, WASTE, 2].into_iter().chain(3..31) {
                for (i, &card) in st.piles[p].iter().enumerate() {
                    spots.push(Spot { card, pile: p, idx: i, pos: rnd(base[p]) });
                }
            }
        }
        Mode::TriPeaks => {
            let stepx = (aw / 10.0).min(w * 1.16);
            let cx = area.center().x;
            let gap = ((ah - 3.5 * h) * 0.6).clamp(w * 0.12, h * 0.35);
            let y0 = y0 + (ah - 3.5 * h - gap - 18.0).max(0.0) * 0.35;
            for i in 0..28 {
                let (x, r) = peak_pos(i);
                base[2 + i] = pos2(cx + (x - 4.5) * stepx - w / 2.0, y0 + r as f32 * h * 0.5);
            }
            let y = y0 + 2.5 * h + gap;
            base[WASTE] = pos2(cx - w / 2.0, y);
            base[STOCK] = pos2(cx - w * 1.7, y);
            for (i, &card) in st.piles[STOCK].iter().enumerate() {
                let back = (st.piles[STOCK].len() - 1 - i) as f32;
                spots.push(Spot { card, pile: STOCK, idx: i, pos: rnd(base[STOCK] - vec2(back * w * 0.11, 0.0)) });
            }
            for p in 1..30 {
                for (i, &card) in st.piles[p].iter().enumerate() {
                    spots.push(Spot { card, pile: p, idx: i, pos: rnd(base[p]) });
                }
            }
        }
    }
    Geo { w, h, base, spots, draw_btn, fan }
}

struct Anim {
    from: Pos2,
    to: Pos2,
    t0: f64,
    dur: f32,
    turn_from: f32,
    turn_to: f32,
}
impl Anim {
    fn k(&self, now: f64) -> f32 {
        let x = (((now - self.t0) / self.dur as f64) as f32).clamp(0.0, 1.0);
        1.0 - (1.0 - x).powi(3)
    }
    fn pos(&self, now: f64) -> Pos2 {
        self.from.lerp(self.to, self.k(now))
    }
    fn turn(&self, now: f64) -> f32 {
        self.turn_from + (self.turn_to - self.turn_from) * self.k(now)
    }
    fn moving(&self, now: f64) -> bool {
        now < self.t0 + self.dur as f64
    }
}

pub struct Drag {
    pub pile: usize,
    pub n: usize,
    grab: Vec2,
    start: Pos2,
    moved: bool,
    /// Position affichée de chaque carte tenue, la première suit la main.
    pos: Vec<Pos2>,
    lift: f32,
    last: f64,
}

/// Ce que la personne vient de demander sur la table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Play(Mv),
    /// Clic simple sur `n` cartes : trouver la meilleure place.
    Auto { pile: usize, n: usize },
    Refuse,
    SendUp,
}

#[derive(Default)]
pub struct Board {
    anims: HashMap<usize, Anim>,
    pub drag: Option<Drag>,
    pub select: Option<usize>,
    /// Cartes mises en valeur par un indice, pile visée, fin de l'effet.
    pub hint: Option<(Vec<usize>, Option<usize>, f64)>,
    shake: HashMap<usize, f64>,
    last_ptr: Option<Pos2>,
    last_w: (f32, Pos2),
    fresh: bool,
    pub cascade: Option<Cascade>,
}

impl Board {
    /// Nouvelle donne : les cartes partiront de la pioche.
    pub fn reset(&mut self) {
        *self = Board { fresh: true, ..Default::default() };
    }

    /// Où une carte est affichée à cet instant.
    #[cfg(test)]
    pub fn shown_at(&self, uid: usize, now: f64) -> Pos2 {
        self.anims[&uid].pos(now)
    }

    pub fn shake(&mut self, st: &State, pile: usize, n: usize, now: f64) {
        for c in st.piles[pile].iter().rev().take(n.max(1)) {
            self.shake.insert(c.uid(), now);
        }
    }

    pub fn show(&mut self, ui: &Ui, deck: &mut Deck, st: &State, area: Rect, active: bool, animate: bool) -> Option<Act> {
        let geo = layout(st, area);
        let now = ui.input(|i| i.time);
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        let resp = ui.interact(area.expand(10.0), ui.scope_id().with("table"), Sense::click_and_drag());

        // Mise à jour des animations.
        let origin = geo.base[STOCK];
        let resized = self.last_w != (geo.w, area.min);
        self.last_w = (geo.w, area.min);
        let fresh = std::mem::take(&mut self.fresh);
        let mut flown = 0;
        for (i, s) in geo.spots.iter().enumerate() {
            let turn = s.card.up() as u8 as f32;
            let start = if fresh { pos2(area.center().x - geo.w / 2.0, area.bottom() + 20.0) } else { origin };
            let a = self.anims.entry(s.card.uid()).or_insert_with(|| Anim {
                from: start,
                to: if animate && fresh { start } else { s.pos },
                t0: now,
                dur: 0.2,
                turn_from: if animate && fresh { 0.0 } else { turn },
                turn_to: if animate && fresh { 0.0 } else { turn },
            });
            if a.to != s.pos || a.turn_to != turn {
                let (from, tf) = (a.pos(now), a.turn(now));
                let delay = if fresh && st.mode != Mode::Klondike { i as f64 * 0.007 } else if fresh { i as f64 * 0.011 } else if a.turn_to == 0.0 && turn == 1.0 && a.to.distance(origin) < geo.w * 0.9 {
                    // Cartes piochées : elles partent l'une après l'autre.
                    flown += 1;
                    (flown - 1) as f64 * if st.mode == Mode::Spider { 0.022 } else { 0.045 }
                } else { 0.0 };
                let snap = !animate || (resized && !fresh);
                *a = Anim {
                    from: if snap { s.pos } else { from },
                    to: s.pos,
                    t0: now + delay,
                    dur: if fresh { 0.3 } else { 0.19 },
                    turn_from: if snap { turn } else { tf },
                    turn_to: turn,
                };
            }
        }

        // Glisser.
        // Au doigt, la position disparaît au moment du lâcher : on garde la dernière.
        let ptr = ui.input(|i| i.pointer.latest_pos()).or(self.last_ptr.filter(|_| self.drag.is_some()));
        self.last_ptr = ptr;
        let mut act = None;
        let mut over_pick = None;
        let at = |me: &Board, q: Pos2| {
            geo.spots.iter().rev().find(|s| geo.rect(me.anims[&s.card.uid()].pos(now)).contains(q)).copied()
        };
        if !active {
            self.drag = None;
        } else if let Some(q) = ptr {
            let pressed = ui.input(|i| i.pointer.primary_pressed()) && resp.is_pointer_button_down_on();
            if pressed {
                act = self.press(st, &geo, at(self, q), q, now);
            } else if ui.input(|i| i.pointer.secondary_pressed()) && resp.is_pointer_button_down_on() {
                act = Some(Act::SendUp);
            }
            if let Some(d) = &mut self.drag {
                d.moved |= d.start.distance(q) > 5.0;
                if !ui.input(|i| i.pointer.primary_down()) {
                    let d = self.drag.take().unwrap();
                    act = if d.moved { Self::target(st, &geo, &d, q).map(|t| Act::Play(t.1)) } else { self.click(st, &d) };
                }
            } else if act.is_none() && resp.hovered() {
                let over = at(self, q);
                let hand = match over {
                    Some(s) if s.pile == STOCK && st.mode != Mode::Pyramid => st.legal(Mv::Deal),
                    Some(s) => {
                        let ok = st.can_pick(s.pile, st.piles[s.pile].len() - s.idx);
                        if ok {
                            over_pick = Some((s.pile, s.idx));
                        }
                        ok
                    }
                    None => false,
                };
                if hand {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
            }
        }

        self.slots(&p, deck, st, &geo);

        // Dessin : cartes posées, puis en mouvement, puis tenues.
        let held: Vec<usize> = match &self.drag {
            Some(d) => st.piles[d.pile].iter().rev().take(d.n).map(|c| c.uid()).collect(),
            _ => vec![],
        };
        let mut late = Vec::new();
        let hinted = self.hint.as_ref().filter(|h| now < h.2);
        let mut anim_on = false;
        let paint = |deck: &mut Deck, s: &Spot, pos: Pos2, turn: f32, lift: f32| {
            let r = geo.rect(pos);
            // Dans une pile droite, seules les cartes du dessus se voient.
            shadow(&p, r, lift);
            deck.card(&p, r, s.card, turn);
        };
        let buried = |s: &Spot| {
            let len = st.piles[s.pile].len();
            let flat = !tableau(st.mode).contains(&s.pile) && !(st.mode == Mode::TriPeaks && s.pile == STOCK);
            let keep = if st.mode == Mode::Spider && s.pile == STOCK { 0 } else { 4 };
            flat && s.idx + keep.max(1) < len && !(keep == 0 && s.idx % 10 == 9)
        };
        for s in &geo.spots {
            let a = &self.anims[&s.card.uid()];
            let still = !a.moving(now);
            if held.contains(&s.card.uid()) || !still {
                anim_on |= !still;
                late.push(*s);
                continue;
            }
            if buried(s) {
                continue;
            }
            let mut pos = a.pos(now);
            if let Some(t) = self.shake.get(&s.card.uid()) {
                let u = (now - t) as f32;
                if u < 0.3 {
                    pos.x += (u * 48.0).sin() * 5.0 * (1.0 - u / 0.3);
                    anim_on = true;
                }
            }
            // La carte survolée se soulève un peu si on peut la prendre.
            let on = over_pick.is_some_and(|(p, i)| s.pile == p && s.idx >= i);
            let up = ctx.animate_bool_with_time(resp.id.with(("survol", s.card.uid())), on && animate, 0.09);
            pos.y -= up * 4.0;
            paint(deck, s, pos, a.turn(now), up * 0.3);
            let sel = self.select == Some(s.pile) && s.idx + 1 == st.piles[s.pile].len();
            let hin = hinted.is_some_and(|h| h.0.contains(&s.card.uid()));
            if sel || hin {
                glow(&p, geo.rect(pos), now);
                anim_on = true;
            }
        }
        for s in &late {
            let a = &self.anims[&s.card.uid()];
            if !held.contains(&s.card.uid()) {
                paint(deck, s, a.pos(now), a.turn(now), 0.35);
            }
        }
        // Places où la carte tenue peut aller ; la plus proche brille.
        if let (Some(d), Some(q)) = (&self.drag, ptr)
            && d.moved
        {
            let best = Self::target(st, &geo, d, q);
            for (to, r, _) in Self::targets(st, &geo, d) {
                if best.is_some_and(|b| b.0 == to) {
                    glow(&p, r, now);
                } else {
                    p.rect_stroke(r, geo.w * 0.07, Stroke::new(2.0, GOLD.gamma_multiply(0.55)), StrokeKind::Outside);
                }
            }
        }
        if let (Some(d), Some(q)) = (&mut self.drag, ptr) {
            let dt = (now - std::mem::replace(&mut d.last, now)).clamp(0.0, 0.1) as f32;
            d.lift += (1.0 - d.lift) * (1.0 - (-dt / 0.05).exp());
            // La première carte colle au pointeur ; les suivantes ondulent derrière.
            d.pos[0] = q - d.grab;
            let follow = 1.0 - (-dt / 0.022).exp();
            for i in 1..d.pos.len() {
                let want = d.pos[i - 1] + vec2(0.0, geo.fan);
                d.pos[i] = d.pos[i].lerp(want, follow);
            }
            let k0 = st.piles[d.pile].len() - d.n;
            for s in geo.spots.iter().filter(|s| s.pile == d.pile && s.idx >= k0) {
                let pos = d.pos[s.idx - k0];
                paint(deck, s, pos, 1.0, d.lift);
                // Une fois lâchée, la carte part de la main ; le court délai
                // évite un à-coup avant que sa destination soit connue.
                let a = self.anims.get_mut(&s.card.uid()).unwrap();
                *a = Anim { from: pos, to: s.pos, t0: now + 0.04, dur: 0.2, turn_from: 1.0, turn_to: 1.0 };
            }
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        }
        if let Some((_, Some(to), end)) = &self.hint
            && now < *end
        {
            let r = geo.spots.iter().rev().find(|s| s.pile == *to).map_or(geo.base[*to], |s| s.pos);
            glow(&p, geo.rect(r), now);
        }
        if self.hint.as_ref().is_some_and(|h| now >= h.2) {
            self.hint = None;
        }
        if anim_on || self.hint.is_some() || self.drag.is_some() {
            ctx.request_repaint();
        }

        // Pioche de Pyramid : le dessus de la pile se joue, un bouton fait avancer.
        if let Some(r) = geo.draw_btn {
            let left = PYRAMID_REDEALS.saturating_sub(st.passes);
            let empty = st.piles[STOCK].is_empty();
            let label = if empty { "Retourner" } else { "Piocher" };
            if button_at(ui, r, label, Kind::Plain, active && st.legal(Mv::Deal)).clicked() {
                act = Some(Act::Play(Mv::Deal));
            }
            let info = match left {
                0 => "Dernier passage".to_string(),
                1 => "Encore 1 retour".into(),
                n => format!("Encore {n} retours"),
            };
            text_in(&p, pos2(r.center().x, r.bottom() + 9.0), Align2::CENTER_CENTER, &info, txt(12.0), dim(), geo.w * 1.6);
        }
        act
    }

    fn press(&mut self, st: &State, geo: &Geo, hit: Option<Spot>, q: Pos2, now: f64) -> Option<Act> {
        self.hint = None;
        let deals = matches!(st.mode, Mode::Klondike | Mode::Spider | Mode::TriPeaks);
        let on_stock = match hit {
            Some(s) => s.pile == STOCK,
            None => geo.rect(geo.base[STOCK]).contains(q),
        };
        if deals && on_stock {
            return Some(if st.legal(Mv::Deal) { Act::Play(Mv::Deal) } else { Act::Refuse });
        }
        let Some(s) = hit else {
            self.select = None;
            return None;
        };
        let mut n = st.piles[s.pile].len() - s.idx;
        if !tableau(st.mode).contains(&s.pile) {
            n = 1;
        }
        if st.can_pick(s.pile, n) {
            // On part de la place visible, même si la carte glissait encore.
            let k = st.piles[s.pile].len() - n;
            let pos: Vec<Pos2> = st.piles[s.pile][k..].iter().map(|c| self.anims[&c.uid()].pos(now)).collect();
            self.drag = Some(Drag { pile: s.pile, n, grab: q - pos[0], start: q, moved: false, pos, lift: 0.0, last: now });
            None
        } else {
            self.select = None;
            (s.card.up() && s.pile != STOCK && !foundations(st.mode).contains(&s.pile)).then_some(Act::Auto { pile: s.pile, n })
        }
    }

    fn click(&mut self, st: &State, d: &Drag) -> Option<Act> {
        if st.mode != Mode::Pyramid {
            return Some(Act::Auto { pile: d.pile, n: d.n });
        }
        let king = Mv::King { a: d.pile as u8 };
        if st.legal(king) {
            self.select = None;
            return Some(Act::Play(king));
        }
        match self.select.take() {
            Some(a) if a == d.pile => None,
            Some(a) if st.legal(Mv::Pair { a: a as u8, b: d.pile as u8 }) => {
                Some(Act::Play(Mv::Pair { a: a as u8, b: d.pile as u8 }))
            }
            _ => {
                self.select = Some(d.pile);
                None
            }
        }
    }

    /// Piles permises pour les cartes tenues, avec la carte à viser.
    fn targets(st: &State, geo: &Geo, d: &Drag) -> Vec<(usize, Rect, Mv)> {
        (0..st.piles.len())
            .filter_map(|to| {
                let mv = if st.mode == Mode::Pyramid {
                    Mv::Pair { a: d.pile as u8, b: to as u8 }
                } else {
                    Mv::Move { from: d.pile as u8, n: d.n as u8, to: to as u8 }
                };
                let top = geo.spots.iter().rev().find(|s| s.pile == to).map_or(geo.base[to], |s| s.pos);
                st.legal(mv).then(|| (to, geo.rect(top), mv))
            })
            .collect()
    }

    /// La pile la plus recouverte par la carte tenue.
    fn target(st: &State, geo: &Geo, d: &Drag, q: Pos2) -> Option<(usize, Mv)> {
        let held = geo.rect(q - d.grab);
        let mut best: Option<(f32, usize, Mv)> = None;
        for (to, top, mv) in Self::targets(st, geo, d) {
            // Toute la colonne sert de cible, pas seulement sa dernière carte.
            let mut zone = geo.rect(geo.base[to]).union(top);
            if tableau(st.mode).contains(&to) && matches!(st.mode, Mode::Klondike | Mode::Spider | Mode::FreeCell) {
                zone.max.y += geo.h * 0.6;
            }
            let o = zone.intersect(held);
            if o.is_positive() && best.is_none_or(|b| o.area() > b.0) {
                best = Some((o.area(), to, mv));
            }
        }
        best.map(|b| (b.1, b.2))
    }

    fn slots(&self, p: &Painter, deck: &mut Deck, st: &State, geo: &Geo) {
        let ghost = Color32::from_white_alpha(34);
        let m = st.mode;
        let slot = |r: Rect| {
            p.rect(r, geo.w * 0.07, Color32::from_black_alpha(34), Stroke::new(1.2, Color32::from_white_alpha(40)), StrokeKind::Inside);
        };
        let show: Vec<usize> = match m {
            Mode::Klondike => (0..13).collect(),
            Mode::FreeCell => (0..16).collect(),
            Mode::Spider => (1..19).collect(),
            Mode::Pyramid => vec![0, 1, 2],
            Mode::TriPeaks => vec![1],
        };
        for i in show {
            if !st.piles[i].is_empty() && !(m == Mode::Spider && i < 9) {
                continue;
            }
            let r = geo.rect(geo.base[i]);
            slot(r);
            if matches!(m, Mode::Klondike | Mode::FreeCell) && foundations(m).contains(&i) {
                deck.suit(p, r.center(), geo.w * 0.46, (i - foundations(m).start) as u8, ghost);
            } else if i == STOCK && (m == Mode::Klondike || (m == Mode::Pyramid && st.passes < PYRAMID_REDEALS)) {
                deck.icon(p, r.center(), geo.w * 0.42, Icon::Redo, ghost);
            }
        }
        let count = |pile: usize, at: Pos2| {
            let n = st.piles[pile].len();
            if n > 0 {
                p.text(at, Align2::LEFT_TOP, num(n as i64), bold(12.0), dim());
            }
        };
        if m == Mode::TriPeaks {
            let r = geo.rect(geo.base[STOCK]);
            count(STOCK, r.left_bottom() + vec2(2.0, 3.0));
            if st.streak > 1 {
                let c = geo.rect(geo.base[WASTE]).right_center() + vec2(geo.w * 0.35, 0.0);
                p.text(c - vec2(0.0, 4.0), Align2::LEFT_BOTTOM, format!("Suite de {}", st.streak), serif(geo.w * 0.24), GOLD);
                p.text(c, Align2::LEFT_TOP, format!("Prochaine carte : +{}", streak_points(st.streak + 1)), txt(13.0), dim());
            }
        }
    }
}

fn glow(p: &Painter, r: Rect, now: f64) {
    let k = 0.65 + 0.35 * (now * 6.0).sin() as f32;
    let rad = r.width() * 0.07;
    p.rect_stroke(r.expand(3.0), rad + 3.0, Stroke::new(5.0, GOLD.gamma_multiply(0.35 * k)), StrokeKind::Outside);
    p.rect_stroke(r, rad, Stroke::new(3.0, GOLD), StrokeKind::Outside);
}

/// La cascade de cartes rebondissantes quand on gagne.
pub struct Cascade {
    /// Trajectoire laissée par chaque carte déjà lancée.
    trails: Vec<(Card, Vec<Pos2>)>,
    queue: Vec<(Card, Pos2)>,
    ball: Option<(Pos2, Vec2)>,
    clock: f64,
    rng: Rng,
    /// Seconde animation : un bouquet de cartes qui jaillit et tourbillonne.
    burst: Option<Vec<Spark>>,
}

struct Spark {
    card: Card,
    pos: Pos2,
    vel: Vec2,
    spin: f32,
    turn: f32,
    wait: f32,
}

impl Cascade {
    pub fn new(st: &State, area: Rect, now: f64) -> Self {
        let geo = layout(st, area);
        let mut queue: Vec<(Card, Pos2)> = Vec::new();
        // On prend le dessus de chaque pile à tour de rôle : rois d'abord.
        let mut spots = geo.spots;
        spots.sort_by_key(|s| (s.idx, s.pile));
        queue.extend(spots.iter().rev().take(52).map(|s| (s.card, s.pos)).collect::<Vec<_>>().into_iter().rev());
        let mut rng = Rng(mix(now.to_bits()));
        let burst = (rng.below(2) == 1).then(|| {
            let k = area.height() / 700.0;
            queue
                .iter()
                .enumerate()
                .map(|(i, &(card, _))| Spark {
                    card,
                    pos: pos2(area.center().x - geo.w / 2.0, area.bottom() + 30.0),
                    vel: vec2((rng.f32() - 0.5) * area.width() * 0.011, -(15.0 + rng.f32() * 9.0) * k.sqrt()),
                    spin: 0.05 + rng.f32() * 0.09,
                    turn: rng.f32() * 6.0,
                    wait: i as f32 * 3.0,
                })
                .collect()
        });
        Cascade { trails: vec![], queue, ball: None, clock: now, rng, burst }
    }

    pub fn show(&mut self, ui: &Ui, deck: &mut Deck, st: &State, area: Rect) {
        let full = ui.max_rect();
        let geo = layout(st, area);
        let now = ui.input(|i| i.time);
        self.clock = self.clock.max(now - 0.1);
        if self.burst.is_some() {
            self.show_burst(ui, deck, &geo, full, now);
            return;
        }
        while self.clock < now {
            self.clock += 1.0 / 60.0;
            for _ in 0..2 {
                self.step(full, geo.size());
            }
        }
        let p = ui.painter();
        for (c, trail) in &self.trails {
            let id = deck.face_id(p.ctx(), *c, geo.w);
            let mut mesh = Mesh::with_texture(id);
            for &q in trail {
                mesh.add_rect_with_uv(geo.rect(q), uv(), Color32::WHITE);
            }
            p.add(mesh);
        }
        if !self.queue.is_empty() || self.ball.is_some() {
            ui.ctx().request_repaint();
        }
    }

    fn show_burst(&mut self, ui: &Ui, deck: &mut Deck, geo: &Geo, full: Rect, now: f64) {
        let list = self.burst.as_mut().unwrap();
        let p = ui.painter();
        while self.clock < now {
            self.clock += 1.0 / 60.0;
            for s in list.iter_mut() {
                if s.wait > 0.0 {
                    s.wait -= 1.0;
                } else {
                    s.vel.y += 0.3;
                    s.pos += s.vel;
                    s.turn += s.spin;
                }
            }
        }
        list.retain(|s| s.wait > 0.0 || s.vel.y < 0.0 || s.pos.y < full.bottom() + geo.h);
        for s in list.iter().filter(|s| s.wait <= 0.0) {
            // La carte pivote sur elle-même : face, tranche, dos, tranche…
            deck.card(p, geo.rect(s.pos), s.card, 0.5 + 0.5 * s.turn.cos());
        }
        if !list.is_empty() {
            ui.ctx().request_repaint();
        }
    }

    fn step(&mut self, full: Rect, size: Vec2) {
        let Some((pos, vel)) = &mut self.ball else {
            if let Some((c, at)) = self.queue.pop() {
                let dir = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                let v = vec2(dir * (2.2 + self.rng.f32() * 4.6), -self.rng.f32() * 5.0);
                self.ball = Some((at, v));
                self.trails.push((c, vec![at]));
                if self.trails.len() > 26 {
                    self.trails.remove(0);
                }
            }
            return;
        };
        vel.y += 0.42;
        *pos += *vel;
        let floor = full.bottom() - size.y;
        if pos.y > floor {
            pos.y = floor;
            vel.y *= -0.8;
        }
        let gone = pos.x + size.x < full.left() || pos.x > full.right();
        self.trails.last_mut().unwrap().1.push(*pos);
        if gone {
            self.ball = None;
        }
    }
}
