//! Le programme : déroulement des parties et navigation entre les écrans.
use crate::art::Look;
use crate::board::*;
use crate::cards::*;
use crate::pool;
use crate::profile::*;
use crate::rules::*;
use crate::session::*;
use crate::solver;
use crate::sound::{Player, Snd};
use crate::ui::*;
use chrono::{Datelike, NaiveDate};
use eframe::egui::*;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Home,
    Mode(Mode),
    Game,
    Daily,
    Career,
    Stats,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Overlay {
    None,
    Rules(Mode),
    Menu,
    /// Confirmer avant d'abandonner ou de tout recommencer.
    Abandon,
}

/// Un chemin gagnant, ou `Err(vrai)` si la position est perdue à coup sûr.
type Answer = Result<Vec<Mv>, bool>;

enum Work {
    Thread { rx: Receiver<Answer>, stop: Arc<AtomicBool> },
    /// Dans un navigateur : un petit morceau de recherche par image.
    Steps(Box<solver::Search>),
}
struct Job {
    work: Work,
    stamp: u64,
    play_all: bool,
}
impl Drop for Job {
    fn drop(&mut self) {
        if let Work::Thread { stop, .. } = &self.work {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

fn answer(r: Result<solver::Found, solver::Miss>) -> Answer {
    r.map(|f| f.path).map_err(|e| matches!(e, solver::Miss::Dead))
}

/// Résultats recalculés seulement quand la position change.
#[derive(Default)]
struct Cache {
    stamp: u64,
    stuck: bool,
    finish: Option<Vec<Mv>>,
}

pub struct App {
    pub p: Profile,
    pub deck: Deck,
    pub board: Board,
    pub game: Option<Session>,
    pub screen: Screen,
    pub overlay: Overlay,
    /// Faux pendant les captures et les tests : rien n'est écrit sur le disque.
    pub persist: bool,
    /// Les navigateurs n'ont pas de fil de calcul séparé.
    pub no_threads: bool,
    pub sound: Player,
    pub reward: Option<Reward>,
    pub end_at: f64,
    job: Option<Job>,
    auto: VecDeque<Mv>,
    auto_next: f64,
    cache: Cache,
    toasts: Vec<(String, f64)>,
    bg: Option<(u8, [u32; 2], TextureHandle)>,
    dirty: bool,
    last_save: f64,
    pub today: NaiveDate,
    pub cal: (i32, u32),
    pub day: NaiveDate,
    pub stat_mode: usize,
    /// Page de niveaux affichée, si ce n'est pas celle du niveau en cours.
    pub page: [Option<usize>; 5],
    now: f64,
    last_tick: f64,
    rng: Rng,
    pub ended: bool,
}

pub const BAR: f32 = 52.0;
/// Un onglet peut se fermer sans prévenir : on y enregistre plus souvent.
const SAVE_EVERY: f64 = if cfg!(target_arch = "wasm32") { 0.4 } else { 2.0 };

impl App {
    pub fn new(p: Profile, persist: bool, sound: Player) -> Self {
        let look = Look { simple: p.settings.simple, four: p.settings.four, back: p.settings.back };
        let seed = chrono::Utc::now().timestamp_micros() as u64;
        let t = today();
        App {
            p,
            deck: Deck::new(look),
            board: Board::default(),
            game: None,
            screen: Screen::Home,
            overlay: Overlay::None,
            persist,
            no_threads: cfg!(target_arch = "wasm32"),
            sound,
            reward: None,
            end_at: 0.0,
            job: None,
            auto: VecDeque::new(),
            auto_next: 0.0,
            cache: Cache::default(),
            toasts: vec![],
            bg: None,
            dirty: false,
            last_save: 0.0,
            today: t,
            cal: (t.year(), t.month()),
            day: t,
            stat_mode: 0,
            page: [None; 5],
            now: 0.0,
            last_tick: 0.0,
            rng: Rng(mix(seed)),
            ended: false,
        }
    }

    pub fn toast(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.toasts.retain(|t| t.0 != s);
        self.toasts.push((s, self.now + 3.2));
    }

    fn play_sound(&self, s: Snd) {
        if self.p.settings.sound {
            self.sound.play(s, self.p.settings.volume);
        }
    }

    // ---- Parties -------------------------------------------------------

    pub fn start(&mut self, spec: Spec, source: Source, goal: Goal) {
        let key = slot(spec.mode, &source);
        self.stash();
        // La partie remplacée était commencée : elle compte comme perdue.
        if let Some(old) = self.p.saves.remove(&key)
            && old.counted
        {
            self.p.count_loss(&old);
        }
        self.enter(Session::new(spec, source, goal));
    }

    pub fn resume(&mut self, key: &str) -> bool {
        self.stash();
        let Some(s) = self.p.saves.get(key).cloned() else { return false };
        self.enter(Session::load(s));
        true
    }

    fn enter(&mut self, g: Session) {
        self.game = Some(g);
        self.screen = Screen::Game;
        self.overlay = Overlay::None;
        self.reward = None;
        self.ended = false;
        self.job = None;
        self.auto.clear();
        self.cache = Cache::default();
        self.toasts.clear();
        self.board.reset();
        self.dirty = true;
        self.play_sound(Snd::Deal);
    }

    pub fn start_free(&mut self, mode: Mode, variant: u8, diff: usize) {
        self.p.settings.last[mode as usize] = (variant, diff);
        let spec = self.new_spec(mode, variant, diff);
        self.start(spec, Source::Free { diff }, Goal::Win);
    }

    fn new_spec(&mut self, mode: Mode, variant: u8, diff: usize) -> Spec {
        if diff < 5 {
            pool::pick(mode, variant, diff, &mut self.rng).0
        } else {
            // Au hasard : un mélange quelconque, peut-être impossible.
            Spec { mode, variant, seed: self.rng.next() as u32, sym: self.rng.below(8) as u8 }
        }
    }

    pub fn start_level(&mut self, mode: Mode, level: usize) {
        let src = Source::Career { level };
        self.p.chapter[mode as usize] = level / pool::PER_CHAPTER;
        self.page[mode as usize] = None;
        if !self.resume(&slot(mode, &src)) {
            self.start(pool::career(mode, level).0, src, Goal::Win);
        }
    }

    pub fn start_daily(&mut self, date: NaiveDate, mode: Mode) {
        let (spec, diff, goal) = daily(date, mode);
        let src = Source::Daily { date: iso(date), diff };
        if !self.resume(&slot(mode, &src)) {
            self.start(spec, src, goal);
        }
    }

    /// Range la partie en cours pour pouvoir la reprendre plus tard.
    pub fn stash(&mut self) {
        if self.between() {
            // Fermé entre deux plateaux : on reprendra à la distribution suivante.
            let mut s = self.game.as_ref().unwrap().s.clone();
            if let Source::Free { diff } = s.source {
                s.deal_no += 1;
                s.moves.clear();
                s.breaks.clear();
                s.spec = self.new_spec(s.spec.mode, s.spec.variant, diff);
                self.p.saves.insert(slot(s.spec.mode, &s.source), s);
            }
            return;
        }
        if let Some(g) = &self.game {
            if g.outcome.is_none() && (!g.s.moves.is_empty() || g.s.deal_no > 0) {
                self.p.saves.insert(g.slot(), g.s.clone());
            } else if g.outcome.is_some() {
                self.p.saves.remove(&g.slot());
            }
        }
    }

    /// Un plateau vient d'être dégagé et il reste des distributions.
    pub fn between(&self) -> bool {
        self.ended
            && self.game.as_ref().is_some_and(|g| {
                g.is_run() && g.outcome == Some(Outcome::Won) && !g.s.assisted && self.reward.is_none()
            })
    }

    /// Distribution suivante de la même partie, score et temps conservés.
    pub fn next_deal(&mut self) {
        let Some(g) = &self.game else { return };
        let mut s = g.s.clone();
        let Source::Free { diff } = s.source else { return };
        if g.outcome.is_none() {
            // Plateau abandonné en cours : ses points restent acquis.
            s.run_score += g.st.score;
        }
        s.deal_no += 1;
        s.moves.clear();
        s.breaks.clear();
        s.spec = self.new_spec(s.spec.mode, s.spec.variant, diff);
        self.enter(Session::load(s));
    }

    /// Termine une partie à plusieurs distributions et la compte.
    pub fn close_run(&mut self) {
        let Some(g) = &mut self.game else { return };
        if g.outcome.is_none() {
            g.s.run_score += g.st.score;
        }
        g.outcome = Some(if g.s.run_boards > 0 { Outcome::Won } else { Outcome::Failed });
        self.ended = true;
        self.overlay = Overlay::None;
        self.auto.clear();
        self.job = None;
        self.end_at = self.now + 0.3;
        self.score_game();
    }

    pub fn leave(&mut self) {
        if self.between() {
            self.close_run();
        }
        self.stash();
        self.dirty = true;
        self.overlay = Overlay::None;
        self.job = None;
        self.auto.clear();
        self.board.cascade = None;
        self.screen = match self.game.take() {
            Some(g) => match g.s.source {
                Source::Daily { .. } => Screen::Daily,
                _ => Screen::Mode(g.mode()),
            },
            None => Screen::Home,
        };
    }

    pub fn play(&mut self, mv: Mv) -> bool {
        let Some(g) = &mut self.game else { return false };
        let before = g.st.progress();
        if !g.play(mv) {
            self.play_sound(Snd::No);
            return false;
        }
        let up = g.st.progress() > before && matches!(g.mode(), Mode::Klondike | Mode::FreeCell | Mode::Spider);
        self.p.count_start(g);
        self.board.select = None;
        self.board.hint = None;
        self.job = None;
        self.dirty = true;
        self.play_sound(if up {
            Snd::Good
        } else if mv == Mv::Deal {
            Snd::Deal
        } else {
            Snd::Card
        });
        self.finish_if_over();
        true
    }

    fn finish_if_over(&mut self) {
        let Some(g) = &mut self.game else { return };
        let Some(o) = g.outcome else { return };
        if self.ended {
            return;
        }
        self.ended = true;
        self.toasts.clear();
        self.auto.clear();
        self.job = None;
        self.overlay = Overlay::None;
        self.board.drag = None;
        let show = o == Outcome::Won && g.st.won() && self.p.settings.animations;
        self.end_at = self.now + if show { 1.9 } else { 0.7 };
        if g.is_run() && o == Outcome::Won && !g.s.assisted {
            g.s.run_boards += 1;
            g.s.run_score += g.st.score;
            if g.s.deal_no + 1 < DEALS {
                // Pas encore la fin : la suite se joue sur un nouveau plateau.
                self.reward = None;
                self.dirty = true;
                self.play_sound(Snd::Win);
                return;
            }
        }
        self.score_game();
    }

    /// Compte la partie finie dans les statistiques et la carrière.
    fn score_game(&mut self) {
        let Some(g) = &mut self.game else { return };
        match g.outcome.unwrap_or(Outcome::Failed) {
            Outcome::Won => {
                let mut r = self.p.count_win(g);
                r.awards = self.p.new_awards(self.today);
                self.reward = Some(r);
                self.play_sound(Snd::Win);
            }
            Outcome::Failed => {
                self.p.count_loss(&g.s);
                self.play_sound(Snd::No);
            }
        }
        self.stash();
        self.dirty = true;
    }

    /// Meilleure destination pour les cartes cliquées.
    pub fn best_target(st: &State, pile: usize, n: usize) -> Option<Mv> {
        let m = st.mode;
        (0..st.piles.len())
            .map(|to| Mv::Move { from: pile as u8, n: n as u8, to: to as u8 })
            .filter(|&mv| st.legal(mv))
            .min_by_key(|&mv| {
                let Mv::Move { to, .. } = mv else { unreachable!() };
                let to = to as usize;
                let class = if foundations(m).contains(&to) {
                    0
                } else if tableau(m).contains(&to) {
                    match (st.piles[to].is_empty(), n) {
                        (false, _) => 1,
                        (true, 1) => 4,
                        (true, _) => 2,
                    }
                } else {
                    3
                };
                let mut s = st.clone();
                s.apply(mv);
                (class, solver::eval(&s))
            })
    }

    fn send_up(&mut self) {
        let Some(g) = &self.game else { return };
        if !matches!(g.mode(), Mode::Klondike | Mode::FreeCell) {
            return;
        }
        let mut st = g.st.clone();
        let mut mvs = Vec::new();
        'again: loop {
            for p in 0..st.piles.len() {
                if foundations(st.mode).contains(&p) || (st.mode == Mode::Klondike && p == STOCK) {
                    continue;
                }
                if let Some(c) = st.top(p) {
                    let to = foundations(st.mode).start + c.suit() as usize;
                    let mv = Mv::Move { from: p as u8, n: 1, to: to as u8 };
                    if st.legal(mv) {
                        st.apply(mv);
                        mvs.push(mv);
                        continue 'again;
                    }
                }
            }
            break;
        }
        self.auto.extend(mvs);
    }

    pub fn undo(&mut self) {
        self.auto.clear();
        self.job = None;
        self.board.select = None;
        self.board.hint = None;
        if self.game.as_mut().is_some_and(|g| g.undo()) {
            self.dirty = true;
            self.play_sound(Snd::Card);
        }
    }

    pub fn restart(&mut self) {
        if let Some(g) = &mut self.game {
            // Une partie perdue puis rejouée est une nouvelle partie.
            if g.outcome.is_some() {
                g.s.counted = false;
            }
            g.restart();
            self.reward = None;
            self.ended = false;
            self.overlay = Overlay::None;
            self.auto.clear();
            self.job = None;
            self.board.reset();
            self.dirty = true;
            let key = g.slot();
            self.p.saves.remove(&key);
            self.play_sound(Snd::Deal);
        }
    }

    /// Nouvelle donne du même genre (partie libre).
    pub fn redeal(&mut self) {
        let Some(g) = &self.game else { return };
        let (mode, variant) = (g.mode(), g.s.spec.variant);
        let Source::Free { diff } = g.s.source else { return };
        self.start_free(mode, variant, diff);
    }

    pub fn ask_solver(&mut self, play_all: bool) {
        let Some(g) = &mut self.game else { return };
        if g.outcome.is_some() || self.job.as_ref().is_some_and(|j| j.play_all == play_all) {
            return;
        }
        if !play_all {
            g.s.hints += 1;
        }
        let budget = if play_all { 250_000 } else { 60_000 };
        let work = if self.no_threads {
            Work::Steps(Box::new(solver::Search::new(&g.st, budget)))
        } else {
            let (tx, rx) = channel();
            let stop = Arc::new(AtomicBool::new(false));
            let (st, s2) = (g.st.clone(), stop.clone());
            std::thread::spawn(move || {
                let _ = tx.send(answer(solver::solve(&st, budget, Some(&s2))));
            });
            Work::Thread { rx, stop }
        };
        self.job = Some(Job { work, stamp: g.stamp, play_all });
    }

    fn poll_job(&mut self) {
        let Some(j) = &mut self.job else { return };
        let r = match &mut j.work {
            Work::Thread { rx, .. } => rx.try_recv().ok(),
            Work::Steps(s) => s.run(1200).map(answer),
        };
        let Some(r) = r else { return };
        let j = self.job.take().unwrap();
        let Some(g) = &mut self.game else { return };
        if g.stamp != j.stamp || g.outcome.is_some() {
            return;
        }
        match r {
            Ok(path) if j.play_all => {
                g.s.assisted = true;
                self.auto = path.into();
                self.toast("L'ordinateur joue : cette partie ne comptera pas comme gagnée");
            }
            Ok(path) => {
                if let Some(&mv) = path.first() {
                    self.show_hint(mv);
                }
            }
            Err(dead) => {
                let sure = dead && matches!(g.mode(), Mode::Pyramid | Mode::TriPeaks);
                self.toast(if sure {
                    "Cette position est perdue : reviens en arrière"
                } else {
                    "Pas de solution trouvée d'ici : annuler quelques coups peut aider"
                });
                if !j.play_all
                    && let Some(mv) = self.guess()
                {
                    self.show_hint(mv);
                }
            }
        }
    }

    /// Coup le plus prometteur à vue, quand aucune solution n'est connue.
    fn guess(&self) -> Option<Mv> {
        let st = &self.game.as_ref()?.st;
        let (mut a, mut b) = (Vec::new(), Vec::new());
        st.moves(&mut a);
        st.stock_plays(&mut b);
        a.iter()
            .map(|&m| (0, m))
            .chain(b)
            .min_by_key(|&(d, m)| {
                let mut s = st.clone();
                (0..d).for_each(|_| s.apply(Mv::Deal));
                s.apply(m);
                solver::eval(&s) + d as i32
            })
            .map(|(d, m)| if d > 0 { Mv::Deal } else { m })
    }

    fn show_hint(&mut self, mv: Mv) {
        let Some(g) = &self.game else { return };
        let top = |p: u8, n: u8| g.st.piles[p as usize].iter().rev().take(n as usize).map(|c| c.uid()).collect::<Vec<_>>();
        let end = self.now + 2.2;
        self.board.hint = Some(match mv {
            Mv::Deal => (vec![], Some(STOCK), end),
            Mv::Move { from, n, to } => (top(from, n), Some(to as usize), end),
            Mv::Pair { a, b } => ([top(a, 1), top(b, 1)].concat(), None, end),
            Mv::King { a } => (top(a, 1), None, end),
        });
        if mv == Mv::Deal {
            self.toast(if g.mode() == Mode::Spider { "Distribue une rangée" } else { "Pioche" });
        }
    }

    // ---- Boucle --------------------------------------------------------

    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.now = ui.input(|i| i.time);
        let t = today();
        if t != self.today {
            // Minuit est passé pendant que le jeu était ouvert.
            if self.day == self.today {
                self.day = t;
                self.cal = (t.year(), t.month());
            }
            self.today = t;
        }
        let s = &self.p.settings;
        self.deck.set_look(Look { simple: s.simple, four: s.four, back: s.back });
        self.background(ui);
        match self.screen {
            Screen::Game => self.game_screen(ui),
            _ => self.pages(ui),
        }
        self.show_toasts(ui);
        // Jamais d'écriture sur le disque pendant qu'une carte est tenue.
        if self.dirty && self.now - self.last_save > SAVE_EVERY && self.board.drag.is_none() {
            self.save_now();
        }
        if self.dirty {
            ctx.request_repaint_after_secs(SAVE_EVERY as f32);
        }
    }

    pub fn save_now(&mut self) {
        self.stash();
        self.dirty = false;
        self.last_save = self.now;
        if self.persist
            && let Err(e) = self.p.save()
        {
            self.toast(format!("Progression non enregistrée : {e}"));
        }
    }
    pub fn touch(&mut self) {
        self.dirty = true;
    }

    fn background(&mut self, ui: &Ui) {
        let r = ui.max_rect();
        let ppp = ui.pixels_per_point();
        let id = self.p.settings.table;
        let size = [(r.width() * ppp) as u32 / 2 + 1, (r.height() * ppp) as u32 / 2 + 1];
        if self.bg.as_ref().is_none_or(|b| b.0 != id || b.1 != size) {
            let pm = crate::art::table(id, size[0], size[1]);
            let img = ColorImage::from_rgba_premultiplied([size[0] as usize, size[1] as usize], pm.data());
            self.bg = Some((id, size, ui.ctx().load_texture("table", img, TextureOptions::LINEAR)));
        }
        ui.painter().image(self.bg.as_ref().unwrap().2.id(), r, uv(), Color32::WHITE);
    }

    fn show_toasts(&mut self, ui: &Ui) {
        let now = self.now;
        self.toasts.retain(|t| now < t.1);
        let p = ui.painter();
        let mut y = ui.max_rect().top() + BAR + 12.0;
        for (s, end) in self.toasts.iter() {
            let a = ((end - now) as f32 / 0.4).clamp(0.0, 1.0);
            let g = p.layout(s.clone(), bold(14.0), CREAM, ui.max_rect().width() - 60.0);
            let r = Rect::from_center_size(pos2(ui.max_rect().center().x, y + 8.0 + g.size().y / 2.0), g.size() + vec2(32.0, 16.0));
            p.rect_filled(r, 10.0, Color32::from_rgba_unmultiplied(24, 20, 26, 236).gamma_multiply(a));
            p.galley_with_override_text_color(r.min + vec2(16.0, 8.0), g, CREAM.gamma_multiply(a));
            y = r.bottom() + 8.0;
        }
        if !self.toasts.is_empty() {
            ui.ctx().request_repaint();
        }
    }

    fn keys(&mut self, ui: &Ui) {
        let k = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if k(Key::F11) {
            let full = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(!full));
        }
        if k(Key::Escape) {
            if self.overlay != Overlay::None {
                self.overlay = Overlay::None;
            } else {
                self.leave();
            }
            return;
        }
        let over = self.game.as_ref().is_none_or(|g| g.outcome.is_some());
        if self.overlay != Overlay::None || over {
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) || k(Key::U) {
            self.undo();
        }
        if k(Key::H) {
            self.ask_solver(false);
        }
        if k(Key::N) {
            self.want_new();
        }
        if k(Key::D) || (ui.memory(|m| m.focused().is_none()) && k(Key::Space)) {
            self.auto.clear();
            self.play(Mv::Deal);
        }
    }

    pub fn want_new(&mut self) {
        let Some(g) = &self.game else { return };
        let free = matches!(g.s.source, Source::Free { .. });
        if g.outcome.is_none() && (g.s.moves.len() > if free { 0 } else { 5 } || g.s.deal_no > 0) {
            self.overlay = Overlay::Abandon;
        } else if free {
            self.redeal();
        } else {
            self.restart();
        }
    }

    /// Fenêtre étroite : les boutons de jeu descendent en bas.
    pub fn compact(full: Rect) -> bool {
        full.width() < 780.0
    }
    pub fn foot(full: Rect) -> f32 {
        if Self::compact(full) { 54.0 } else { 0.0 }
    }

    pub fn board_area(full: Rect) -> Rect {
        let m = (full.width() * 0.015).clamp(6.0, 26.0);
        Rect::from_min_max(full.min + vec2(m, BAR + 12.0), full.max - vec2(m, 14.0 + Self::foot(full)))
    }

    fn game_screen(&mut self, ui: &mut Ui) {
        self.keys(ui);
        self.poll_job();
        if self.screen != Screen::Game || self.game.is_none() {
            ui.ctx().request_repaint();
            return;
        }
        let now = self.now;
        let full = ui.max_rect();
        let area = Self::board_area(full);
        let ctx = ui.ctx().clone();

        // Coups joués tout seuls (fin automatique, solution, clic droit).
        if !self.auto.is_empty() {
            if now >= self.auto_next {
                let mv = self.auto.pop_front().unwrap();
                if !self.play(mv) {
                    self.auto.clear();
                }
                let slow = self.game.as_ref().is_some_and(|g| g.s.assisted);
                self.auto_next = now + if slow { 0.26 } else { 0.09 };
            }
            ctx.request_repaint();
        }
        let g = self.game.as_mut().unwrap();
        // Le temps s'arrête derrière un menu ou quand la fenêtre perd le focus.
        let dt = (now - std::mem::replace(&mut self.last_tick, now)).clamp(0.0, 1.5) as f32;
        if self.overlay == Overlay::None && ui.input(|i| i.focused) && g.outcome.is_none() {
            g.tick(dt);
            ctx.request_repaint_after_secs(0.5);
        }
        self.finish_if_over();
        let g = self.game.as_ref().unwrap();
        if self.cache.stamp != g.stamp {
            self.cache = Cache { stamp: g.stamp, stuck: g.st.stuck(), finish: g.st.easy_finish() };
        }
        let playing = g.outcome.is_none();
        let active = playing && self.overlay == Overlay::None && self.auto.is_empty();
        let st = g.st.clone();
        let cascade = self.p.settings.animations && g.outcome == Some(Outcome::Won) && st.won();
        let act = self.board.show(ui, &mut self.deck, &st, area, active, self.p.settings.animations);
        if cascade && now > self.end_at - 1.5 {
            let mut c = self.board.cascade.take().unwrap_or_else(|| Cascade::new(&st, area, now));
            c.show(ui, &mut self.deck, &st, area);
            self.board.cascade = Some(c);
        }
        match act {
            Some(Act::Play(mv)) => {
                self.play(mv);
            }
            Some(Act::Auto { pile, n }) => match Self::best_target(&st, pile, n) {
                Some(mv) if st.can_pick(pile, n) => {
                    self.play(mv);
                }
                _ => {
                    self.board.shake(&st, pile, n, now);
                    self.play_sound(Snd::No);
                }
            },
            Some(Act::Refuse) => {
                self.play_sound(Snd::No);
                if st.mode == Mode::Spider && !st.piles[STOCK].is_empty() {
                    self.toast("Remplis d'abord les colonnes vides avant de distribuer");
                }
            }
            Some(Act::SendUp) => self.send_up(),
            None => {}
        }
        self.game_bar(ui, full);
        self.game_footer(ui, full, active);
        if self.game.as_ref().is_some_and(|g| g.outcome.is_some()) {
            if now >= self.end_at {
                self.end_panel(ui, full);
            } else {
                ctx.request_repaint();
            }
        }
        self.overlays(ui, full);
        if self.job.is_some() {
            ctx.request_repaint_after_secs(0.03);
        }
    }

    /// Bandeau du bas : fin automatique ou blocage.
    fn game_footer(&mut self, ui: &Ui, full: Rect, active: bool) {
        if !active || self.game.as_ref().is_none_or(|g| g.stamp != self.cache.stamp) {
            return;
        }
        let p = ui.painter().clone();
        let full = full.with_max_y(full.bottom() - Self::foot(full));
        if let Some(f) = &self.cache.finish {
            let r = Rect::from_center_size(pos2(full.center().x, full.bottom() - 40.0), vec2(230.0, 40.0));
            shadow(&p, r, 0.6);
            if button_at(ui, r, "Terminer la partie", Kind::Primary, true).clicked() {
                self.auto = f.clone().into();
            }
        } else if self.cache.stuck {
            let w = 560.0f32.min(full.width() - 20.0);
            // Deux étages quand le texte et les boutons ne tiennent pas côte à côte.
            let two = w < 540.0;
            let hh = if two { 84.0 } else { 52.0 };
            let r = Rect::from_center_size(pos2(full.center().x, full.bottom() - hh / 2.0 - 14.0), vec2(w, hh));
            shadow(&p, r, 0.6);
            p.rect_filled(r, 12.0, Color32::from_rgb(34, 28, 36));
            let q = if two { r.min + vec2(18.0, 22.0) } else { r.left_center() + vec2(18.0, 0.0) };
            text_in(&p, q, Align2::LEFT_CENTER, "Plus aucun coup utile", bold(15.0), CREAM, if two { w - 36.0 } else { w * 0.34 });
            let free = self.game.as_ref().is_some_and(|g| matches!(g.s.source, Source::Free { .. }));
            let run = self.game.as_ref().filter(|g| g.is_run()).map(|g| g.s.deal_no + 1 < DEALS);
            let names: &[&str] = match run {
                Some(true) => &["Annuler", "Redistribuer"],
                Some(false) => &["Annuler", "Terminer"],
                None if free => &["Annuler", "Recommencer", "Nouvelle"],
                None => &["Annuler", "Recommencer"],
            };
            let bw = if two { (w - 20.0 + 6.0) / names.len() as f32 - 6.0 } else { 116.0 };
            for (i, n) in names.iter().enumerate() {
                let x = r.right() - 10.0 - (names.len() - i) as f32 * (bw + 6.0) + 6.0;
                let b = Rect::from_min_size(pos2(x, r.top() + 9.0), vec2(bw, 34.0));
                let b = if two { b.translate(vec2(0.0, 32.0)) } else { b };
                if button_at(ui, b, n, if i == 0 { Kind::Primary } else { Kind::Plain }, true).clicked() {
                    match i {
                        0 => self.undo(),
                        1 if run == Some(true) => self.next_deal(),
                        1 if run == Some(false) => self.close_run(),
                        1 => self.restart(),
                        _ => self.want_new(),
                    }
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.frame(ui);
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save_now();
    }
}
