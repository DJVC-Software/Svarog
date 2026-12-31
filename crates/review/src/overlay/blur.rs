//! Le flou gaussien de l'ombre douce (SV-470) : celui que `gblur` pose sur
//! la silhouette du titre (`render/compile/text/shade.rs`), d'écart-type
//! `sigma` pixels, en deux passes — les lignes, puis les colonnes — sur
//! tous les plans, l'alpha compris, comme `gblur` les floute tous.

/// `rgba`, une image prémultipliée de `size` pixels, floutée de `sigma`.
pub fn blurred(rgba: &[u8], size: (usize, usize), sigma: f64) -> Vec<u8> {
    let kernel = kernel(sigma);
    let rows = pass(rgba, size, &kernel, (4, size.0 * 4));
    pass(&rows, size, &kernel, (size.0 * 4, 4))
}

/// Les poids du noyau, de son centre à son bord, de somme 1 une fois
/// repliés.
fn kernel(sigma: f64) -> Vec<f64> {
    let sigma = sigma.max(0.1);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "un rayon de quelques pixels"
    )]
    let radius = (sigma * 3.0).ceil() as usize;
    let weights: Vec<f64> = (0..=radius)
        .map(|at| {
            #[expect(clippy::cast_precision_loss, reason = "un rayon de quelques pixels")]
            let at = at as f64;
            (-(at * at) / (2.0 * sigma * sigma)).exp()
        })
        .collect();
    let total: f64 = weights.iter().skip(1).sum::<f64>() * 2.0 + weights[0];
    weights.into_iter().map(|weight| weight / total).collect()
}

/// Une passe du noyau le long d'un axe : `(step, stride)` donnent l'écart
/// en octets d'un pixel au suivant sur l'axe, et d'une ligne de l'axe à la
/// suivante. Chaque plan de chaque ligne est d'abord copié entre deux
/// marges de vide, le rayon du noyau : la boucle du noyau n'a plus de bord
/// à tester, et une ligne vide est passée (SV-479, le karaoké en
/// repeignait une vingtaine de millisecondes à chaque mot neuf).
fn pass(
    rgba: &[u8],
    (width, height): (usize, usize),
    kernel: &[f64],
    (step, stride): (usize, usize),
) -> Vec<u8> {
    let (along, across) = if step == 4 {
        (width, height)
    } else {
        (height, width)
    };
    let radius = kernel.len() - 1;
    let mut out = vec![0; rgba.len()];
    let mut padded = vec![0.0; along + 2 * radius];
    for line in 0..across {
        for channel in 0..4 {
            let at = |index: usize| line * stride + index * step + channel;
            let mut blank = true;
            for index in 0..along {
                let byte = rgba[at(index)];
                blank &= byte == 0;
                padded[radius + index] = f64::from(byte);
            }
            if blank {
                continue;
            }
            for index in 0..along {
                out[at(index)] = sample(&padded[index..=index + 2 * radius], kernel);
            }
        }
    }
    out
}

/// Le pixel au milieu de `window`, large de deux rayons du noyau, flouté
/// par `kernel`.
fn sample(window: &[f64], kernel: &[f64]) -> u8 {
    let centre = kernel.len() - 1;
    let sum: f64 = kernel
        .iter()
        .enumerate()
        .map(|(offset, weight)| {
            let before = if offset > 0 {
                window[centre - offset]
            } else {
                0.0
            };
            (window[centre + offset] + before) * weight
        })
        .sum();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "borné à un octet"
    )]
    let byte = sum.round().clamp(0.0, 255.0) as u8;
    byte
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blur_spreads_a_point_and_keeps_its_weight() {
        let mut rgba = vec![0; 9 * 9 * 4];
        let centre = (4 * 9 + 4) * 4;
        rgba[centre..centre + 4].copy_from_slice(&[255; 4]);
        let out = blurred(&rgba, (9, 9), 1.0);
        let alpha: u32 = out
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| u32::from(px[3]))
            .sum();
        assert!(out[centre + 3] < 100, "{}", out[centre + 3]);
        assert!(out[centre + 4 + 3] > 0, "le voisin reçoit");
        assert!((235..=275).contains(&alpha), "{alpha}");
    }
}
