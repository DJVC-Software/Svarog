//! L'étirement temporel du son accéléré (SV-481) : la hauteur gardée, la
//! durée divisée par la vitesse, par WSOLA (*waveform similarity
//! overlap-add*, Verhelst et Roelands, 1993), sans dépendance.
//!
//! **La méthode** : la sortie se fait de fenêtres de [`WINDOW`]
//! échantillons (21 ms), pondérées par une fenêtre de Hann et posées
//! toutes les [`HOP`], à moitié l'une sur l'autre : leurs poids se
//! somment à un. La fenêtre `m` se lit dans l'entrée autour de
//! `m × HOP × vitesse`, décalée d'au plus [`SEEK`] échantillons (5 ms)
//! là où elle ressemble le plus à ce qui suivait la précédente dans
//! l'entrée : la corrélation de leurs sommes des deux canaux, un
//! échantillon sur [`STRIDE`]. Les ondes se raccordent en phase, et la
//! hauteur ne bouge pas, quelle que soit la vitesse.
//!
//! **Ses artefacts** : à ×2, la parole reste nette ; à ×4 et ×8, on
//! n'entend plus qu'une fenêtre de 21 ms sur 4 ou 8, des syllabes
//! hachées, comme dans les monteurs ; un son tenu reste propre. Une note
//! très grave, plus longue qu'une demi-fenêtre, peut se doubler d'un
//! léger battement.
//!
//! **Calé sur l'horloge** : la fenêtre `m` est centrée, dans l'entrée, sur
//! le rang que la sortie au centre de sa place représente. L'échantillon
//! `o` qui sort est donc l'entrée de rang `o × vitesse`, à `SEEK` près.
//!
//! **Rien ne s'alloue après [`Stretch::new`]** : la lecture de l'entrée,
//! la recherche, l'addition et la file de sortie travaillent dans les
//! tampons qu'il a pris.

/// Les échantillons d'une fenêtre : 1 024, 21 ms à 48 kHz.
pub(super) const WINDOW: usize = 1_024;
/// L'écart entre deux fenêtres à la sortie.
pub(super) const HOP: usize = WINDOW / 2;
/// Le décalage le plus grand cherché dans l'entrée.
pub(super) const SEEK: usize = 256;
/// La corrélation lit un échantillon sur autant.
const STRIDE: usize = 4;

/// L'entrée lue par rang : `read(k, out)` remplit `out` des échantillons
/// stéréo entrelacés des rangs `k` et suivants.
pub(super) trait Input {
    /// Les échantillons depuis le rang `k`, dans `out`.
    fn read(&mut self, k: i64, out: &mut [f32]);
}

/// Un étirement en cours, et ses tampons.
pub(super) struct Stretch {
    speed: i64,
    hann: Vec<f32>,
    /// La sortie en cours d'addition, depuis la place de la fenêtre
    /// suivante.
    sum: Vec<f32>,
    /// La sortie finie, pas encore rendue, et combien elle en tient.
    ready: Vec<f32>,
    held: usize,
    /// La fenêtre suivante, et le rang de l'entrée où la précédente a été
    /// prise.
    next: i64,
    taken: Option<i64>,
    /// L'entrée autour de la fenêtre, ce qui suivait la précédente, et
    /// leurs sommes des deux canaux.
    region: Vec<f32>,
    after: Vec<f32>,
    mono: Vec<f32>,
}

impl Stretch {
    /// Un étirement à `speed` fois la vitesse, qui rend des blocs d'au
    /// plus `block` échantillons.
    pub(super) fn new(speed: i64, block: usize) -> Self {
        let hann = (0..WINDOW)
            .map(|index| {
                #[expect(clippy::cast_precision_loss, reason = "rang d'une fenêtre")]
                let phase = index as f32 / WINDOW as f32;
                0.5 - 0.5 * (std::f32::consts::TAU * phase).cos()
            })
            .collect();
        Self {
            speed: speed.max(1),
            hann,
            sum: vec![0.0; WINDOW * 2],
            ready: vec![0.0; (HOP + block) * 2],
            held: 0,
            // Une fenêtre avant la première : la sortie commence pleine,
            // sans la montée d'une fenêtre seule.
            next: -1,
            taken: None,
            region: vec![0.0; (WINDOW + 2 * SEEK) * 2],
            after: vec![0.0; WINDOW * 2],
            mono: vec![0.0; WINDOW * 2 + 2 * SEEK],
        }
    }

    /// Les échantillons suivants de la sortie, autant que `out` en tient
    /// (au plus le bloc), lus de `input`.
    pub(super) fn pull(&mut self, out: &mut [f32], input: &mut impl Input) {
        let frames = out.len() / 2;
        while self.held < frames {
            self.window(input);
        }
        out.copy_from_slice(&self.ready[..frames * 2]);
        self.ready.copy_within(frames * 2..self.held * 2, 0);
        self.held -= frames;
    }

    /// La fenêtre suivante prise dans `input`, ajoutée, et ce qu'elle
    /// finit passé à la sortie.
    fn window(&mut self, input: &mut impl Input) {
        let half = i64::try_from(WINDOW / 2).unwrap_or(0);
        let place = self.next * i64::try_from(HOP).unwrap_or(0);
        let nominal = (place + half) * self.speed - half;
        let low = nominal - i64::try_from(SEEK).unwrap_or(0);
        input.read(low, &mut self.region);
        let shift = match self.taken {
            None => SEEK,
            Some(taken) => {
                input.read(taken + i64::try_from(HOP).unwrap_or(0), &mut self.after);
                self.likeliest()
            }
        };
        self.taken = Some(low + i64::try_from(shift).unwrap_or(0));
        let taken = &self.region[shift * 2..(shift + WINDOW) * 2];
        for (index, (sum, sample)) in self.sum.iter_mut().zip(taken).enumerate() {
            *sum += sample * self.hann[index / 2];
        }
        if self.next >= 0 {
            let end = (self.held + HOP) * 2;
            self.ready[self.held * 2..end].copy_from_slice(&self.sum[..HOP * 2]);
            self.held += HOP;
        }
        self.sum.copy_within(HOP * 2.., 0);
        self.sum[(WINDOW - HOP) * 2..].fill(0.0);
        self.next += 1;
    }

    /// Le décalage, dans la région lue, où l'entrée ressemble le plus à
    /// ce qui suivait la fenêtre précédente.
    fn likeliest(&mut self) -> usize {
        let (region, after) = self.mono.split_at_mut(WINDOW + 2 * SEEK);
        for (mono, pair) in region.iter_mut().zip(self.region.as_chunks::<2>().0) {
            *mono = pair[0] + pair[1];
        }
        for (mono, pair) in after.iter_mut().zip(self.after.as_chunks::<2>().0) {
            *mono = pair[0] + pair[1];
        }
        let mut best = (SEEK, f32::NEG_INFINITY);
        for shift in 0..=2 * SEEK {
            let score: f32 = (0..WINDOW)
                .step_by(STRIDE)
                .map(|index| region[shift + index] * after[index])
                .sum();
            if score > best.1 {
                best = (shift, score);
            }
        }
        best.0
    }
}

#[cfg(test)]
impl Stretch {
    /// La place et la taille de chaque tampon (`tread/tests.rs`).
    pub(super) fn footprint(&self) -> Vec<(usize, usize)> {
        let floats = [
            &self.hann,
            &self.sum,
            &self.ready,
            &self.region,
            &self.after,
            &self.mono,
        ];
        floats
            .iter()
            .map(|kept| (kept.as_ptr().addr(), kept.capacity()))
            .collect()
    }
}

#[cfg(test)]
mod tests;
