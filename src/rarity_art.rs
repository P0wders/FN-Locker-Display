//! Rarity background images from fortnite.gg (`assets/rarity/<key>.png`,
//! 230 × 66 each), bundled into the program. Used behind the rarity rows of
//! the Filters menu and as the tile background (app and Default export
//! style). A rarity without an image (Mythic) keeps the drawn gradient.

use crate::data::rarity_key;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

macro_rules! art {
    ($($k:literal),* $(,)?) => {
        &[$(($k, include_bytes!(concat!("../assets/rarity/", $k, ".png")) as &[u8])),*]
    };
}

/// (rarity key, PNG bytes). Keys are `data::rarity_key` values.
static ART: &[(&str, &[u8])] = art!(
    // series
    "crew", "gaminglegends", "icon", "dc", "marvel", "starwars", "frozen", "lava",
    "dark", "shadow", "slurp", "golden",
    // rarities
    "legendary", "epic", "rare", "uncommon", "common",
    // brands
    "adidas", "alanwalker", "astonmartin", "bmw", "bugatti", "chevrolet", "chrysler",
    "defender", "dodge", "ferrari", "ford", "hyundai", "jeep", "lamborghini", "maserati",
    "mclaren", "mercedes", "nissan", "pontiac", "porsche", "puma", "ram", "rivian", "tesla",
);

pub fn png(rarity: &str) -> Option<&'static [u8]> {
    let k = rarity_key(rarity);
    ART.iter().find(|(n, _)| *n == k).map(|(_, b)| *b)
}

pub fn has(rarity: &str) -> bool {
    png(rarity).is_some()
}

type Cache<K> = OnceLock<Mutex<HashMap<K, Option<Arc<image::RgbaImage>>>>>;

/// The image decoded (once per rarity).
pub fn decoded(rarity: &str) -> Option<Arc<image::RgbaImage>> {
    static CACHE: Cache<String> = OnceLock::new();
    let k = rarity_key(rarity);
    let mut m = CACHE.get_or_init(Default::default).lock().unwrap();
    m.entry(k)
        .or_insert_with(|| {
            let bytes = png(rarity)?;
            Some(Arc::new(image::load_from_memory(bytes).ok()?.to_rgba8()))
        })
        .clone()
}

/// Source rectangle (x, y, w, h) that crops a `sw` × `sh` image to cover a
/// box with aspect ratio `aspect` (centre crop, like CSS `object-fit: cover`).
pub fn cover_crop(sw: u32, sh: u32, aspect: f32) -> (u32, u32, u32, u32) {
    let src = sw as f32 / sh as f32;
    if src > aspect {
        let w = ((sh as f32 * aspect).round() as u32).clamp(1, sw);
        ((sw - w) / 2, 0, w, sh)
    } else {
        let h = ((sw as f32 / aspect).round() as u32).clamp(1, sh);
        (0, (sh - h) / 2, sw, h)
    }
}

/// The image cropped to cover `w` × `h` and resized to it (cached), for the
/// export renderer.
pub fn cover(rarity: &str, w: u32, h: u32) -> Option<Arc<image::RgbaImage>> {
    static CACHE: Cache<(String, u32, u32)> = OnceLock::new();
    let key = (rarity_key(rarity), w, h);
    if let Some(hit) = CACHE.get_or_init(Default::default).lock().unwrap().get(&key) {
        return hit.clone();
    }
    let out = decoded(rarity).map(|src| {
        let (x, y, cw, ch) = cover_crop(src.width(), src.height(), w as f32 / h as f32);
        let crop = image::imageops::crop_imm(&*src, x, y, cw, ch).to_image();
        Arc::new(image::imageops::resize(&crop, w, h, image::imageops::FilterType::CatmullRom))
    });
    CACHE.get().unwrap().lock().unwrap().insert(key, out.clone());
    out
}

/// Brightness of a fortnite.gg cosmetic card's background at (`u`, `v`),
/// both -1..1 from the centre: a flat middle that falls off toward the
/// edges and strongly into the corners. Fitted to their 210 × 260 cards
/// (edge middles ≈ 0.8, corners ≈ 0.42 of the centre).
pub fn vignette(u: f32, v: f32) -> f32 {
    let r = (u * u + v * v).sqrt();
    (1.0 - 0.2 * r.powf(3.4)).clamp(0.38, 1.0)
}

/// A card background like fortnite.gg's: the rarity image cropped to cover
/// `w` × `h`, with the vignette applied (cached).
pub fn card(rarity: &str, w: u32, h: u32) -> Option<Arc<image::RgbaImage>> {
    static CACHE: Cache<(String, u32, u32)> = OnceLock::new();
    let key = (rarity_key(rarity), w, h);
    if let Some(hit) = CACHE.get_or_init(Default::default).lock().unwrap().get(&key) {
        return hit.clone();
    }
    let out = cover(rarity, w, h).map(|base| {
        let mut img = (*base).clone();
        for (x, y, px) in img.enumerate_pixels_mut() {
            let u = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let v = (y as f32 + 0.5) / h as f32 * 2.0 - 1.0;
            let k = vignette(u, v);
            for c in 0..3 {
                px[c] = (px[c] as f32 * k).round() as u8;
            }
        }
        Arc::new(img)
    });
    CACHE.get().unwrap().lock().unwrap().insert(key, out.clone());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_image_decodes_and_maps() {
        for (k, _) in ART {
            let img = decoded(k).unwrap_or_else(|| panic!("{k} doesn't decode"));
            assert_eq!((img.width(), img.height()), (230, 66), "{k}");
        }
        // fortnite.gg / API spellings map to the same image.
        assert!(has("gaming") && has("GamingLegends"));
        assert!(has("Icon Series") && has("MercedesBenz"));
        assert!(!has("mythic"));
    }

    #[test]
    fn cover_crop_is_centred() {
        assert_eq!(cover_crop(230, 66, 1.0), (82, 0, 66, 66));
        assert_eq!(cover_crop(230, 66, 10.0), (0, 21, 230, 23));
        let tile = cover("epic", 128, 128).unwrap();
        assert_eq!((tile.width(), tile.height()), (128, 128));
    }

    #[test]
    fn vignette_matches_fortnite_gg_cards() {
        assert!((vignette(0.0, 0.0) - 1.0).abs() < 1e-6);
        // Middle of a side ≈ 0.83, corner ≈ 0.42 (measured 0.83 and 0.41).
        assert!((vignette(0.95, 0.0) - 0.83).abs() < 0.02);
        assert!((vignette(0.95, 0.96) - 0.42).abs() < 0.03);
        let c = card("marvel", 84, 105).unwrap();
        let (mid, corner) = (c.get_pixel(42, 52)[0] as f32, c.get_pixel(0, 0)[0] as f32);
        assert!(corner < mid * 0.6, "corner {corner} vs middle {mid}");
    }
}
