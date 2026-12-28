//! Solveur commun aux cinq jeux : recherche « meilleur d'abord », limitée en
//! nombre de positions (jamais en temps) pour donner partout le même résultat.
use crate::cards::*;
use crate::rules::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub struct IdHash(u64);
impl Hasher for IdHash {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {}
    fn write_u64(&mut self, v: u64) {
        self.0 = v;
    }
}
pub type Seen = HashSet<u64, BuildHasherDefault<IdHash>>;

fn pile_hash(v: &[Card], salt: u64) -> u64 {
    let mut h = mix(salt.wrapping_add(0x51_7C_C1));
    for c in v {
        h = (h ^ c.face() as u64).wrapping_mul(0x100_0000_01B3).rotate_left(23) ^ h >> 17;
    }
    mix(h)
}

/// Empreinte d'une position ; l'ordre des colonnes n'y compte pas quand il ne
/// change rien au jeu.
pub fn key(s: &State) -> u64 {
    let mut h = 0u64;
    let t = tableau(s.mode);
    match s.mode {
        Mode::Klondike | Mode::Spider | Mode::FreeCell => {
            for p in t {
                h = h.wrapping_add(pile_hash(&s.piles[p], 1));
            }
            match s.mode {
                Mode::Klondike => {
                    for f in 2..6 {
                        h = h.wrapping_add(mix(1000 + f as u64 * 20 + s.piles[f].len() as u64));
                    }
                    if s.variant == 1 {
                        // Une carte à la fois : seule la suite des cartes compte.
                        let mut v = s.piles[WASTE].clone();
                        v.extend(s.piles[STOCK].iter().rev().map(|c| c.face_up()));
                        h = h.wrapping_add(pile_hash(&v, 2));
                    } else {
                        h = h.wrapping_add(pile_hash(&s.piles[STOCK], 2)).wrapping_add(pile_hash(&s.piles[WASTE], 3));
                    }
                }
                Mode::FreeCell => {
                    for c in 0..4 {
                        if let Some(c) = s.top(c) {
                            h = h.wrapping_add(mix(7000 + c.face() as u64));
                        }
                    }
                }
                _ => h = h.wrapping_add(mix(9000 + s.piles[STOCK].len() as u64)),
            }
        }
        _ => {
            let mut m = 0u64;
            for (i, p) in t.enumerate() {
                m |= (!s.piles[p].is_empty() as u64) << i;
            }
            h = mix(m) ^ mix(77 + s.piles[STOCK].len() as u64 + 100 * s.passes as u64);
            h = if s.mode == Mode::TriPeaks {
                h.wrapping_add(mix(500 + s.top(WASTE).map_or(0, |c| c.rank()) as u64))
            } else {
                h.wrapping_add(pile_hash(&s.piles[WASTE], 5)).wrapping_add(pile_hash(&s.piles[STOCK], 6))
            };
        }
    }
    h
}

/// Distance estimée à la victoire (plus petit = mieux).
pub fn eval(s: &State) -> i32 {
    let t = tableau(s.mode);
    let mut h = 0i32;
    match s.mode {
        Mode::Klondike => {
            for p in t {
                let v = &s.piles[p];
                let hidden = v.iter().filter(|c| !c.up()).count() as i32;
                h += hidden * 10 + hidden * hidden;
                // Une petite carte coincée sous une suite retarde les fondations.
                for (i, c) in v.iter().enumerate() {
                    if c.up() {
                        let need = c.rank() as i32 - s.piles[2 + c.suit() as usize].len() as i32;
                        if need <= 2 {
                            h += (v.len() - 1 - i).min(4) as i32;
                        }
                    }
                }
            }
            h += 4 * (s.piles[STOCK].len() + s.piles[WASTE].len()) as i32;
            let f: Vec<i32> = (2..6).map(|p| s.piles[p].len() as i32).collect();
            let lo = *f.iter().min().unwrap();
            for x in f {
                h += (13 - x) * 5 + (x - lo - 3).max(0) * 3;
            }
        }
        Mode::FreeCell => {
            let f: [i32; 4] = std::array::from_fn(|i| s.piles[4 + i].len() as i32);
            h += (52 - f.iter().sum::<i32>()) * 6;
            for p in t {
                let v = &s.piles[p];
                if v.is_empty() {
                    h -= 6;
                }
                let mut low = 99;
                for (i, c) in v.iter().enumerate() {
                    let r = c.rank() as i32;
                    if low < r {
                        h += 3;
                    }
                    low = low.min(r);
                    if r == f[c.suit() as usize] + 1 {
                        h += 4 * (v.len() - 1 - i) as i32;
                    }
                }
            }
            h += 5 * (0..4).filter(|&p| !s.piles[p].is_empty()).count() as i32;
        }
        Mode::Spider => {
            let left = 8 - s.progress() as i32;
            h += left * 60;
            for p in t {
                let v = &s.piles[p];
                if v.is_empty() {
                    h -= 25;
                }
                let mut run = 0;
                for i in 0..v.len() {
                    if !v[i].up() {
                        h += 14;
                        continue;
                    }
                    if i == 0 {
                        // Un roi au fond d'une colonne est à sa place.
                        h += (13 - v[i].rank() as i32) / 3;
                    } else if v[i - 1].up() && v[i - 1].rank() == v[i].rank() + 1 {
                        if v[i - 1].suit() == v[i].suit() {
                            run += 1;
                            h -= 2 + run / 3;
                            continue;
                        }
                        h += 5;
                    } else {
                        h += 10;
                    }
                    run = 0;
                }
            }
            // Distribuer salit dix colonnes : on compense pour ne pas s'enliser avant.
            h += (s.piles[STOCK].len() / 10) as i32 * 82;
        }
        Mode::Pyramid => {
            let left = 28 - s.progress() as i32;
            h += left * 10 + (s.piles[STOCK].len() + s.piles[WASTE].len()) as i32 + s.passes as i32 * 6;
        }
        Mode::TriPeaks => {
            for p in t {
                if !s.piles[p].is_empty() {
                    h += if s.piles[p][0].up() { 6 } else { 9 };
                }
            }
            h += (23 - s.piles[STOCK].len() as i32) * 5;
        }
    }
    h
}

struct Node {
    parent: u32,
    deals: u8,
    mv: Mv,
    st: Option<Box<State>>,
}

pub struct Found {
    pub path: Vec<Mv>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub nodes: usize,
}

/// Pourquoi aucune solution n'est rendue.
pub enum Miss {
    /// Tout a été exploré : la position est perdue.
    Dead,
    /// Limite de recherche atteinte : on ne sait pas.
    Unknown,
}

/// Une recherche qu'on peut faire avancer par petits morceaux.
pub struct Search {
    nodes: Vec<Node>,
    seen: Seen,
    heap: BinaryHeap<Reverse<(i32, u32, u32)>>,
    scratch: State,
    expanded: usize,
    budget: usize,
}

impl Search {
    pub fn new(start: &State, budget: usize) -> Self {
        let mut seen = Seen::default();
        seen.insert(key(start));
        Search {
            nodes: vec![Node { parent: 0, deals: 0, mv: Mv::Deal, st: Some(Box::new(start.clone())) }],
            seen,
            heap: BinaryHeap::from([Reverse((0, 0, 0))]),
            scratch: start.clone(),
            expanded: 0,
            budget,
        }
    }

    /// Examine au plus `n` positions ; `None` tant que rien n'est décidé.
    pub fn run(&mut self, n: usize) -> Option<Result<Found, Miss>> {
        let (mut mvs, mut stock) = (Vec::new(), Vec::new());
        let Search { nodes, seen, heap, scratch, expanded, budget } = self;
        for _ in 0..n {
            let Some(Reverse((_, depth, at))) = heap.pop() else { return Some(Err(Miss::Dead)) };
            *expanded += 1;
            if *expanded > *budget {
                return Some(Err(Miss::Unknown));
            }
            let cur = nodes[at as usize].st.take().unwrap();
            cur.moves(&mut mvs);
            cur.stock_plays(&mut stock);
            for (deals, mv) in mvs.iter().map(|&m| (0u8, m)).chain(stock.iter().copied()) {
                scratch.copy_from(&cur);
                for _ in 0..deals {
                    scratch.apply(Mv::Deal);
                }
                scratch.apply(mv);
                if !seen.insert(key(scratch)) {
                    continue;
                }
                let id = nodes.len() as u32;
                if scratch.won() {
                    nodes.push(Node { parent: at, deals, mv, st: None });
                    return Some(Ok(Found { path: trace(nodes, id), nodes: *expanded }));
                }
                let d = depth + 1 + deals as u32;
                nodes.push(Node { parent: at, deals, mv, st: Some(Box::new(scratch.clone())) });
                heap.push(Reverse((eval(scratch) * 4 + d as i32, d, id)));
            }
        }
        None
    }
}

/// Cherche une suite de coups gagnante depuis `start`.
pub fn solve(start: &State, budget: usize, stop: Option<&AtomicBool>) -> Result<Found, Miss> {
    let mut s = Search::new(start, budget);
    loop {
        if let Some(r) = s.run(256) {
            return r;
        }
        if stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
            return Err(Miss::Unknown);
        }
    }
}

fn trace(nodes: &[Node], mut id: u32) -> Vec<Mv> {
    let mut out = Vec::new();
    while id != 0 {
        let n = &nodes[id as usize];
        out.push(n.mv);
        out.extend(std::iter::repeat_n(Mv::Deal, n.deals as usize));
        id = n.parent;
    }
    out.reverse();
    out
}

#[cfg(not(target_arch = "wasm32"))]
/// Part de parties gagnées par un joueur qui choisit au feeling, sans prévoir
/// ni annuler : mesure de la difficulté ressentie.
pub fn casual_rate(start: &State, tries: usize, rng: &mut Rng) -> f32 {
    let mut wins = 0;
    let (mut mvs, mut stock) = (Vec::new(), Vec::new());
    let mut scratch = start.clone();
    for _ in 0..tries {
        let mut st = start.clone();
        let mut seen = Seen::default();
        seen.insert(key(&st));
        for _ in 0..260 {
            if st.won() {
                wins += 1;
                break;
            }
            st.moves(&mut mvs);
            st.stock_plays(&mut stock);
            let mut best: Option<(f32, State)> = None;
            for (deals, mv) in mvs.iter().map(|&m| (0u8, m)).chain(stock.iter().copied()) {
                scratch.copy_from(&st);
                for _ in 0..deals {
                    scratch.apply(Mv::Deal);
                }
                scratch.apply(mv);
                if seen.contains(&key(&scratch)) {
                    continue;
                }
                let noise = -(rng.f32().max(1e-6).ln()) * 6.0;
                let v = eval(&scratch) as f32 + noise + deals as f32;
                if best.as_ref().is_none_or(|b| v < b.0) {
                    best = Some((v, scratch.clone()));
                }
            }
            match best {
                Some((_, s)) => {
                    seen.insert(key(&s));
                    st = s;
                }
                None => break,
            }
        }
    }
    wins as f32 / tries as f32
}
