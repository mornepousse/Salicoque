//! Dessin des écrans : accueil, choix d'un jeu, défis, carrière, chiffres,
//! réglages, et tout ce qui entoure la table pendant une partie.
use crate::app::*;
use crate::art::{BACKS, TABLES};
use crate::cards::Card;
use crate::pool::{self, DIFFS};
use crate::profile::*;
use crate::rules::*;
use crate::session::*;
use crate::ui::*;
use chrono::{Datelike, NaiveDate};
use eframe::egui::*;

const DAYS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];

fn date_fr(d: NaiveDate) -> String {
    let n = if d.day() == 1 { "1er".into() } else { d.day().to_string() };
    format!("{} {n} {}", DAYS[d.weekday().num_days_from_monday() as usize], MONTHS[d.month0() as usize])
}
fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
fn tagline(m: Mode) -> &'static str {
    match m {
        Mode::Klondike => "Le solitaire classique : monter les quatre couleurs de l'as au roi.",
        Mode::Spider => "Deux jeux de cartes, dix colonnes, huit suites à ranger.",
        Mode::FreeCell => "Tout est visible, quatre cases libres : une partie de réflexion.",
        Mode::Pyramid => "Démonter la pyramide par paires qui font 13.",
        Mode::TriPeaks => "Enchaîner les cartes voisines pour dégager trois sommets.",
    }
}
fn rules(m: Mode) -> &'static [&'static str] {
    match m {
        Mode::Klondike => &[
            "But : monter chaque couleur de l'as au roi sur les quatre emplacements du haut.",
            "Dans les colonnes, les cartes descendent en alternant rouge et noir. Une suite se déplace d'un bloc.",
            "Une colonne vide n'accepte qu'un roi.",
            "Clique sur la pioche pour tirer 1 ou 3 cartes. Quand elle est vide, le talon se retourne autant de fois que tu veux. Une fois la pioche épuisée et toutes les cartes visibles, la partie peut se terminer toute seule.",
        ],
        Mode::Spider => &[
            "But : former huit suites complètes du roi à l'as, de la même couleur. Elles se rangent toutes seules.",
            "Une carte se pose sur n'importe quelle carte plus haute d'un rang, mais seules les suites d'une même couleur se déplacent d'un bloc.",
            "Une colonne vide accepte tout.",
            "La pioche distribue une carte sur chaque colonne. Aucune colonne ne doit être vide à ce moment-là.",
            "Tu pars de 500 points. Chaque coup en coûte un, annulation comprise, et chaque suite rangée en rapporte 100.",
        ],
        Mode::FreeCell => &[
            "But : monter chaque couleur de l'as au roi sur les quatre emplacements de droite.",
            "Les quatre cases de gauche gardent chacune une carte en attente.",
            "Dans les colonnes, les cartes descendent en alternant rouge et noir.",
            "Plus il y a de cases et de colonnes vides, plus la suite que tu peux déplacer d'un coup est longue.",
        ],
        Mode::Pyramid => &[
            "But : retirer les 28 cartes de la pyramide.",
            "Retire deux cartes libres qui font 13 ensemble. Valet = 11, dame = 12, as = 1. Un roi part tout seul.",
            "Une carte est libre quand rien ne la recouvre. Le dessus de la pioche et celui du talon se jouent aussi.",
            "Clique sur les deux cartes l'une après l'autre, ou glisse l'une sur l'autre. La pioche peut être retournée deux fois.",
            "Chaque retrait vaut 5 points, chaque rangée finie bien plus. En partie libre, tu as trois distributions.",
        ],
        Mode::TriPeaks => &[
            "But : retirer toutes les cartes des trois sommets.",
            "Clique sur une carte découverte juste au-dessus ou juste au-dessous de celle du talon. L'as suit le roi comme le deux.",
            "Les cartes enchaînées rapportent 100, 300, 500, 700 points… Piocher ou annuler remet la suite à zéro. Les sommets valent 500, 1 000 puis 5 000 points.",
            "La pioche ne sert qu'une fois. En partie libre, tu as trois distributions pour marquer le plus de points.",
        ],
    }
}

impl App {
    // ---- Autour de la table --------------------------------------------

    pub(crate) fn game_bar(&mut self, ui: &Ui, full: Rect) {
        let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR));
        let p = ui.painter().clone();
        p.rect_filled(bar, 0.0, Color32::from_black_alpha(96));
        let Some(g) = &self.game else { return };
        let playing = g.outcome.is_none();
        let (mode, s) = (g.mode(), g.s.clone());
        let mid = bar.center().y;
        let back = Rect::from_center_size(pos2(bar.left() + 28.0, mid), vec2(40.0, 38.0));
        let rb = button_at(ui, back, "", Kind::Quiet, true);
        self.deck.icon(&p, back.center(), 22.0, Icon::Back, CREAM);
        // Un titre et ce que la donne représente.
        let sub = label(s.spec, &s.source);
        let tx = back.right() + 6.0;
        let name = p.text(pos2(tx, mid + 2.0), Align2::LEFT_BOTTOM, mode.name(), serif(18.0), CREAM);
        let title_w = if Self::compact(full) { (full.width() * 0.4 - 40.0).clamp(96.0, 190.0) } else { 190.0 };
        let diff = Profile::diff_of(&s.source);
        // Fenêtre étroite : la médaille suit le nom du jeu, faute de place dessous.
        let (lead, at) = match Self::compact(full) {
            true => (0.0, pos2(name.right() + 13.0, name.center().y)),
            false if diff < DIFFS.len() => (18.0, pos2(tx + 7.0, mid + 12.5)),
            false => (0.0, name.min),
        };
        self.deck.medal(&p, at, 14.0, diff);
        text_in(&p, pos2(tx + lead, mid + 4.0), Align2::LEFT_TOP, &sub, txt(12.5), dim(), title_w - lead);

        // Actions à droite.
        let free = matches!(s.source, Source::Free { .. });
        let mut items = [("Annuler", 76.0), ("Indice", 66.0), (if free { "Nouvelle" } else { "Rejouer" }, 80.0), ("Menu", 60.0)];
        let mut x = bar.right() - 10.0;
        let mut mid = mid;
        let compact = Self::compact(full);
        if compact {
            // Les actions passent en bas, à portée de pouce.
            let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - Self::foot(full)), full.max);
            p.rect_filled(foot, 0.0, Color32::from_black_alpha(96));
            mid = foot.center().y;
            let w = (full.width() - 20.0 - 18.0) / 4.0;
            items.iter_mut().for_each(|i| i.1 = w);
        }
        let mut hit = None;
        for (i, (name, w)) in items.iter().enumerate().rev() {
            let r = Rect::from_min_max(pos2(x - w, mid - 17.0), pos2(x, mid + 17.0));
            let on = playing && (i != 0 || g.can_undo()) && self.overlay == Overlay::None;
            if button_at(ui, r, name, Kind::Plain, on).clicked() {
                hit = Some(i);
            }
            x -= w + 6.0;
        }

        let mid = bar.center().y;
        if compact {
            x = bar.right() - 4.0;
        }

        // Compteurs au centre de la place restante.
        let mut stats: Vec<(String, &str, bool)> = Vec::new();
        let mut score = s.run_score;
        if playing || s.assisted {
            score += g.st.score;
        }
        let run = g.is_run();
        stats.push((num(if run { score } else { g.st.score } as i64), "points", false));
        let moves_goal = match s.goal {
            Goal::WinMoves(n) | Goal::Half(n) => Some(n),
            _ => None,
        };
        stats.push(match moves_goal {
            Some(n) => (format!("{} / {n}", s.count), "coups", s.count + 10 >= n),
            None => (num(s.count as i64), "coups", false),
        });
        if let Goal::WinTime(t) = s.goal {
            let left = (t as f32 - s.elapsed).max(0.0).ceil() as u32;
            stats.push((clock(left), "restant", left < 30));
        } else if self.p.settings.show_time {
            stats.push((clock(s.elapsed as u32), "temps", false));
        }
        if matches!(s.goal, Goal::Half(_) | Goal::Rank { .. }) {
            let (a, b) = g.goal_progress();
            stats.push((format!("{a} / {b}"), "objectif", false));
        }
        if run {
            stats.push((format!("{} / {DEALS}", s.deal_no + 1), "donne", false));
        }
        let left = tx + title_w + 6.0;
        let cell = ((x - left) / stats.len() as f32).min(104.0);
        let x0 = (left + x) / 2.0 - cell * stats.len() as f32 / 2.0;
        for (i, (v, cap, warn)) in stats.iter().enumerate() {
            let c = x0 + (i as f32 + 0.5) * cell;
            let col = if *warn { GOLD } else { CREAM };
            text_in(&p, pos2(c, mid + 3.0), Align2::CENTER_BOTTOM, v, bold(17.0), col, cell - 6.0);
            text_in(&p, pos2(c, mid + 4.0), Align2::CENTER_TOP, cap, txt(12.0), dim(), cell - 6.0);
        }
        if rb.clicked() {
            self.leave();
            return;
        }
        match hit {
            Some(0) => self.undo(),
            Some(1) => self.ask_solver(false),
            Some(2) => self.want_new(),
            Some(3) => self.overlay = Overlay::Menu,
            _ => {}
        }
    }

    fn sheet(&self, ui: &Ui, full: Rect, size: Vec2, veil: u8) -> Rect {
        let p = ui.painter();
        // Le voile capte les clics destinés à la table.
        ui.interact(full, ui.scope_id().with("voile"), Sense::click_and_drag());
        p.rect_filled(full, 0.0, Color32::from_black_alpha(veil));
        let size = size.min(full.size() - vec2(16.0, 16.0));
        let r = Rect::from_center_size(full.center(), size);
        shadow(p, r, 1.0);
        let t = &TABLES[self.p.settings.table as usize % TABLES.len()];
        p.rect_filled(r, 16.0, hex(t.edge).lerp_to_gamma(Color32::BLACK, 0.25));
        p.rect_stroke(r, 16.0, Stroke::new(1.0, Color32::from_white_alpha(40)), StrokeKind::Inside);
        r
    }

    pub(crate) fn end_panel(&mut self, ui: &Ui, full: Rect) {
        let Some(g) = &self.game else { return };
        let (mode, s, outcome) = (g.mode(), g.s.clone(), g.outcome);
        let won = outcome == Some(Outcome::Won);
        let (run, between) = (g.is_run(), self.between());
        let score = g.st.score;
        let left = DEALS.saturating_sub(s.deal_no + 1);
        let r = self.sheet(ui, full, vec2(470.0, 400.0), 90);
        let p = ui.painter().clone();
        let cx = r.center().x;
        let mut y = r.top() + 26.0;
        let title = match (won, s.assisted) {
            (true, true) => "Voilà la solution",
            (true, false) if between => "Plateau dégagé !",
            (true, false) if s.goal != Goal::Win => "Objectif atteint !",
            (false, _) if run => "Partie terminée",
            (true, false) => "Gagné !",
            _ => "Objectif manqué",
        };
        text_in(&p, pos2(cx, y), Align2::CENTER_TOP, title, serif(34.0), if won { GOLD } else { CREAM }, r.width() - 40.0);
        y += 52.0;
        let reward = self.reward.clone().unwrap_or_default();
        if let (Source::Career { level }, true, false) = (&s.source, won, s.assisted) {
            stars(&mut self.deck, &p, pos2(cx, y + 16.0), 34.0, reward.stars, tier(level / pool::PER_CHAPTER), Color32::from_white_alpha(38));
            let (m, t) = pool::career_par(mode, *level);
            y += 42.0;
            let line = format!("Gagner  ·  {m} coups au plus  ·  moins de {}", clock(t));
            text_in(&p, pos2(cx, y), Align2::CENTER_TOP, &line, txt(13.0), dim(), r.width() - 30.0);
            y += 28.0;
        } else {
            let boards = plural(s.run_boards, "plateau dégagé", "plateaux dégagés");
            let line = match (won, s.assisted) {
                (true, false) if between => match left {
                    1 => "Il te reste une distribution pour augmenter ton score.",
                    _ => "Il te reste deux distributions pour augmenter ton score.",
                },
                (true, false) if run => &format!("{boards} en {DEALS} distributions."),
                (false, _) if run => "Aucun plateau dégagé cette fois. La partie compte comme perdue.",
                (true, true) => "L'ordinateur a terminé la partie. Elle compte comme jouée, pas comme gagnée.",
                (true, false) => match s.source {
                    Source::Daily { .. } => "Le défi est validé dans ton calendrier.",
                    _ => "La partie est ajoutée à tes statistiques.",
                },
                _ => "Tu peux recommencer autant de fois que tu veux.",
            };
            let gl = p.layout(line.into(), txt(14.0), dim(), r.width() - 60.0);
            let h = gl.size().y;
            p.galley(pos2(cx - gl.size().x / 2.0, y), gl, dim());
            y += h + 18.0;
        }
        let mut cells = vec![(clock(s.elapsed as u32), "temps"), (num(s.count as i64), "coups")];
        if won {
            cells.push((num(if run && !s.assisted { s.run_score } else { reward.score.max(score) } as i64), "points"));
        } else if run {
            cells.push((num(s.run_score as i64), "points"));
        }
        let cw = (r.width() - 60.0) / cells.len() as f32;
        let row = Rect::from_min_size(pos2(r.left() + 30.0, y), vec2(r.width() - 60.0, 62.0));
        p.rect_filled(row, 10.0, Color32::from_white_alpha(16));
        for (i, (v, n)) in cells.iter().enumerate() {
            let x = row.left() + (i as f32 + 0.5) * cw;
            p.text(pos2(x, y + 10.0), Align2::CENTER_TOP, v, bold(21.0), CREAM);
            p.text(pos2(x, y + 36.0), Align2::CENTER_TOP, *n, txt(12.5), dim());
        }
        y += 74.0;
        if won && !s.assisted && !between {
            let mut l = format!("+{} points d'expérience", num(reward.xp as i64));
            if let Some(n) = reward.mode_up {
                l = format!("{l}  ·  Niveau {n} en {}", mode.name());
            }
            if let Some(n) = reward.level_up {
                l = format!("{l}  ·  Niveau général {n}");
            }
            text_in(&p, pos2(cx, y), Align2::CENTER_TOP, &l, bold(15.0), GOLD, r.width() - 30.0);
            y += 24.0;
            if !reward.records.is_empty() {
                let l = format!("Nouveau record : {}", reward.records.join(", ").to_lowercase());
                text_in(&p, pos2(cx, y), Align2::CENTER_TOP, &l, txt(14.0), CREAM, r.width() - 40.0);
                y += 22.0;
            }
            if !reward.awards.is_empty() {
                let n = if reward.awards.len() > 1 { "Succès obtenus" } else { "Succès obtenu" };
                let l = format!("{n} : {}", reward.awards.join(", "));
                text_in(&p, pos2(cx, y), Align2::CENTER_TOP, &l, txt(14.0), CREAM, r.width() - 40.0);
            }
        }
        // Une solution montrée n'ouvre pas le niveau suivant.
        let won_own = won && !s.assisted;
        let next = match (&s.source, won_own) {
            _ if between => "Distribution suivante",
            (Source::Free { .. }, _) => "Nouvelle partie",
            (Source::Career { level }, true) if (level + 1) % pool::PER_CHAPTER != 0 => "Niveau suivant",
            (Source::Daily { .. }, true) => "Voir le calendrier",
            _ => "Recommencer",
        };
        let by = r.bottom() - 62.0;
        let bw = (r.width() - 60.0 - 20.0) / 3.0;
        let at = |i: f32, n: f32| Rect::from_min_size(pos2(r.left() + 30.0 + i * (bw + 10.0), by), vec2(bw * n + 10.0 * (n - 1.0), 40.0));
        let go = button_at(ui, at(1.0, 2.0), next, Kind::Primary, true).clicked() || ui.input(|i| i.key_pressed(Key::Enter));
        if button_at(ui, at(0.0, 1.0), if between { "Arrêter là" } else if won { "Quitter" } else { "Retour" }, Kind::Plain, true).clicked() {
            if between { self.close_run() } else { self.leave() }
        } else if go && between {
            self.next_deal();
        } else if go {
            match (&s.source, won_own) {
                (Source::Free { .. }, _) => self.redeal(),
                (Source::Career { level }, true) if (level + 1) % pool::PER_CHAPTER != 0 => self.start_level(mode, level + 1),
                (Source::Daily { .. }, true) => self.leave(),
                _ => self.restart(),
            }
        }
    }

    pub(crate) fn overlays(&mut self, ui: &Ui, full: Rect) {
        let p = ui.painter().clone();
        match self.overlay {
            Overlay::None => {}
            Overlay::Rules(m) => {
                let slim = full.width() < 600.0;
                let r = self.sheet(ui, full, vec2(600.0, 450.0), 140);
                p.text(r.min + vec2(28.0, 22.0), Align2::LEFT_TOP, format!("Jouer à {}", m.name()), serif(26.0), CREAM);
                let mut y = r.top() + 70.0;
                for l in rules(m) {
                    self.deck.suit(&p, pos2(r.left() + 36.0, y + 9.0), 12.0, m as u8 % 4, GOLD);
                    y += wrapped(&p, pos2(r.left() + 54.0, y), l, txt(if slim { 13.0 } else { 15.0 }), CREAM, r.width() - 84.0) + if slim { 6.0 } else { 11.0 };
                }
                let keys = "Clavier : Ctrl+Z annuler · H indice · Espace piocher · N nouvelle partie · F11 plein écran. Clic droit : monter toutes les cartes possibles.";
                if !slim {
                    wrapped(&p, pos2(r.left() + 30.0, y + 6.0), keys, txt(13.0), dim(), r.width() - 60.0);
                }
                let b = Rect::from_min_size(r.max - vec2(148.0, 58.0), vec2(120.0, 38.0));
                if button_at(ui, b, "Compris", Kind::Primary, true).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.overlay = Overlay::None;
                }
            }
            Overlay::Menu => {
                let r = self.sheet(ui, full, vec2(330.0, 356.0), 120);
                p.text(r.center_top() + vec2(0.0, 20.0), Align2::CENTER_TOP, "Pause", serif(26.0), CREAM);
                let names = ["Reprendre", "Recommencer la donne", "Règles du jeu", "Voir la solution", "Quitter la partie"];
                for (i, n) in names.iter().enumerate() {
                    let b = Rect::from_min_size(pos2(r.left() + 28.0, r.top() + 68.0 + i as f32 * 52.0), vec2(r.width() - 56.0, 42.0));
                    if button_at(ui, b, n, if i == 0 { Kind::Primary } else { Kind::Plain }, true).clicked() {
                        self.overlay = Overlay::None;
                        match i {
                            1 => self.restart(),
                            2 => self.overlay = Overlay::Rules(self.game.as_ref().unwrap().mode()),
                            3 => {
                                self.toast("Recherche d'une solution…");
                                self.ask_solver(true);
                            }
                            4 => self.leave(),
                            _ => {}
                        }
                    }
                }
            }
            Overlay::Abandon => {
                let free = self.game.as_ref().is_some_and(|g| matches!(g.s.source, Source::Free { .. }));
                let r = self.sheet(ui, full, vec2(420.0, 200.0), 120);
                p.text(r.min + vec2(28.0, 24.0), Align2::LEFT_TOP, if free { "Abandonner cette partie ?" } else { "Tout recommencer ?" }, serif(if full.width() < 440.0 { 18.0 } else { 22.0 }), CREAM);
                wrapped(&p, r.min + vec2(28.0, 64.0), if free { "Elle comptera comme perdue et ta série de victoires s'arrêtera." } else { "La même donne repart du début, avec le compteur et le temps à zéro." }, txt(15.0), dim(), r.width() - 56.0);
                let bw = (r.width() - 66.0) / 2.0;
                let b = |i: f32| Rect::from_min_size(pos2(r.left() + 28.0 + i * (bw + 10.0), r.bottom() - 62.0), vec2(bw, 40.0));
                if button_at(ui, b(0.0), "Continuer", Kind::Primary, true).clicked() {
                    self.overlay = Overlay::None;
                }
                if button_at(ui, b(1.0), if free { "Abandonner" } else { "Recommencer" }, Kind::Plain, true).clicked() {
                    self.overlay = Overlay::None;
                    if free { self.redeal() } else { self.restart() }
                }
            }
        }
    }

    // ---- Pages ---------------------------------------------------------

    pub(crate) fn pages(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F11)) {
            let on = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(!on));
        }
        if self.overlay == Overlay::None && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.screen = Screen::Home;
        }
        self.nav(ui, full);
        let body = Rect::from_min_max(full.min + vec2(0.0, Self::nav_h(full)), full.max);
        let screen = self.screen;
        let mut child = ui.new_child(UiBuilder::new().max_rect(body).id_salt("corps"));
        let id = IdSalt::new(match screen {
            Screen::Mode(m) => m.name().to_string(),
            s => format!("{s:?}"),
        });
        ScrollArea::vertical().id_salt(id).auto_shrink(false).show(&mut child, |ui| {
            let side = if body.width() < 600.0 { 20.0 } else { 40.0 };
            let w = (body.width() - side).min(if screen == Screen::Home { 1560.0 } else { 1180.0 });
            let x = body.center().x - w / 2.0;
            let top = ui.cursor().top();
            // L'accueil et le calendrier profitent de toute la hauteur.
            let area = Rect::from_min_size(pos2(x, top + 18.0), vec2(w, body.height() - 36.0));
            let end = match screen {
                Screen::Mode(m) => self.mode_page(ui, area, m),
                Screen::Daily => self.daily_page(ui, area),
                Screen::Career => self.career_page(ui, area),
                Screen::Stats => self.stats_page(ui, area),
                Screen::Settings => self.settings_page(ui, area),
                _ => self.home_page(ui, area),
            };
            ui.allocate_space(vec2(body.width() - 1.0, (end + 18.0 - top).max(1.0)));
        });
        self.overlays(ui, full);
    }

    fn nav_h(full: Rect) -> f32 {
        if full.width() < 720.0 { BAR + 38.0 } else { BAR }
    }

    fn nav(&mut self, ui: &Ui, full: Rect) {
        let p = ui.painter().clone();
        let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR));
        let two = Self::nav_h(full) > BAR;
        p.rect_filled(bar.with_max_y(bar.top() + Self::nav_h(full)), 0.0, Color32::from_black_alpha(80));
        let mid = bar.center().y;
        let narrow = bar.width() < 860.0;
        self.deck.suit(&p, pos2(bar.left() + 32.0, mid), 22.0, 0, GOLD);
        let t = p.text(pos2(bar.left() + 50.0, mid), Align2::LEFT_CENTER, "Salicoque", serif(23.0), CREAM);
        let tabs = [
            ("Jouer", Screen::Home, 70.0),
            (if narrow { "Défis" } else { "Défis du jour" }, Screen::Daily, if narrow { 78.0 } else { 120.0 }),
            ("Carrière", Screen::Career, 90.0),
            ("Statistiques", Screen::Stats, 110.0),
            ("Réglages", Screen::Settings, 90.0),
        ];
        let mut x = t.right() + 24.0;
        // Fenêtre étroite : les onglets occupent une seconde ligne.
        let total: f32 = tabs.iter().map(|t| t.2 + 4.0).sum();
        let k = if two { ((full.width() - 12.0) / total).min(1.3) } else { 1.0 };
        if two {
            x = full.left() + 6.0;
        }
        let ty = if two { bar.bottom() + 16.0 } else { mid };
        let base = bar.top() + Self::nav_h(full);
        for (n, s, w) in tabs {
            let w = (w + 4.0) * k - 4.0;
            let r = Rect::from_min_size(pos2(x, ty - 18.0), vec2(w, 36.0));
            let on = self.screen == s || (s == Screen::Home && matches!(self.screen, Screen::Mode(_)));
            if button_at(ui, r, n, Kind::Quiet, true).clicked() {
                self.screen = s;
            }
            if on {
                p.rect_filled(Rect::from_min_size(pos2(r.left() + 8.0, base - 3.0), vec2(w - 16.0, 3.0)), 1.5, GOLD);
            }
            x += w + 4.0;
        }
        // Niveau du joueur.
        let (lv, have, need) = self.p.level();
        let r = bar.right() - 20.0;
        let room = if two { r - t.right() - 20.0 } else { r - x - 10.0 };
        if room > 60.0 {
            let c = pos2(r - 16.0, mid);
            p.circle_filled(c, 16.0, GOLD);
            text_in(&p, c, Align2::CENTER_CENTER, &lv.to_string(), bold(15.0), INK, 26.0);
            if room > 170.0 {
                let b = Rect::from_min_size(pos2(r - 152.0, mid + 5.0), vec2(108.0, 6.0));
                bar_with(&p, b, have, need);
                p.text(pos2(b.left(), mid + 2.0), Align2::LEFT_BOTTOM, title(lv), bold(13.0), CREAM);
            }
        }
    }

    fn home_page(&mut self, ui: &Ui, a: Rect) -> f32 {
        let p = ui.painter().clone();
        let gap = 14.0;
        let low = (a.height() * 0.32).clamp(168.0, 260.0);
        let tile_h = (a.height() - low - gap).clamp(230.0, 560.0);
        // Sur une fenêtre étroite, les tuiles passent sur deux rangées.
        // puis sur une liste.
        let list = a.width() < 540.0;
        let per = if list { 1 } else if a.width() < 700.0 { 3 } else { 5 };
        let tw = (a.width() - gap * (per - 1) as f32) / per as f32;
        let th = if list { 88.0 } else if per == 5 { tile_h } else { 220.0 };
        let gap_y = if list { 8.0 } else { gap };
        for (i, m) in MODES.into_iter().enumerate() {
            let min = a.min + vec2((i % per) as f32 * (tw + gap), (i / per) as f32 * (th + gap_y));
            let r = Rect::from_min_size(min, vec2(tw, th));
            let resp = zone(ui, r, m.name());
            let hot = resp.hovered();
            p.rect_filled(r, 14.0, if hot { Color32::from_black_alpha(104) } else { panel() });
            p.rect_stroke(r, 14.0, Stroke::new(1.0, if hot { GOLD.gamma_multiply(0.8) } else { line() }), StrokeKind::Inside);
            let art = if list {
                Rect::from_min_size(r.min + vec2(8.0, 7.0), vec2(104.0, th - 14.0))
            } else {
                Rect::from_min_max(r.min + vec2(10.0, 14.0), pos2(r.right() - 10.0, r.bottom() - 82.0))
            };
            mini(&mut self.deck, &p, art.translate(vec2(0.0, if hot { -3.0 } else { 0.0 })), m);
            let x = if list { art.right() + 14.0 } else { r.left() + 16.0 };
            let tw = r.right() - x + 16.0;
            text_in(&p, pos2(x, r.bottom() - 42.0), Align2::LEFT_BOTTOM, m.name(), serif(21.0), CREAM, tw - 30.0);
            let st = &self.p.modes[m as usize];
            let key = slot(m, &Source::Free { diff: 0 });
            let (s, c) = if self.p.saves.contains_key(&key) {
                ("Partie en cours".to_string(), GOLD)
            } else {
                (plural(st.played, "partie jouée", "parties jouées"), dim())
            };
            text_in(&p, pos2(x, r.bottom() - 38.0), Align2::LEFT_TOP, &s, txt(13.5), c, tw - 26.0);
            let done = self.p.levels_done(m);
            bar(&p, Rect::from_min_size(pos2(x, r.bottom() - 14.0), vec2(tw - 32.0, 4.0)), done as f32 / pool::LEVELS as f32);
            if resp.clicked() {
                self.screen = Screen::Mode(m);
            }
        }
        let rows = 5usize.div_ceil(per) as f32;
        let y = a.top() + rows * (th + gap_y);
        let h = low.max(168.0);
        // Sans place côte à côte, les deux panneaux s'empilent.
        let stack = a.width() < 700.0;
        let dw = if stack { a.width() } else { a.width() * 0.6 - gap / 2.0 };

        // Défis du jour.
        let r = Rect::from_min_size(pos2(a.left(), y), vec2(dw, h));
        p.rect_filled(r, 14.0, panel());
        let t = p.text(r.min + vec2(20.0, 16.0), Align2::LEFT_TOP, "Défis du jour", serif(20.0), CREAM);
        text_in(&p, pos2(t.right() + 12.0, t.bottom() - 3.0), Align2::LEFT_BOTTOM, &date_fr(self.today), txt(14.0), dim(), r.right() - t.right() - 26.0);
        let cw = (r.width() - 28.0) / 5.0;
        for (i, m) in MODES.into_iter().enumerate() {
            let c = Rect::from_min_max(
                pos2(r.left() + 14.0 + i as f32 * cw + 3.0, r.top() + 52.0),
                pos2(r.left() + 14.0 + (i + 1) as f32 * cw - 3.0, r.bottom() - 16.0),
            );
            let done = self.p.daily_done(&iso(self.today), m);
            let (_, diff, goal) = daily(self.today, m);
            let resp = zone(ui, c, &format!("Défi {}", m.name())).on_hover_text(goal_text(m, goal));
            let fill = if resp.hovered() { 40 } else { 18 };
            p.rect_filled(c, 10.0, Color32::from_white_alpha(fill));
            let ic = pos2(c.center().x, c.top() + (c.height() - 40.0) * 0.5);
            if done {
                p.circle_filled(ic, 17.0, GOLD);
                self.deck.icon(&p, ic, 20.0, Icon::Check, INK);
            } else {
                p.circle_stroke(ic, 16.0, Stroke::new(1.5, Color32::from_white_alpha(70)));
                self.deck.suit(&p, ic, 15.0, [0, 1, 2, 3, 0][i], CREAM);
            }
            text_in(&p, pos2(c.center().x, c.bottom() - 24.0), Align2::CENTER_BOTTOM, m.name(), bold(14.0), CREAM, cw - 12.0);
            let t = text_in(&p, pos2(c.center().x + 8.5, c.bottom() - 23.0), Align2::CENTER_TOP, DIFFS[diff], txt(12.5), dim(), cw - 29.0);
            self.deck.medal(&p, pos2(t.left() - 10.0, t.center().y), 14.0, diff);
            if resp.clicked() {
                self.start_daily(self.today, m);
                return y + h;
            }
        }

        // Compteurs.
        let y = if stack { y + h + gap } else { y };
        let r = Rect::from_min_max(pos2(if stack { a.left() } else { r.right() + gap }, y), pos2(a.right(), y + h));
        p.rect_filled(r, 14.0, panel());
        let (won, played) = (self.p.won(), self.p.played());
        let big = p.text(r.min + vec2(20.0, 10.0), Align2::LEFT_TOP, num(played as i64), bold(46.0), CREAM);
        p.text(pos2(big.right() + 10.0, big.bottom() - 9.0), Align2::LEFT_BOTTOM, if played < 2 { "partie jouée" } else { "parties jouées" }, txt(16.0), dim());
        let rate = if played > 0 { format!("{} %", won * 100 / played) } else { "–".into() };
        let ds = self.p.daily_streak(self.today);
        let stars_n: u32 = MODES.iter().map(|&m| self.p.star_count(m)).sum();
        let items = [
            (num(won as i64), if won < 2 { "gagnée" } else { "gagnées" }),
            (rate, "de victoires"),
            (num(stars_n as i64), if stars_n < 2 { "étoile" } else { "étoiles" }),
            (num(ds as i64), if ds < 2 { "jour de défis" } else { "jours de défis" }),
        ];
        let cw = (r.width() - 40.0) / 4.0;
        for (i, (v, n)) in items.iter().enumerate() {
            let x = r.left() + 20.0 + i as f32 * cw;
            text_in(&p, pos2(x, r.top() + 72.0), Align2::LEFT_TOP, v, bold(20.0), CREAM, cw - 8.0);
            text_in(&p, pos2(x, r.top() + 98.0), Align2::LEFT_TOP, n, txt(13.0), dim(), cw - 8.0);
        }
        let (lv, have, need) = self.p.level();
        let ly = r.bottom() - 18.0;
        bar_with(&p, Rect::from_min_max(pos2(r.left() + 20.0, ly - 6.0), pos2(r.right() - 20.0, ly)), have, need);
        let s = format!("Niveau {lv} · {}", title(lv));
        p.text(pos2(r.left() + 20.0, ly - 10.0), Align2::LEFT_BOTTOM, s, bold(13.5), CREAM);
        let s = format!("{} / {}", num(have as i64), num(need as i64));
        p.text(pos2(r.right() - 20.0, ly - 10.0), Align2::RIGHT_BOTTOM, s, txt(13.0), dim());
        y + h
    }

    fn mode_page(&mut self, ui: &Ui, a: Rect, m: Mode) -> f32 {
        let p = ui.painter().clone();
        let mut y = a.top();
        let t = p.text(pos2(a.left(), y), Align2::LEFT_TOP, m.name(), serif(34.0), CREAM);
        let rb = Rect::from_min_size(pos2(a.right() - 130.0, y + 4.0), vec2(130.0, 36.0));
        if button_at(ui, rb, "Règles du jeu", Kind::Plain, true).clicked() {
            self.overlay = Overlay::Rules(m);
        }
        let stack = a.width() < 640.0;
        if stack {
            y += 48.0;
            y += wrapped(&p, pos2(a.left(), y), tagline(m), txt(14.0), dim(), a.width()) + 12.0;
        } else {
            text_in(&p, pos2(t.right() + 16.0, t.bottom() - 8.0), Align2::LEFT_BOTTOM, tagline(m), txt(14.5), dim(), rb.left() - t.right() - 34.0);
            y += 58.0;
        }
        let lw = if stack { a.width() } else { (a.width() * 0.3).clamp(250.0, 320.0) };

        // Partie libre.
        let key = slot(m, &Source::Free { diff: 0 });
        let saved = self.p.saves.get(&key).cloned();
        let mut ly = y;
        let (mut variant, mut diff) = self.p.settings.last[m as usize];
        if !m.variants().contains(&variant) {
            variant = m.usual();
        }
        let lh = 24.0 + 30.0 + if m.variants().len() > 1 { 74.0 } else { 0.0 } + 28.0 + 3.0 * 42.0 + 60.0 + if saved.is_some() { 66.0 } else { 0.0 };
        p.rect_filled(Rect::from_min_size(pos2(a.left(), y), vec2(lw, lh)), 14.0, panel());
        let (x, iw) = (a.left() + 18.0, lw - 36.0);
        ly += 16.0;
        p.text(pos2(x, ly), Align2::LEFT_TOP, "Partie libre", serif(20.0), CREAM);
        ly += 38.0;
        if let Some(s) = &saved {
            let b = Rect::from_min_size(pos2(x, ly), vec2(iw, 52.0));
            let l = format!("Reprendre ({}, {})", plural(s.count, "coup", "coups"), clock(s.elapsed as u32));
            if button_at(ui, b, &l, Kind::Primary, true).clicked() {
                self.resume(&key);
                return ly;
            }
            ly += 66.0;
        }
        let nv = m.variants().len();
        if nv > 1 {
            p.text(pos2(x, ly), Align2::LEFT_TOP, if m == Mode::Klondike { "Cartes piochées" } else { "Couleurs" }, txt(13.5), dim());
            ly += 22.0;
            let w = (iw - 6.0 * (nv - 1) as f32) / nv as f32;
            for (i, &v) in m.variants().iter().enumerate() {
                let b = Rect::from_min_size(pos2(x + i as f32 * (w + 6.0), ly), vec2(w, 36.0));
                if button_at(ui, b, m.variant_name(v), if v == variant { Kind::On } else { Kind::Plain }, true).clicked() {
                    variant = v;
                }
            }
            ly += 52.0;
        }
        p.text(pos2(x, ly), Align2::LEFT_TOP, "Difficulté", txt(13.5), dim());
        ly += 22.0;
        let w = (iw - 6.0) / 2.0;
        for i in 0..6 {
            let b = Rect::from_min_size(pos2(x + (i % 2) as f32 * (w + 6.0), ly + (i / 2) as f32 * 42.0), vec2(w, 36.0));
            let n = DIFFS.get(i).copied().unwrap_or("Au hasard");
            let mut r = tier_button(ui, &mut self.deck, b, n, if i == diff { Kind::On } else { Kind::Plain }, i);
            r = r.on_hover_text(if i < 5 { "Donne vérifiée : elle peut être gagnée" } else { "Mélange quelconque : certaines donnes sont impossibles" });
            if r.clicked() {
                diff = i;
            }
        }
        ly += 3.0 * 42.0 + 8.0;
        self.p.settings.last[m as usize] = (variant, diff);
        let b = Rect::from_min_size(pos2(x, ly), vec2(iw, 42.0));
        let label = if saved.is_some() { "Nouvelle partie" } else { "Jouer" };
        if button_at(ui, b, label, if saved.is_some() { Kind::Plain } else { Kind::Primary }, true).clicked() {
            self.start_free(m, variant, diff);
            return ly;
        }
        let mut left_end = y + lh + 14.0;

        // Résumé des chiffres.
        let st = self.p.modes[m as usize].clone();
        let r = Rect::from_min_size(pos2(a.left(), left_end), vec2(lw, 122.0));
        p.rect_filled(r, 14.0, panel());
        let rate = if st.played > 0 { format!("{} %", st.won * 100 / st.played) } else { "–".into() };
        for (i, (v, n)) in [(num(st.played as i64), "jouées"), (rate, "gagnées"), (st.best_time.map_or("–".into(), clock), "meilleur temps")].iter().enumerate() {
            let cx = x + (i as f32 + 0.5) * iw / 3.0;
            p.text(pos2(cx, r.top() + 14.0), Align2::CENTER_TOP, v, bold(19.0), CREAM);
            text_in(&p, pos2(cx, r.top() + 41.0), Align2::CENTER_TOP, n, txt(12.5), dim(), iw / 3.0 - 4.0);
        }
        let (l, have, need) = level_of(self.p.xp_mode[m as usize]);
        let s = format!("Niveau {l} · {}", title(l));
        text_in(&p, pos2(x, r.top() + 72.0), Align2::LEFT_TOP, &s, bold(13.5), CREAM, iw * 0.62);
        let s = format!("{} / {}", num(have as i64), num(need as i64));
        p.text(pos2(x + iw, r.top() + 72.0), Align2::RIGHT_TOP, s, txt(12.5), dim());
        bar_with(&p, Rect::from_min_size(pos2(x, r.top() + 97.0), vec2(iw, 6.0)), have, need);
        left_end = r.bottom();

        // Les niveaux : une difficulté à la fois, par pages de cinquante.
        let rx = if stack { a.left() } else { a.left() + lw + 16.0 };
        let y = if stack { left_end + 14.0 } else { y };
        let rw = a.right() - rx;
        let (x, iw) = (rx + 18.0, rw - 36.0);
        let per = pool::PER_CHAPTER;
        let c = self.p.chapter[m as usize].min(4);
        let tint = tier(c);
        let next = self.p.next_in(m, c);
        let open = self.p.open_until(m, c);
        const PAGE: usize = 50;
        let pages = per / PAGE;
        let here = next % per / PAGE;
        let page = self.page[m as usize].unwrap_or(here).min(pages - 1);
        let cols = if rw > 520.0 { 10 } else { 5 };
        let cw = iw / cols as f32;
        let rows = PAGE / cols;
        let slim = rw < 520.0;
        let tab_rows = if slim { 2 } else { 1 };
        let head = 54.0 + tab_rows as f32 * 42.0 + 8.0 + 62.0 + 46.0;
        let ch = if stack { (cw * 0.62).clamp(44.0, 58.0) } else { ((a.height() - head - 72.0) / rows as f32).clamp(44.0, 64.0) };
        let r = Rect::from_min_size(pos2(rx, y), vec2(rw, head + rows as f32 * ch + 14.0));
        p.rect_filled(r, 14.0, panel());
        let t = p.text(r.min + vec2(18.0, 16.0), Align2::LEFT_TOP, "Cinq mille niveaux", serif(20.0), CREAM);
        let s = num(self.p.star_count(m) as i64);
        let sr = p.text(pos2(r.right() - 18.0, r.top() + 19.0), Align2::RIGHT_TOP, s, bold(15.0), CREAM);
        self.deck.icon(&p, pos2(sr.left() - 13.0, sr.center().y), 16.0, Icon::Star, GOLD);
        let v = m.variant_name(pool::chapter(m, c).0);
        if !v.is_empty() {
            text_in(&p, pos2(t.right() + 12.0, t.bottom() - 3.0), Align2::LEFT_BOTTOM, v, txt(14.0), dim(), sr.left() - t.right() - 46.0);
        }

        // Difficultés.
        let mut ry = r.top() + 54.0;
        let per_row = if slim { 3 } else { 5 };
        for (i, name) in DIFFS.iter().enumerate() {
            let n = if slim && i >= 3 { 2 } else { per_row };
            let w = (iw - 6.0 * (n - 1) as f32) / n as f32;
            let b = Rect::from_min_size(pos2(x + (i % per_row) as f32 * (w + 6.0), ry + (i / per_row) as f32 * 42.0), vec2(w, 36.0));
            if tier_button(ui, &mut self.deck, b, name, if i == c { Kind::On } else { Kind::Plain }, i).clicked() && i != c {
                self.p.chapter[m as usize] = i;
                self.page[m as usize] = None;
                self.touch();
                return ly;
            }
        }
        ry += tab_rows as f32 * 42.0 + 8.0;

        // Les vingt pages d'un coup d'œil : colorées à mesure qu'on avance.
        let done = self.p.done_in(m, c);
        p.text(pos2(x, ry), Align2::LEFT_TOP, format!("{} sur {} gagnés", num(done as i64), num(per as i64)), txt(13.5), dim());
        ry += 24.0;
        let sw = iw / pages as f32;
        for i in 0..pages {
            let z = Rect::from_min_size(pos2(x + i as f32 * sw, ry), vec2(sw, 26.0));
            let resp = zone(ui, z, &format!("Niveaux {} à {}", i * PAGE + 1, (i + 1) * PAGE));
            let bar = Rect::from_center_size(z.center(), vec2(sw - 4.0, if i == page || resp.hovered() { 14.0 } else { 8.0 }));
            let won = (0..PAGE).filter(|k| self.p.stars(m, c * per + i * PAGE + k) & 1 == 1).count();
            p.rect_filled(bar, 4.0, Color32::from_white_alpha(if i == page { 64 } else { 26 }));
            if won > 0 {
                let w = (bar.width() * won as f32 / PAGE as f32).max(3.0);
                p.rect_filled(Rect::from_min_size(bar.min, vec2(w, bar.height())), 4.0, tint);
            }
            if i == page {
                p.rect_stroke(bar, 4.0, Stroke::new(1.5, CREAM), StrokeKind::Outside);
            }
            if resp.on_hover_text(format!("Niveaux {} à {} : {won} gagnés", i * PAGE + 1, (i + 1) * PAGE)).clicked() {
                self.page[m as usize] = Some(i);
            }
        }
        ry += 38.0;

        // Page précédente, suivante, et retour au niveau en cours.
        let side = 40.0;
        for (i, on) in [(0usize, page > 0), (1, page + 1 < pages)] {
            let b = Rect::from_min_size(pos2(x + i as f32 * (side + 6.0), ry), vec2(side, 34.0));
            let hit = button_at(ui, b, "", Kind::Plain, on).on_hover_text(if i == 0 { "Page précédente" } else { "Page suivante" }).clicked();
            let (o, d) = (b.center(), if i == 0 { 4.0 } else { -4.0 });
            let line = Stroke::new(2.5, CREAM.gamma_multiply(if on { 1.0 } else { 0.35 }));
            p.line(vec![o + vec2(d * 0.7, -7.0), o - vec2(d, 0.0), o + vec2(d * 0.7, 7.0)], line);
            if hit && on {
                self.page[m as usize] = Some(if i == 0 { page - 1 } else { page + 1 });
            }
        }
        let label = format!("{} à {}", num((page * PAGE + 1) as i64), num(((page + 1) * PAGE) as i64));
        let gw = 132.0;
        text_in(&p, pos2(x + 2.0 * side + 20.0, ry + 17.0), Align2::LEFT_CENTER, &label, bold(15.0), CREAM, iw - 2.0 * side - 30.0 - gw);
        let b = Rect::from_min_size(pos2(x + iw - gw, ry), vec2(gw, 34.0));
        if tier_button(ui, &mut self.deck, b, &format!("Jouer le {}", num((next % per + 1) as i64)), Kind::Primary, c).clicked() {
            self.start_level(m, next);
            return ly;
        }
        ry += 46.0;

        for k in 0..PAGE {
            let lvl = c * per + page * PAGE + k;
            let cell = Rect::from_min_size(pos2(x + (k % cols) as f32 * cw, ry + (k / cols) as f32 * ch), vec2(cw, ch)).shrink(3.0);
            if !ui.is_rect_visible(cell) {
                continue;
            }
            let shown = num((lvl % per + 1) as i64);
            let bits = self.p.stars(m, lvl);
            let cur = lvl == next;
            let col = if cur { INK } else { CREAM };
            if lvl <= open || bits > 0 {
                let resp = zone(ui, cell, &format!("Niveau {shown}"));
                let hot = resp.hovered();
                let fill = match (cur, hot) {
                    (true, true) => tint.lerp_to_gamma(Color32::WHITE, 0.25),
                    (true, false) => tint,
                    (_, true) => tint.gamma_multiply(0.42),
                    _ if bits > 0 => tint.gamma_multiply(0.24),
                    _ => Color32::from_white_alpha(18),
                };
                p.rect_filled(cell, 8.0, fill);
                p.text(pos2(cell.center().x, cell.center().y + 2.0), Align2::CENTER_BOTTOM, &shown, bold(16.0), col);
                let off = if cur { Color32::from_black_alpha(60) } else { Color32::from_white_alpha(44) };
                stars(&mut self.deck, &p, pos2(cell.center().x, cell.bottom() - 10.0), 10.0, bits, if cur { INK } else { tint }, off);
                if self.p.saves.contains_key(&slot(m, &Source::Career { level: lvl })) {
                    p.rect_stroke(cell, 8.0, Stroke::new(1.5, if cur { CREAM } else { tint }), StrokeKind::Outside);
                }
                let clicked = resp.clicked();
                resp.on_hover_ui(|ui| {
                    let (mv, tm) = pool::career_par(m, lvl);
                    ui.label(RichText::new(format!("Niveau {shown}")).font(bold(15.0)));
                    ui.label(format!("1re étoile : gagner\n2e étoile : {mv} coups au plus\n3e étoile : moins de {}", clock(tm)));
                });
                if clicked {
                    self.start_level(m, lvl);
                    return ly;
                }
            } else {
                p.rect_filled(cell, 8.0, Color32::from_black_alpha(40));
                p.text(cell.center(), Align2::CENTER_CENTER, &shown, txt(14.0), CREAM.gamma_multiply(0.42));
            }
        }
        left_end.max(r.bottom())
    }

    fn daily_page(&mut self, ui: &Ui, a: Rect) -> f32 {
        let p = ui.painter().clone();
        let (cy, cm) = self.cal;
        let first = NaiveDate::from_ymd_opt(cy, cm, 1).unwrap();
        let next_first = if cm == 12 { NaiveDate::from_ymd_opt(cy + 1, 1, 1) } else { NaiveDate::from_ymd_opt(cy, cm + 1, 1) }.unwrap();
        let days = (next_first - first).num_days() as u32;
        let stack = a.width() < 700.0;
        let lw = if stack { a.width() } else { (a.width() * 0.46).clamp(330.0, 520.0) };
        let lead = first.weekday().num_days_from_monday() as usize;
        let weeks = (lead + days as usize).div_ceil(7);
        let h = if stack { 430.0 } else { a.height().clamp(424.0, 560.0) };
        let r = Rect::from_min_size(a.min, vec2(lw, h));
        p.rect_filled(r, 14.0, panel());
        p.text(pos2(r.center().x, r.top() + 30.0), Align2::CENTER_CENTER, cap(&format!("{} {cy}", MONTHS[cm as usize - 1])), serif(21.0), CREAM);
        let prev = Rect::from_center_size(pos2(r.left() + 34.0, r.top() + 30.0), vec2(38.0, 36.0));
        if button_at(ui, prev, "", Kind::Quiet, true).on_hover_text("Mois précédent").clicked() {
            self.cal = if cm == 1 { (cy - 1, 12) } else { (cy, cm - 1) };
        }
        self.deck.icon(&p, prev.center(), 20.0, Icon::Back, CREAM);
        let nx = Rect::from_center_size(pos2(r.right() - 34.0, r.top() + 30.0), vec2(38.0, 36.0));
        let can = next_first <= self.today;
        if button_at(ui, nx, " ", Kind::Quiet, can).on_hover_text("Mois suivant").clicked() {
            self.cal = if cm == 12 { (cy + 1, 1) } else { (cy, cm + 1) };
        }
        let c = nx.center();
        let col = CREAM.gamma_multiply(if can { 1.0 } else { 0.3 });
        p.line(vec![c + vec2(-3.0, -6.0), c + vec2(3.0, 0.0), c + vec2(-3.0, 6.0)], Stroke::new(2.2, col));
        // Badge du mois.
        let got = self.p.month_coins(cy, cm);
        let goals = BADGES;
        let foot = 84.0;
        let gx = r.left() + 16.0;
        let cw = (r.width() - 32.0) / 7.0;
        let gy = r.top() + 78.0;
        let ch = ((r.bottom() - foot - gy) / weeks as f32).min(64.0);
        for (i, d) in ["L", "M", "M", "J", "V", "S", "D"].iter().enumerate() {
            p.text(pos2(gx + (i as f32 + 0.5) * cw, r.top() + 64.0), Align2::CENTER_CENTER, *d, bold(12.5), dim());
        }
        for d in 1..=days {
            let i = lead + d as usize - 1;
            let date = first.with_day(d).unwrap();
            let cell = Rect::from_min_size(pos2(gx + (i % 7) as f32 * cw, gy + (i / 7) as f32 * ch), vec2(cw, ch)).shrink(2.0);
            if date > self.today {
                p.text(cell.center(), Align2::CENTER_CENTER, d.to_string(), txt(14.0), CREAM.gamma_multiply(0.35));
                continue;
            }
            let resp = zone(ui, cell, &format!("{d} {}", MONTHS[cm as usize - 1]));
            let sel = date == self.day;
            let n = self.p.daily_count(&iso(date));
            let fill = if sel { GOLD } else { Color32::from_white_alpha(if resp.hovered() { 48 } else if n > 0 { 28 } else { 12 }) };
            p.rect_filled(cell, 8.0, fill);
            if date == self.today && !sel {
                p.rect_stroke(cell, 8.0, Stroke::new(1.5, GOLD), StrokeKind::Inside);
            }
            let fg = if sel { INK } else { CREAM };
            p.text(cell.center() - vec2(0.0, 5.0), Align2::CENTER_CENTER, d.to_string(), bold(14.5), fg);
            // Cinq points : un par défi.
            for k in 0..5 {
                let on = self.p.daily_done(&iso(date), MODES[k]);
                let q = pos2(cell.center().x + (k as f32 - 2.0) * 6.6, cell.bottom() - 8.0);
                p.circle_filled(q, 2.3, if on { if sel { INK } else { GOLD } } else { fg.gamma_multiply(0.25) });
            }
            if resp.clicked() {
                self.day = date;
            }
        }
        let by = r.bottom() - 34.0;
        let track = Rect::from_min_max(pos2(gx + 4.0, by), pos2(r.right() - 20.0, by + 7.0));
        let max = goals[3].0 as f32;
        bar(&p, track, got as f32 / max);
        p.text(pos2(track.left(), by - 9.0), Align2::LEFT_BOTTOM, format!("{} pièces sur {}", num(got as i64), num(goals[3].0 as i64)), bold(13.5), CREAM);
        for (i, (g, n)) in goals.into_iter().enumerate() {
            let x = track.left() + track.width() * g as f32 / max;
            let on = got >= g;
            let c = pos2(x, track.center().y);
            if on {
                self.deck.medal(&p, c, 17.0, i);
            } else {
                p.circle_filled(c, 6.5, hex(0x5d6a66));
                p.circle_stroke(c, 6.5, Stroke::new(1.5, tier(i)));
            }
            let al = if g as f32 == max { Align2::RIGHT_TOP } else { Align2::CENTER_TOP };
            let x = if g as f32 == max { x + 6.0 } else { x.max(track.left() + 20.0) };
            p.text(pos2(x, by + 13.0), al, n, if on { bold(12.0) } else { txt(12.0) }, if on { tier(i) } else { dim() });
        }

        // Les cinq défis de la date choisie.
        let rx = if stack { a.left() } else { r.right() + 16.0 };
        let top = if stack { r.bottom() + 16.0 } else { a.top() };
        let rw = a.right() - rx;
        let t = p.text(pos2(rx + 4.0, top + 2.0), Align2::LEFT_TOP, cap(&date_fr(self.day)), serif(24.0), CREAM);
        let ds = self.p.daily_streak(self.today);
        if ds > 0 && a.right() - t.right() > 150.0 {
            let s = p.text(pos2(a.right() - 4.0, t.center().y), Align2::RIGHT_CENTER, plural(ds, "jour d'affilée", "jours d'affilée"), bold(14.0), CREAM);
            self.deck.icon(&p, pos2(s.left() - 14.0, s.center().y), 18.0, Icon::Flame, GOLD);
        }
        let rh = if stack { 72.0 } else { ((h - 46.0 - 4.0 * 9.0) / 5.0).max(62.0) };
        let day = self.day;
        for (i, m) in MODES.into_iter().enumerate() {
            let row = Rect::from_min_size(pos2(rx, top + 46.0 + i as f32 * (rh + 9.0)), vec2(rw, rh));
            let done = self.p.daily_done(&iso(day), m);
            let (spec, diff, goal) = daily(day, m);
            p.rect_filled(row, 12.0, panel());
            let cwid = (rh - 18.0) / 1.4;
            let ic = Rect::from_min_size(row.min + vec2(14.0, 9.0), vec2(cwid, rh - 18.0));
            shadow(&p, ic, 0.0);
            let (s, k) = [(0, 13), (0, 1), (1, 12), (3, 13), (2, 11)][i];
            self.deck.face(&p, ic, s, k);
            let bw = if rw < 420.0 { 82.0 } else { 100.0 };
            let x = ic.right() + 14.0;
            let tw = row.right() - bw - 26.0 - x;
            let v = m.variant_name(spec.variant);
            let v = if v.is_empty() { String::new() } else { format!(" · {v}") };
            let sub = format!("{}{v} · {} pièces", DIFFS[diff], COINS[diff]);
            let nr = p.text(pos2(x, row.center().y - 2.0), Align2::LEFT_BOTTOM, m.name(), bold(16.0), CREAM);
            self.deck.medal(&p, pos2(nr.right() + 18.0, nr.center().y), 16.0, diff);
            text_in(&p, pos2(nr.right() + 30.0, nr.bottom() - 1.0), Align2::LEFT_BOTTOM, &sub, txt(13.0), dim(), tw - nr.width() - 30.0);
            text_in(&p, pos2(x, row.center().y + 2.0), Align2::LEFT_TOP, &goal_text(m, goal), txt(14.0), CREAM, tw);
            let b = Rect::from_center_size(pos2(row.right() - 14.0 - bw / 2.0, row.center().y), vec2(bw, 38.0));
            let key = slot(m, &Source::Daily { date: iso(day), diff });
            let label = if done { "Rejouer" } else if self.p.saves.contains_key(&key) { "Reprendre" } else { "Jouer" };
            if done {
                let c = ic.right_bottom() - vec2(4.0, 4.0);
                p.circle_filled(c, 11.0, GOLD);
                self.deck.icon(&p, c, 13.0, Icon::Check, INK);
            }
            if button_at(ui, b.translate(vec2(0.0, 0.0)), label, if done { Kind::Plain } else { Kind::Primary }, true).clicked() {
                self.start_daily(day, m);
                break;
            }
        }
        let list = 46.0 + 5.0 * (rh + 9.0) - 9.0;
        if stack { top + list } else { a.top() + h.max(list) }
    }

    fn career_page(&mut self, ui: &Ui, a: Rect) -> f32 {
        let p = ui.painter().clone();
        let (lv, have, need) = self.p.level();
        let r = Rect::from_min_size(a.min, vec2(a.width(), 116.0));
        p.rect_filled(r, 14.0, panel());
        let c = pos2(r.left() + 66.0, r.center().y);
        p.circle_filled(c, 40.0, GOLD);
        p.circle_stroke(c, 45.0, Stroke::new(1.5, GOLD.gamma_multiply(0.6)));
        text_in(&p, c, Align2::CENTER_CENTER, &lv.to_string(), bold(36.0), INK, 58.0);
        let x = r.left() + 132.0;
        let slim = a.width() < 640.0;
        let tr = p.text(pos2(x, r.top() + 18.0), Align2::LEFT_TOP, title(lv), serif(if slim { 19.0 } else { 25.0 }), CREAM);
        let xp = format!("{} {}", num(self.p.xp as i64), if slim { "points" } else { "points d'expérience" });
        text_in(&p, pos2(r.right() - 24.0, r.top() + 26.0), Align2::RIGHT_TOP, &xp, txt(14.0), dim(), r.right() - 34.0 - tr.right());
        bar_with(&p, Rect::from_min_max(pos2(x, r.top() + 60.0), pos2(r.right() - 24.0, r.top() + 69.0)), have, need);
        let unlock = BACKS.iter().map(|b| (b.level, format!("le dos « {} »", b.name))).chain(TABLES.iter().map(|t| (t.level, format!("la table « {} »", t.name)))).filter(|u| u.0 > lv).min_by_key(|u| u.0);
        let mut s = format!("Encore {} points pour le niveau {}.", num((need - have) as i64), lv + 1);
        if let Some((l, n)) = unlock
            && !slim
        {
            s += &format!(" Au niveau {l}, tu débloques {n}.");
        }
        text_in(&p, pos2(x, r.top() + 80.0), Align2::LEFT_TOP, &s, txt(14.0), CREAM, r.right() - 24.0 - x);
        let mut y = r.bottom() + 14.0;

        // Un résumé par jeu, qui mène au prochain niveau.
        let gap = 10.0;
        let per = if a.width() < 480.0 { 2 } else if slim { 3 } else { 5 };
        let tw = (a.width() - (per - 1) as f32 * gap) / per as f32;
        for (i, m) in MODES.into_iter().enumerate() {
            let min = pos2(a.left() + (i % per) as f32 * (tw + gap), y + (i / per) as f32 * 156.0);
            let t = Rect::from_min_size(min, vec2(tw, 146.0));
            p.rect_filled(t, 12.0, panel());
            text_in(&p, t.min + vec2(14.0, 11.0), Align2::LEFT_TOP, m.name(), serif(18.0), CREAM, tw - 28.0);
            let l = level_of(self.p.xp_mode[i]).0;
            text_in(&p, t.min + vec2(14.0, 36.0), Align2::LEFT_TOP, &format!("{l} · {}", title(l)), bold(13.5), GOLD, tw - 28.0);
            let n = self.p.levels_done(m);
            text_in(&p, t.min + vec2(14.0, 57.0), Align2::LEFT_TOP, &format!("{} / {} niveaux", num(n as i64), num(pool::LEVELS as i64)), txt(13.5), dim(), tw - 28.0);
            bar(&p, Rect::from_min_size(t.min + vec2(14.0, 80.0), vec2(tw - 28.0, 5.0)), n as f32 / pool::LEVELS as f32);
            let next = self.p.next_level(m);
            let b = Rect::from_min_size(t.min + vec2(12.0, 98.0), vec2(tw - 24.0, 36.0));
            let c = next / pool::PER_CHAPTER;
            if tier_button(ui, &mut self.deck, b, &format!("{} {}", DIFFS[c], num((next % pool::PER_CHAPTER + 1) as i64)), Kind::Plain, c).clicked() {
                self.start_level(m, next);
                return y;
            }
        }
        y += 5usize.div_ceil(per) as f32 * 156.0 + 6.0;

        let list = awards(&self.p);
        let got = list.iter().filter(|w| w.cur >= w.goal).count();
        let t = p.text(pos2(a.left() + 4.0, y), Align2::LEFT_TOP, "Succès", serif(22.0), CREAM);
        p.text(pos2(t.right() + 10.0, t.bottom() - 3.0), Align2::LEFT_BOTTOM, format!("{got} sur {}", list.len()), txt(14.0), dim());
        y += 40.0;
        let cols = if a.width() > 820.0 { 3 } else if a.width() > 560.0 { 2 } else { 1 };
        let w = (a.width() - gap * (cols - 1) as f32) / cols as f32;
        for (i, aw) in list.iter().enumerate() {
            let c = Rect::from_min_size(pos2(a.left() + (i % cols) as f32 * (w + gap), y + (i / cols) as f32 * 72.0), vec2(w, 62.0));
            let ok = aw.cur >= aw.goal;
            p.rect_filled(c, 10.0, if ok { Color32::from_white_alpha(30) } else { panel() });
            let ic = pos2(c.left() + 29.0, c.center().y);
            p.circle_filled(ic, 17.0, if ok { GOLD } else { Color32::from_white_alpha(22) });
            self.deck.icon(&p, ic, 18.0, if ok { Icon::Star } else { Icon::Lock }, if ok { INK } else { CREAM.gamma_multiply(0.55) });
            let tx = c.left() + 56.0;
            text_in(&p, pos2(tx, c.center().y), Align2::LEFT_BOTTOM, aw.name, bold(14.5), CREAM, w - 130.0);
            text_in(&p, pos2(tx, c.center().y + 2.0), Align2::LEFT_TOP, aw.desc, txt(13.0), dim(), w - 66.0);
            if !ok {
                p.text(pos2(c.right() - 12.0, c.center().y - 1.0), Align2::RIGHT_BOTTOM, format!("{} / {}", num(aw.cur as i64), num(aw.goal as i64)), txt(12.5), dim());
            }
        }
        y + list.len().div_ceil(cols) as f32 * 72.0 - 10.0
    }

    fn stats_page(&mut self, ui: &Ui, a: Rect) -> f32 {
        let p = ui.painter().clone();
        let (played, won) = (self.p.played(), self.p.won());
        let time: f64 = self.p.modes.iter().map(|m| m.total_time).sum();
        let hours = if time >= 3600.0 { format!("{} h {:02}", time as u64 / 3600, time as u64 / 60 % 60) } else { format!("{} min", time as u64 / 60) };
        let r = Rect::from_min_size(a.min, vec2(a.width(), 92.0));
        p.rect_filled(r, 14.0, panel());
        let rate = |w: u32, n: u32| if n > 0 { format!("{} %", w * 100 / n) } else { "–".into() };
        let head = [(num(played as i64), "parties jouées"), (num(won as i64), "gagnées"), (rate(won, played), "de victoires"), (hours, "de jeu")];
        for (i, (v, n)) in head.iter().enumerate() {
            let x = r.left() + (i as f32 + 0.5) * r.width() / 4.0;
            let q = r.width() / 4.0 - 8.0;
            text_in(&p, pos2(x, r.top() + 12.0), Align2::CENTER_TOP, v, bold(if a.width() < 480.0 { 24.0 } else { 34.0 }), CREAM, q);
            text_in(&p, pos2(x, r.top() + 58.0), Align2::CENTER_TOP, n, txt(14.0), dim(), q);
        }
        // Tableau : une colonne par jeu.
        let y = r.bottom() + 14.0;
        let names = ["Parties jouées", "Parties gagnées", "Taux de victoire", "Série en cours", "Meilleure série", "Meilleur temps", "Moins de coups", "Meilleur score", "Temps de jeu"];
        let rh = 34.0;
        let r = Rect::from_min_size(pos2(a.left(), y), vec2(a.width(), 48.0 + names.len() as f32 * rh + 8.0));
        p.rect_filled(r, 14.0, panel());
        let slim = a.width() < 700.0;
        let nw = if slim { 96.0 } else { (a.width() * 0.22).max(150.0) };
        let cw = (a.width() - nw - 16.0) / 5.0;
        for (i, n) in names.iter().enumerate() {
            let ry = r.top() + 48.0 + i as f32 * rh;
            p.hline(r.left() + 16.0..=r.right() - 16.0, ry, Stroke::new(1.0, line()));
            let q = if slim { nw - 14.0 } else { nw };
            text_in(&p, pos2(r.left() + if slim { 12.0 } else { 20.0 }, ry + rh / 2.0), Align2::LEFT_CENTER, n, txt(14.0), dim(), q);
        }
        let opt = |v: Option<u32>, f: fn(u32) -> String| v.map_or("–".to_string(), f);
        for (i, m) in MODES.into_iter().enumerate() {
            let s = &self.p.modes[i];
            let x = r.left() + nw + (i as f32 + 0.5) * cw;
            text_in(&p, pos2(x, r.top() + 25.0), Align2::CENTER_CENTER, m.name(), serif(if slim { 12.5 } else { 17.0 }), CREAM, cw - 4.0);
            let t = s.total_time as u64;
            let vals = [
                num(s.played as i64),
                num(s.won as i64),
                rate(s.won, s.played),
                num(s.streak as i64),
                num(s.best_streak as i64),
                opt(s.best_time, clock),
                opt(s.fewest_moves, |v| num(v as i64)),
                if s.best_score > 0 { num(s.best_score as i64) } else { "–".into() },
                if t >= 3600 { format!("{} h {:02}", t / 3600, t / 60 % 60) } else { format!("{} min", t / 60) },
            ];
            for (k, v) in vals.iter().enumerate() {
                text_in(&p, pos2(x, r.top() + 48.0 + (k as f32 + 0.5) * rh), Align2::CENTER_CENTER, v, bold(15.0), CREAM, cw - 5.0);
            }
        }
        // Réussite par difficulté.
        let y = r.bottom() + 14.0;
        let down = if slim { 40.0 } else { 0.0 };
        let r = Rect::from_min_size(pos2(a.left(), y), vec2(a.width(), 64.0 + down + 6.0 * 32.0));
        p.rect_filled(r, 14.0, panel());
        let t = p.text(r.min + vec2(20.0, 16.0), Align2::LEFT_TOP, "Par difficulté", serif(18.0), CREAM);
        let from = if slim { r.left() - 4.0 } else { t.right() };
        let bw = ((r.right() - 16.0 - from - 20.0) / 5.0 - 6.0).min(100.0);
        for (i, m) in MODES.into_iter().enumerate() {
            let b = Rect::from_min_size(pos2(r.right() - 16.0 - (5 - i) as f32 * (bw + 6.0) + 6.0, r.top() + 13.0 + down), vec2(bw, 32.0));
            if button_at(ui, b, m.name(), if i == self.stat_mode { Kind::On } else { Kind::Plain }, true).clicked() {
                self.stat_mode = i;
            }
        }
        for (i, (n, w)) in self.p.modes[self.stat_mode].by_diff.iter().enumerate() {
            let ry = r.top() + 72.0 + down + i as f32 * 30.0;
            self.deck.medal(&p, pos2(r.left() + 28.0, ry), 17.0, i);
            p.text(pos2(r.left() + 43.0, ry), Align2::LEFT_CENTER, DIFFS.get(i).copied().unwrap_or("Au hasard"), txt(14.0), CREAM);
            let b = Rect::from_min_max(pos2(r.left() + 118.0, ry - 5.0), pos2(r.right() - if slim { 148.0 } else { 190.0 }, ry + 5.0));
            bar_in(&p, b, if *n > 0 { *w as f32 / *n as f32 } else { 0.0 }, tier(i));
            let s = if *n > 0 { format!("{} sur {}", num(*w as i64), plural(*n, "partie", "parties")) } else { "pas encore jouée".into() };
            p.text(pos2(r.right() - 20.0, ry), Align2::RIGHT_CENTER, s, txt(13.5), dim());
        }
        // Dernières parties.
        let y = r.bottom() + 14.0;
        let last: Vec<Past> = self.p.log.iter().rev().take(10).cloned().collect();
        let r = Rect::from_min_size(pos2(a.left(), y), vec2(a.width(), 60.0 + last.len().max(1) as f32 * 34.0));
        p.rect_filled(r, 14.0, panel());
        p.text(r.min + vec2(20.0, 16.0), Align2::LEFT_TOP, "Dernières parties", serif(18.0), CREAM);
        if last.is_empty() {
            text_in(&p, pos2(r.left() + 20.0, r.top() + 66.0), Align2::LEFT_CENTER, "Tes parties terminées apparaîtront ici.", txt(14.0), dim(), r.width() - 40.0);
        }
        for (i, g) in last.iter().enumerate() {
            let ry = r.top() + 68.0 + i as f32 * 34.0;
            p.hline(r.left() + 16.0..=r.right() - 16.0, ry - 17.0, Stroke::new(1.0, line()));
            let x = r.left() + 20.0;
            let ic = pos2(x + 8.0, ry);
            if g.won {
                p.circle_filled(ic, 9.0, GOLD);
                self.deck.icon(&p, ic, 11.0, Icon::Check, INK);
            } else {
                p.circle_stroke(ic, 8.0, Stroke::new(1.5, dim()));
            }
            p.text(pos2(x + 28.0, ry), Align2::LEFT_CENTER, g.mode.name(), bold(14.0), CREAM);
            let end = format!("{}  ·  {}", plural(g.moves, "coup", "coups"), clock(g.secs));
            let e = p.text(pos2(r.right() - 20.0, ry), Align2::RIGHT_CENTER, end, txt(13.5), dim());
            let diff = DIFFS.iter().position(|d| g.what.contains(d)).unwrap_or(DIFFS.len());
            self.deck.medal(&p, pos2(x + 107.0, ry), 14.0, diff);
            text_in(&p, pos2(x + 119.0, ry), Align2::LEFT_CENTER, &g.what, txt(13.5), dim(), e.left() - x - 131.0);
        }
        r.bottom()
    }

    fn settings_page(&mut self, ui: &mut Ui, a: Rect) -> f32 {
        let p = ui.painter().clone();
        let lv = self.p.level().0;
        let before = serde_json::to_string(&self.p.settings).unwrap_or_default();
        let mut y = a.top();
        // Dos de cartes.
        let gap = 12.0;
        let per = if a.width() < 640.0 { 4 } else { 8 };
        let cw = ((a.width() - 36.0 - (per - 1) as f32 * gap) / per as f32).min(92.0);
        let step = cw * 1.4 + 36.0;
        let r = Rect::from_min_size(pos2(a.left(), y), vec2(a.width(), 54.0 + step * (8 / per) as f32));
        p.rect_filled(r, 14.0, panel());
        p.text(r.min + vec2(18.0, 14.0), Align2::LEFT_TOP, "Dos des cartes", serif(18.0), CREAM);
        for (i, b) in BACKS.iter().enumerate() {
            let c = Rect::from_min_size(pos2(r.left() + 18.0 + (i % per) as f32 * (cw + gap), r.top() + 50.0 + (i / per) as f32 * step), vec2(cw, (cw * 1.4).round()));
            shadow(&p, c, 0.0);
            self.deck.back(&p, c, i as u8);
            if self.choice(ui, c, b.name, b.level, lv, self.p.settings.back == i as u8) {
                self.p.settings.back = i as u8;
            }
        }
        y = r.bottom() + 14.0;
        // Tables.
        let per = if a.width() < 640.0 { 4 } else { 7 };
        let tw = (a.width() - 36.0 - (per - 1) as f32 * gap) / per as f32;
        let r = Rect::from_min_size(pos2(a.left(), y), vec2(a.width(), 54.0 + 98.0 * TABLES.len().div_ceil(per) as f32));
        p.rect_filled(r, 14.0, panel());
        p.text(r.min + vec2(18.0, 14.0), Align2::LEFT_TOP, "Couleur de la table", serif(18.0), CREAM);
        for (i, t) in TABLES.iter().enumerate() {
            let c = Rect::from_min_size(pos2(r.left() + 18.0 + (i % per) as f32 * (tw + gap), r.top() + 50.0 + (i / per) as f32 * 98.0), vec2(tw, 62.0));
            p.rect_filled(c, 8.0, hex(t.edge));
            p.rect_filled(c.shrink(7.0), 6.0, hex(t.mid));
            if self.choice(ui, c, t.name, t.level, lv, self.p.settings.table == i as u8) {
                self.p.settings.table = i as u8;
            }
        }
        y = r.bottom() + 14.0;
        // Options.
        let s = &mut self.p.settings;
        let rows: [(&str, &str, &mut bool); 5] = [
            ("Sons", "Bruits de cartes et victoire", &mut s.sound),
            ("Animations", "Déplacements, distribution et cascade finale", &mut s.animations),
            ("Afficher le temps", "Le chronomètre compte toujours pour les étoiles et les records", &mut s.show_time),
            ("Cartes simplifiées", "Un seul grand symbole au centre", &mut s.simple),
            ("Quatre couleurs", "Trèfles verts et carreaux bleus, plus faciles à distinguer", &mut s.four),
        ];
        let r = Rect::from_min_size(pos2(a.left(), y), vec2(a.width(), 16.0 + 6.0 * 50.0));
        p.rect_filled(r, 14.0, panel());
        for (i, (n, d, v)) in rows.into_iter().enumerate() {
            let row = Rect::from_min_size(pos2(r.left(), r.top() + 8.0 + i as f32 * 50.0), vec2(r.width(), 50.0));
            let resp = zone(ui, row.shrink2(vec2(8.0, 2.0)), n);
            if resp.hovered() {
                p.rect_filled(row.shrink2(vec2(8.0, 2.0)), 8.0, Color32::from_white_alpha(12));
            }
            p.text(pos2(row.left() + 20.0, row.center().y), Align2::LEFT_CENTER, n, bold(15.0), CREAM);
            if row.width() > 640.0 {
                text_in(&p, pos2(row.left() + 210.0, row.center().y), Align2::LEFT_CENTER, d, txt(13.5), dim(), row.width() - 310.0);
            }
            if resp.clicked() {
                *v = !*v;
            }
            let k = Rect::from_center_size(pos2(row.right() - 44.0, row.center().y), vec2(44.0, 24.0));
            p.rect_filled(k, 12.0, if *v { GOLD } else { Color32::from_white_alpha(44) });
            let kx = if *v { k.right() - 12.0 } else { k.left() + 12.0 };
            p.circle_filled(pos2(kx, k.center().y), 9.0, if *v { INK } else { CREAM });
        }
        let ry = r.top() + 8.0 + 5.5 * 50.0;
        p.text(pos2(r.left() + 20.0, ry), Align2::LEFT_CENTER, "Volume", bold(15.0), CREAM);
        let tr = if r.width() > 640.0 {
            Rect::from_center_size(pos2(r.left() + 330.0, ry), vec2(240.0, 8.0))
        } else {
            Rect::from_min_max(pos2(r.left() + 110.0, ry - 4.0), pos2(r.right() - 30.0, ry + 4.0))
        };
        let resp = ui.interact(tr.expand2(vec2(10.0, 12.0)), ui.scope_id().with("volume"), Sense::click_and_drag());
        if let Some(q) = resp.interact_pointer_pos() {
            self.p.settings.volume = ((q.x - tr.left()) / tr.width()).clamp(0.05, 1.0);
        }
        let v = self.p.settings.volume;
        bar(&p, tr, v);
        p.circle_filled(pos2(tr.left() + tr.width() * v, ry), 9.0, CREAM);
        if resp.drag_stopped() || resp.clicked() {
            self.sound.play(crate::sound::Snd::Good, v);
        }
        if serde_json::to_string(&self.p.settings).unwrap_or_default() != before {
            self.touch();
        }
        r.bottom()
    }

    /// Case d'un choix décoratif, verrouillée tant que le niveau manque.
    fn choice(&mut self, ui: &Ui, c: Rect, name: &str, need: u32, lv: u32, on: bool) -> bool {
        let p = ui.painter();
        let open = lv >= need;
        if !open {
            p.rect_filled(c, 7.0, Color32::from_black_alpha(150));
            self.deck.icon(p, c.center(), 22.0, Icon::Lock, CREAM);
        }
        if on {
            p.rect_stroke(c.expand(2.0), 8.0, Stroke::new(3.0, GOLD), StrokeKind::Outside);
        }
        let label = if open { name.to_string() } else { format!("Niveau {need}") };
        text_in(p, pos2(c.center().x, c.bottom() + 8.0), Align2::CENTER_TOP, &label, txt(13.0), if on { GOLD } else { dim() }, c.width() + 8.0);
        open && zone(ui, c, name).clicked()
    }
}

fn bar_with(p: &Painter, r: Rect, have: u64, need: u64) {
    bar(p, r, have as f32 / need as f32);
}

/// Petite scène de cartes qui montre la disposition du jeu.
fn mini(d: &mut crate::ui::Deck, p: &Painter, a: Rect, m: Mode) {
    let mut put = |x: f32, y: f32, w: f32, c: Option<(u8, u8)>| {
        let r = Rect::from_min_size(pos2(x.round(), y.round()), vec2(w, (w * 1.4).round()));
        shadow(p, r, 0.0);
        match c {
            Some((s, k)) => d.card(p, r, Card::new(s, k, 0).face_up(), 1.0),
            None => d.card(p, r, Card::new(0, 1, 0), 0.0),
        }
    };
    let c = a.center();
    // Largeur de carte pour une scène de `w` × `h` largeurs de carte.
    let fit = |w: f32, h: f32| (a.width() / w).min(a.height() / h).floor();
    match m {
        Mode::Klondike => {
            let w = fit(3.4, 2.5);
            let (x, y) = (c.x - w * 1.65, c.y - w * 1.2);
            for (i, up) in [(0, 13), (1, 12), (2, 11)].into_iter().enumerate() {
                let cx = x + i as f32 * w * 1.15;
                for k in 0..i {
                    put(cx, y + k as f32 * w * 0.16, w, None);
                }
                put(cx, y + i as f32 * w * 0.16, w, Some(up));
                if i == 1 {
                    put(cx, y + w * 0.5, w, Some((2, 11)));
                    put(cx, y + w * 0.84, w, Some((3, 10)));
                }
            }
        }
        Mode::Spider => {
            let w = fit(2.6, 3.05);
            let (x, y) = (c.x - w * 1.1, c.y - w * 1.5);
            for k in 0..5 {
                put(x, y + k as f32 * w * 0.34, w, Some((0, 13 - k)));
            }
            for k in 0..3 {
                put(x + w * 1.2, y + k as f32 * w * 0.16, w, None);
            }
            for k in 0..3 {
                put(x + w * 1.2, y + (0.48 + k as f32 * 0.34) * w, w, Some((0, 8 - k)));
            }
        }
        Mode::FreeCell => {
            let w = fit(4.3, 3.35).min(a.width() / 4.3);
            let (x, y) = (c.x - w * 2.12, c.y - w * 1.6);
            for i in 0..4 {
                let cx = x + i as f32 * w * 1.08;
                let r = Rect::from_min_size(pos2(cx, y), vec2(w, w * 1.4));
                p.rect(r, w * 0.07, Color32::from_black_alpha(40), Stroke::new(1.0, Color32::from_white_alpha(60)), StrokeKind::Inside);
                for (k, f) in [[(1, 9), (0, 8), (3, 7)], [(2, 12), (1, 11), (0, 10)], [(3, 5), (2, 4), (1, 3)], [(0, 13), (3, 12), (2, 11)]][i].iter().enumerate() {
                    put(cx, y + w * (1.55 + k as f32 * 0.2), w, Some(*f));
                }
            }
            put(x + w * 1.08, y, w, Some((1, 1)));
        }
        Mode::Pyramid => {
            let w = fit(4.4, 3.5);
            let y = c.y - w * 1.7;
            let f = [(1, 13), (0, 6), (3, 7), (2, 9), (1, 4), (0, 12), (3, 1), (0, 10), (1, 3), (2, 8)];
            for (i, &card) in f.iter().enumerate() {
                let (r, k) = pyr_pos(i);
                put(c.x + (k as f32 - r as f32 / 2.0) * w * 1.08 - w / 2.0, y + r as f32 * w * 0.66, w, Some(card));
            }
        }
        Mode::TriPeaks => {
            let w = fit(4.5, 3.2);
            let y = c.y - w * 1.5;
            for i in 0..2 {
                put(c.x + (i as f32 * 2.0 - 1.5) * w * 1.08, y, w, None);
            }
            for i in 0..4 {
                put(c.x + (i as f32 - 2.0) * w * 1.08 + w * 0.04, y + w * 0.6, w, Some([(0, 5), (1, 6), (2, 7), (3, 8)][i]));
            }
            put(c.x - w / 2.0, y + w * 1.6, w, Some((1, 9)));
        }
    }
}
