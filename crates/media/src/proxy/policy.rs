//! Ce qu'est un proxy : sa hauteur, son encodage, ce qu'on fait du son.
//! Une politique par moteur, reçue par construction ; les valeurs par
//! défaut sont celles de docs/INGENIERIE.md § 4.3 et du ticket SV-056.
//!
//! H.264 par `libx264` et `yuv420p`, sans choix : c'est ce que tout
//! décodeur lit sans aide matérielle, et ce que le proxy sert — un aperçu
//! rapide, jamais un rendu. `crf` et `preset` sont ceux de `libx264` :
//! 28 est trois crans sous la qualité par défaut (23), assez pour juger
//! d'un cadrage ; `veryfast` encode plusieurs fois plus vite que `medium`
//! pour un fichier un peu plus gros, et un proxy se regarde plus qu'il ne
//! se stocke.

/// Ce que le générateur produit, pour toute source qui le mérite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyPolicy {
    /// Hauteur du proxy, en lignes ; une source qui en a moins garde les
    /// siennes, un proxy ne s'agrandit pas. Une hauteur impaire — celle-ci
    /// ou celle de la source — est ramenée à l'entier pair inférieur :
    /// `libx264` en `yuv420p` refuse une hauteur impaire.
    pub max_height: u32,
    /// Facteur de qualité constante de `libx264`, 0 (sans perte) à 51.
    pub crf: u8,
    /// Préréglage de `libx264` : `ultrafast` à `placebo`.
    pub preset: String,
    /// Ce que devient la piste audio.
    pub audio: ProxyAudio,
}

/// La piste audio d'un proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyAudio {
    /// Recopiée telle quelle : aucun décodage, aucune perte de plus. Un
    /// codec que MP4 n'admet pas fait échouer ffmpeg, dont la cause arrive
    /// dans [`crate::Error::Unreadable`] ; [`ProxyAudio::Aac128`] est
    /// alors le recours.
    Copy,
    /// Réencodée en AAC à 128 kbit/s, ce que MP4 admet toujours.
    Aac128,
}

impl Default for ProxyPolicy {
    /// 540 lignes, `crf` 28, `veryfast`, audio recopié : le proxy de
    /// § 4.3, sur lequel aperçu et transcription travaillent.
    fn default() -> Self {
        Self {
            max_height: 540,
            crf: 28,
            preset: "veryfast".to_owned(),
            audio: ProxyAudio::Copy,
        }
    }
}

impl ProxyAudio {
    /// Les arguments `-c:a …` de ffmpeg pour cette piste.
    pub(super) const fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::Copy => &["-c:a", "copy"],
            Self::Aac128 => &["-c:a", "aac", "-b:a", "128k"],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_policy_is_540_lines_crf_28_veryfast_with_the_audio_copied() {
        // Les valeurs du ticket, pas les constantes que le code lit.
        let policy = ProxyPolicy::default();
        assert_eq!(policy.max_height, 540);
        assert_eq!(policy.crf, 28);
        assert_eq!(policy.preset, "veryfast");
        assert_eq!(policy.audio, ProxyAudio::Copy);
    }
}
