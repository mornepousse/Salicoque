//! Petits sons fabriqués par le programme. Ils passent par le lecteur du
//! système sous Linux, par Windows lui-même, ou par le navigateur. Quand rien
//! n'est disponible, le jeu reste muet.
use crate::cards::Rng;
pub use out::Player;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Snd {
    Card,
    Deal,
    Good,
    No,
    Win,
}
const RATE: f32 = 44100.0;

fn synth(s: Snd) -> Vec<f32> {
    let mut rng = Rng(3);
    let mut noise = |len: f32, decay: f32, tone: f32| {
        let (mut lp, mut out) = (0.0f32, Vec::new());
        for i in 0..(len * RATE) as usize {
            let t = i as f32 / RATE;
            lp += ((rng.f32() * 2.0 - 1.0) - lp) * tone;
            out.push(lp * (-t * decay).exp() * (t * 900.0).min(1.0));
        }
        out
    };
    let bell = |notes: &[(f32, f32)], len: f32, decay: f32, gain: f32| {
        (0..(len * RATE) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                notes
                    .iter()
                    .filter(|n| t >= n.0)
                    .map(|&(t0, f)| {
                        let u = t - t0;
                        let w = u * f * std::f32::consts::TAU;
                        (w.sin() + 0.35 * (2.0 * w).sin() * (-u * 9.0).exp()) * (-u * decay).exp() * (u * 300.0).min(1.0)
                    })
                    .sum::<f32>()
                    * gain
            })
            .collect::<Vec<f32>>()
    };
    match s {
        Snd::Card => noise(0.07, 70.0, 0.28),
        Snd::Deal => noise(0.12, 38.0, 0.42).iter().map(|v| v * 0.7).collect(),
        Snd::Good => bell(&[(0.0, 659.3), (0.07, 987.8)], 0.5, 9.0, 0.16),
        Snd::No => bell(&[(0.0, 165.0)], 0.16, 26.0, 0.28),
        Snd::Win => bell(
            &[(0.0, 523.3), (0.13, 659.3), (0.26, 784.0), (0.39, 1046.5), (0.39, 784.0), (0.39, 659.3)],
            1.9,
            2.8,
            0.13,
        ),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn wav(v: &[f32], vol: f32) -> Vec<u8> {
    let n = v.len() as u32 * 2;
    let rate = RATE as u32;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend(b"RIFF");
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    // Son brut, une voie.
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(n.to_le_bytes());
    for x in v {
        b.extend((((x * vol).clamp(-1.0, 1.0) * 32000.0).round() as i16).to_le_bytes());
    }
    b
}

#[cfg(not(any(windows, target_arch = "wasm32")))]
mod out {
    use super::*;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::sync::mpsc::{Sender, channel};

    /// File d'attente vers un fil séparé : le jeu n'attend jamais le son.
    pub struct Player(Option<Sender<(Snd, f32)>>);

    impl Player {
        pub fn silent() -> Self {
            Player(None)
        }
        pub fn start() -> Self {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let found = ["pw-play", "paplay", "aplay", "afplay"]
                .iter()
                .find_map(|p| std::env::split_paths(&path).map(|d| d.join(p)).find(|f| f.is_file()));
            let Some(cmd) = found else { return Player(None) };
            let (tx, rx) = channel::<(Snd, f32)>();
            std::thread::spawn(move || {
                let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
                let dir = dir.join("salicoque-sons");
                let _ = std::fs::create_dir_all(&dir);
                let mut kids: Vec<std::process::Child> = Vec::new();
                while let Ok((s, vol)) = rx.recv() {
                    kids.retain_mut(|k| matches!(k.try_wait(), Ok(None)));
                    if kids.len() >= 4 {
                        continue;
                    }
                    let f = dir.join(format!("{}-{}.wav", s as u8, (vol * 20.0).round() as u32));
                    if !f.exists() && std::fs::write(&f, wav(&synth(s), vol)).is_err() {
                        continue;
                    }
                    let quiet = Stdio::null;
                    kids.extend(Command::new(&cmd).arg(&f).stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn());
                }
                for mut k in kids {
                    let _ = k.wait();
                }
            });
            Player(Some(tx))
        }
        pub fn play(&self, s: Snd, vol: f32) {
            if let Some(tx) = &self.0 {
                let _ = tx.send((s, vol));
            }
        }
    }
}

#[cfg(windows)]
mod out {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(sound: *const u8, module: *const u8, flags: u32) -> i32;
    }
    const ASYNC_FROM_MEMORY: u32 = 0x0001 | 0x0002 | 0x0004;

    /// Les sons restent en mémoire jusqu'à la fin : Windows les lit pendant
    /// que le jeu continue.
    pub struct Player(Option<RefCell<HashMap<(Snd, u32), &'static [u8]>>>);

    impl Player {
        pub fn silent() -> Self {
            Player(None)
        }
        pub fn start() -> Self {
            Player(Some(RefCell::default()))
        }
        pub fn play(&self, s: Snd, vol: f32) {
            let Some(map) = &self.0 else { return };
            let k = (vol * 20.0).round() as u32;
            let data = *map.borrow_mut().entry((s, k)).or_insert_with(|| wav(&synth(s), k as f32 / 20.0).leak());
            // Sûr : `data` est un fichier WAV complet qui n'est jamais libéré.
            unsafe { PlaySoundW(data.as_ptr(), std::ptr::null(), ASYNC_FROM_MEMORY) };
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod out {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use web_sys::{AudioBuffer, AudioContext};

    #[derive(Default)]
    pub struct Web {
        ctx: Option<AudioContext>,
        bufs: HashMap<Snd, AudioBuffer>,
    }
    #[derive(Default)]
    pub struct Player(RefCell<Web>);

    impl Player {
        pub fn start() -> Self {
            Player::default()
        }
        /// Le son s'ouvre au premier bruit, donc après un clic : les
        /// navigateurs le refusent avant.
        pub fn play(&self, s: Snd, vol: f32) {
            let _ = self.0.borrow_mut().play(s, vol);
        }
    }
    impl Web {
        fn play(&mut self, s: Snd, vol: f32) -> Result<(), wasm_bindgen::JsValue> {
            if self.ctx.is_none() {
                self.ctx = Some(AudioContext::new()?);
            }
            let ctx = self.ctx.as_ref().unwrap();
            if ctx.state() == web_sys::AudioContextState::Suspended {
                let _ = ctx.resume()?;
            }
            if !self.bufs.contains_key(&s) {
                let v = synth(s);
                let b = ctx.create_buffer(1, v.len() as u32, RATE)?;
                b.copy_to_channel(&v, 0)?;
                self.bufs.insert(s, b);
            }
            let (src, gain) = (ctx.create_buffer_source()?, ctx.create_gain()?);
            src.set_buffer(self.bufs.get(&s));
            gain.gain().set_value(vol);
            src.connect_with_audio_node(&gain)?;
            gain.connect_with_audio_node(&ctx.destination())?;
            src.start()
        }
    }
}
