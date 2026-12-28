//! Démarrage dans une page web : le jeu remplit la zone « jeu » de la page.
//! Sans WebGL, il se dessine lui-même (voir `soft`) dans une image ordinaire.
use crate::soft::{Soft, TILE};
use crate::{app::App, profile::Profile, sound::Player, ui};
use eframe::egui::{self, Event, Pos2, pos2, vec2};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::{Clamped, JsCast, JsValue, closure::Closure};
use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement, KeyboardEvent, PointerEvent, WheelEvent, Window};

pub fn main() {
    wasm_bindgen_futures::spawn_local(async {
        let win = web_sys::window().expect("pas de page");
        let doc = win.document().expect("pas de page");
        let mut res = Err(JsValue::from_str("sans 3D"));
        if has_webgl(&doc) && !win.location().search().is_ok_and(|s| s.contains("sans3d")) {
            res = eframe::WebRunner::new()
                .start(
                    canvas(&doc),
                    eframe::WebOptions::default(),
                    Box::new(|cc| {
                        ui::setup(&cc.egui_ctx);
                        Ok(Box::new(app()))
                    }),
                )
                .await;
        }
        if let Err(e) = res {
            web_sys::console::info_2(&"Affichage de secours :".into(), &e);
            // Zone neuve : l'ancienne peut rester liée à l'essai en 3D.
            let old = canvas(&doc);
            if let Ok(new) = old.clone_node() {
                let _ = old.replace_with_with_node_1(&new);
            }
            res = Runner::start(win, canvas(&doc));
        }
        if let Some(e) = doc.get_element_by_id("attente") {
            match res {
                Ok(()) => e.remove(),
                Err(_) => e.set_text_content(Some("Le jeu n'a pas pu démarrer dans ce navigateur.")),
            }
        }
    });
}

fn app() -> App {
    App::new(Profile::load(), true, Player::start())
}

fn canvas(doc: &Document) -> HtmlCanvasElement {
    doc.get_element_by_id("jeu").and_then(|c| c.dyn_into().ok()).expect("zone de jeu absente")
}

fn has_webgl(doc: &Document) -> bool {
    let Some(c) = doc.create_element("canvas").ok().and_then(|c| c.dyn_into::<HtmlCanvasElement>().ok()) else {
        return false;
    };
    ["webgl2", "webgl"].iter().any(|k| matches!(c.get_context(k), Ok(Some(_))))
}

/// Au-delà, le dessin sans carte graphique deviendrait lent.
const MAX_PIXELS: f32 = 2_600_000.0;

struct Runner {
    win: Window,
    canvas: HtmlCanvasElement,
    out: CanvasRenderingContext2d,
    ctx: egui::Context,
    app: App,
    soft: Soft,
    events: Vec<Event>,
    mods: egui::Modifiers,
    /// Doigt suivi ; les autres sont ignorés.
    finger: Option<i32>,
    size: (f32, f32, f32),
    /// Prochaine image à dessiner, en secondes.
    next: f64,
}

impl Runner {
    fn start(win: Window, canvas: HtmlCanvasElement) -> Result<(), JsValue> {
        let out = canvas.get_context("2d")?.ok_or("pas de dessin 2D")?.dyn_into::<CanvasRenderingContext2d>()?;
        let ctx = egui::Context::default();
        ui::setup(&ctx);
        let me = Rc::new(RefCell::new(Runner {
            win: win.clone(),
            canvas: canvas.clone(),
            out,
            ctx,
            app: app(),
            soft: Soft::default(),
            events: vec![],
            mods: Default::default(),
            finger: None,
            size: (0.0, 0.0, 0.0),
            next: 0.0,
        }));
        for kind in ["pointerdown", "pointermove", "pointerup", "pointercancel", "pointerleave"] {
            listen(&canvas, kind, &me, move |r, e: PointerEvent| r.pointer(kind, &e))?;
        }
        listen(&canvas, "wheel", &me, |r, e: WheelEvent| {
            e.prevent_default();
            let unit = match e.delta_mode() {
                WheelEvent::DOM_DELTA_LINE => egui::MouseWheelUnit::Line,
                WheelEvent::DOM_DELTA_PAGE => egui::MouseWheelUnit::Page,
                _ => egui::MouseWheelUnit::Point,
            };
            r.events.push(Event::MouseWheel {
                unit,
                delta: -vec2(e.delta_x() as f32, e.delta_y() as f32),
                modifiers: r.mods,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            });
        })?;
        listen(&win, "keydown", &me, |r, e: KeyboardEvent| r.key(&e, true))?;
        listen(&win, "keyup", &me, |r, e: KeyboardEvent| r.key(&e, false))?;

        // Une image par rafraîchissement de l'écran, seulement s'il y a du neuf.
        let tick: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::default();
        let again = tick.clone();
        *tick.borrow_mut() = Some(Closure::new(move || {
            let mut r = me.borrow_mut();
            r.frame();
            if let Some(t) = &*again.borrow() {
                let _ = r.win.request_animation_frame(t.as_ref().unchecked_ref());
            }
        }));
        win.request_animation_frame(tick.borrow().as_ref().unwrap().as_ref().unchecked_ref())?;
        Ok(())
    }

    fn pointer(&mut self, kind: &str, e: &PointerEvent) {
        let b = self.canvas.get_bounding_client_rect();
        let pos = pos2(e.client_x() as f32 - b.left() as f32, e.client_y() as f32 - b.top() as f32);
        let touch = e.pointer_type() == "touch";
        if touch && self.finger.is_some_and(|f| f != e.pointer_id()) {
            return;
        }
        let button = match e.button() {
            2 => egui::PointerButton::Secondary,
            1 => egui::PointerButton::Middle,
            _ => egui::PointerButton::Primary,
        };
        let press = |pressed| Event::PointerButton { pos, button, pressed, modifiers: self.mods };
        let mut add = vec![];
        match kind {
            "pointerdown" => {
                e.prevent_default();
                let _ = self.canvas.set_pointer_capture(e.pointer_id());
                add.extend([Event::PointerMoved(pos), press(true)]);
            }
            "pointermove" => add.push(Event::PointerMoved(pos)),
            "pointerup" => {
                add.push(press(false));
                if touch {
                    add.push(Event::PointerGone);
                }
            }
            _ => add.push(Event::PointerGone),
        }
        if touch {
            let phase = match kind {
                "pointerdown" => egui::TouchPhase::Start,
                "pointermove" => egui::TouchPhase::Move,
                "pointerup" => egui::TouchPhase::End,
                _ => egui::TouchPhase::Cancel,
            };
            self.finger = matches!(kind, "pointerdown" | "pointermove").then(|| e.pointer_id());
            self.events.push(Event::Touch {
                device_id: egui::TouchDeviceId(0),
                id: egui::TouchId(e.pointer_id() as u64),
                phase,
                pos,
                force: None,
            });
        }
        self.events.append(&mut add);
    }

    fn key(&mut self, e: &KeyboardEvent, pressed: bool) {
        self.mods = egui::Modifiers {
            alt: e.alt_key(),
            ctrl: e.ctrl_key(),
            shift: e.shift_key(),
            mac_cmd: e.meta_key(),
            command: e.ctrl_key() || e.meta_key(),
        };
        // F11 et les autres raccourcis du navigateur lui restent.
        let Some(key) = egui::Key::from_name(&e.key()).filter(|k| *k != egui::Key::F11) else { return };
        if matches!(key, egui::Key::Space | egui::Key::Tab) || (self.mods.command && key == egui::Key::Z) {
            e.prevent_default();
        }
        self.events.push(Event::Key { key, physical_key: None, pressed, repeat: e.repeat(), modifiers: self.mods });
    }

    fn frame(&mut self) {
        let now = self.win.performance().map_or(0.0, |p| p.now() / 1000.0);
        let (w, h) = (self.canvas.client_width() as f32, self.canvas.client_height() as f32);
        if w < 1.0 || h < 1.0 {
            return;
        }
        let ppp = (self.win.device_pixel_ratio() as f32).min(2.0).min((MAX_PIXELS / (w * h)).sqrt()).max(0.5);
        let resized = self.size != (w, h, ppp);
        if !resized && self.events.is_empty() && now < self.next {
            return;
        }
        let px = [(w * ppp).round() as usize, (h * ppp).round() as usize];
        if resized {
            self.size = (w, h, ppp);
            self.canvas.set_width(px[0] as u32);
            self.canvas.set_height(px[1] as u32);
            self.soft = std::mem::take(&mut self.soft).resized();
        }
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(now),
            max_texture_side: Some(4096),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
        let app = &mut self.app;
        let out = self.ctx.run_ui(input, |ui| app.frame(ui));
        let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(1.0, |v| v.repaint_delay.as_secs_f64());
        self.next = now + delay.min(3600.0);
        let cursor = match out.platform_output.cursor_icon {
            egui::CursorIcon::PointingHand => "pointer",
            egui::CursorIcon::Grab => "grab",
            egui::CursorIcon::Grabbing => "grabbing",
            egui::CursorIcon::Text => "text",
            _ => "default",
        };
        let _ = self.canvas.style().set_property("cursor", cursor);
        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let changed = self.soft.paint(px, out.pixels_per_point, &prims, out.textures_delta);
        self.show(changed);
    }

    /// Recopie les carreaux redessinés, en groupant ceux qui se suivent.
    fn show(&self, changed: Vec<(usize, usize)>) {
        let (w, h) = (self.soft.w, self.soft.h);
        let mut buf: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < changed.len() {
            let (tx, ty) = changed[i];
            let mut n = 1;
            while changed.get(i + n) == Some(&(tx + n, ty)) {
                n += 1;
            }
            i += n;
            let (x0, y0) = (tx * TILE, ty * TILE);
            let (x1, y1) = ((x0 + n * TILE).min(w), (y0 + TILE).min(h));
            buf.clear();
            for y in y0..y1 {
                buf.extend_from_slice(self.soft.px[y * w + x0..y * w + x1].as_flattened());
            }
            let (iw, ih) = ((x1 - x0) as u32, (y1 - y0) as u32);
            if let Ok(img) = web_sys::ImageData::new_with_u8_clamped_array_and_sh(Clamped(&buf), iw, ih) {
                let _ = self.out.put_image_data(&img, x0 as f64, y0 as f64);
            }
        }
    }
}

fn listen<E: JsCast + 'static>(
    target: &web_sys::EventTarget,
    kind: &str,
    me: &Rc<RefCell<Runner>>,
    f: impl Fn(&mut Runner, E) + 'static,
) -> Result<(), JsValue> {
    let me = me.clone();
    let c = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| f(&mut me.borrow_mut(), e.unchecked_into()));
    target.add_event_listener_with_callback(kind, c.as_ref().unchecked_ref())?;
    // L'écoute dure autant que la page.
    c.forget();
    Ok(())
}
