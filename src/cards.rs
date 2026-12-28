//! Cartes, générateur aléatoire stable et mélange.
use serde::{Deserialize, Serialize};


/// Bits 0-3 : rang (1 = as … 13 = roi), 4-5 : couleur (♠ ♥ ♣ ♦), 6 : face visible,
/// 7+ : numéro unique dans la partie (sert aux animations, Spider a des doubles).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Card(pub u16);

impl Card {
    pub fn new(suit: u8, rank: u8, uid: usize) -> Self {
        Card(rank as u16 | (suit as u16) << 4 | (uid as u16) << 7)
    }
    pub fn rank(self) -> u8 {
        (self.0 & 15) as u8
    }
    pub fn suit(self) -> u8 {
        (self.0 >> 4 & 3) as u8
    }
    pub fn red(self) -> bool {
        self.suit() & 1 == 1
    }
    pub fn up(self) -> bool {
        self.0 & 64 != 0
    }
    pub fn uid(self) -> usize {
        (self.0 >> 7) as usize
    }
    pub fn face_up(self) -> Self {
        Card(self.0 | 64)
    }
    pub fn face_down(self) -> Self {
        Card(self.0 & !64)
    }
    /// Valeur sans le numéro unique : deux cartes identiques se valent.
    pub fn face(self) -> u8 {
        (self.0 & 127) as u8
    }
}

/// splitmix64 : même suite de nombres sur toutes les machines et versions.
#[derive(Clone)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix(self.0)
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 32) * n as u64 >> 32) as usize
    }
    pub fn f32(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

pub fn mix(mut z: u64) -> u64 {
    z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ z >> 31
}
