//! Essais : règles, donnes, disposition, et parties jouées à la souris dans
//! l'interface réelle, sans fenêtre.
use crate::app::*;
use crate::board::layout;
use crate::cards::*;
use crate::pool;
use crate::profile::*;
use crate::rules::*;
use crate::session::*;
use crate::solver;
use eframe::egui::*;

fn faces(st: &State) -> Vec<u8> {
    let mut v: Vec<u8> = st.piles.iter().flatten().map(|c| c.face() & 63).collect();
    v.sort();
    v
}

/// Joue au hasard partout : aucune carte perdue, coups proposés tous permis.
#[test]
fn hasard_sans_perte() {
    let mut rng = Rng(1);
    for m in MODES {
        for &variant in m.variants() {
            for seed in 0..60 {
                let mut st = State::deal(Spec { mode: m, variant, seed, sym: (seed % 8) as u8 });
                let all = faces(&st);
                assert_eq!(all.len(), if m == Mode::Spider { 104 } else { 52 });
                let mut mv = Vec::new();
                for _ in 0..150 {
                    st.moves(&mut mv);
                    assert!(mv.iter().all(|&x| st.legal(x)), "{m:?} {mv:?}");
                    if m == Mode::Klondike && st.legal(Mv::Deal) {
                        mv.push(Mv::Deal);
                    }
                    if mv.is_empty() {
                        break;
                    }
                    st.apply(mv[rng.below(mv.len())]);
                    assert_eq!(faces(&st), all);
                }
            }
        }
    }
}

#[test]
fn regles_precises() {
    let c = |s, r| Card::new(s, r, 0).face_up();
    let mk = |mode, n: usize| State { mode, variant: 1, piles: vec![vec![]; n], score: 0, streak: 0, passes: 0, fan: 0 };
    // Klondike : rouge sur noir, roi seul sur colonne vide.
    let mut st = mk(Mode::Klondike, 13);
    st.piles[6] = vec![c(0, 8)];
    st.piles[7] = vec![c(1, 7)];
    st.piles[8] = vec![c(2, 7)];
    assert!(st.legal(Mv::Move { from: 7, n: 1, to: 6 }));
    assert!(!st.legal(Mv::Move { from: 8, n: 1, to: 6 }));
    assert!(!st.legal(Mv::Move { from: 7, n: 1, to: 9 }));
    // FreeCell : (cases libres + 1) × 2^colonnes vides, sans compter l'arrivée.
    let mut st = mk(Mode::FreeCell, 16);
    st.piles[8] = vec![c(0, 6), c(1, 5), c(0, 4), c(1, 3), c(0, 2)];
    for p in 0..3 {
        st.piles[p] = vec![c(2, 9 + p as u8)];
    }
    for p in 10..16 {
        st.piles[p] = vec![c(3, 12)];
    }
    assert!(st.legal(Mv::Move { from: 8, n: 2, to: 9 }));
    assert!(!st.legal(Mv::Move { from: 8, n: 3, to: 9 }));
    st.piles[10] = vec![c(2, 6)];
    st.piles[11] = vec![c(3, 7)];
    assert!(st.legal(Mv::Move { from: 8, n: 4, to: 10 }));
    assert!(!st.legal(Mv::Move { from: 8, n: 5, to: 11 }));
    st.piles[0].clear();
    assert!(st.legal(Mv::Move { from: 8, n: 5, to: 11 }));
    // Spider : la suite complète part toute seule, colonne vide = pas de pioche.
    let mut st = mk(Mode::Spider, 19);
    st.piles[0] = vec![c(1, 1); 10];
    st.piles[9] = (2..=13).rev().map(|r| c(0, r)).collect();
    st.piles[10] = vec![c(0, 1)];
    assert!(!st.legal(Mv::Deal));
    st.apply(Mv::Move { from: 10, n: 1, to: 9 });
    assert_eq!((st.progress(), st.piles[9].len()), (1, 0));
    // TriPeaks : as et roi se suivent.
    let mut st = mk(Mode::TriPeaks, 30);
    st.piles[1] = vec![c(0, 13)];
    st.piles[2] = vec![c(1, 1)];
    st.piles[3] = vec![c(1, 11)];
    assert!(st.legal(Mv::Move { from: 2, n: 1, to: 1 }));
    assert!(!st.legal(Mv::Move { from: 3, n: 1, to: 1 }));
    // Pyramid : une carte recouverte ne se joue pas.
    let mut st = mk(Mode::Pyramid, 31);
    st.piles[3] = vec![c(0, 6)];
    st.piles[4] = vec![c(1, 7)];
    assert!(!st.legal(Mv::Pair { a: 3, b: 4 }));
    st.piles[1] = vec![c(1, 6)];
    assert!(st.legal(Mv::Pair { a: 1, b: 4 }));
}

/// Chaque niveau de carrière et chaque défi de l'année peut être réussi.
fn winnable(m: Mode) {
    let check = |spec: Spec, goal: Goal, what: String| {
        let budget = if spec.mode == Mode::Spider { 60_000 } else { 40_000 };
        let Ok(f) = solver::solve(&State::deal(Spec { sym: 0, ..spec }), budget, None) else { panic!("{what} sans solution") };
        // Les autres habillages de couleurs se jouent avec les mêmes coups.
        let mut g = Session::new(spec, Source::Free { diff: 0 }, goal);
        for mv in f.path {
            if g.outcome.is_some() {
                break;
            }
            let mv = translate(&g.st, spec, mv);
            assert!(g.play(mv), "{what} {mv:?}");
        }
        assert_eq!(g.outcome, Some(Outcome::Won), "{what} {goal:?}");
    };
    for l in (0..pool::LEVELS).step_by(101) {
        check(pool::career(m, l).0, Goal::WinMoves(pool::career_par(m, l).0), format!("{m:?} niveau {l}"));
    }
    let d0 = chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    for d in 0..60 {
        let date = d0 + chrono::Days::new(d);
        let (spec, _, goal) = daily(date, m);
        check(spec, goal, format!("{m:?} défi {date}"));
    }
}
/// La fondation dépend de la couleur affichée : on la retrouve après échange.
fn translate(st: &State, spec: Spec, mv: Mv) -> Mv {
    let f = foundations(spec.mode);
    match mv {
        Mv::Move { from, n, to } if matches!(spec.mode, Mode::Klondike | Mode::FreeCell) => {
            let suit_of = |p: u8| {
                let probe = State::deal(Spec { mode: Mode::FreeCell, variant: 1, seed: 1, sym: 0 });
                let other = State::deal(Spec { mode: Mode::FreeCell, variant: 1, seed: 1, sym: spec.sym });
                let k = p as usize - f.start;
                let at = probe.piles.iter().flatten().position(|c| c.suit() as usize == k).unwrap();
                (f.start + other.piles.iter().flatten().nth(at).unwrap().suit() as usize) as u8
            };
            let map = |p: u8| if f.contains(&(p as usize)) { suit_of(p) } else { p };
            let _ = st;
            Mv::Move { from: map(from), n, to: map(to) }
        }
        m => m,
    }
}
#[test]
fn gagnable_klondike() {
    winnable(Mode::Klondike);
}
#[test]
fn gagnable_spider() {
    winnable(Mode::Spider);
}
#[test]
fn gagnable_freecell() {
    winnable(Mode::FreeCell);
}
#[test]
fn gagnable_pyramid() {
    winnable(Mode::Pyramid);
}
#[test]
fn gagnable_tripeaks() {
    winnable(Mode::TriPeaks);
}

/// Aucune carte ne sort de la fenêtre, quelle que soit sa taille.
#[test]
fn cartes_dans_la_fenetre() {
    let mut rng = Rng(5);
    for size in [vec2(392.0, 481.0), vec2(473.0, 1000.0), vec2(760.0, 480.0), vec2(951.0, 520.0), vec2(1240.0, 800.0), vec2(620.0, 1000.0), vec2(2560.0, 1300.0)] {
        let area = App::board_area(Rect::from_min_size(Pos2::ZERO, size));
        for m in MODES {
            for &variant in m.variants() {
                let mut st = State::deal(Spec { mode: m, variant, seed: 3, sym: 0 });
                let mut mv = Vec::new();
                for step in 0..250 {
                    let g = layout(&st, area);
                    for s in &g.spots {
                        let r = g.rect(s.pos);
                        assert!(area.expand(6.0).contains_rect(r), "{m:?} {size:?} coup {step} pile {} {r:?} {area:?}", s.pile);
                    }
                    st.moves(&mut mv);
                    if mv.is_empty() {
                        break;
                    }
                    st.apply(mv[rng.below(mv.len())]);
                }
            }
        }
    }
}

// ---- Interface ---------------------------------------------------------

struct Bench {
    app: App,
    ctx: Context,
    t: f64,
    size: Vec2,
    ptr: Pos2,
    /// Textes visibles de la dernière image.
    texts: Vec<(String, Rect)>,
}
impl Bench {
    fn new() -> Self {
        let ctx = Context::default();
        crate::ui::setup(&ctx);
        let app = App::new(Profile::default(), false, crate::sound::Player::silent());
        let mut b = Bench { app, ctx, t: 0.0, size: vec2(1240.0, 800.0), ptr: Pos2::ZERO, texts: vec![] };
        b.wait(0.1);
        b
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.t += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.t),
            events,
            focused: true,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
        self.texts.clear();
        for c in &out.shapes {
            if let Shape::Text(t) = &c.shape
                && !t.galley.text().trim().is_empty()
            {
                let r = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                if c.clip_rect.intersects(r) {
                    self.texts.push((t.galley.text().to_string(), r));
                }
            }
        }
    }
    fn wait(&mut self, s: f64) {
        for _ in 0..(s * 60.0) as usize {
            self.frame(vec![]);
        }
    }
    fn go(&mut self, p: Pos2) {
        self.ptr = p;
        self.frame(vec![Event::PointerMoved(p)]);
    }
    fn button(&mut self, down: bool) {
        self.frame(vec![Event::PointerButton { pos: self.ptr, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE }]);
    }
    fn click(&mut self, p: Pos2) {
        self.go(p);
        self.button(true);
        self.button(false);
        self.frame(vec![]);
    }
    fn drag(&mut self, a: Pos2, b: Pos2) {
        self.go(a);
        self.button(true);
        self.go(a.lerp(b, 0.5));
        self.go(b);
        self.button(false);
        self.frame(vec![]);
    }
    fn st(&self) -> &State {
        &self.app.game.as_ref().unwrap().st
    }
    fn geo(&self) -> crate::board::Geo {
        layout(self.st(), App::board_area(Rect::from_min_size(Pos2::ZERO, self.size)))
    }
    /// Point visible de la carte qui est à `n` du bout de la pile.
    fn at(&self, pile: usize, n: usize) -> Pos2 {
        let g = self.geo();
        let len = self.st().piles[pile].len();
        g.spots.iter().find(|s| s.pile == pile && s.idx + n == len).map_or(g.base[pile], |s| s.pos) + vec2(9.0, 7.0)
    }
    /// Joue un coup comme une personne le ferait.
    fn by_hand(&mut self, mv: Mv) {
        let g = self.geo();
        match mv {
            Mv::Deal => match g.draw_btn {
                Some(r) => self.click(r.center()),
                None => {
                    let p = g.spots.iter().rev().find(|s| s.pile == STOCK).map_or(g.base[STOCK], |s| s.pos);
                    self.click(p + g.size() / 2.0);
                }
            },
            Mv::Move { from, to, .. } if self.app.game.as_ref().unwrap().mode() == Mode::TriPeaks => {
                let _ = to;
                let p = self.corner(from as usize);
                self.click(p);
            }
            Mv::Move { from, n, to } => {
                let a = self.at(from as usize, n as usize);
                let b = self.at(to as usize, 1);
                self.drag(a, b + vec2(3.0, 12.0));
            }
            Mv::Pair { a, b } => {
                let (a, b) = (self.corner(a as usize), self.corner(b as usize));
                self.click(a);
                self.click(b);
            }
            Mv::King { a } => {
                let a = self.corner(a as usize);
                self.click(a);
            }
        }
        self.wait(if mv == Mv::Deal { 0.5 } else { 0.25 });
    }
    fn corner(&self, pile: usize) -> Pos2 {
        self.geo().rect(self.at(pile, 1) - vec2(9.0, 7.0)).center()
    }
}

/// Une partie entière de chaque jeu, gagnée uniquement à la souris.
fn full_game(m: Mode) {
    let mut b = Bench::new();
    b.app.start_level(m, 0);
    b.wait(1.5);
    let path = solver::solve(b.st(), 60_000, None).ok().unwrap().path;
    for (i, &mv) in path.iter().enumerate() {
        let want = {
            let mut s = b.st().clone();
            assert!(s.legal(mv));
            s.apply(mv);
            s
        };
        b.by_hand(mv);
        assert_eq!(b.app.game.as_ref().unwrap().s.moves.len(), i + 1, "{m:?} coup {i} {mv:?} non joué");
        assert_eq!(b.st().piles, want.piles, "{m:?} coup {i} {mv:?} joué autrement");
    }
    assert_eq!(b.app.game.as_ref().unwrap().outcome, Some(Outcome::Won));
    assert_eq!((b.app.p.played(), b.app.p.won()), (1, 1));
    assert!(b.app.p.stars(m, 0) & 1 == 1 && b.app.p.xp > 0);
    // L'écran de fin mène au niveau suivant.
    b.wait(4.0);
    b.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    b.wait(0.2);
    assert_eq!(b.app.game.as_ref().unwrap().s.source, Source::Career { level: 1 });
}
#[test]
fn souris_klondike() {
    full_game(Mode::Klondike);
}
#[test]
fn souris_spider() {
    full_game(Mode::Spider);
}
#[test]
fn souris_freecell() {
    full_game(Mode::FreeCell);
}
#[test]
fn souris_pyramid() {
    full_game(Mode::Pyramid);
}
#[test]
fn souris_tripeaks() {
    full_game(Mode::TriPeaks);
}

#[test]
fn reprise_annulation_et_chrono() {
    let mut b = Bench::new();
    b.app.start_free(Mode::Klondike, 1, 0);
    b.wait(1.5);
    let start = b.st().piles.clone();
    b.by_hand(Mv::Deal);
    b.by_hand(Mv::Deal);
    assert_eq!(b.st().piles[WASTE].len(), 2);
    b.wait(3.0);
    let t = b.app.game.as_ref().unwrap().s.elapsed;
    assert!((3.0..4.2).contains(&t), "chrono {t}");
    b.app.undo();
    b.app.undo();
    assert_eq!(b.st().piles, start);
    b.by_hand(Mv::Deal);
    let left = b.st().piles.clone();
    // Quitter puis relire depuis le texte du fichier de sauvegarde.
    b.app.leave();
    let json = serde_json::to_string(&b.app.p).unwrap();
    b.app.p = serde_json::from_str(&json).unwrap();
    assert!(b.app.resume("libre-Klondike"));
    assert_eq!(b.st().piles, left);
    assert_eq!(b.app.p.played(), 1);
    // Une nouvelle donne par-dessus compte la première comme perdue.
    b.app.p.modes[0].streak = 4;
    b.app.redeal();
    assert_eq!((b.app.p.played(), b.app.p.modes[0].streak), (1, 0));
}

#[test]
fn defi_manque_puis_reussi() {
    let mut b = Bench::new();
    let (day, m) = (0..40)
        .map(|d| today() - chrono::Days::new(d))
        .flat_map(|d| MODES.map(|m| (d, m)))
        .find(|&(d, m)| matches!(daily(d, m).2, Goal::Half(_)) && m == Mode::Klondike)
        .unwrap();
    b.app.start_daily(day, m);
    let Goal::Half(n) = daily(day, m).2 else { unreachable!() };
    for _ in 0..n {
        b.app.play(Mv::Deal);
    }
    assert_eq!(b.app.game.as_ref().unwrap().outcome, Some(Outcome::Failed));
    assert_eq!(b.app.p.daily_count(&iso(day)), 0);
    b.app.restart();
    let path = solver::solve(b.st(), 80_000, None).ok().unwrap().path;
    for mv in path {
        if b.app.game.as_ref().unwrap().outcome.is_none() {
            b.app.play(mv);
        }
    }
    assert_eq!(b.app.game.as_ref().unwrap().outcome, Some(Outcome::Won));
    assert!(b.app.p.daily_done(&iso(day), m));
}

#[test]
fn indice_et_solution() {
    let mut b = Bench::new();
    b.app.start_level(Mode::FreeCell, 0);
    b.wait(1.0);
    b.app.ask_solver(false);
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        b.frame(vec![]);
        if b.app.board.hint.is_some() {
            break;
        }
    }
    assert!(b.app.board.hint.is_some());
    b.app.ask_solver(true);
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(3));
        b.wait(0.3);
        if b.app.ended {
            break;
        }
    }
    // Résolue par l'ordinateur : jouée, mais ni gagnée ni étoilée.
    assert_eq!((b.app.ended, b.app.p.played(), b.app.p.won(), b.app.p.xp), (true, 1, 0, 0));
}

/// Tous les écrans se dessinent, de la plus petite à la plus grande fenêtre.
#[test]
fn ecrans() {
    for size in [vec2(560.0, 400.0), vec2(760.0, 480.0), vec2(1240.0, 800.0), vec2(2560.0, 1300.0)] {
        let mut b = Bench::new();
        b.size = size;
        let mut all = vec![Screen::Home, Screen::Daily, Screen::Career, Screen::Stats, Screen::Settings];
        all.extend(MODES.map(Screen::Mode));
        for s in all {
            b.app.screen = s;
            b.wait(0.1);
        }
        for m in MODES {
            b.app.overlay = Overlay::Rules(m);
            b.wait(0.1);
        }
    }
}

/// Le parcours depuis l'accueil : une tuile, « Jouer », puis retour.
#[test]
fn parcours_accueil() {
    let mut b = Bench::new();
    b.click(pos2(150.0, 200.0));
    assert_eq!(b.app.screen, Screen::Mode(Mode::Klondike));
    b.wait(0.1);
    // Bouton « Jouer » en bas du panneau de partie libre.
    b.click(pos2(170.0, 52.0 + 18.0 + 58.0 + 16.0 + 38.0 + 22.0 + 52.0 + 22.0 + 126.0 + 8.0 + 20.0));
    assert_eq!(b.app.screen, Screen::Game);
    b.wait(1.2);
    b.click(pos2(28.0, 26.0));
    assert_eq!(b.app.screen, Screen::Mode(Mode::Klondike));
}

/// Les cent premières années de défis et de niveaux restent dans la réserve.
#[test]
fn defis_stables() {
    let d = chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
    for k in 0..36_500 {
        for m in MODES {
            daily(d + chrono::Days::new(k), m);
        }
    }
    assert_eq!(daily(d, Mode::Klondike).0, daily(d, Mode::Klondike).0);
}

/// Une carte tenue suit la main sans saut, puis glisse sans revenir en arrière.
#[test]
fn glisser_fluide() {
    let mut b = Bench::new();
    b.app.start_level(Mode::FreeCell, 0);
    b.wait(1.5);
    let uid = b.st().piles[8].last().unwrap().uid();
    let a = b.at(8, 1);
    let home = a - vec2(9.0, 7.0);
    b.go(a);
    b.button(true);
    let mut slow = 0.0f64;
    for i in 1..=60 {
        let q = a + vec2(-i as f32 * 0.5, -i as f32 * 2.0);
        let t = std::time::Instant::now();
        b.go(q);
        slow = slow.max(t.elapsed().as_secs_f64());
        let off = b.app.board.shown_at(uid, b.t) - (home + (q - a));
        assert!(off.length() < 0.6, "écart {off:?} à l'image {i}");
    }
    println!("image la plus lente : {:.2} ms", slow * 1000.0);
    // Lâchée sur la case libre 0 : chaque image la rapproche du but.
    let goal = b.geo().base[0];
    b.go(goal + vec2(39.0, 37.0));
    let mut dist = b.app.board.shown_at(uid, b.t).distance(goal);
    b.button(false);
    for _ in 0..20 {
        let d = b.app.board.shown_at(uid, b.t).distance(goal);
        assert!(d <= dist + 0.6, "recul de {dist} à {d}");
        dist = d;
        b.frame(vec![]);
    }
    assert!(b.st().piles[0].len() == 1 && dist < 1.0);
}

/// Aucun texte ne déborde ni n'en recouvre un autre, même fenêtre étroite.
#[test]
fn textes_lisibles() {
    let mut bad = std::collections::BTreeSet::new();
    for size in [vec2(392.0, 481.0), vec2(392.0, 2600.0), vec2(473.0, 1400.0), vec2(600.0, 2600.0), vec2(720.0, 2600.0), vec2(790.0, 1800.0), vec2(951.0, 1048.0), vec2(1240.0, 800.0)] {
        let mut b = Bench::new();
        b.app.p = crate::desktop::demo_profile();
        b.size = size;
        let mut names: Vec<(String, Box<dyn Fn(&mut App)>)> = Vec::new();
        for s in [Screen::Home, Screen::Daily, Screen::Career, Screen::Stats, Screen::Settings].into_iter().chain(MODES.map(Screen::Mode)) {
            names.push((format!("{s:?}"), Box::new(move |a: &mut App| a.screen = s)));
        }
        for m in MODES {
            names.push((format!("jeu {m:?}"), Box::new(move |a: &mut App| a.start_free(m, *m.variants().last().unwrap(), 2))));
            names.push((format!("défi {m:?}"), Box::new(move |a: &mut App| a.start_daily(today(), m))));
        }
        for (name, go) in names {
            go(&mut b.app);
            b.wait(0.2);
            assert!(b.texts.len() > 5, "{name} : {} textes vus", b.texts.len());
            for (i, (s, r)) in b.texts.iter().enumerate() {
                if r.left() < -0.5 || r.right() > size.x + 0.5 {
                    bad.insert(format!("{size:?} {name} déborde : {s}"));
                }
                for (s2, r2) in &b.texts[..i] {
                    // Sous la barre de navigation, le défilement passe derrière : seul le corps compte.
                    let o = r.shrink(1.0).intersect(r2.shrink(1.0));
                    if o.is_positive() {
                        bad.insert(format!("{size:?} {name} se touchent : {s} / {s2}"));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.into_iter().collect::<Vec<_>>().join("\n"));
}

/// Trois distributions font une seule partie, au score et à l'expérience cumulés.
#[test]
fn partie_en_trois_distributions() {
    let solve = |b: &mut Bench| {
        for mv in solver::solve(b.st(), 40_000, None).ok().unwrap().path {
            b.app.play(mv);
        }
    };
    let mut b = Bench::new();
    b.app.start_free(Mode::Pyramid, 1, 0);
    for i in 0..3 {
        solve(&mut b);
        b.wait(3.0);
        assert_eq!(b.app.between(), i < 2);
        let s = b.app.game.as_ref().unwrap().s.run_score;
        assert!((1245 * (i + 1)..=1290 * (i + 1)).contains(&s), "score {s}");
        if i < 2 {
            assert_eq!((b.app.p.won(), b.app.p.xp), (0, 0));
            b.app.next_deal();
        }
    }
    let m = &b.app.p.modes[Mode::Pyramid as usize];
    assert_eq!((m.played, m.won, m.best_run, b.app.p.xp, m.best_time), (1, 1, 3, 700, None));
    // S'arrêter après un plateau compte comme gagné ; sans plateau, comme perdu.
    b.app.redeal();
    solve(&mut b);
    b.wait(3.0);
    b.app.leave();
    assert_eq!((b.app.p.played(), b.app.p.won()), (2, 2));
    b.app.start_free(Mode::TriPeaks, 1, 4);
    b.app.play(Mv::Deal);
    // Quitter puis reprendre entre deux distributions ne perd rien.
    b.app.next_deal();
    b.app.leave();
    assert!(b.app.resume("libre-TriPeaks"));
    assert_eq!(b.app.game.as_ref().unwrap().s.deal_no, 1);
    b.app.next_deal();
    b.app.close_run();
    b.wait(1.0);
    assert_eq!((b.app.p.played(), b.app.p.won(), b.app.p.log.len()), (3, 2, 3));
}

/// Barème publié : un plateau parfait de TriPeaks vaut 84 900 points.
#[test]
fn bareme_et_niveaux() {
    assert_eq!((1..=28).map(streak_points).sum::<i32>() + 6500, 84_900);
    for xp in [0, 90, 199, 200, 1234, 9400] {
        let mut p = Profile { xp, ..Default::default() };
        p.modes[0].won = 3;
        let (mut l, mut left) = (1, xp);
        while left >= 200 + 50 * (l - 1) {
            left -= 200 + 50 * (l - 1);
            l += 1;
        }
        p.rescale();
        assert_eq!(p.level().0 as u64, l, "{xp}");
        assert_eq!(p.xp_mode[0], p.xp);
    }
    assert_eq!((title(4), title(5), title(99), title(140)), ("Nouveau", "Recrue", "Légende", "Grand maître"));
}

/// La recherche par morceaux du navigateur trouve le même chemin que l'autre.
#[test]
fn indices_sans_fil_de_calcul() {
    for m in MODES {
        let mut a = App::new(Profile::default(), false, crate::sound::Player::silent());
        a.start_level(m, 0);
        let st = a.game.as_ref().unwrap().st.clone();
        let whole = solver::solve(&st, 60_000, None).map(|f| f.path).ok();
        let mut s = solver::Search::new(&st, 60_000);
        let parts = loop {
            if let Some(r) = s.run(7) {
                break r.map(|f| f.path).ok();
            }
        };
        assert!(whole.is_some() && whole == parts, "{m:?}");
    }
}

/// Affichage de secours : redessiner les seuls carreaux changés donne la même
/// image que tout redessiner. Avec IMAGES=dossier, enregistre les images.
#[test]
fn dessin_sans_carte_graphique() {
    use crate::soft::Soft;
    let ctx = Context::default();
    crate::ui::setup(&ctx);
    let mut app = App::new(crate::desktop::demo_profile(), false, crate::sound::Player::silent());
    let (mut live, mut deltas) = (Soft::default(), Vec::new());
    let (size, mut worst) = ([1240, 800], 0.0f64);
    for n in 0..90 {
        let mut events = vec![];
        if n == 30 {
            app.start_level(Mode::Klondike, 0);
        }
        if n > 70 {
            events.push(Event::PointerMoved(pos2(400.0 + 4.0 * n as f32, 420.0)));
        }
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1240.0, 800.0))),
            time: Some(n as f64 / 30.0),
            max_texture_side: Some(4096),
            events,
            focused: true,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.frame(ui));
        let prims = ctx.tessellate(std::mem::take(&mut out.shapes), 1.0);
        let copy = |d: &TexturesDelta| TexturesDelta { set: d.set.clone(), free: d.free.clone() };
        deltas.push(copy(&out.textures_delta));
        let t = std::time::Instant::now();
        live.paint(size, 1.0, &prims, std::mem::take(&mut out.textures_delta));
        worst = worst.max(t.elapsed().as_secs_f64());
        if [25, 40, 89].contains(&n) {
            let mut fresh = Soft::default();
            for d in &deltas[..deltas.len() - 1] {
                fresh.paint(size, 1.0, &[], copy(d));
            }
            fresh.paint(size, 1.0, &prims, copy(deltas.last().unwrap()));
            assert!(live.px == fresh.px, "image {n}");
            assert!(live.px.iter().collect::<std::collections::HashSet<_>>().len() > 500);
            if let Ok(dir) = std::env::var("IMAGES") {
                let mut pm = tiny_skia::Pixmap::new(1240, 800).unwrap();
                pm.data_mut().copy_from_slice(live.px.as_flattened());
                pm.save_png(format!("{dir}/soft-{n}.png")).unwrap();
            }
        }
    }
    deltas.iter_mut().for_each(|d| d.clear());
    println!("image la plus lente : {:.1} ms", worst * 1000.0);
}

/// Klondike : l'éventail ne garde que le dernier tirage, et la fin automatique
/// attend que la pioche soit épuisée.
#[test]
fn pioche_et_fin_automatique() {
    let c = |s: u8, r: u8| Card::new(s, r, s as usize * 13 + r as usize - 1).face_up();
    let mut st = State { mode: Mode::Klondike, variant: 3, piles: vec![vec![]; 13], score: 0, streak: 0, passes: 0, fan: 0 };
    for s in 0..4u8 {
        st.piles[2 + s as usize] = (1..=11).map(|r| c(s, r)).collect();
    }
    // Restent les dames et les rois ; les dames de pique, cœur, trèfle et carreau sont à la pioche.
    for s in 0..4usize {
        st.piles[6 + s] = vec![c(s as u8, 13)];
        st.piles[STOCK].push(c(s as u8, 12).face_down());
    }
    assert!(st.easy_finish().is_none(), "pioche pleine");
    st.apply(Mv::Deal);
    assert_eq!((st.fan, st.piles[WASTE].len()), (3, 3));
    for left in [2, 1, 1] {
        let to = 2 + st.top(WASTE).unwrap().suit();
        st.apply(Mv::Move { from: WASTE as u8, n: 1, to });
        assert_eq!(st.fan, left);
        assert!(st.easy_finish().is_none(), "il reste une carte à piocher");
    }
    st.apply(Mv::Deal);
    assert_eq!((st.fan, st.piles[WASTE].len()), (1, 1));
    assert!(st.easy_finish().is_none(), "il reste une carte au talon");
    let to = 2 + st.top(WASTE).unwrap().suit();
    st.apply(Mv::Move { from: WASTE as u8, n: 1, to });
    assert_eq!(st.easy_finish().map(|v| v.len()), Some(4));

    // Rejouer une carte ne ramène pas une ancienne dans l'éventail.
    let mut st = State::deal(Spec { mode: Mode::Klondike, variant: 3, seed: 1, sym: 0 });
    st.apply(Mv::Deal);
    st.apply(Mv::Deal);
    st.fan = 2;
    st.piles[WASTE].pop();
    let area = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 740.0));
    let geo = layout(&st, area);
    let xs: Vec<f32> = geo.spots.iter().filter(|s| s.pile == WASTE).map(|s| s.pos.x).collect();
    assert_eq!(xs.len(), 5);
    assert!(xs[0] == xs[3] && xs[4] > xs[3], "{xs:?}");
}

/// Annuler : le compteur redescend, Spider paie, TriPeaks perd sa suite. Une
/// partie rechargée retrouve exactement le même état.
#[test]
fn annuler_comme_windows() {
    let moves = |g: &Session| {
        let mut v = Vec::new();
        g.st.moves(&mut v);
        v
    };
    let same = |g: &Session| {
        let r = Session::load(g.s.clone());
        assert_eq!((r.st.score, r.st.streak, r.s.count), (g.st.score, g.st.streak, g.s.count));
    };
    let new = |mode: Mode, seed| {
        Session::new(Spec { mode, variant: mode.variants()[0], seed, sym: 0 }, Source::Career { level: 0 }, Goal::Win)
    };
    let mut g = new(Mode::Spider, 5);
    let m = moves(&g)[0];
    assert!(g.play(m));
    assert_eq!((g.st.score, g.s.count), (499, 1));
    assert!(g.undo());
    assert_eq!((g.st.score, g.s.count), (498, 0));
    same(&g);
    assert!(g.play(m) && g.play(moves(&g)[0]) && g.undo() && g.undo());
    assert_eq!(g.st.score, 494);
    same(&g);

    // TriPeaks : une donne où deux cartes s'enchaînent.
    let two = |g: &mut Session| {
        (0..2).all(|_| {
            let m = moves(g).into_iter().find(|m| matches!(m, Mv::Move { .. }));
            m.is_some_and(|m| g.play(m))
        })
    };
    let mut g = (0..200).map(|s| new(Mode::TriPeaks, s)).find_map(|mut g| two(&mut g).then_some(g)).unwrap();
    assert_eq!((g.st.streak, g.st.score), (2, 400));
    assert!(g.undo());
    assert_eq!((g.st.streak, g.st.score), (0, 100));
    same(&g);
    let m = moves(&g).into_iter().find(|m| matches!(m, Mv::Move { .. })).unwrap();
    assert!(g.play(m));
    assert_eq!((g.st.streak, g.st.score), (1, 200));
    same(&g);
}

/// Vingt-cinq mille niveaux : aucune donne en double, trois cartes au Klondike.
#[test]
fn niveaux_tous_differents() {
    assert_eq!(pool::LEVELS, 5000);
    for m in MODES {
        let mut seen = std::collections::HashSet::new();
        for l in 0..pool::LEVELS {
            let (spec, moves, ch) = pool::career(m, l);
            assert!(seen.insert((spec.variant, spec.seed)), "{m:?} niveau {l} en double");
            assert!(moves > 15 && ch == l / 1000 && spec.sym < 8);
            assert!(m != Mode::Klondike || spec.variant == 3);
        }
    }
}

/// Les étoiles et les parties en cours des versions à cent niveaux sont
/// reprises, sur les mêmes donnes.
#[test]
fn reprise_des_cent_niveaux() {
    let mut p = Profile { scale: 1, ..Default::default() };
    p.settings.last[0] = (1, 3);
    p.career[1] = vec![7; 23];
    p.career[1][21] = 0;
    let spec = Spec { mode: Mode::Spider, variant: 1, seed: 3, sym: 0 };
    let s = Session::new(spec, Source::Career { level: 21 }, Goal::Win).s;
    p.saves.insert(slot(Mode::Spider, &s.source), s);
    p.regroup();
    assert_eq!((p.scale, p.settings.last[0]), (2, (3, 3)));
    assert_eq!((p.done_in(Mode::Spider, 0), p.done_in(Mode::Spider, 1), p.star_count(Mode::Spider)), (20, 2, 66));
    assert_eq!((p.next_in(Mode::Spider, 0), p.next_level(Mode::Spider)), (20, 1001));
    assert_eq!(p.open_until(Mode::Spider, 1), 1004);
    assert!(p.saves.contains_key("carriere-Spider-1001"));
    let back: Profile = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!((back.star_count(Mode::Spider), back.saves.len()), (66, 1));
    // Donnes des vingt premiers niveaux, relevées sur la version 1.0.3.
    for (m, l, seed) in ANCIENS {
        let new = l / 20 * 1000 + l % 20;
        assert_eq!(pool::career(m, new).0.seed, seed, "{m:?} {l}");
    }
}
const ANCIENS: [(Mode, usize, u32); 40] = [
    (Mode::Spider, 0, 1333),
    (Mode::Spider, 7, 577),
    (Mode::Spider, 19, 594),
    (Mode::Spider, 20, 355),
    (Mode::Spider, 38, 1298),
    (Mode::Spider, 45, 2994),
    (Mode::Spider, 59, 865),
    (Mode::Spider, 63, 1213),
    (Mode::Spider, 81, 7264),
    (Mode::Spider, 99, 7154),
    (Mode::FreeCell, 0, 1035),
    (Mode::FreeCell, 7, 960),
    (Mode::FreeCell, 19, 980),
    (Mode::FreeCell, 20, 479),
    (Mode::FreeCell, 38, 1135),
    (Mode::FreeCell, 45, 1694),
    (Mode::FreeCell, 59, 402),
    (Mode::FreeCell, 63, 68),
    (Mode::FreeCell, 81, 990),
    (Mode::FreeCell, 99, 1515),
    (Mode::Pyramid, 0, 4191),
    (Mode::Pyramid, 7, 2655),
    (Mode::Pyramid, 19, 2163),
    (Mode::Pyramid, 20, 24),
    (Mode::Pyramid, 38, 1458),
    (Mode::Pyramid, 45, 979),
    (Mode::Pyramid, 59, 3913),
    (Mode::Pyramid, 63, 1290),
    (Mode::Pyramid, 81, 4350),
    (Mode::Pyramid, 99, 2049),
    (Mode::TriPeaks, 0, 1762),
    (Mode::TriPeaks, 7, 2113),
    (Mode::TriPeaks, 19, 360),
    (Mode::TriPeaks, 20, 801),
    (Mode::TriPeaks, 38, 1185),
    (Mode::TriPeaks, 45, 605),
    (Mode::TriPeaks, 59, 198),
    (Mode::TriPeaks, 63, 1211),
    (Mode::TriPeaks, 81, 1660),
    (Mode::TriPeaks, 99, 1792),
];

/// La page des niveaux : la dernière page s'affiche, et le bouton doré lance
/// le niveau en cours de la difficulté choisie.
#[test]
fn page_des_niveaux() {
    for size in [vec2(392.0, 700.0), vec2(1240.0, 1000.0)] {
        let mut b = Bench::new();
        b.size = size;
        b.app.p.levels[0][2] = vec![1; 7];
        b.app.p.chapter[0] = 2;
        b.app.screen = Screen::Mode(Mode::Klondike);
        b.app.page[0] = Some(19);
        b.wait(0.2);
        for _ in 0..40 {
            b.frame(vec![Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0.0, -60.0),
                modifiers: Modifiers::NONE,
                phase: TouchPhase::Move,
                source: MouseWheelSource::Unknown,
            }]);
            b.go(size.to_pos2() * 0.5);
        }
        b.wait(0.5);
        assert!(b.texts.iter().any(|t| t.0.replace(|c: char| !c.is_ascii_digit(), "") == "1000"), "{size:?}");
        let r = (0..40).find_map(|_| {
            let r = b.texts.iter().find(|t| t.0 == "Jouer le 8" && t.1.top() > 100.0).map(|t| t.1);
            if r.is_none() {
                b.frame(vec![Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0.0, 40.0),
                    modifiers: Modifiers::NONE,
                    phase: TouchPhase::Move,
                    source: MouseWheelSource::Unknown,
                }]);
                b.wait(0.2);
            }
            r
        });
        b.wait(0.4);
        let r = b.texts.iter().find(|t| t.0 == "Jouer le 8").map(|t| t.1).or(r).unwrap();
        b.click(r.center());
        let g = b.app.game.as_ref().expect("niveau non lancé");
        assert!(matches!(g.s.source, Source::Career { level: 2007 }) && g.s.spec.variant == 3);
    }
}
