//! Démarrage dans une page web : le jeu remplit la zone « jeu » de la page.
use crate::{app::App, profile::Profile, sound::Player, ui};
use wasm_bindgen::JsCast;

pub fn main() {
    wasm_bindgen_futures::spawn_local(async {
        let doc = web_sys::window().and_then(|w| w.document()).expect("pas de page");
        let canvas = doc.get_element_by_id("jeu").expect("zone de jeu absente");
        let canvas = canvas.dyn_into::<web_sys::HtmlCanvasElement>().expect("zone de jeu invalide");
        let res = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| {
                    ui::setup(&cc.egui_ctx);
                    Ok(Box::new(App::new(Profile::load(), true, Player::start())))
                }),
            )
            .await;
        if let Some(e) = doc.get_element_by_id("attente") {
            match res {
                Ok(()) => e.remove(),
                Err(_) => e.set_text_content(Some("Le jeu n'a pas pu démarrer : ce navigateur n'affiche pas la 3D (WebGL).")),
            }
        }
    });
}
