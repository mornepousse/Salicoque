//! Outil d'atelier (`--forge`) : cherche des donnes gagnables et les classe.
//! Ses résultats sont livrés dans `assets/donnes.bin`.
use crate::cards::*;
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
            let next = AtomicU32::new(1);
            let rows = Mutex::new(Vec::new());
            std::thread::scope(|sc| {
                for _ in 0..threads {
                    sc.spawn(|| {
                        loop {
                            let seed = next.fetch_add(1, Ordering::Relaxed);
                            if seed > per {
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
            // Du plus facile au plus difficile.
            rows.sort_by(|a, b| b.rate.total_cmp(&a.rate).then(a.nodes.cmp(&b.nodes)).then(a.seed.cmp(&b.seed)));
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
