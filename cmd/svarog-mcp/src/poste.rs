//! La sonde du poste, gardée d'un lancement à l'autre (SV-417).
//!
//! Le premier `preview` ou `render_start` d'un serveur interroge ffmpeg
//! (`-version`, `-filters`, `-encoders`), puis encode une trame avec chaque
//! encodeur matériel candidat : sept processus, trois secondes mesurées
//! sur le poste de développement, à chaque lancement — donc à chaque
//! réouverture d'un projet dans la fenêtre, alors que rien n'a changé.
//!
//! **Ce qu'elles ont lu se garde sous l'identité des binaires** : chemin,
//! taille et date de modification de `ffmpeg` et de `ffprobe`. Une mise à
//! jour de ffmpeg change au moins l'une ; tout se resonde alors, et se
//! réécrit. Un fichier qui ne se lit pas, d'une autre version de format ou
//! d'autres binaires est un absent. Un binaire dont la date ne se lit pas
//! n'a pas d'identité : rien ne se garde pour lui.
//!
//! Le pilote d'une carte graphique peut changer sans que ffmpeg change :
//! la liste d'encodeurs gardée resterait celle d'avant. Un rendu sur un
//! encodeur matériel disparu échoue et le dit ; vider le cache resonde.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use svarog_media::{BinariesError, BinariesParts, FfmpegBinaries};
use svarog_platform::config::Config;
use svarog_render::HardwareEncoders;

/// La version du format ; un fichier d'une autre est un absent.
const VERSION: u32 = 1;
/// Ce que l'interrogation de ffmpeg a lu.
const BINARIES: &str = "binaires.json";
/// Les encodeurs matériels que la sonde a retenus.
const ENCODERS: &str = "encodeurs.json";

/// L'identité d'un binaire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    path: PathBuf,
    size: u64,
    /// Date de modification, en nanosecondes depuis l'époque Unix.
    modified: u128,
}

/// Un fichier gardé : ce qu'il porte, et les binaires qui l'ont rendu.
#[derive(Serialize, Deserialize)]
struct Kept<T> {
    version: u32,
    binaries: Vec<Stamp>,
    value: T,
}

/// Le répertoire où la sonde se garde ; aucun, et rien ne se garde.
#[derive(Debug, Clone)]
pub struct Poste {
    dir: Option<PathBuf>,
}

impl Poste {
    pub const fn new(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }

    /// Les binaires que `config` désigne : ce qu'une interrogation passée
    /// des mêmes binaires a lu, sinon une interrogation, gardée.
    ///
    /// # Errors
    ///
    /// Celles de [`FfmpegBinaries::discover`].
    pub async fn binaries(&self, config: &Config) -> Result<FfmpegBinaries, BinariesError> {
        let (ffmpeg, ffprobe) = FfmpegBinaries::locate(config)?;
        let stamps = stamps(&[&ffmpeg, &ffprobe]);
        let kept = self.read::<BinariesParts>(BINARIES, stamps.as_deref());
        if let Some(binaries) = kept.and_then(|parts| FfmpegBinaries::from_parts(parts).ok()) {
            return Ok(binaries);
        }
        let binaries = FfmpegBinaries::probe(ffmpeg, ffprobe).await?;
        self.write(BINARIES, stamps, &binaries.parts());
        Ok(binaries)
    }

    /// Les encodeurs matériels de `binaries` : ceux qu'une sonde passée des
    /// mêmes binaires a retenus, sinon une sonde, gardée. Bloquant comme
    /// [`HardwareEncoders::detect`].
    pub fn encoders(&self, binaries: &FfmpegBinaries) -> HardwareEncoders {
        let stamps = stamps(&[binaries.ffmpeg(), binaries.ffprobe()]);
        if let Some(names) = self.read::<Vec<String>>(ENCODERS, stamps.as_deref()) {
            return HardwareEncoders::from_names(&names);
        }
        let encoders = HardwareEncoders::detect(binaries);
        self.write(ENCODERS, stamps, &encoders.names());
        encoders
    }

    /// Ce que `name` garde pour les binaires de `stamps`, s'il se lit.
    fn read<T: DeserializeOwned>(&self, name: &str, stamps: Option<&[Stamp]>) -> Option<T> {
        let bytes = fs::read(self.dir.as_ref()?.join(name)).ok()?;
        let kept: Kept<T> = serde_json::from_slice(&bytes).ok()?;
        (kept.version == VERSION && Some(kept.binaries.as_slice()) == stamps).then_some(kept.value)
    }

    /// Écrit `value` en `name` pour les binaires de `stamps`, à côté puis
    /// renommé : deux serveurs du même cache ne lisent jamais un fichier à
    /// moitié écrit.
    fn write<T: Serialize>(&self, name: &str, stamps: Option<Vec<Stamp>>, value: &T) {
        let (Some(dir), Some(binaries)) = (&self.dir, stamps) else {
            return;
        };
        let kept = Kept {
            version: VERSION,
            binaries,
            value,
        };
        let aside = dir.join(format!("{name}.{}.tmp", std::process::id()));
        let written = serde_json::to_vec(&kept)
            .map_err(std::io::Error::other)
            .and_then(|bytes| {
                fs::create_dir_all(dir)?;
                fs::write(&aside, bytes)?;
                fs::rename(&aside, dir.join(name))
            });
        // Une sonde qui ne se garde pas se refera au prochain lancement.
        if let Err(error) = written {
            tracing::debug!(%error, file = name, "sonde du poste non gardée");
        }
    }
}

/// L'identité de chaque binaire de `paths` ; aucune si l'un ne se lit pas.
fn stamps(paths: &[&Path]) -> Option<Vec<Stamp>> {
    paths
        .iter()
        .map(|path| {
            let meta = fs::metadata(path).ok()?;
            let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            Some(Stamp {
                path: path.to_path_buf(),
                size: meta.len(),
                modified: modified.as_nanos(),
            })
        })
        .collect()
}

#[cfg(all(test, unix))]
mod tests {
    use std::error::Error as StdError;
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Un faux ffmpeg qui note chacun de ses lancements dans `lancements`,
    /// à côté de lui : une version récente, les filtres requis, un
    /// encodeur matériel qui encode sa trame. `extra` change sa taille.
    const FAKE: &str = r#"#!/bin/sh
echo "$*" >> "$(dirname "$0")/lancements"
case "$*" in
  *-version*) echo "ffmpeg version 7.1.1 Copyright (c) 2000-2025" ;;
  *-filters*) for f in xfade acrossfade drawtext subtitles loudnorm scdet silencedetect concat amix; do echo " ... $f A->A filtre"; done ;;
  *-encoders*) echo " V....D h264_nvenc NVIDIA" ;;
esac
exit 0
"#;

    /// Un répertoire neuf, qui porte le faux `ffmpeg` et le faux `ffprobe`.
    fn fakes(name: &str, extra: &str) -> Result<PathBuf, Box<dyn StdError>> {
        let dir = std::env::temp_dir().join(format!("svarog-poste-{name}-{}", std::process::id()));
        // Absent au premier passage : rien à retirer n'est pas un échec.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        for program in ["ffmpeg", "ffprobe"] {
            write_fake(&dir.join(program), extra)?;
        }
        Ok(dir)
    }

    fn write_fake(path: &Path, extra: &str) -> Result<(), Box<dyn StdError>> {
        fs::write(path, format!("{FAKE}{extra}"))?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
        // Un processus voisin a pu hériter du descripteur qui l'écrivait :
        // l'exécuter échoue alors en « Text file busy » le temps qu'il
        // lance son propre programme (SV-385).
        for _ in 0..200 {
            match std::process::Command::new(path).arg("-pret").output() {
                Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                other => return Ok(other.map(drop)?),
            }
        }
        Err("faux ffmpeg jamais exécutable".into())
    }

    /// Les lancements notés depuis la création.
    fn launches(dir: &Path) -> usize {
        let noted = fs::read_to_string(dir.join("lancements")).unwrap_or_default();
        noted.lines().filter(|line| !line.contains("-pret")).count()
    }

    fn config(dir: &Path) -> Config {
        let mut config = Config::default();
        config.paths.ffmpeg = Some(dir.to_path_buf());
        config
    }

    /// LE CRITÈRE de SV-417 : la seconde sonde des mêmes binaires — un
    /// serveur relancé à la réouverture d'un projet — ne lance rien, et
    /// rend ce que la première a lu.
    ///
    /// La mutation qu'il tue : la sonde refaite à chaque lancement.
    #[tokio::test]
    async fn the_same_binaries_are_not_asked_twice() -> TestResult {
        let dir = fakes("memes", "")?;
        let poste = Poste::new(Some(dir.join("poste")));
        let first = poste.binaries(&config(&dir)).await?;
        let encoders = poste.encoders(&first);
        let asked = launches(&dir);
        let again = Poste::new(Some(dir.join("poste")));
        let second = again.binaries(&config(&dir)).await?;
        let kept = again.encoders(&second);
        let relaunched = launches(&dir) - asked;
        fs::remove_dir_all(&dir)?;
        assert!(
            asked >= 4,
            "version, filtres, encodeurs, une trame : {asked}"
        );
        assert_eq!(relaunched, 0);
        assert_eq!(second, first);
        assert_eq!(kept.names(), ["h264_nvenc"]);
        assert_eq!(kept, encoders);
        Ok(())
    }

    /// Un ffmpeg mis à jour est un autre ffmpeg : sa sonde se refait.
    ///
    /// La mutation qu'elle tue : une identité qui ne regarde que le
    /// chemin, et garde les filtres d'une version d'avant.
    #[tokio::test]
    async fn a_changed_ffmpeg_is_asked_again() -> TestResult {
        let dir = fakes("change", "")?;
        let poste = Poste::new(Some(dir.join("poste")));
        let first = poste.binaries(&config(&dir)).await?;
        poste.encoders(&first);
        write_fake(&dir.join("ffmpeg"), "# mis à jour\n")?;
        let asked = launches(&dir);
        let second = poste.binaries(&config(&dir)).await?;
        poste.encoders(&second);
        let relaunched = launches(&dir) - asked;
        fs::remove_dir_all(&dir)?;
        assert!(relaunched >= 4, "{relaunched} lancements");
        Ok(())
    }

    /// Un fichier gardé qui ne se lit pas est un absent : la sonde se
    /// refait, sans erreur.
    #[tokio::test]
    async fn an_unreadable_kept_probe_is_asked_again() -> TestResult {
        let dir = fakes("illisible", "")?;
        let poste = Poste::new(Some(dir.join("poste")));
        poste.binaries(&config(&dir)).await?;
        fs::write(dir.join("poste").join(BINARIES), "{\"version\":1,")?;
        let asked = launches(&dir);
        poste.binaries(&config(&dir)).await?;
        let relaunched = launches(&dir) - asked;
        fs::remove_dir_all(&dir)?;
        assert_eq!(relaunched, 3);
        Ok(())
    }
}
