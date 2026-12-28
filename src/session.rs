//! Une partie en cours : coups, annulation, objectif, temps, sauvegarde.
use crate::rules::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Goal {
    Win,
    WinMoves(u32),
    WinTime(u32),
    /// Atteindre la moitié du jeu en un nombre de coups limité.
    Half(u32),
    /// Sortir les `n` cartes d'un rang (monter les dames, retirer les as…).
    Rank { rank: u8, n: u8 },
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Source {
    /// Difficulté 0-4, ou 5 : au hasard, sans garantie.
    Free { diff: usize },
    Career { level: usize },
    /// Date au format AAAA-MM-JJ.
    Daily { date: String, diff: usize },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    Won,
    /// Objectif manqué (trop de coups ou de temps).
    Failed,
}

/// Ce qui est écrit sur le disque : la donne et la liste des coups suffisent
/// à tout reconstruire.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Saved {
    pub spec: Spec,
    pub source: Source,
    pub goal: Goal,
    pub moves: Vec<Mv>,
    pub count: u32,
    pub elapsed: f32,
    pub undos: u32,
    pub hints: u32,
    pub counted: bool,
    pub assisted: bool,
    pub run_boards: u32,
    pub run_score: i32,
    /// Distributions déjà épuisées (Pyramid et TriPeaks en partie libre).
    #[serde(default)]
    pub deal_no: u32,
    /// TriPeaks : nombres de coups auxquels une annulation a cassé la suite.
    #[serde(default)]
    pub breaks: Vec<u32>,
}

/// Une partie libre de Pyramid ou de TriPeaks donne droit à trois distributions.
pub const DEALS: u32 = 3;

/// Spider : le coup annulé reste payé, et l'annulation compte comme un coup.
const UNDO_COST: i32 = 2;

pub struct Session {
    pub s: Saved,
    pub st: State,
    past: Vec<State>,
    pub outcome: Option<Outcome>,
    /// Change à chaque coup : permet de jeter un calcul périmé.
    pub stamp: u64,
}

impl Session {
    pub fn new(spec: Spec, source: Source, goal: Goal) -> Self {
        Self::load(Saved {
            spec,
            source,
            goal,
            moves: vec![],
            count: 0,
            elapsed: 0.0,
            undos: 0,
            hints: 0,
            counted: false,
            assisted: false,
            run_boards: 0,
            run_score: 0,
            deal_no: 0,
            breaks: vec![],
        })
    }

    pub fn load(mut s: Saved) -> Self {
        let mut st = State::deal(s.spec);
        let mut past = Vec::new();
        let mut kept = 0;
        if st.mode == Mode::Spider {
            st.score = (st.score - UNDO_COST * s.undos as i32).max(0);
        }
        for &m in &s.moves {
            if s.breaks.contains(&kept) {
                st.streak = 0;
            }
            if !st.legal(m) {
                break;
            }
            past.push(st.clone());
            st.apply(m);
            kept += 1;
        }
        s.moves.truncate(kept as usize);
        if s.breaks.contains(&kept) {
            st.streak = 0;
        }
        let mut me = Session { s, st, past, outcome: None, stamp: 1 };
        me.check();
        me
    }

    pub fn mode(&self) -> Mode {
        self.s.spec.mode
    }

    /// Partie en plusieurs distributions, au score cumulé.
    pub fn is_run(&self) -> bool {
        matches!(self.s.source, Source::Free { .. }) && matches!(self.mode(), Mode::Pyramid | Mode::TriPeaks)
    }

    /// Avancement de l'objectif : (fait, à faire).
    pub fn goal_progress(&self) -> (u32, u32) {
        match self.s.goal {
            Goal::Rank { rank, n } => {
                let st = &self.st;
                let done = match st.mode {
                    Mode::Klondike | Mode::FreeCell => {
                        foundations(st.mode).filter(|&p| st.piles[p].len() >= rank as usize).count() as u32
                    }
                    _ => (n as u32).saturating_sub(rank_left(st, rank)),
                };
                (done, n as u32)
            }
            Goal::Half(_) => (self.st.progress(), self.st.progress_max() / 2),
            _ => (self.st.progress(), self.st.progress_max()),
        }
    }

    pub fn slot(&self) -> String {
        slot(self.mode(), &self.s.source)
    }

    pub fn play(&mut self, mv: Mv) -> bool {
        if self.outcome.is_some() || !self.st.legal(mv) {
            return false;
        }
        self.past.push(self.st.clone());
        self.st.apply(mv);
        self.s.moves.push(mv);
        self.s.count += 1;
        self.stamp += 1;
        self.check();
        true
    }

    pub fn can_undo(&self) -> bool {
        self.outcome.is_none() && !self.past.is_empty()
    }

    /// Comme dans le jeu de Windows : le compteur de coups redescend, mais
    /// annuler coûte un point à Spider et casse la suite à TriPeaks.
    pub fn undo(&mut self) -> bool {
        if !self.can_undo() {
            return false;
        }
        self.st = self.past.pop().unwrap();
        self.s.moves.pop();
        self.s.count = self.s.count.saturating_sub(1);
        self.s.undos += 1;
        match self.mode() {
            Mode::Spider => {
                for st in self.past.iter_mut().chain([&mut self.st]) {
                    st.score = (st.score - UNDO_COST).max(0);
                }
            }
            Mode::TriPeaks => {
                let at = self.s.moves.len() as u32;
                self.st.streak = 0;
                self.s.breaks.retain(|&b| b < at);
                self.s.breaks.push(at);
            }
            _ => {}
        }
        self.stamp += 1;
        true
    }

    pub fn restart(&mut self) {
        self.st = State::deal(self.s.spec);
        self.past.clear();
        self.s.moves.clear();
        self.s.breaks.clear();
        self.s.count = 0;
        self.s.elapsed = 0.0;
        self.s.undos = 0;
        self.s.hints = 0;
        self.s.assisted = false;
        self.outcome = None;
        self.stamp += 1;
    }

    pub fn tick(&mut self, dt: f32) {
        if self.outcome.is_none() && !self.s.moves.is_empty() {
            self.s.elapsed += dt;
            self.check();
        }
    }

    pub fn goal_reached(&self) -> bool {
        match self.s.goal {
            Goal::Half(_) | Goal::Rank { .. } => {
                let (a, b) = self.goal_progress();
                a >= b
            }
            _ => self.st.won(),
        }
    }

    fn check(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        let over = match self.s.goal {
            Goal::Win | Goal::Rank { .. } => false,
            Goal::WinMoves(n) | Goal::Half(n) => {
                self.s.count > n || (self.s.count == n && !self.goal_reached())
            }
            Goal::WinTime(t) => self.s.elapsed > t as f32,
        };
        if over {
            self.outcome = Some(Outcome::Failed);
        } else if self.goal_reached() {
            self.outcome = Some(Outcome::Won);
        }
    }

    /// Prime de rapidité ajoutée au score à la victoire.
    pub fn time_bonus(&self) -> i32 {
        let t = self.s.elapsed.max(30.0);
        let k = match self.mode() {
            Mode::Klondike => 700_000.0,
            Mode::Spider => 60_000.0,
            Mode::FreeCell => 100_000.0,
            Mode::Pyramid | Mode::TriPeaks => return 0,
        };
        (k / t) as i32 / 5 * 5
    }

    /// Étoiles de carrière : bit 0 victoire, bit 1 coups, bit 2 temps.
    pub fn stars(&self) -> u8 {
        let Source::Career { level } = self.s.source else { return 0 };
        let (moves, secs) = crate::pool::career_par(self.mode(), level);
        1 | ((self.s.count <= moves) as u8) << 1 | ((self.s.elapsed <= secs as f32) as u8) << 2
    }
}

/// Cartes d'un rang encore sur le plateau (Pyramid et TriPeaks).
pub fn rank_left(st: &State, rank: u8) -> u32 {
    tableau(st.mode).filter(|&p| st.top(p).is_some_and(|c| c.rank() == rank)).count() as u32
}

pub fn slot(mode: Mode, source: &Source) -> String {
    match source {
        Source::Free { .. } => format!("libre-{}", mode.name()),
        Source::Career { level } => format!("carriere-{}-{level}", mode.name()),
        Source::Daily { date, .. } => format!("defi-{date}-{}", mode.name()),
    }
}
