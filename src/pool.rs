//! Réserve de donnes gagnables, classées de la plus facile à la plus dure.
use crate::cards::*;
use crate::rules::*;
use std::sync::OnceLock;

static BIN: &[u8] = include_bytes!("../assets/donnes.bin");
pub const DIFFS: [&str; 5] = ["Facile", "Moyen", "Difficile", "Expert", "Maître"];

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub seed: u32,
    /// Longueur d'une solution connue.
    pub moves: u32,
    /// Coup où cette solution atteint la moitié du jeu.
    pub half: u32,
}

type Pools = Vec<((Mode, u8), Vec<Entry>)>;

fn pools() -> &'static Pools {
    static P: OnceLock<Pools> = OnceLock::new();
    P.get_or_init(|| {
        let u32_at = |o: usize| u32::from_le_bytes(BIN[o..o + 4].try_into().unwrap());
        let u16_at = |o: usize| u16::from_le_bytes(BIN[o..o + 2].try_into().unwrap()) as u32;
        let mut at = 0;
        let mut out = Vec::new();
        for m in MODES {
            for &v in m.variants() {
                let n = u32_at(at) as usize;
                at += 4;
                let rows =
                    (0..n).map(|i| at + i * 8).map(|o| Entry { seed: u32_at(o), moves: u16_at(o + 4), half: u16_at(o + 6) });
                out.push(((m, v), rows.collect()));
                at += n * 8;
            }
        }
        out
    })
}

/// Donnes d'une variante pour une difficulté de 0 à 4.
pub fn band(mode: Mode, variant: u8, diff: usize) -> &'static [Entry] {
    let v = &pools().iter().find(|p| p.0 == (mode, variant)).unwrap().1;
    let n = v.len();
    &v[n * diff / 5..n * (diff + 1) / 5]
}

pub fn pick(mode: Mode, variant: u8, diff: usize, rng: &mut Rng) -> (Spec, Entry) {
    let b = band(mode, variant, diff);
    let e = b[rng.below(b.len())];
    (Spec { mode, variant, seed: e.seed, sym: rng.below(8) as u8 }, e)
}

pub const LEVELS: usize = 100;
pub const PER_CHAPTER: usize = 20;

/// Niveau de carrière `n` (0 à 99) d'un jeu : toujours la même donne.
pub fn career(mode: Mode, n: usize) -> (Spec, Entry, usize) {
    let ch = n / PER_CHAPTER;
    let (variant, diff) = match mode {
        Mode::Klondike => [(1, 0), (1, 2), (3, 1), (3, 2), (3, 4)][ch],
        Mode::Spider => [(1, 0), (1, 3), (2, 1), (2, 3), (4, 2)][ch],
        _ => (1, ch),
    };
    let b = band(mode, variant, diff);
    let mut rng = Rng(mix(n as u64 * 31 + mode as u64 * 7919 + 5));
    // La difficulté monte aussi à l'intérieur du chapitre.
    let k = n % PER_CHAPTER;
    let i = (b.len() * k + rng.below(b.len())) / PER_CHAPTER;
    let e = b[i.min(b.len() - 1)];
    (Spec { mode, variant, seed: e.seed, sym: rng.below(8) as u8 }, e, ch)
}

/// Coups et secondes à ne pas dépasser pour les deux étoiles bonus.
pub fn career_par(mode: Mode, n: usize) -> (u32, u32) {
    let (_, e, ch) = career(mode, n);
    let moves = (e.moves as f32 * 1.25) as u32 / 5 * 5 + 10;
    let base = [360, 600, 420, 210, 180][mode as usize];
    (moves, base + base * ch as u32 / 4)
}
