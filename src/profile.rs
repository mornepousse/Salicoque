//! Profil du joueur : statistiques, carrière, défis du jour, succès, réglages.
use crate::cards::{Rng, mix};
use crate::pool;
use crate::rules::*;
use crate::session::*;
use crate::store;
use crate::ui::num;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeStats {
    pub played: u32,
    pub won: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub best_time: Option<u32>,
    pub fewest_moves: Option<u32>,
    pub best_score: i32,
    pub best_run: u32,
    pub total_time: f64,
    /// (jouées, gagnées) par difficulté ; la dernière case est « au hasard ».
    pub by_diff: [(u32, u32); 6],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub table: u8,
    pub back: u8,
    pub sound: bool,
    pub volume: f32,
    pub simple: bool,
    pub four: bool,
    pub show_time: bool,
    pub animations: bool,
    /// Dernier choix de partie libre : (variante, difficulté) par jeu.
    pub last: [(u8, usize); 5],
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            table: 0,
            back: 0,
            sound: true,
            volume: 0.6,
            simple: false,
            four: false,
            show_time: true,
            animations: true,
            last: MODES.map(|m| (m.usual(), 0)),
        }
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Version de la sauvegarde (1 : expérience du jeu Windows, 2 : cinq mille
    /// niveaux par jeu).
    pub scale: u32,
    pub xp: u64,
    /// Expérience propre à chaque jeu.
    pub xp_mode: [u64; 5],
    pub modes: [ModeStats; 5],
    /// Étoiles par niveau : jeu, puis difficulté, puis niveau.
    pub levels: [[Vec<u8>; 5]; 5],
    /// Difficulté du dernier niveau joué, par jeu.
    pub chapter: [usize; 5],
    /// Étoiles des versions à cent niveaux ; vide une fois reprises.
    #[serde(skip_serializing_if = "no_stars")]
    pub career: [Vec<u8>; 5],
    /// Date → défis réussis (un bit par jeu).
    pub daily: BTreeMap<String, u8>,
    /// Succès obtenus → date.
    pub awards: BTreeMap<String, String>,
    pub settings: Settings,
    pub saves: BTreeMap<String, Saved>,
    pub clean_wins: u32,
    /// Dernières parties, la plus récente à la fin.
    pub log: Vec<Past>,
}

/// Une ligne de l'historique.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Past {
    pub date: String,
    pub mode: Mode,
    pub what: String,
    pub won: bool,
    pub moves: u32,
    pub secs: u32,
}
const LOG_MAX: usize = 200;
const VERSION: u32 = 2;

fn no_stars(v: &[Vec<u8>; 5]) -> bool {
    v.iter().all(Vec::is_empty)
}

/// « Niveau 12 · Facile », « Défi du 3 mars · Expert », « Moyen · 1 carte ».
pub fn label(spec: Spec, source: &Source) -> String {
    let name = |d: usize| pool::DIFFS.get(d).copied().unwrap_or("Au hasard");
    match source {
        Source::Free { diff } => match spec.mode.variant_name(spec.variant) {
            "" => name(*diff).to_string(),
            v => format!("{} · {v}", name(*diff)),
        },
        Source::Career { level } => format!("Niveau {} · {}", num((level % pool::PER_CHAPTER + 1) as i64), name(level / pool::PER_CHAPTER)),
        Source::Daily { date, diff } => {
            let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap_or_default();
            format!("Défi du {} {} · {}", d.day(), MONTHS[d.month0() as usize], name(*diff))
        }
    }
}
pub const MONTHS: [&str; 12] = [
    "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre",
];

/// Ce qui vient d'être gagné, pour l'écran de fin.
#[derive(Clone, Default, Debug)]
pub struct Reward {
    pub xp: u64,
    pub score: i32,
    pub bonus: i32,
    pub stars: u8,
    pub level_up: Option<u32>,
    /// Niveau atteint dans ce jeu.
    pub mode_up: Option<u32>,
    pub records: Vec<&'static str>,
    pub awards: Vec<&'static str>,
}

impl Profile {
    pub fn load() -> Profile {
        match store::read("profil") {
            Some(b) => {
                let mut p: Profile = serde_json::from_str(&b).unwrap_or_else(|_| {
                    // Sauvegarde abîmée : on la garde de côté plutôt que de l'écraser.
                    let _ = store::write("profil-illisible", &b);
                    Profile::default()
                });
                if p.scale < 1 {
                    let _ = store::write("profil-ancien-bareme", &b);
                    p.rescale();
                }
                if p.scale < 2 {
                    let _ = store::write("profil-cent-niveaux", &b);
                    p.regroup();
                }
                p
            }
            None => Profile { scale: VERSION, ..Default::default() },
        }
    }

    /// Passe à la nouvelle échelle d'expérience en gardant le même niveau et
    /// le même avancement ; le total est réparti selon les victoires.
    pub fn rescale(&mut self) {
        let (mut l, mut left) = (1u64, self.xp);
        while left >= 200 + 50 * (l - 1) {
            left -= 200 + 50 * (l - 1);
            l += 1;
        }
        let part = left as f64 / (200 + 50 * (l - 1)) as f64;
        self.xp = (1..l).map(need).sum::<u64>() + (need(l) as f64 * part).ceil() as u64;
        let won = self.won().max(1) as u64;
        self.xp_mode = std::array::from_fn(|i| self.xp * self.modes[i].won as u64 / won);
        self.scale = 1;
    }

    /// Passe de cent niveaux par jeu à mille par difficulté : les vingt
    /// niveaux de chaque chapitre deviennent les vingt premiers.
    pub fn regroup(&mut self) {
        const OLD: usize = 20;
        for (m, stars) in std::mem::take(&mut self.career).into_iter().enumerate() {
            self.chapter[m] = (stars.len().saturating_sub(1) / OLD).min(4);
            for (c, part) in stars.chunks(OLD).take(5).enumerate() {
                self.levels[m][c] = part.to_vec();
            }
        }
        for (key, mut s) in std::mem::take(&mut self.saves) {
            let key = match &mut s.source {
                Source::Career { level } => {
                    *level = (*level / OLD).min(4) * pool::PER_CHAPTER + *level % OLD;
                    slot(s.spec.mode, &s.source)
                }
                _ => key,
            };
            self.saves.insert(key, s);
        }
        // Au Klondike, on pioche désormais trois cartes, sauf choix contraire.
        self.settings.last[Mode::Klondike as usize].0 = Mode::Klondike.usual();
        self.scale = 2;
    }

    pub fn save(&self) -> Result<(), String> {
        store::write("profil", &serde_json::to_string(self).map_err(|e| e.to_string())?)
    }

    pub fn played(&self) -> u32 {
        self.modes.iter().map(|m| m.played).sum()
    }
    pub fn won(&self) -> u32 {
        self.modes.iter().map(|m| m.won).sum()
    }

    /// (niveau, points dans le niveau, points pour le suivant)
    pub fn level(&self) -> (u32, u64, u64) {
        level_of(self.xp)
    }

    pub fn stars(&self, mode: Mode, level: usize) -> u8 {
        let (c, k) = (level / pool::PER_CHAPTER, level % pool::PER_CHAPTER);
        self.levels[mode as usize][c].get(k).copied().unwrap_or(0)
    }
    /// Niveaux gagnés dans une difficulté.
    pub fn done_in(&self, mode: Mode, ch: usize) -> usize {
        self.levels[mode as usize][ch].iter().filter(|s| **s & 1 != 0).count()
    }
    pub fn levels_done(&self, mode: Mode) -> usize {
        (0..5).map(|c| self.done_in(mode, c)).sum()
    }
    pub fn star_count(&self, mode: Mode) -> u32 {
        self.levels[mode as usize].iter().flatten().map(|s| s.count_ones()).sum()
    }
    /// Premiers niveaux pas encore gagnés d'une difficulté.
    fn waiting(&self, mode: Mode, ch: usize) -> impl Iterator<Item = usize> {
        let from = ch * pool::PER_CHAPTER;
        (from..from + pool::PER_CHAPTER).filter(move |&l| self.stars(mode, l) & 1 == 0)
    }
    /// Dernier niveau ouvert d'une difficulté : on peut en laisser deux en
    /// attente avant d'être arrêté.
    pub fn open_until(&self, mode: Mode, ch: usize) -> usize {
        self.waiting(mode, ch).nth(2).unwrap_or((ch + 1) * pool::PER_CHAPTER - 1)
    }
    pub fn next_in(&self, mode: Mode, ch: usize) -> usize {
        self.waiting(mode, ch).next().unwrap_or((ch + 1) * pool::PER_CHAPTER - 1)
    }
    /// Niveau proposé : la suite de la dernière difficulté jouée.
    pub fn next_level(&self, mode: Mode) -> usize {
        self.next_in(mode, self.chapter[mode as usize].min(4))
    }

    pub fn daily_done(&self, date: &str, mode: Mode) -> bool {
        self.daily.get(date).is_some_and(|b| b >> mode as u8 & 1 == 1)
    }
    pub fn daily_count(&self, date: &str) -> u32 {
        self.daily.get(date).map_or(0, |b| b.count_ones())
    }
    /// Pièces gagnées pendant un mois de défis.
    pub fn month_coins(&self, y: i32, m: u32) -> u32 {
        let p = format!("{y:04}-{m:02}-");
        let of = |(k, bits): (&String, &u8)| -> u32 {
            let Ok(d) = NaiveDate::parse_from_str(k, "%Y-%m-%d") else { return 0 };
            let sum: u32 =
                MODES.iter().filter(|&&m| bits >> m as u8 & 1 == 1).map(|&m| COINS[daily_diff(d, m)]).sum();
            sum + if bits.count_ones() == 5 { DAY_BONUS } else { 0 }
        };
        self.daily.iter().filter(|(k, _)| k.starts_with(&p)).map(of).sum()
    }
    /// Jours d'affilée avec au moins un défi réussi.
    pub fn daily_streak(&self, today: NaiveDate) -> u32 {
        let mut d = today;
        if self.daily_count(&iso(d)) == 0 {
            d = d.pred_opt().unwrap();
        }
        let mut n = 0;
        while self.daily_count(&iso(d)) > 0 {
            n += 1;
            d = d.pred_opt().unwrap();
        }
        n
    }

    pub fn diff_of(source: &Source) -> usize {
        match source {
            Source::Free { diff } | Source::Daily { diff, .. } => *diff,
            Source::Career { level } => level / pool::PER_CHAPTER,
        }
    }

    /// Premier coup d'une partie : elle compte désormais comme jouée.
    pub fn count_start(&mut self, g: &mut Session) {
        if !g.s.counted {
            g.s.counted = true;
            let m = &mut self.modes[g.mode() as usize];
            m.played += 1;
            m.by_diff[Self::diff_of(&g.s.source)].0 += 1;
        }
    }

    fn remember(&mut self, s: &Saved, won: bool) {
        self.log.push(Past {
            date: iso(today()),
            mode: s.spec.mode,
            what: label(s.spec, &s.source),
            won,
            moves: s.count,
            secs: s.elapsed as u32,
        });
        let extra = self.log.len().saturating_sub(LOG_MAX);
        self.log.drain(..extra);
    }

    pub fn count_loss(&mut self, s: &Saved) {
        let m = &mut self.modes[s.spec.mode as usize];
        m.streak = 0;
        m.total_time += s.elapsed as f64;
        self.remember(s, false);
    }

    pub fn count_win(&mut self, g: &mut Session) -> Reward {
        let mode = g.mode();
        self.remember(&g.s, !g.s.assisted);
        let mut r = Reward { score: g.st.score, ..Default::default() };
        if g.s.assisted {
            self.modes[mode as usize].total_time += g.s.elapsed as f64;
            return r;
        }
        let full = g.st.won();
        let before = self.level().0;
        let diff = Self::diff_of(&g.s.source);
        let run = g.is_run();
        let mode_before = level_of(self.xp_mode[mode as usize]).0;
        let mut xp = match &g.s.source {
            Source::Free { .. } if run => RUN_XP[g.s.run_boards.clamp(1, 3) as usize - 1][diff],
            Source::Free { .. } => match (mode, g.s.spec.variant) {
                (Mode::Klondike, _) => [300, 500, 700, 1000, 2000, 300][diff],
                (Mode::Spider, 1) => [400, 600, 1000, 1500, 2000, 400][diff],
                (Mode::Spider, 2) => [800, 1000, 1500, 2000, 3000, 1500][diff],
                (Mode::Spider, _) => [1500, 2000, 2500, 3000, 4000, 3000][diff],
                _ => [300, 500, 700, 1000, 2000, 300][diff],
            },
            _ => [300, 500, 1000, 2000, 3000, 300][diff],
        } as f32;
        if run {
            r.score = g.s.run_score;
        } else if full {
            r.bonus = g.time_bonus();
            r.score += r.bonus;
        }
        // Une partie en trois distributions n'a ni temps ni coups comparables.
        let full = full && !run;
        let m = &mut self.modes[mode as usize];
        m.won += 1;
        m.by_diff[diff].1 += 1;
        m.streak += 1;
        m.best_streak = m.best_streak.max(m.streak);
        m.best_run = m.best_run.max(g.s.run_boards);
        m.total_time += g.s.elapsed as f64;
        if full {
            let t = g.s.elapsed.ceil() as u32;
            let first = m.won == 1;
            if m.best_time.is_none_or(|b| t < b) {
                m.best_time = Some(t);
                if !first {
                    r.records.push("Meilleur temps");
                }
            }
            if m.fewest_moves.is_none_or(|b| g.s.count < b) {
                m.fewest_moves = Some(g.s.count);
                if !first {
                    r.records.push("Moins de coups");
                }
            }
        }
        if (full || run) && r.score > m.best_score {
            if m.best_score > 0 {
                r.records.push("Meilleur score");
            }
            m.best_score = r.score;
        }
        if g.s.undos == 0 && g.s.hints == 0 {
            self.clean_wins += 1;
        }
        match &g.s.source {
            Source::Career { level } => {
                r.stars = g.stars();
                let k = level % pool::PER_CHAPTER;
                let v = &mut self.levels[mode as usize][level / pool::PER_CHAPTER];
                if v.len() <= k {
                    v.resize(k + 1, 0);
                }
                let new = (r.stars & !v[k]).count_ones();
                v[k] |= r.stars;
                xp = if new > 0 { xp + 100.0 * new as f32 } else { xp * 0.4 };
            }
            Source::Daily { date, .. } => {
                let b = self.daily.entry(date.clone()).or_default();
                let new = *b >> mode as u8 & 1 == 0;
                *b |= 1 << mode as u8;
                if !new {
                    xp *= 0.4;
                }
            }
            Source::Free { .. } => {}
        }
        r.xp = xp.round() as u64;
        self.xp += r.xp;
        self.xp_mode[mode as usize] += r.xp;
        let mode_after = level_of(self.xp_mode[mode as usize]).0;
        r.mode_up = (mode_after > mode_before).then_some(mode_after);
        let after = self.level().0;
        r.level_up = (after > before).then_some(after);
        r
    }

    /// Enregistre les succès tout juste atteints et les renvoie.
    pub fn new_awards(&mut self, today: NaiveDate) -> Vec<&'static str> {
        let mut out = Vec::new();
        for a in awards(self) {
            if a.cur >= a.goal && !self.awards.contains_key(a.name) {
                self.awards.insert(a.name.into(), iso(today));
                out.push(a.name);
            }
        }
        out
    }
}

/// Expérience par difficulté (la dernière : au hasard) pour un, deux ou trois
/// plateaux dégagés dans une partie de Pyramid ou de TriPeaks.
const RUN_XP: [[i32; 6]; 3] =
    [[150, 250, 350, 500, 800, 150], [400, 600, 800, 1200, 2000, 300], [700, 1000, 1500, 2000, 3000, 450]];

fn need(level: u64) -> u64 {
    1000 + 200 * (level - 1)
}

pub fn level_of(xp: u64) -> (u32, u64, u64) {
    let (mut l, mut left) = (1u64, xp);
    while left >= need(l) {
        left -= need(l);
        l += 1;
    }
    (l as u32, left, need(l))
}

/// Un titre tous les cinq niveaux, comme dans le jeu Windows.
pub fn title(level: u32) -> &'static str {
    const T: [&str; 21] = [
        "Nouveau", "Recrue", "Passionné", "Apprenti", "Diplômé", "Connaisseur", "Talentueux", "Doué", "Chevronné",
        "Spécialiste", "Expert", "Vétéran", "Pro", "Requin des cartes", "Génie", "Maître", "Superstar", "As",
        "Champion", "Légende", "Grand maître",
    ];
    T[(level as usize / 5).min(20)]
}

pub struct Award {
    pub name: &'static str,
    pub desc: &'static str,
    pub cur: u32,
    pub goal: u32,
}

pub fn awards(p: &Profile) -> Vec<Award> {
    let a = |name, desc, cur: u32, goal| Award { name, desc, cur: cur.min(goal), goal };
    let won = p.won();
    let w = |m: Mode| p.modes[m as usize].won;
    let stars: u32 = MODES.iter().map(|&m| p.star_count(m)).sum();
    let done = MODES.map(|m| p.levels_done(m) as u32);
    let (levels, most) = (done.iter().sum::<u32>(), done.into_iter().max().unwrap_or(0));
    let daily: u32 = p.daily.values().map(|b| b.count_ones()).sum();
    let full_days = p.daily.values().filter(|b| b.count_ones() == 5).count() as u32;
    let hard = |d: usize| p.modes.iter().map(|m| m.by_diff[d].1).sum::<u32>();
    let streak = p.modes.iter().map(|m| m.best_streak).max().unwrap_or(0);
    let chapter = |c: usize| {
        MODES
            .iter()
            .any(|&m| (0..20).all(|k| p.stars(m, c * pool::PER_CHAPTER + k) & 1 == 1)) as u32
    };
    let quick = |m: Mode, s: u32| p.modes[m as usize].best_time.is_some_and(|t| t <= s) as u32;
    vec![
        a("Première victoire", "Gagner une partie", won, 1),
        a("Bien lancé", "Gagner 10 parties", won, 10),
        a("Pilier de table", "Gagner 100 parties", won, 100),
        a("Mille et une donnes", "Jouer 1 001 parties", p.played(), 1001),
        a("Touche-à-tout", "Gagner dans les cinq jeux", MODES.iter().filter(|&&m| w(m) > 0).count() as u32, 5),
        a("Maître du Klondike", "Gagner 50 parties de Klondike", w(Mode::Klondike), 50),
        a("Tisseur de toiles", "Gagner 25 parties de Spider", w(Mode::Spider), 25),
        a("Esprit libre", "Gagner 50 parties de FreeCell", w(Mode::FreeCell), 50),
        a("Pilleur de tombes", "Gagner 50 parties de Pyramid", w(Mode::Pyramid), 50),
        a("Alpiniste", "Gagner 50 parties de TriPeaks", w(Mode::TriPeaks), 50),
        a("Bonne série", "Gagner 5 parties d'affilée dans un jeu", streak, 5),
        a("Inarrêtable", "Gagner 15 parties d'affilée dans un jeu", streak, 15),
        a("Sans filet", "Gagner 10 parties sans annuler ni indice", p.clean_wins, 10),
        a("Les grands moyens", "Gagner 10 parties en Expert", hard(3), 10),
        a("Au sommet", "Gagner 10 parties en Maître", hard(4), 10),
        a("Main leste", "Finir un Klondike en 3 minutes", quick(Mode::Klondike, 180), 1),
        a("Express", "Finir un TriPeaks en 1 minute", quick(Mode::TriPeaks, 60), 1),
        a("Rendez-vous", "Réussir 10 défis du jour", daily, 10),
        a("Fidèle au poste", "Réussir 150 défis du jour", daily, 150),
        a("Journée parfaite", "Réussir les cinq défis d'une même date", full_days, 1),
        a("Premier chapitre", "Finir les 20 premiers niveaux Facile d'un jeu", chapter(0), 1),
        a("Dernier chapitre", "Finir les 20 premiers niveaux Maître d'un jeu", chapter(4), 1),
        a("Au long cours", "Gagner 100 niveaux", levels, 100),
        a("Tour du monde", "Gagner 1 000 niveaux", levels, 1000),
        a("Marathonien", "Gagner 1 000 niveaux dans un seul jeu", most, 1000),
        a("Ciel étoilé", "Gagner 100 étoiles de carrière", stars, 100),
        a("Voie lactée", "Gagner 750 étoiles de carrière", stars, 750),
    ]
}

pub fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// Pièces d'un défi selon sa difficulté, et prime pour les cinq du jour.
pub const COINS: [u32; 5] = [100, 150, 200, 300, 300];
pub const DAY_BONUS: u32 = 250;
/// Badges du mois : (pièces, nom).
pub const BADGES: [(u32, &str); 4] = [(3000, "Bronze"), (9000, "Argent"), (17000, "Or"), (25000, "Diamant")];

pub fn daily_diff(date: NaiveDate, mode: Mode) -> usize {
    [0, 1, 1, 2, 3][((date.num_days_from_ce() as u64 + mode as u64 * 2) % 5) as usize]
}

/// Défi d'une date et d'un jeu : le même pour toujours, sans connexion.
pub fn daily(date: NaiveDate, mode: Mode) -> (Spec, usize, Goal) {
    let mut rng = Rng(mix(date.num_days_from_ce() as u64 * 5 + mode as u64 + 0xDEF1));
    let diff = daily_diff(date, mode);
    let rare = rng.below(4) == 0;
    let variant = match (mode, diff) {
        (Mode::Klondike, _) => 3,
        (Mode::Spider, 1) if rare => 2,
        (Mode::Spider, 3) if rare => 4,
        (Mode::Spider, d) => [1, 1, 2, 2][d],
        _ => 1,
    };
    let (spec, e) = pool::pick(mode, variant, diff, &mut rng);
    let goal = match rng.below(10) {
        0..4 => Goal::Win,
        4..7 if mode != Mode::Spider => rank_goal(spec, diff, &mut rng),
        4..8 => Goal::Half((e.half * 3 / 2 + 14) / 5 * 5),
        _ => Goal::WinMoves((e.moves * 13 / 10 + 14) / 5 * 5),
    };
    (spec, diff, goal)
}

fn rank_goal(spec: Spec, diff: usize, rng: &mut Rng) -> Goal {
    if matches!(spec.mode, Mode::Klondike | Mode::FreeCell) {
        // Plus le rang est haut, plus il faut avancer dans la partie.
        return Goal::Rank { rank: (3 + diff * 3 + rng.below(3)).min(13) as u8, n: 4 };
    }
    let st = State::deal(spec);
    let some: Vec<(u8, u32)> = (1..=13).map(|r| (r, rank_left(&st, r))).filter(|r| r.1 >= 2).collect();
    let (rank, n) = some[rng.below(some.len())];
    Goal::Rank { rank, n: n as u8 }
}

pub fn goal_text(mode: Mode, g: Goal) -> String {
    match g {
        Goal::Win => match mode {
            Mode::Pyramid => "Démonter toute la pyramide".into(),
            Mode::TriPeaks => "Dégager les trois sommets".into(),
            _ => "Terminer la partie".into(),
        },
        Goal::WinMoves(n) => format!("Terminer en {n} coups au plus"),
        Goal::WinTime(t) => format!("Terminer en {} minutes{}", t / 60, if t % 60 != 0 { " 30" } else { "" }),
        Goal::Rank { rank, n } => {
            const N: [&str; 14] = [
                "", "as", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "valets", "dames",
                "rois",
            ];
            let n = ["", "", "deux", "trois", "quatre"][n as usize];
            match mode {
                Mode::Klondike | Mode::FreeCell => format!("Monter les {n} {} sur les as", N[rank as usize]),
                _ => format!("Retirer les {n} {} du plateau", N[rank as usize]),
            }
        }
        Goal::Half(n) => match mode {
            Mode::Klondike | Mode::FreeCell => format!("Monter 26 cartes sur les as en {n} coups"),
            Mode::Spider => format!("Compléter 4 suites en {n} coups"),
            _ => format!("Retirer 14 cartes en {n} coups"),
        },
    }
}
