//! Ce qu'une entrée du cache est : le média, par son empreinte, et ce
//! qu'on en a tiré, avec les paramètres qui ont décidé du résultat. La clé
//! se lit comme le chemin du fichier sous la racine —
//! `<empreinte>/<catégorie>-<paramètres>.<extension>` — et c'est ce texte
//! que l'index garde : deux demandes qui produiraient le même fichier ont
//! la même clé, où que soit la source et quel que soit son nom.
//!
//! Les paramètres sont typés, pas des chaînes : la forme canonique est
//! calculée ici, une fois — une durée réduite par PGCD, un format par son
//! extension —, et un appelant ne peut pas écrire `Wav` là où un autre
//! écrit `wav`. Du code pur, fixé par des tests à la lettre près : un nom
//! qui bouge invalide tous les caches.
//!
//! C'est pour cela que [`CacheCategory::Thumbnail`] porte un
//! [`ThumbnailFormat`] et non son extension en chaîne : la même règle que
//! pour [`AudioSpec`], les deux formats étant du domaine. Une chaîne
//! fournie par l'appelant rendrait à chaque appelant le choix de la forme
//! écrite, et les tests d'ici ne fixeraient plus les noms.

use std::fmt;
use std::num::{NonZeroU8, NonZeroUsize};
use std::path::PathBuf;

use svarog_timeline::{TimeRange, Timecode};

use crate::domain::fingerprint::reduced;
use crate::domain::{AudioSpec, MediaFingerprint, ThumbnailFormat};

/// Marque du fichier en cours d'écriture, avant l'extension : ffmpeg lit
/// le muxeur dans la dernière extension, elle doit rester en place.
pub(super) const TEMP_MARK: &str = "tmp";

/// `file_name` est-il un fichier en cours d'écriture — `<nom>.tmp.<ext>`,
/// l'index (`cache.tmp.json`) comme une entrée ? Ce que le balayage à
/// l'ouverture efface (`sweep.rs`) ; un `.tmp` final n'est pas à nous.
pub(super) fn is_temporary(file_name: &str) -> bool {
    file_name.rsplit('.').nth(1) == Some(TEMP_MARK)
}

/// Une entrée du cache : le média et ce qu'on en a tiré.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheKey {
    /// Identité du média source ; son nom court est le dossier de l'entrée.
    pub fingerprint: MediaFingerprint,
    /// Ce qui a été produit, avec ses paramètres.
    pub category: CacheCategory,
}

/// Ce qu'on tire d'un média, et les paramètres qui décident du résultat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheCategory {
    /// Proxy de travail (`proxy.rs`), réduit à `max_height` lignes.
    Proxy {
        /// Hauteur de la [`crate::ProxyPolicy`] qui l'a produit.
        max_height: u32,
    },
    /// Vignette (`thumbnails.rs`), l'image à 10 % de la durée.
    Thumbnail {
        /// Format de l'image.
        format: ThumbnailFormat,
    },
    /// Bande de `count` vignettes côte à côte.
    Strip {
        /// Nombre d'images.
        count: NonZeroU8,
        /// Format de l'image.
        format: ThumbnailFormat,
    },
    /// Pics audio (`waveform.rs`) sur une plage ou sur tout le média, en
    /// `buckets` seaux ; la forme écrite du `.peaks` est celle de
    /// `waveform/peaks.rs`, que [`crate::read_peaks`] relit.
    Waveform {
        /// Plage lue ; `None` pour tout le média.
        range: Option<TimeRange>,
        /// Nombre de seaux.
        buckets: NonZeroUsize,
    },
    /// Rythme de tout le média (`beats.rs`, SV-432) ; la forme écrite du
    /// `.beats` est celle de `beats/store.rs`.
    Beats,
    /// Extrait audio (`ffmpeg_audio.rs`) dans une forme donnée.
    Audio {
        /// Fréquence, canaux, conteneur.
        spec: AudioSpec,
    },
}

impl CacheKey {
    /// `<empreinte>/<catégorie>-<paramètres>.<extension>`, relatif à la
    /// racine du cache.
    pub(crate) fn relative_path(&self) -> PathBuf {
        let category = &self.category;
        PathBuf::from(self.fingerprint.to_string()).join(format!(
            "{}.{}",
            category.stem(),
            category.extension()
        ))
    }

    /// Le même chemin, avec la marque du fichier en cours d'écriture :
    /// `<empreinte>/<catégorie>-<paramètres>.tmp.<extension>`.
    pub(super) fn temp_path(&self) -> PathBuf {
        let category = &self.category;
        PathBuf::from(self.fingerprint.to_string()).join(format!(
            "{}.{TEMP_MARK}.{}",
            category.stem(),
            category.extension()
        ))
    }
}

/// Le texte de la clé, celui de l'index : le chemin relatif, avec `/`
/// quel que soit le système.
impl fmt::Display for CacheKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}/{}.{}",
            self.fingerprint,
            self.category.stem(),
            self.category.extension()
        )
    }
}

impl CacheCategory {
    /// Le nom du fichier sans extension : la catégorie, puis ses
    /// paramètres sous forme canonique, séparés par `-`.
    fn stem(&self) -> String {
        match self {
            Self::Proxy { max_height } => format!("proxy-{max_height}"),
            Self::Thumbnail { .. } => "thumb".to_owned(),
            Self::Strip { count, .. } => format!("strip-{count}"),
            Self::Waveform { range, buckets } => match range {
                Some(range) => format!(
                    "waveform-{}-{}-{buckets}",
                    fraction(range.start()),
                    fraction(range.duration())
                ),
                None => format!("waveform-all-{buckets}"),
            },
            Self::Beats => "beats".to_owned(),
            Self::Audio { spec } => format!("audio-{}-{}", spec.sample_rate, spec.channels),
        }
    }

    /// L'extension du fichier, sans le point : celle que le producteur
    /// écrit, et que ffmpeg lit pour choisir son muxeur.
    const fn extension(&self) -> &'static str {
        match self {
            Self::Proxy { .. } => "mp4",
            Self::Thumbnail { format } | Self::Strip { format, .. } => format.extension(),
            Self::Waveform { .. } => "peaks",
            Self::Beats => "beats",
            Self::Audio { spec } => spec.format.extension(),
        }
    }
}

/// `num_den` réduit : `24000/48000` et `1/2` sont le même instant, donc le
/// même nom ; `/` n'est pas admis dans un nom de fichier.
fn fraction(t: Timecode) -> String {
    let t = reduced(t);
    format!("{}_{}", t.num(), t.den())
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::NonZeroU32;

    use crate::domain::AudioFormat;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
    const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

    fn sample() -> Result<MediaFingerprint, Box<dyn StdError>> {
        Ok(MediaFingerprint {
            size: 3,
            head: EMPTY.parse()?,
            tail: EMPTY.parse()?,
            duration: Timecode::new(90, 1)?,
        })
    }

    fn key(category: CacheCategory) -> Result<CacheKey, Box<dyn StdError>> {
        Ok(CacheKey {
            fingerprint: sample()?,
            category,
        })
    }

    fn buckets(n: usize) -> Result<NonZeroUsize, String> {
        NonZeroUsize::new(n).ok_or_else(|| "compte nul".to_owned())
    }

    fn strip(count: u8, format: ThumbnailFormat) -> Result<CacheCategory, String> {
        Ok(CacheCategory::Strip {
            count: NonZeroU8::new(count).ok_or("compte nul")?,
            format,
        })
    }

    fn audio(sample_rate: u32, channels: u8, format: AudioFormat) -> Result<CacheCategory, String> {
        Ok(CacheCategory::Audio {
            spec: AudioSpec {
                sample_rate: NonZeroU32::new(sample_rate).ok_or("fréquence nulle")?,
                channels: NonZeroU8::new(channels).ok_or("canal nul")?,
                format,
            },
        })
    }

    #[test]
    fn each_category_names_its_file_under_the_fingerprint_and_does_not_move() -> TestResult {
        // Un nom qui bouge invalide tous les caches : les valeurs sont
        // fixées, le nom court de l'empreinte en dossier.
        let thumbnail = CacheCategory::Thumbnail {
            format: ThumbnailFormat::WebP,
        };
        let whole_waveform = CacheCategory::Waveform {
            range: None,
            buckets: buckets(200)?,
        };
        let cases: [(CacheCategory, &str); 6] = [
            (CacheCategory::Proxy { max_height: 540 }, "proxy-540.mp4"),
            (thumbnail, "thumb.webp"),
            (strip(4, ThumbnailFormat::Png)?, "strip-4.png"),
            (whole_waveform, "waveform-all-200.peaks"),
            (CacheCategory::Beats, "beats.beats"),
            (audio(16_000, 1, AudioFormat::Wav)?, "audio-16000-1.wav"),
        ];
        for (category, file) in cases {
            let key = key(category)?;
            assert_eq!(key.to_string(), format!("0aad407564b2060f/{file}"));
            assert_eq!(
                key.relative_path(),
                PathBuf::from("0aad407564b2060f").join(file)
            );
        }
        Ok(())
    }

    #[test]
    fn a_waveform_range_is_named_by_reduced_start_and_duration() -> TestResult {
        let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
        let start = Timecode::new(3, 1)?.rescale(base)?;
        let duration = Timecode::new(2, 1)?.rescale(base)?;
        assert_eq!(
            format!("{start:?}/{duration:?}"),
            "144000/48000/96000/48000"
        );
        let key = key(CacheCategory::Waveform {
            range: Some(TimeRange::new(start, duration)?),
            buckets: buckets(50)?,
        })?;
        assert_eq!(
            key.to_string(),
            "0aad407564b2060f/waveform-3_1-2_1-50.peaks"
        );
        Ok(())
    }

    #[test]
    fn the_temporary_file_keeps_the_extension_last() -> TestResult {
        let key = key(CacheCategory::Proxy { max_height: 540 })?;
        assert_eq!(
            key.temp_path(),
            PathBuf::from("0aad407564b2060f").join("proxy-540.tmp.mp4")
        );
        Ok(())
    }

    #[test]
    fn a_temporary_is_recognised_by_the_mark_before_its_extension() {
        for temporary in ["proxy-540.tmp.mp4", "cache.tmp.json", "strip-4.tmp.webp"] {
            assert!(is_temporary(temporary), "{temporary}");
        }
        for entry in [
            "proxy-540.mp4",
            "cache.json",
            "x.tmp",
            "tmp",
            "waveform-all-200.peaks",
        ] {
            assert!(!is_temporary(entry), "{entry}");
        }
    }
}
