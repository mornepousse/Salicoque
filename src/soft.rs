//! Dessin de l'interface sans carte graphique. L'image est découpée en carreaux
//! et seuls ceux dont le contenu a changé sont redessinés.
use eframe::egui::{self, Color32, epaint::Primitive};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

pub const TILE: usize = 64;

struct Tex {
    w: usize,
    h: usize,
    px: Vec<Color32>,
    /// Change à chaque mise à jour de l'image.
    rev: u64,
}

#[derive(Clone, Copy)]
struct Vert {
    x: f32,
    y: f32,
    /// Position dans la texture, en pixels.
    u: f32,
    v: f32,
    c: [f32; 4],
}

struct Tri {
    v: [Vert; 3],
    tex: egui::TextureId,
    clip: [i32; 4],
}

#[derive(Default)]
pub struct Soft {
    tex: HashMap<egui::TextureId, Tex>,
    revs: u64,
    pub w: usize,
    pub h: usize,
    /// Rouge, vert, bleu, opacité (toujours pleine).
    pub px: Vec<[u8; 4]>,
    seen: Vec<u64>,
}

impl Soft {
    /// La zone d'affichage a été vidée : tout est à redessiner.
    #[cfg(target_arch = "wasm32")]
    pub fn resized(mut self) -> Self {
        (self.w, self.h) = (0, 0);
        self
    }

    /// Dessine une image ; rend les carreaux redessinés (colonne, ligne).
    pub fn paint(
        &mut self,
        size: [usize; 2],
        ppp: f32,
        prims: &[egui::ClippedPrimitive],
        mut delta: egui::TexturesDelta,
    ) -> Vec<(usize, usize)> {
        for (id, list) in delta.set.drain() {
            for d in list {
                self.set_texture(id, &d);
            }
        }
        let [w, h] = size;
        let (cols, rows) = (w.div_ceil(TILE), h.div_ceil(TILE));
        if (self.w, self.h) != (w, h) {
            (self.w, self.h) = (w, h);
            self.px = vec![[0, 0, 0, 255]; w * h];
            self.seen = vec![0; cols * rows];
        }
        let mut tris: Vec<Tri> = Vec::new();
        let mut bins: Vec<Vec<u32>> = vec![Vec::new(); cols * rows];
        let mut sums: Vec<DefaultHasher> = (0..cols * rows).map(|_| DefaultHasher::new()).collect();
        for p in prims {
            let Primitive::Mesh(m) = &p.primitive else { continue };
            let Some(t) = self.tex.get(&m.texture_id) else { continue };
            let c = p.clip_rect;
            let clip = [
                ((c.min.x * ppp).round() as i32).clamp(0, w as i32),
                ((c.min.y * ppp).round() as i32).clamp(0, h as i32),
                ((c.max.x * ppp).round() as i32).clamp(0, w as i32),
                ((c.max.y * ppp).round() as i32).clamp(0, h as i32),
            ];
            for i in m.indices.chunks_exact(3) {
                let v = [i[0], i[1], i[2]].map(|i| {
                    let v = &m.vertices[i as usize];
                    let (u, vv) = (v.uv.x * t.w as f32 - 0.5, v.uv.y * t.h as f32 - 0.5);
                    Vert { x: v.pos.x * ppp, y: v.pos.y * ppp, u, v: vv, c: v.color.to_array().map(f32::from) }
                });
                if v.iter().all(|v| v.c == [0.0; 4]) {
                    continue;
                }
                let lo = |f: fn(&Vert) -> f32| v.iter().map(f).fold(f32::MAX, f32::min).floor() as i32;
                let hi = |f: fn(&Vert) -> f32| v.iter().map(f).fold(f32::MIN, f32::max).ceil() as i32;
                let (x0, x1) = (lo(|v| v.x).max(clip[0]), hi(|v| v.x).min(clip[2]));
                let (y0, y1) = (lo(|v| v.y).max(clip[1]), hi(|v| v.y).min(clip[3]));
                if x0 >= x1 || y0 >= y1 {
                    continue;
                }
                let mut s = DefaultHasher::new();
                for a in &v {
                    for f in [a.x, a.y, a.u, a.v, a.c[0], a.c[1], a.c[2], a.c[3]] {
                        s.write_u32(f.to_bits());
                    }
                }
                (clip, t.rev).hash(&mut s);
                let s = s.finish();
                let id = tris.len() as u32;
                tris.push(Tri { v, tex: m.texture_id, clip });
                for ty in y0 as usize / TILE..=(y1 as usize - 1) / TILE {
                    for tx in x0 as usize / TILE..=(x1 as usize - 1) / TILE {
                        bins[ty * cols + tx].push(id);
                        sums[ty * cols + tx].write_u64(s);
                    }
                }
            }
        }
        let mut out = Vec::new();
        for (k, sum) in sums.iter().enumerate() {
            // Jamais 0 : c'est la marque d'un carreau pas encore dessiné.
            let sum = sum.finish() | 1;
            if self.seen[k] == sum {
                continue;
            }
            self.seen[k] = sum;
            let (tx, ty) = (k % cols, k / cols);
            let (x0, y0) = (tx * TILE, ty * TILE);
            let (x1, y1) = ((x0 + TILE).min(w), (y0 + TILE).min(h));
            for y in y0..y1 {
                self.px[y * w + x0..y * w + x1].fill([0, 0, 0, 255]);
            }
            for &i in &bins[k] {
                let t = &tris[i as usize];
                let c = t.clip;
                let area = [c[0].max(x0 as i32), c[1].max(y0 as i32), c[2].min(x1 as i32), c[3].min(y1 as i32)];
                fill(&mut self.px, w, &t.v, &self.tex[&t.tex], area);
            }
            out.push((tx, ty));
        }
        for id in delta.free.drain() {
            self.tex.remove(&id);
        }
        out
    }

    fn set_texture(&mut self, id: egui::TextureId, d: &egui::epaint::ImageDelta) {
        let egui::ImageData::Color(img) = &d.image;
        let [w, h] = img.resolution();
        self.revs += 1;
        let Some([x, y]) = d.pos else {
            self.tex.insert(id, Tex { w, h, px: img.pixels().to_vec(), rev: self.revs });
            return;
        };
        let Some(t) = self.tex.get_mut(&id) else { return };
        for (r, line) in img.pixels().chunks_exact(w).enumerate() {
            let at = (y + r) * t.w + x;
            t.px[at..at + w].copy_from_slice(line);
        }
        t.rev = self.revs;
    }
}

/// Texture lue entre quatre pixels, sur 8 bits de fraction.
#[inline]
fn sample(t: &Tex, u: f32, v: f32) -> [u32; 4] {
    let u = (u.clamp(0.0, (t.w - 1) as f32) * 256.0 + 0.5) as usize;
    let v = (v.clamp(0.0, (t.h - 1) as f32) * 256.0 + 0.5) as usize;
    let (x, y, fx, fy) = (u >> 8, v >> 8, (u & 255) as u32, (v & 255) as u32);
    let a = y * t.w + x;
    let p = t.px[a].to_array();
    if fx == 0 && fy == 0 {
        return p.map(u32::from);
    }
    let dx = usize::from(x + 1 < t.w);
    let dy = if y + 1 < t.h { t.w } else { 0 };
    let (q, r, s) = (t.px[a + dx].to_array(), t.px[a + dy].to_array(), t.px[a + dy + dx].to_array());
    std::array::from_fn(|i| {
        let top = p[i] as u32 * (256 - fx) + q[i] as u32 * fx;
        let low = r[i] as u32 * (256 - fx) + s[i] as u32 * fx;
        (top * (256 - fy) + low * fy + 32768) >> 16
    })
}

#[inline]
fn div255(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

#[inline]
fn blend(d: &mut [u8; 4], s: [u32; 4]) {
    if s[3] >= 255 {
        *d = [s[0].min(255) as u8, s[1].min(255) as u8, s[2].min(255) as u8, 255];
    } else if s != [0; 4] {
        for i in 0..3 {
            d[i] = (s[i] + div255(d[i] as u32 * (255 - s[3]))).min(255) as u8;
        }
    }
}

/// Remplit un triangle ligne par ligne. Deux triangles voisins calculent leur
/// bord commun de la même façon : ni trou, ni pixel peint deux fois.
fn fill(px: &mut [[u8; 4]], w: usize, v: &[Vert; 3], tex: &Tex, area: [i32; 4]) {
    let mut o = [&v[0], &v[1], &v[2]];
    o.sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap_or(std::cmp::Ordering::Equal));
    let [a, b, c] = o;
    let det = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
    if det.abs() < 1e-6 {
        return;
    }
    let slope = |p: f32, q: f32, r: f32| {
        let (q, r) = (q - p, r - p);
        ((q * (c.y - a.y) - r * (b.y - a.y)) / det, (r * (b.x - a.x) - q * (c.x - a.x)) / det)
    };
    let edge = |p: &Vert, q: &Vert, y: f32| p.x + (y - p.y) * (q.x - p.x) / (q.y - p.y);
    let (du, dv) = (slope(a.u, b.u, c.u), slope(a.v, b.v, c.v));
    let one_color = a.c == b.c && b.c == c.c;
    let one_texel = (a.u, a.v) == (b.u, b.v) && (b.u, b.v) == (c.u, c.v);
    let dc: [(f32, f32); 4] = std::array::from_fn(|i| slope(a.c[i], b.c[i], c.c[i]));
    let flat = a.c.map(|x| x as u32);
    let texel = if one_texel { sample(tex, a.u, a.v) } else { [255; 4] };
    let tint = |t: [u32; 4], c: [u32; 4]| -> [u32; 4] {
        if c == [255; 4] { t } else { std::array::from_fn(|i| div255(t[i] * c[i])) }
    };
    let y0 = ((a.y - 0.5).ceil() as i32).max(area[1]);
    let y1 = ((c.y - 0.5).ceil() as i32).min(area[3]);
    for y in y0..y1 {
        let cy = y as f32 + 0.5;
        let long = edge(a, c, cy);
        let short = if cy < b.y { edge(a, b, cy) } else { edge(b, c, cy) };
        let (l, r) = if long < short { (long, short) } else { (short, long) };
        let x0 = ((l - 0.5).ceil() as i32).max(area[0]);
        let x1 = ((r - 0.5).ceil() as i32).min(area[2]);
        if x0 >= x1 {
            continue;
        }
        let row = &mut px[y as usize * w + x0 as usize..y as usize * w + x1 as usize];
        let (ox, oy) = (x0 as f32 + 0.5 - a.x, cy - a.y);
        if one_color && one_texel {
            let s = tint(texel, flat);
            row.iter_mut().for_each(|d| blend(d, s));
            continue;
        }
        let (u, v) = (a.u + du.0 * ox + du.1 * oy, a.v + dv.0 * ox + dv.1 * oy);
        let col: [f32; 4] = std::array::from_fn(|i| a.c[i] + dc[i].0 * ox + dc[i].1 * oy);
        for (k, d) in row.iter_mut().enumerate() {
            let k = k as f32;
            let t = if one_texel { texel } else { sample(tex, u + du.0 * k, v + dv.0 * k) };
            let c = if one_color {
                flat
            } else {
                std::array::from_fn(|i| (col[i] + dc[i].0 * k + 0.5).clamp(0.0, 255.0) as u32)
            };
            blend(d, tint(t, c));
        }
    }
}
