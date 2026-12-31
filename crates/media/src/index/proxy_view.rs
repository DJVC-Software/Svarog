//! Ce qu'un proxy offre à qui veut lire une image sans toucher la source
//! (docs/INGENIERIE.md § 4.3, SV-287).
//!
//! [`MediaEntry::proxy`] est un **chemin nu** : il dit qu'une politique a
//! demandé un proxy, il ne dit ni où en est le cache, ni à quelle hauteur
//! il a été écrit. Ces deux questions se posent ici, une fois, plutôt
//! que chez chaque lecteur.
//!
//! **La hauteur ne se lit nulle part, elle se dérive**, et c'est le
//! risque que ce fichier ferme. `proxy-<H>.mp4` est produit par
//! `proxy/command.rs::proxy_height` sur la politique **du moment de
//! l'écriture** ; l'index, lui, ne garde que le chemin. Redériver avec la
//! politique **courante** donne donc une hauteur fausse dès que la
//! politique a été relevée depuis — 1080 dérivé pour un fichier écrit en
//! 540 —, et un lecteur qui croit à cette hauteur agrandit un proxy en
//! silence, c'est-à-dire exactement ce que SV-287 interdit. Le nom du
//! cache dit sous quelle politique le fichier a été écrit, et c'est lui
//! qui juge : une entrée dont le nom ne correspond pas à `max_height`
//! n'a pas de proxy lisible, point. Enregistrer la hauteur dans l'entrée
//! plutôt que la dériver est **SV-292** ; cela change le fichier de
//! projet sérialisé, donc pas ici.

use std::path::PathBuf;

use crate::cache::{CacheCategory, CacheKey};
use crate::proxy::proxy_height;

use super::MediaEntry;

/// Un proxy lisible : où il est, et ce qu'il montre.
///
/// Sa **hauteur** et non ses deux dimensions : `scale=-2:<H>` fixe la
/// hauteur et laisse ffmpeg arrondir la largeur au rapport de la source,
/// au pair le plus proche. La hauteur se redérive donc à l'exact, la
/// largeur non, et rendre un nombre qu'on a deviné serait pire que n'en
/// rendre aucun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyView {
    /// Le fichier, dans le cache.
    pub path: PathBuf,
    /// Ses lignes.
    pub height: u32,
}

impl MediaEntry {
    /// Le proxy de cette entrée **s'il est lisible sous `max_height`**.
    ///
    /// `max_height` est la hauteur de la [`crate::ProxyPolicy`] du
    /// moteur qui demande. Trois raisons de ne rien rendre, et aucune
    /// n'est un refus : l'entrée n'a pas de proxy ; son fichier ne porte
    /// pas le nom qu'aurait un proxy de cette politique — il a été écrit
    /// sous une autre, sa hauteur ne se dérive plus (voir l'en-tête) ; le
    /// cache l'a évincé depuis. Qui lit une image lit alors la source.
    ///
    /// Le chemin est pris tel que l'index le porte. Un index chargé d'un
    /// fichier de projet a vu ses chemins résolus (SV-113) ; un chemin
    /// relatif se jugerait ici contre le répertoire courant, et c'est le
    /// chargement, non cette lecture, qui a la racine.
    #[must_use]
    pub fn proxy_view(&self, max_height: u32) -> Option<ProxyView> {
        let path = self.proxy.as_ref()?;
        let written_as = CacheKey {
            fingerprint: self.fingerprint,
            category: CacheCategory::Proxy { max_height },
        };
        // `ends_with` compare des composants entiers : le cache peut
        // avoir déménagé, l'empreinte et le nom du fichier, non.
        if !path.ends_with(written_as.relative_path()) || !path.is_file() {
            return None;
        }
        let height = proxy_height(max_height, self.info.video_height()?);
        Some(ProxyView {
            path: path.clone(),
            height,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::fs;
    use std::path::Path;

    use svarog_timeline::{FrameRate, Timecode};

    use crate::domain::{MediaFingerprint, MediaInfo, Stream};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
    const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

    fn fingerprint() -> Result<MediaFingerprint, Box<dyn StdError>> {
        Ok(MediaFingerprint {
            size: 3,
            head: EMPTY.parse()?,
            tail: EMPTY.parse()?,
            duration: Timecode::new(10, 1)?,
        })
    }

    /// Une entrée sondée `width × height`, dont le proxy est `proxy`.
    fn entry(
        proxy: Option<PathBuf>,
        (width, height): (u32, u32),
    ) -> Result<MediaEntry, Box<dyn StdError>> {
        let duration = Timecode::new(10, 1)?;
        Ok(MediaEntry {
            path: PathBuf::from("source.mp4"),
            fingerprint: fingerprint()?,
            info: MediaInfo {
                container: "mov,mp4".to_owned(),
                duration,
                streams: vec![Stream::Video {
                    codec: "h264".to_owned(),
                    width,
                    height,
                    frame_rate: FrameRate::FPS_25,
                    pixel_format: "yuv420p".to_owned(),
                    color: None,
                }],
                sequence: None,
            },
            proxy,
            imported_at: 0,
        })
    }

    /// Le fichier qu'un proxy de `max_height` aurait dans `root`, écrit.
    fn written(root: &Path, max_height: u32) -> Result<PathBuf, Box<dyn StdError>> {
        let key = CacheKey {
            fingerprint: fingerprint()?,
            category: CacheCategory::Proxy { max_height },
        };
        let file = root.join(key.relative_path());
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&file, b"x")?;
        Ok(file)
    }

    /// Un répertoire à ce test, effacé par l'appelant.
    fn temp_dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
        let dir = std::env::temp_dir().join(format!("svarog-proxy-view-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn an_entry_without_a_proxy_has_no_view() -> TestResult {
        assert_eq!(entry(None, (1_920, 1_080))?.proxy_view(540), None);
        Ok(())
    }

    #[test]
    fn a_proxy_written_under_this_policy_is_read_at_its_derived_height() -> TestResult {
        let dir = temp_dir("courante")?;
        let file = written(&dir, 540)?;
        let view = entry(Some(file.clone()), (1_920, 1_080))?.proxy_view(540);
        assert_eq!(
            view,
            Some(ProxyView {
                path: file,
                height: 540
            })
        );
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_proxy_written_under_another_policy_is_ignored() -> TestResult {
        // Le fichier est un `proxy-540.mp4` bien réel ; c'est la
        // politique courante qui a été relevée à 1080 depuis. Dériver
        // sans lire le nom rendrait 1080 pour un fichier de 540 lignes :
        // un agrandissement muet, que le lecteur ne pourrait pas voir.
        let dir = temp_dir("relevee")?;
        let file = written(&dir, 540)?;
        assert_eq!(entry(Some(file), (1_920, 1_080))?.proxy_view(1_080), None);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_proxy_the_cache_has_evicted_is_no_longer_a_view() -> TestResult {
        let dir = temp_dir("evince")?;
        let file = written(&dir, 540)?;
        fs::remove_file(&file)?;
        assert_eq!(entry(Some(file), (1_920, 1_080))?.proxy_view(540), None);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_source_shorter_than_the_policy_keeps_its_own_lines() -> TestResult {
        // 480 lignes sous une politique de 540 : le proxy ne s'agrandit
        // pas (`proxy/command.rs`), et la vue le dit.
        let dir = temp_dir("petite")?;
        let file = written(&dir, 540)?;
        let small = entry(Some(file), (640, 480))?;
        assert_eq!(small.proxy_view(540).map(|view| view.height), Some(480));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
