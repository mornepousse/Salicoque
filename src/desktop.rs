//! Fenêtre sur ordinateur, options de lancement et captures de contrôle.
use crate::app::{self, App, Screen};
use crate::{art, cards, forge, profile, rules, solver, sound, ui};
use eframe::egui;
use std::sync::{Arc, Mutex};

const FRAMES: u32 = 120;

/// Capture : ouvre normalement, dessine, enregistre l'image et quitte.
struct Shot {
    app: App,
    file: String,
    n: u32,
    got: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    ok: Arc<Mutex<bool>>,
}

impl eframe::App for Shot {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.app.frame(ui);
        self.n += 1;
        let ctx = ui.ctx().clone();
        if self.n == FRAMES {
            let g = self.got.clone();
            ctx.request_screenshot(move |i| *g.lock().unwrap() = Some(i));
        }
        if let Some(img) = self.got.lock().unwrap().take() {
            let [w, h] = img.resolution();
            let mut pm = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
            for (d, s) in pm.data_mut().chunks_exact_mut(4).zip(img.pixels()) {
                d.copy_from_slice(&[s.r(), s.g(), s.b(), 255]);
            }
            match pm.save_png(&self.file) {
                Ok(()) => *self.ok.lock().unwrap() = true,
                Err(e) => eprintln!("Image non enregistrée : {e}"),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--niveaux") if args.len() > 2 => return forge::levels(&args[1..]),
        Some("--forge") => return forge::run(&args[1..]),
        Some("--icone") if args.len() > 1 => return art::save_icons(&args[1]),
        Some("--planche") if args.len() > 1 => return art::sheet(&args[1]),
        _ => {}
    }
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let shot = opt("--screenshot");
    if args.iter().any(|a| a == "--screenshot") && shot.is_none() {
        eprintln!("Usage : salicoque --screenshot <fichier.png>");
        std::process::exit(2);
    }
    let (screen, zoom) = (opt("--ecran"), opt("--zoom").and_then(|z| z.parse::<f32>().ok()));
    let mut vp = egui::ViewportBuilder::default()
        .with_title("Salicoque")
        .with_app_id("salicoque")
        .with_icon(egui::IconData { rgba: art::icon(128).data().to_vec(), width: 128, height: 128 })
        .with_inner_size([1240.0, 800.0])
        .with_min_inner_size([760.0, 480.0]);
    if shot.is_some() {
        vp = vp.with_active(false);
        if cfg!(windows) {
            vp = vp.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let options = eframe::NativeOptions { viewport: vp, ..Default::default() };
    let ok = Arc::new(Mutex::new(shot.is_none()));
    let ok2 = ok.clone();
    let res = eframe::run_native(
        "salicoque",
        options,
        Box::new(move |cc| {
            ui::setup(&cc.egui_ctx);
            if let Some(z) = zoom {
                cc.egui_ctx.set_zoom_factor(z);
            }
            let Some(file) = shot else {
                return Ok(Box::new(App::new(profile::Profile::load(), true, sound::Player::start())));
            };
            // Une capture part d'un profil neuf et n'écrit que son image.
            let demo = screen.as_deref().is_some_and(|s| s.ends_with('+'));
            let mut app = App::new(if demo { demo_profile() } else { Default::default() }, false, sound::Player::silent());
            if let Some(s) = &screen {
                open(&mut app, s.trim_end_matches('+'));
            }
            Ok(Box::new(Shot { app, file, n: 0, got: Default::default(), ok: ok2 }))
        }),
    );
    if let Err(e) = res {
        eprintln!("La fenêtre n'a pas pu s'ouvrir : {e}");
        std::process::exit(1);
    }
    if !*ok.lock().unwrap() {
        std::process::exit(1);
    }
}

/// Écran à montrer sur une capture de contrôle : « jeu:spider », « defis »…
pub fn open(app: &mut App, name: &str) {
    let (kind, rest) = name.split_once(':').unwrap_or((name, ""));
    let mode = rules::MODES.into_iter().find(|m| m.name().eq_ignore_ascii_case(rest)).unwrap_or(rules::Mode::Klondike);
    match kind {
        "mode" => app.screen = Screen::Mode(mode),
        "defis" => app.screen = Screen::Daily,
        "carriere" => app.screen = Screen::Career,
        "stats" => app.screen = Screen::Stats,
        "reglages" => app.screen = Screen::Settings,
        "regles" => {
            app.screen = Screen::Mode(mode);
            app.overlay = app::Overlay::Rules(mode);
        }
        "jeu" | "milieu" | "fin" => {
            app.start_level(mode, 2);
            let st = app.game.as_ref().unwrap().st.clone();
            if kind != "jeu"
                && let Ok(f) = solver::solve(&st, 60_000, None)
            {
                let n = if kind == "fin" { f.path.len() } else { f.path.len() / 2 };
                for &m in &f.path[..n] {
                    app.play(m);
                }
            }
        }
        _ => {}
    }
}

pub fn demo_profile() -> profile::Profile {
    let mut p = profile::Profile { scale: 2, chapter: [1, 0, 2, 0, 0], xp: 41_300, xp_mode: [14_200, 11_900, 6100, 5200, 3900], ..Default::default() };
    let mut rng = cards::Rng(4);
    for (i, m) in p.modes.iter_mut().enumerate() {
        m.played = 40 + rng.below(160) as u32;
        m.won = m.played * (45 + rng.below(40) as u32) / 100;
        m.streak = rng.below(6) as u32;
        m.best_streak = 6 + rng.below(9) as u32;
        m.best_time = Some(95 + rng.below(200) as u32);
        m.fewest_moves = Some(60 + rng.below(60) as u32);
        m.best_score = 2000 + rng.below(9000) as i32;
        m.total_time = 20_000.0 + rng.below(30_000) as f64;
        m.by_diff = [(40, 34), (30, 20), (18, 9), (9, 3), (3, 1), (0, 0)];
        for (c, n) in [340, 128, 61, 12, 3].into_iter().enumerate() {
            p.levels[i][c] = (0..n / (i + 1) + rng.below(9)).map(|_| [1, 3, 7, 5, 7][rng.below(5)]).collect();
        }
    }
    let t = profile::today();
    for d in 0..24 {
        if d % 7 != 5 {
            p.daily.insert(profile::iso(t - chrono::Days::new(d)), if d == 0 { 0b00101 } else { rng.below(31) as u8 + 1 });
        }
    }
    p
}
