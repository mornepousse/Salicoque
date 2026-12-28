#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Salicoque : cinq jeux de solitaire, des niveaux, des défis du jour et une
//! carrière. `--screenshot <fichier.png>` enregistre l'image de la fenêtre.
mod app;
mod art;
mod board;
mod cards;
#[cfg(not(target_arch = "wasm32"))]
mod forge;
mod pool;
mod profile;
mod rules;
mod screens;
mod session;
#[cfg(any(target_arch = "wasm32", test))]
mod soft;
mod solver;
mod sound;
mod store;
#[cfg(test)]
mod tests;
mod ui;

#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(target_arch = "wasm32")]
mod web;

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    desktop::main();
    #[cfg(target_arch = "wasm32")]
    web::main();
}
