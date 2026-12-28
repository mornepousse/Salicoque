//! Outil d'atelier (`--forge`) : cherche des donnes gagnables et les classe.
//! Ses résultats sont livrés dans `assets/donnes.bin` et `assets/niveaux.bin`.
use crate::cards::*;
use crate::pool;
use crate::rules::*;
use crate::solver::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

pub fn budget(mode: Mode, variant: u8) -> usize {
    match (mode, variant) {
        (Mode::Spider, 4) => 60_000,
        (Mode::Klondike, _) => 40_000,
        _ => 30_000,
    }
}

#[derive(Clone, Copy)]
pub struct Row {
    pub seed: u32,
    pub moves: u16,
    pub half: u16,
    pub rate: f32,
    pub nodes: u32,
}

/// Évalue une graine : solution, longueur, coup où la moitié est atteinte.
pub fn grade(mode: Mode, variant: u8, seed: u32) -> Option<Row> {
    let st = State::deal(Spec { mode, variant, seed, sym: 0 });
    let f = solve(&st, budget(mode, variant), None).ok()?;
    let mut s = st.clone();
    let mut half = 0;
    for (i, &m) in f.path.iter().enumerate() {
        assert!(s.legal(m), "coup interdit {m:?} dans {mode:?} {variant} graine {seed}");
        s.apply(m);
        if half == 0 && s.progress() * 2 >= s.progress_max() {
            half = i + 1;
        }
    }
    assert!(s.won());
    let rate = casual_rate(&st, 48, &mut Rng(seed as u64));
    Some(Row { seed, moves: f.path.len() as u16, half: half as u16, rate, nodes: f.nodes as u32 })
}

/// Évalue toutes les graines d'un intervalle, de la plus facile à la plus dure.
fn sweep(mode: Mode, variant: u8, seeds: std::ops::RangeInclusive<u32>, threads: usize) -> Vec<Row> {
    let next = AtomicU32::new(*seeds.start());
    let rows = Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed > *seeds.end() {
                        break;
                    }
                    if let Some(r) = grade(mode, variant, seed) {
                        rows.lock().unwrap().push(r);
                    }
                }
            });
        }
    });
    let mut rows = rows.into_inner().unwrap();
    rows.sort_by(|a, b| b.rate.total_cmp(&a.rate).then(a.nodes.cmp(&b.nodes)).then(a.seed.cmp(&b.seed)));
    rows
}

/// `--niveaux <fils> <fichier>` : les mille niveaux de chaque difficulté.
pub fn levels(args: &[String]) {
    let threads: usize = args.first().and_then(|a| a.parse().ok()).unwrap_or(12);
    // Graines jamais utilisées par la réserve des parties libres et des défis.
    const FROM: u32 = 10_001;
    let mut bin: Vec<u8> = Vec::new();
    for mode in MODES {
        let mut done: Vec<(u8, Vec<Row>)> = Vec::new();
        for ch in 0..pool::DIFFS.len() {
            let (variant, diff) = pool::chapter(mode, ch);
            if !done.iter().any(|d| d.0 == variant) {
                let n = match (mode, variant) {
                    (Mode::Klondike, _) => 8000,
                    (Mode::Spider, 2) => 9000,
                    // Le calcul est long : moins de donnes, tranche plus large.
                    (Mode::Spider, 4) => 32_000,
                    (Mode::Pyramid, _) => 12_500,
                    _ => 5600,
                };
                let t0 = std::time::Instant::now();
                let rows = sweep(mode, variant, FROM..=FROM + n, threads);
                println!("{} v{variant} : {} gagnables en {:.0} s", mode.name(), rows.len(), t0.elapsed().as_secs_f32());
                done.push((variant, rows));
            }
            let all = &done.iter().find(|d| d.0 == variant).unwrap().1;
            let n = all.len();
            let part = if variant == 4 { &all[n * 3 / 10..n * 7 / 10] } else { &all[n * diff / 5..n * (diff + 1) / 5] };
            let want = pool::PER_CHAPTER;
            assert!(part.len() >= want, "{mode:?} {ch} : {} donnes seulement", part.len());
            for k in 0..want {
                let r = &part[k * part.len() / want];
                let mut row = (r.seed, r.moves, (mix(r.seed as u64 * 5 + mode as u64) % 8) as u16);
                if k < FIRST && mode != Mode::Klondike {
                    row = first(mode, variant, diff, ch * FIRST + k);
                }
                assert!(row.1 < 1 << 13);
                bin.extend(row.0.to_le_bytes());
                bin.extend((row.1 | row.2 << 13).to_le_bytes());
            }
        }
    }
    std::fs::write(&args[1], bin).expect("écriture des niveaux");
}

/// Les cent niveaux des premières versions ouvrent chaque difficulté.
const FIRST: usize = 20;
fn first(mode: Mode, variant: u8, diff: usize, n: usize) -> (u32, u16, u16) {
    let b = pool::band(mode, variant, diff);
    let mut rng = Rng(mix(n as u64 * 31 + mode as u64 * 7919 + 5));
    let i = (b.len() * (n % FIRST) + rng.below(b.len())) / FIRST;
    let e = b[i.min(b.len() - 1)];
    (e.seed, e.moves as u16, rng.below(8) as u16)
}

pub fn run(args: &[String]) {
    let threads: usize = args.first().and_then(|a| a.parse().ok()).unwrap_or(12);
    // Facteur 1.0 : environ 2000 donnes gagnables par variante.
    let scale: f32 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(0.05);
    let out = args.get(2);
    let mut bin: Vec<u8> = Vec::new();
    for mode in MODES {
        for &variant in mode.variants() {
            let base = match (mode, variant) {
                (Mode::Klondike, 1) => 2400,
                (Mode::Klondike, _) | (Mode::Spider, 2) => 3000,
                (Mode::Spider, 4) => 9000,
                (Mode::Pyramid, _) => 4400,
                _ => 2200,
            };
            let per = (base as f32 * scale) as u32;
            let t0 = std::time::Instant::now();
            let rows = sweep(mode, variant, 1..=per, threads);
            let q = |f: usize| rows.get(rows.len() * f / 10).map_or((0., 0, 0), |r| (r.rate, r.nodes, r.moves));
            println!(
                "{:9} v{variant} : {:5}/{per} gagnables en {:5.1}s  | 10% {:?} 30% {:?} 50% {:?} 70% {:?} 90% {:?}",
                mode.name(),
                rows.len(),
                t0.elapsed().as_secs_f32(),
                q(1),
                q(3),
                q(5),
                q(7),
                q(9)
            );
            bin.extend((rows.len() as u32).to_le_bytes());
            for r in &rows {
                bin.extend(r.seed.to_le_bytes());
                bin.extend(r.moves.to_le_bytes());
                bin.extend(r.half.to_le_bytes());
            }
        }
    }
    if let Some(p) = out {
        std::fs::write(p, bin).expect("écriture du fichier de donnes");
    }
}
