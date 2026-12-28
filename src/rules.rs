//! Règles des cinq jeux : distribution, coups permis, application d'un coup.
use crate::cards::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash, PartialOrd, Ord)]
pub enum Mode {
    Klondike,
    Spider,
    FreeCell,
    Pyramid,
    TriPeaks,
}
pub const MODES: [Mode; 5] = [Mode::Klondike, Mode::Spider, Mode::FreeCell, Mode::Pyramid, Mode::TriPeaks];

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Klondike => "Klondike",
            Mode::Spider => "Spider",
            Mode::FreeCell => "FreeCell",
            Mode::Pyramid => "Pyramid",
            Mode::TriPeaks => "TriPeaks",
        }
    }
    /// Variantes : nombre de cartes piochées (Klondike) ou de couleurs (Spider).
    pub fn variants(self) -> &'static [u8] {
        match self {
            Mode::Klondike => &[1, 3],
            Mode::Spider => &[1, 2, 4],
            _ => &[1],
        }
    }
    /// Variante proposée d'abord : trois cartes piochées au Klondike.
    pub fn usual(self) -> u8 {
        if self == Mode::Klondike { 3 } else { 1 }
    }
    pub fn variant_name(self, v: u8) -> &'static str {
        match (self, v) {
            (Mode::Klondike, 1) => "1 carte",
            (Mode::Klondike, _) => "3 cartes",
            (Mode::Spider, 1) => "1 couleur",
            (Mode::Spider, 2) => "2 couleurs",
            (Mode::Spider, _) => "4 couleurs",
            _ => "",
        }
    }
}

/// TriPeaks : 100 points, puis 300, 500, 700… tant que la suite continue.
pub fn streak_points(n: u16) -> i32 {
    100 * (2 * n as i32 - 1)
}

/// Ce qui définit entièrement une donne.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Spec {
    pub mode: Mode,
    pub variant: u8,
    pub seed: u32,
    /// Échange de couleurs équivalent (0-7) : change l'aspect, pas la solution.
    pub sym: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mv {
    /// Pioche (ou retourne le talon quand la pioche est vide).
    Deal,
    Move { from: u8, n: u8, to: u8 },
    Pair { a: u8, b: u8 },
    King { a: u8 },
}

#[derive(Clone, Debug)]
pub struct State {
    pub mode: Mode,
    pub variant: u8,
    pub piles: Vec<Vec<Card>>,
    pub score: i32,
    /// Cartes jouées à la suite (TriPeaks).
    pub streak: u16,
    /// Fois où le talon a été retourné.
    pub passes: u16,
    /// Cartes du talon montrées en éventail (Klondike) : ce qui reste du
    /// dernier tirage, au moins une.
    pub fan: u8,
}

pub const STOCK: usize = 0;
pub const WASTE: usize = 1;
pub const PYRAMID_REDEALS: u16 = 2;

/// Premières piles « à construire » et nombre, par jeu.
pub fn foundations(m: Mode) -> std::ops::Range<usize> {
    match m {
        Mode::Klondike => 2..6,
        Mode::FreeCell => 4..8,
        Mode::Spider => 1..9,
        Mode::Pyramid => 2..3,
        Mode::TriPeaks => 0..0,
    }
}
pub fn tableau(m: Mode) -> std::ops::Range<usize> {
    match m {
        Mode::Klondike => 6..13,
        Mode::FreeCell => 8..16,
        Mode::Spider => 9..19,
        Mode::Pyramid => 3..31,
        Mode::TriPeaks => 2..30,
    }
}

/// (rangée, colonne) d'une place de la pyramide.
pub fn pyr_pos(i: usize) -> (usize, usize) {
    let mut r = 0;
    let mut s = 0;
    while i >= s + r + 1 {
        s += r + 1;
        r += 1;
    }
    (r, i - s)
}

/// Les deux places qui recouvrent la place `i`, s'il y en a.
pub fn covers(m: Mode, i: usize) -> Option<[usize; 2]> {
    match m {
        Mode::Pyramid => {
            let (r, _) = pyr_pos(i);
            (r < 6).then(|| [i + r + 1, i + r + 2])
        }
        _ => match i {
            0..3 => Some([3 + 2 * i, 4 + 2 * i]),
            3..9 => {
                let (p, k) = ((i - 3) / 2, (i - 3) % 2);
                Some([9 + 3 * p + k, 10 + 3 * p + k])
            }
            9..18 => Some([i + 9, i + 10]),
            _ => None,
        },
    }
}

/// Position horizontale (en largeurs de carte) et rangée d'une place de TriPeaks.
pub fn peak_pos(i: usize) -> (f32, usize) {
    match i {
        0..3 => (3.0 * i as f32 + 1.5, 0),
        3..9 => {
            let (p, k) = ((i - 3) / 2, (i - 3) % 2);
            ((3 * p + k) as f32 + 1.0, 1)
        }
        9..18 => ((i - 9) as f32 + 0.5, 2),
        _ => ((i - 18) as f32, 3),
    }
}

fn swap_suit(s: u8, sym: u8) -> u8 {
    let mut s = s;
    if sym & 1 != 0 && s & 1 == 1 {
        s ^= 2;
    }
    if sym & 2 != 0 && s & 1 == 0 {
        s ^= 2;
    }
    if sym & 4 != 0 {
        s ^= 1;
    }
    s
}

impl State {
    pub fn deal(spec: Spec) -> State {
        let Spec { mode, variant, seed, sym } = spec;
        let sym = match (mode, variant) {
            (Mode::Spider, 1) => 0,
            (Mode::Spider, 2) => sym & 4,
            _ => sym,
        };
        let mut deck: Vec<Card> = if mode == Mode::Spider {
            (0..104)
                .map(|i| {
                    let k = (i / 13) as u8;
                    let suit = match variant {
                        1 => 0,
                        2 => k % 2,
                        _ => k % 4,
                    };
                    Card::new(swap_suit(suit, sym), (i % 13) as u8 + 1, i)
                })
                .collect()
        } else {
            (0..52).map(|i| Card::new(swap_suit((i / 13) as u8, sym), (i % 13) as u8 + 1, i)).collect()
        };
        // La graine ne dépend pas de `sym` : même mélange, autres couleurs.
        Rng(mix(seed as u64 ^ (mode as u64) << 40 ^ (variant as u64) << 48)).shuffle(&mut deck);
        let npiles = tableau(mode).end;
        let mut piles: Vec<Vec<Card>> = vec![Vec::new(); npiles];
        let mut score = 0;
        let t = tableau(mode).start;
        match mode {
            Mode::Klondike => {
                for c in 0..7 {
                    for r in 0..=c {
                        let card = deck.pop().unwrap();
                        piles[t + c].push(if r == c { card.face_up() } else { card });
                    }
                }
                piles[STOCK] = deck;
            }
            Mode::Spider => {
                for i in 0..54 {
                    let card = deck.pop().unwrap();
                    piles[t + i % 10].push(if i >= 44 { card.face_up() } else { card });
                }
                piles[STOCK] = deck;
                score = 500;
            }
            Mode::FreeCell => {
                for i in 0..52 {
                    piles[t + i % 8].push(deck.pop().unwrap().face_up());
                }
            }
            Mode::Pyramid => {
                for i in 0..28 {
                    piles[t + i].push(deck.pop().unwrap().face_up());
                }
                piles[STOCK] = deck;
                if let Some(c) = piles[STOCK].last_mut() {
                    *c = c.face_up();
                }
            }
            Mode::TriPeaks => {
                for i in 0..28 {
                    let c = deck.pop().unwrap();
                    piles[t + i].push(if i >= 18 { c.face_up() } else { c });
                }
                piles[WASTE].push(deck.pop().unwrap().face_up());
                piles[STOCK] = deck;
            }
        }
        State { mode, variant, piles, score, streak: 0, passes: 0, fan: 0 }
    }

    pub fn copy_from(&mut self, o: &State) {
        self.mode = o.mode;
        self.variant = o.variant;
        self.piles.clone_from(&o.piles);
        self.score = o.score;
        self.streak = o.streak;
        self.passes = o.passes;
        self.fan = o.fan;
    }

    pub fn top(&self, p: usize) -> Option<Card> {
        self.piles[p].last().copied()
    }

    pub fn won(&self) -> bool {
        match self.mode {
            Mode::Klondike | Mode::FreeCell => foundations(self.mode).all(|p| self.piles[p].len() == 13),
            Mode::Spider => foundations(self.mode).all(|p| !self.piles[p].is_empty()),
            _ => tableau(self.mode).all(|p| self.piles[p].is_empty()),
        }
    }

    /// Avancement compté par les objectifs partiels.
    pub fn progress(&self) -> u32 {
        match self.mode {
            Mode::Klondike | Mode::FreeCell => foundations(self.mode).map(|p| self.piles[p].len() as u32).sum(),
            Mode::Spider => foundations(self.mode).filter(|&p| !self.piles[p].is_empty()).count() as u32,
            _ => tableau(self.mode).filter(|&p| self.piles[p].is_empty()).count() as u32,
        }
    }
    pub fn progress_max(&self) -> u32 {
        match self.mode {
            Mode::Klondike | Mode::FreeCell => 52,
            Mode::Spider => 8,
            _ => 28,
        }
    }

    pub fn uncovered(&self, place: usize) -> bool {
        let t = tableau(self.mode).start;
        covers(self.mode, place).is_none_or(|c| c.iter().all(|&k| self.piles[t + k].is_empty()))
    }

    /// Carte jouable isolément (Pyramid et TriPeaks).
    pub fn exposed(&self, p: usize) -> bool {
        if self.piles[p].is_empty() {
            return false;
        }
        let t = tableau(self.mode);
        if t.contains(&p) {
            return self.uncovered(p - t.start);
        }
        self.mode == Mode::Pyramid && (p == STOCK || p == WASTE)
    }

    fn free_cells(&self) -> usize {
        (0..4).filter(|&p| self.piles[p].is_empty()).count()
    }

    /// Longueur de la suite déplaçable au bout d'une colonne.
    pub fn run_len(&self, p: usize) -> usize {
        let v = &self.piles[p];
        let mut n = 0;
        for i in (0..v.len()).rev() {
            if !v[i].up() {
                break;
            }
            if n > 0 {
                let (a, b) = (v[i], v[i + 1]);
                let ok = a.rank() == b.rank() + 1
                    && if self.mode == Mode::Spider { a.suit() == b.suit() } else { a.red() != b.red() };
                if !ok {
                    break;
                }
            }
            n += 1;
        }
        n
    }

    /// Peut-on prendre les `n` dernières cartes de cette pile ?
    pub fn can_pick(&self, p: usize, n: usize) -> bool {
        let m = self.mode;
        if n == 0 || n > self.piles[p].len() {
            return false;
        }
        match m {
            Mode::Klondike | Mode::FreeCell | Mode::Spider => {
                if tableau(m).contains(&p) {
                    n <= self.run_len(p)
                } else {
                    n == 1
                        && match m {
                            Mode::Klondike => p != STOCK,
                            Mode::FreeCell => true,
                            _ => false,
                        }
                }
            }
            _ => n == 1 && self.exposed(p),
        }
    }

    pub fn legal(&self, mv: Mv) -> bool {
        let m = self.mode;
        match mv {
            Mv::Deal => match m {
                Mode::FreeCell => false,
                Mode::Klondike => self.piles[STOCK].len() + self.piles[WASTE].len() > 0,
                Mode::Pyramid => {
                    !self.piles[STOCK].is_empty()
                        || (!self.piles[WASTE].is_empty() && self.passes < PYRAMID_REDEALS)
                }
                Mode::TriPeaks => !self.piles[STOCK].is_empty(),
                Mode::Spider => {
                    let total: usize = tableau(m).map(|p| self.piles[p].len()).sum();
                    !self.piles[STOCK].is_empty()
                        && (total < 10 || tableau(m).all(|p| !self.piles[p].is_empty()))
                }
            },
            Mv::King { a } => m == Mode::Pyramid && self.exposed(a as usize) && self.top(a as usize).unwrap().rank() == 13,
            Mv::Pair { a, b } => {
                m == Mode::Pyramid
                    && a != b
                    && self.exposed(a as usize)
                    && self.exposed(b as usize)
                    && self.top(a as usize).unwrap().rank() + self.top(b as usize).unwrap().rank() == 13
            }
            Mv::Move { from, n, to } => {
                let (from, n, to) = (from as usize, n as usize, to as usize);
                if from == to || to >= self.piles.len() || !self.can_pick(from, n) {
                    return false;
                }
                let v = &self.piles[from];
                let c = v[v.len() - n];
                let top = self.top(to);
                match m {
                    Mode::Klondike | Mode::FreeCell => {
                        if foundations(m).contains(&to) {
                            if n != 1 || foundations(m).contains(&from) {
                                return false;
                            }
                            // Une fondation par couleur, dans l'ordre fixe.
                            (to - foundations(m).start) as u8 == c.suit() && self.piles[to].len() as u8 + 1 == c.rank()
                        } else if tableau(m).contains(&to) {
                            if m == Mode::FreeCell {
                                let empties =
                                    tableau(m).filter(|&p| p != to && p != from && self.piles[p].is_empty()).count();
                                if n > (self.free_cells() + 1) << empties {
                                    return false;
                                }
                            }
                            match top {
                                None => m == Mode::FreeCell || c.rank() == 13,
                                Some(t) => t.up() && t.rank() == c.rank() + 1 && t.red() != c.red(),
                            }
                        } else {
                            m == Mode::FreeCell && to < 4 && n == 1 && top.is_none() && from >= 4 && !foundations(m).contains(&from)
                        }
                    }
                    Mode::Spider => {
                        tableau(m).contains(&to) && top.is_none_or(|t| t.up() && t.rank() == c.rank() + 1)
                    }
                    Mode::TriPeaks => {
                        to == WASTE && tableau(m).contains(&from) && {
                            let d = (top.unwrap().rank() as i32 - c.rank() as i32).rem_euclid(13);
                            d == 1 || d == 12
                        }
                    }
                    Mode::Pyramid => false,
                }
            }
        }
    }

    /// Applique un coup déjà vérifié par `legal`.
    pub fn apply(&mut self, mv: Mv) {
        let m = self.mode;
        match mv {
            Mv::Deal => {
                self.streak = 0;
                match m {
                    Mode::Klondike => {
                        if self.piles[STOCK].is_empty() {
                            let w = std::mem::take(&mut self.piles[WASTE]);
                            self.piles[STOCK].extend(w.iter().rev().map(|c| c.face_down()));
                            self.passes += 1;
                            if self.variant == 1 {
                                self.add_score(-100);
                            }
                        } else {
                            self.fan = self.variant.min(self.piles[STOCK].len() as u8);
                            for _ in 0..self.variant {
                                if let Some(c) = self.piles[STOCK].pop() {
                                    self.piles[WASTE].push(c.face_up());
                                }
                            }
                        }
                    }
                    Mode::Spider => {
                        self.add_score(-1);
                        for p in tableau(m) {
                            if let Some(c) = self.piles[STOCK].pop() {
                                self.piles[p].push(c.face_up());
                            }
                        }
                        for p in tableau(m) {
                            self.collect_suit(p);
                        }
                    }
                    Mode::Pyramid => {
                        if let Some(c) = self.piles[STOCK].pop() {
                            self.piles[WASTE].push(c.face_up());
                        } else {
                            let w = std::mem::take(&mut self.piles[WASTE]);
                            self.piles[STOCK].extend(w.iter().rev().map(|c| c.face_down()));
                            self.passes += 1;
                        }
                        self.flip_top(STOCK);
                    }
                    Mode::TriPeaks => {
                        let c = self.piles[STOCK].pop().unwrap();
                        self.piles[WASTE].push(c.face_up());
                    }
                    Mode::FreeCell => {}
                }
            }
            Mv::King { a } => {
                self.discard(a as usize);
                self.add_score(5);
                self.pyramid_rows(&[a]);
            }
            Mv::Pair { a, b } => {
                self.discard(a as usize);
                self.discard(b as usize);
                self.add_score(5);
                self.pyramid_rows(&[a, b]);
            }
            Mv::Move { from, n, to } => {
                let (from, n, to) = (from as usize, n as usize, to as usize);
                let at = self.piles[from].len() - n;
                let (src, dst) = if from < to {
                    let (l, r) = self.piles.split_at_mut(to);
                    (&mut l[from], &mut r[0])
                } else {
                    let (l, r) = self.piles.split_at_mut(from);
                    (&mut r[0], &mut l[to])
                };
                dst.extend(src.drain(at..));
                match m {
                    Mode::Klondike => {
                        let f = foundations(m);
                        if from == WASTE {
                            self.fan = self.fan.saturating_sub(1).max(1);
                        }
                        if f.contains(&to) {
                            self.add_score(10);
                        } else if from == WASTE {
                            self.add_score(5);
                        } else if f.contains(&from) {
                            self.add_score(-15);
                        }
                        if tableau(m).contains(&from) && self.flip_top(from) {
                            self.add_score(5);
                        }
                    }
                    Mode::FreeCell => {
                        let f = foundations(m);
                        self.add_score(if f.contains(&to) {
                            10
                        } else if f.contains(&from) {
                            -15
                        } else {
                            0
                        });
                    }
                    Mode::Spider => {
                        self.add_score(-1);
                        self.flip_top(from);
                        self.collect_suit(to);
                    }
                    Mode::TriPeaks => {
                        self.streak += 1;
                        self.add_score(streak_points(self.streak));
                        let place = from - 2;
                        if place < 3 {
                            let cleared = (2..5).filter(|&p| self.piles[p].is_empty()).count();
                            self.add_score([0, 500, 1000, 5000][cleared]);
                        }
                        for i in 0..18 {
                            if !self.piles[2 + i].is_empty() && self.uncovered(i) {
                                self.flip_top(2 + i);
                            }
                        }
                    }
                    Mode::Pyramid => {}
                }
            }
        }
    }

    fn add_score(&mut self, d: i32) {
        self.score = (self.score + d).max(0);
    }

    fn discard(&mut self, p: usize) {
        let c = self.piles[p].pop().unwrap();
        self.piles[2].push(c);
        if p == STOCK {
            self.flip_top(STOCK);
        }
    }

    /// Prime quand une rangée entière de la pyramide disparaît.
    fn pyramid_rows(&mut self, played: &[u8]) {
        let mut rows: Vec<usize> =
            played.iter().filter(|&&p| p >= 3).map(|&p| pyr_pos(p as usize - 3).0).collect();
        rows.dedup();
        for r in rows {
            let s = r * (r + 1) / 2;
            if (s..=s + r).all(|i| self.piles[3 + i].is_empty()) {
                self.add_score([500, 250, 150, 100, 75, 50, 25][r]);
            }
        }
    }

    fn flip_top(&mut self, p: usize) -> bool {
        match self.piles[p].last_mut() {
            Some(c) if !c.up() => {
                *c = c.face_up();
                true
            }
            _ => false,
        }
    }

    /// Spider : range une suite complète roi → as de même couleur.
    fn collect_suit(&mut self, p: usize) {
        let v = &self.piles[p];
        if v.len() >= 13 && v[v.len() - 1].rank() == 1 && self.run_len(p) >= 13 {
            let at = v.len() - 13;
            let run: Vec<Card> = self.piles[p].drain(at..).collect();
            let done = foundations(Mode::Spider).find(|&d| self.piles[d].is_empty()).unwrap();
            self.piles[done] = run;
            self.add_score(100);
            self.flip_top(p);
        }
    }

    /// Coups sensés (les allers-retours inutiles sont écartés). Sert au
    /// solveur, aux indices et à la détection de blocage.
    pub fn moves(&self, out: &mut Vec<Mv>) {
        out.clear();
        let m = self.mode;
        let mk = |from: usize, n: usize, to: usize| Mv::Move { from: from as u8, n: n as u8, to: to as u8 };
        match m {
            Mode::Klondike => {
                if let Some(c) = self.top(WASTE) {
                    self.plays(WASTE, c, 1, out);
                }
                for p in tableau(m) {
                    let len = self.piles[p].len();
                    if len == 0 {
                        continue;
                    }
                    let f = 2 + self.top(p).unwrap().suit() as usize;
                    if self.legal(mk(p, 1, f)) {
                        out.push(mk(p, 1, f));
                    }
                    let run = self.run_len(p);
                    for n in 1..=run {
                        let c = self.piles[p][len - n];
                        let whole = n == run;
                        if whole && len == n && c.rank() == 13 {
                            continue;
                        }
                        if !whole {
                            // Couper une suite n'aide que si la carte découverte monte.
                            let under = self.piles[p][len - n - 1];
                            if self.piles[2 + under.suit() as usize].len() as u8 + 1 != under.rank() {
                                continue;
                            }
                        }
                        self.plays_tableau(p, n, out);
                    }
                }
                // Redescendre une carte de fondation sert parfois.
                for f in 2..6 {
                    if let Some(c) = self.top(f)
                        && c.rank() > 2
                    {
                        self.plays_tableau(f, 1, out);
                    }
                }
            }
            Mode::FreeCell => {
                for p in (0..4).chain(tableau(m)) {
                    if let Some(c) = self.top(p) {
                        let f = 4 + c.suit() as usize;
                        if self.legal(mk(p, 1, f)) {
                            out.push(mk(p, 1, f));
                        }
                    }
                }
                let empties = tableau(m).filter(|&p| self.piles[p].is_empty()).count();
                let free = self.free_cells();
                for p in 0..4 {
                    if self.top(p).is_some() {
                        self.plays_tableau(p, 1, out);
                    }
                }
                for p in tableau(m) {
                    let len = self.piles[p].len();
                    if len == 0 {
                        continue;
                    }
                    let run = self.run_len(p);
                    let mut empty_done = false;
                    for to in tableau(m) {
                        if to == p {
                            continue;
                        }
                        match self.top(to) {
                            Some(t) => {
                                // Une seule longueur peut convenir.
                                let low = self.top(p).unwrap();
                                if t.rank() > low.rank() {
                                    let n = (t.rank() - low.rank()) as usize;
                                    if n <= run && self.legal(mk(p, n, to)) {
                                        out.push(mk(p, n, to));
                                    }
                                }
                            }
                            None if !empty_done => {
                                empty_done = true;
                                let max = ((free + 1) << (empties - 1)).min(run);
                                for n in [max, 1] {
                                    if n < len && !out.contains(&mk(p, n, to)) {
                                        out.push(mk(p, n, to));
                                    }
                                }
                            }
                            None => {}
                        }
                    }
                    if free > 0 {
                        let cell = (0..4).find(|&c| self.piles[c].is_empty()).unwrap();
                        out.push(mk(p, 1, cell));
                    }
                }
            }
            Mode::Spider => {
                for p in tableau(m) {
                    let len = self.piles[p].len();
                    if len == 0 {
                        continue;
                    }
                    let run = self.run_len(p);
                    let low = self.top(p).unwrap().rank();
                    let mut empty_done = false;
                    for to in tableau(m) {
                        if to == p {
                            continue;
                        }
                        match self.top(to) {
                            Some(t) => {
                                if t.rank() > low && (t.rank() - low) as usize <= run {
                                    let n = (t.rank() - low) as usize;
                                    let same = t.suit() == self.top(p).unwrap().suit();
                                    // Couper une suite seulement pour en allonger une autre de même couleur.
                                    if n == run || same {
                                        out.push(mk(p, n, to));
                                    }
                                }
                            }
                            None if !empty_done => {
                                empty_done = true;
                                if run < len {
                                    out.push(mk(p, run, to));
                                }
                            }
                            None => {}
                        }
                    }
                }
                if self.legal(Mv::Deal) {
                    out.push(Mv::Deal);
                }
            }
            Mode::Pyramid => {
                let open: Vec<usize> = (0..self.piles.len()).filter(|&p| p != 2 && self.exposed(p)).collect();
                for (i, &a) in open.iter().enumerate() {
                    let ra = self.top(a).unwrap().rank();
                    if ra == 13 {
                        out.push(Mv::King { a: a as u8 });
                    }
                    for &b in &open[i + 1..] {
                        if ra + self.top(b).unwrap().rank() == 13 {
                            out.push(Mv::Pair { a: a as u8, b: b as u8 });
                        }
                    }
                }
                if self.legal(Mv::Deal) {
                    out.push(Mv::Deal);
                }
            }
            Mode::TriPeaks => {
                for p in tableau(m) {
                    if self.exposed(p) && self.legal(mk(p, 1, WASTE)) {
                        out.push(mk(p, 1, WASTE));
                    }
                }
                if self.legal(Mv::Deal) {
                    out.push(Mv::Deal);
                }
            }
        }
    }

    fn plays(&self, from: usize, c: Card, n: usize, out: &mut Vec<Mv>) {
        let f = 2 + c.suit() as usize;
        if self.piles[f].len() as u8 + 1 == c.rank() {
            out.push(Mv::Move { from: from as u8, n: 1, to: f as u8 });
        }
        self.plays_tableau(from, n, out);
    }

    fn plays_tableau(&self, from: usize, n: usize, out: &mut Vec<Mv>) {
        let mut empty_done = false;
        for to in tableau(self.mode) {
            if to == from || (self.piles[to].is_empty() && empty_done) {
                continue;
            }
            let mv = Mv::Move { from: from as u8, n: n as u8, to: to as u8 };
            if self.legal(mv) {
                empty_done |= self.piles[to].is_empty();
                out.push(mv);
            }
        }
    }

    /// Klondike : coups possibles avec chaque carte que la pioche peut
    /// amener, avec le nombre de tirages nécessaires.
    pub fn stock_plays(&self, out: &mut Vec<(u8, Mv)>) {
        out.clear();
        let (s, w) = (&self.piles[STOCK], &self.piles[WASTE]);
        let total = s.len() + w.len();
        if self.mode != Mode::Klondike || total == 0 {
            return;
        }
        let v = self.variant as usize;
        let mut seen = 1u64 << w.len();
        let mut cur = w.len();
        let mut tmp = Vec::new();
        for d in 1..=(2 * total / v + 4) {
            cur = if cur < total { (cur + v).min(total) } else { 0 };
            if seen >> cur & 1 == 1 {
                continue;
            }
            seen |= 1 << cur;
            if cur == 0 {
                continue;
            }
            let c = if cur <= w.len() { w[cur - 1] } else { s[s.len() - (cur - w.len())] };
            tmp.clear();
            self.plays(WASTE, c.face_up(), 1, &mut tmp);
            // `plays_tableau` passe par `legal`, qui regarde le talon actuel : on refait le test ici.
            tmp.retain(|m| matches!(m, Mv::Move { to, .. } if (2..6).contains(to)));
            let mut empty_done = false;
            for to in tableau(self.mode) {
                let ok = match self.top(to) {
                    None => !std::mem::replace(&mut empty_done, true) && c.rank() == 13,
                    Some(t) => t.rank() == c.rank() + 1 && t.red() != c.red(),
                };
                if ok {
                    tmp.push(Mv::Move { from: WASTE as u8, n: 1, to: to as u8 });
                }
            }
            out.extend(tmp.iter().map(|&m| (d as u8, m)));
        }
    }

    /// Reste-t-il au moins un coup utile ?
    pub fn stuck(&self) -> bool {
        if self.won() {
            return false;
        }
        let mut v = Vec::new();
        self.moves(&mut v);
        match self.mode {
            Mode::Klondike => {
                let mut s = Vec::new();
                self.stock_plays(&mut s);
                // Redescendre une fondation ne compte pas comme une issue.
                v.retain(|m| !matches!(m, Mv::Move { from, .. } if (2..6).contains(from)));
                v.is_empty() && s.is_empty()
            }
            Mode::Pyramid => {
                if v.iter().any(|m| *m != Mv::Deal) {
                    return false;
                }
                // Dérouler la pioche restante pour voir si une paire apparaît.
                let mut st = self.clone();
                for _ in 0..80 {
                    if !st.legal(Mv::Deal) {
                        return true;
                    }
                    st.apply(Mv::Deal);
                    st.moves(&mut v);
                    if v.iter().any(|m| *m != Mv::Deal) {
                        return false;
                    }
                }
                true
            }
            _ => v.is_empty(),
        }
    }

    /// Fin automatique : la partie se gagne en ne faisant que monter des cartes.
    pub fn easy_finish(&self) -> Option<Vec<Mv>> {
        if !matches!(self.mode, Mode::Klondike | Mode::FreeCell) || self.won() {
            return None;
        }
        if self.piles.iter().skip(2).any(|p| p.iter().any(|c| !c.up())) {
            return None;
        }
        // Au Klondike, il faut d'abord avoir placé toute la pioche.
        if self.mode == Mode::Klondike && !(self.piles[STOCK].is_empty() && self.piles[WASTE].is_empty()) {
            return None;
        }
        let up = foundations(self.mode);
        let mut st = self.clone();
        let mut out = Vec::new();
        while !st.won() {
            let mv = (0..st.piles.len()).filter(|p| !up.contains(p)).find_map(|p| {
                let to = up.start + st.top(p)?.suit() as usize;
                let mv = Mv::Move { from: p as u8, n: 1, to: to as u8 };
                st.legal(mv).then_some(mv)
            })?;
            st.apply(mv);
            out.push(mv);
        }
        Some(out)
    }
}
