use super::*;
use rune::Pixels;

// Deterministic value noise. Stretching each octave horizontally gives the
// water short ripples over broader swells without animating the plot.
fn hash(x: u32, y: u32) -> f32 {
    let mut n = x
        .wrapping_mul(374761393)
        .wrapping_add(y.wrapping_mul(668265263));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}
fn noise(x: f32, y: f32) -> f32 {
    let (i, j) = (x as u32, y as u32);
    let ease = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (ease(x.fract()), ease(y.fract()));
    let row = |j| hash(i, j) * (1. - u) + hash(i + 1, j) * u;
    row(j) * (1. - v) + row(j + 1) * v
}
fn texture() -> Pixels {
    let (w, h) = (960, 600);
    let mut pixels = Vec::with_capacity(w * h * 4);
    for j in 0..h {
        for i in 0..w {
            let x = i as f32 / w as f32;
            let y = j as f32 / h as f32;
            let dx = x - 0.51;
            let grain = hash(i as u32, j as u32);
            let depth = (y - 0.788) / 0.212;
            let [r, g, b] = if depth < 0. {
                let t = y / 0.788;
                let haze = t.powf(2.25) * (0.68 + 0.36 * (-dx * dx * 14.).exp());
                let cloud = (noise(x * 7., y * 6.) + 0.5 * noise(x * 27., y * 22.) - 0.75) * t * 5.;
                let light = if grain > 0.99925 {
                    hash(j as u32, i as u32).powi(3) * 104.
                } else {
                    0.
                };
                let a = cloud + light + grain * 2.;
                [
                    4. + 24. * haze + a,
                    7. + 39. * haze + a,
                    16. + 49. * haze + a,
                ]
            } else {
                let swell = noise(20. * x, depth * 38.);
                let wave = noise(x * 54., depth * 113. + swell * 1.6);
                let ripple = noise(x * 175., depth * 248. + wave * 2.);
                let glint = (wave * 0.55 + ripple * 0.3 + grain * 0.15).powi(4);
                let reflection =
                    (-((dx + (swell - 0.5) * 0.043) / (0.052 + depth * 0.036)).powi(2)).exp();
                let a = (swell * 6.
                    + wave * 4.
                    + ripple * 4.
                    + grain * 3.
                    + reflection * (13. + 144. * glint))
                    * (1. - 0.55 * depth);
                [1. + a, 6. + a * 1.14, 14. + a * 1.36]
            };
            pixels.extend_from_slice(&[r as u8, g as u8, b as u8, 255]);
        }
    }
    // Sparse, sub-point flecks of light above the horizon, dimmer than data marks.
    for n in 0..105 {
        let x = (hash(n, 12) * (w as f32 - 30.)) as usize + 15;
        let y = (hash(n, 44) * (h as f32 * 0.60)) as usize + 54;
        let gain = 22. + hash(n, 87).powi(3) * 154.;
        let spread = 1. + gain / 48.;
        for j in y.saturating_sub(5)..=(y + 5).min(h - 1) {
            for i in x.saturating_sub(5)..=(x + 5).min(w - 1) {
                let d = (i.abs_diff(x).pow(2) + j.abs_diff(y).pow(2)) as f32;
                let intensity = gain * ((-d / spread).exp() + 0.08 * (-d / 20.).exp());
                let offset = (j * w + i) * 4;
                for (channel, scale) in [0.77, 0.83, 1.].into_iter().enumerate() {
                    pixels[offset + channel] =
                        pixels[offset + channel].saturating_add((intensity * scale) as u8);
                }
            }
        }
    }
    Pixels::from_rgba(w as u32, h as u32, pixels)
}
pub fn sky(w: f32, h: f32) -> El {
    // All viewport sizes sample the same texture. Keep the sized element
    // across telemetry updates, replacing it only when the window changes.
    thread_local! {
        static SKY: Pixels = texture();
        static LAYER: std::cell::RefCell<cache::Slot<(f32,f32),El>> = Default::default();
    }
    LAYER.with(|layer| {
        layer
            .borrow_mut()
            .get((w, h), || SKY.with(|pixels| el().size(w, h).pixels(pixels)))
            .clone()
    })
}
