//! L'affiche d'un projet (SV-415) : l'image du moniteur que la fenêtre
//! montrait quand le projet s'est fermé, réduite, gardée dans le cache de
//! Svarog, et que l'accueil montre à côté du projet récent.
//!
//! **Une affiche se nomme par une empreinte du chemin du projet** :
//! FNV-1a sur 64 bits, écrite en hexadécimal. Elle doit rester la même
//! d'une version de Svarog à l'autre, ce que le hachage de la bibliothèque
//! standard ne promet pas.
//!
//! **Une image toute noire ne remplace pas une affiche** : un montage dont
//! la tête est restée au début, sur un fondu au noir, laisserait sinon une
//! case noire là où l'affiche d'avant montrait quelque chose.

use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

use egui::ColorImage;

use crate::album::{encode_png, reduced};
use crate::domain::{ProjectPath, Shot};

/// La hauteur d'une affiche, en pixels : deux fois sa case sur l'accueil,
/// pour un écran à haute densité.
const HEIGHT: usize = 180;

/// Sous ce niveau, sur 255, aucun pixel ne se voit : l'image est noire.
const DARK: u8 = 12;

/// Le fichier de l'affiche de `project` dans `dir`.
pub(crate) fn file(dir: &Path, project: &ProjectPath) -> PathBuf {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in project.as_str().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    dir.join(format!("{hash:016x}.png"))
}

/// Garde `shot` comme affiche de `project` dans `dir`, réduite ; rien
/// pour une image toute noire. La fenêtre l'appelle à sa fermeture ; une
/// capture de l'accueil, pour y montrer des affiches sans monter.
///
/// # Errors
///
/// Le répertoire ou le fichier qui ne s'écrit pas.
pub fn keep(dir: &Path, project: &ProjectPath, shot: &Shot) -> io::Result<()> {
    let lit = shot
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[..3].iter().any(|channel| *channel > DARK));
    if !lit {
        return Ok(());
    }
    let (size, rgba) = reduced(shot, HEIGHT);
    fs::create_dir_all(dir)?;
    fs::write(file(dir, project), encode_png(size, &rgba)?)
}

/// L'affiche de `project` dans `dir`, si elle y est et se lit.
pub(crate) fn read(dir: &Path, project: &ProjectPath) -> Option<ColorImage> {
    let bytes = fs::read(file(dir, project)).ok()?;
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgba).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    rgba.truncate(info.buffer_size());
    let size = [info.width as usize, info.height as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, &rgba))
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::error::Error as StdError;

    use svarog_timeline::Timecode;

    use super::{file, keep, read};
    use crate::domain::{ProjectPath, Shot};

    type TestResult = Result<(), Box<dyn StdError>>;

    fn shot(level: u8) -> Shot {
        Shot {
            at: Timecode::ZERO,
            width: 32,
            height: 18,
            rgba: [level, level / 2, 40, 255].repeat(32 * 18),
        }
    }

    fn dir(name: &str) -> std::path::PathBuf {
        env::temp_dir().join(format!("svarog-affiches-{name}-{}", std::process::id()))
    }

    #[test]
    fn a_kept_poster_reads_back_at_its_size() -> TestResult {
        let dir = dir("relue");
        let project = ProjectPath::new(env::temp_dir().join("Essai.svarog"))?;
        keep(&dir, &project, &shot(200))?;
        let read = read(&dir, &project).ok_or("aucune affiche relue")?;
        assert_eq!(read.size, [32, 18]);
        assert_eq!(read.pixels[0].r(), 200);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    /// La mutation qu'il tue : une image noire qui écrase l'affiche.
    #[test]
    fn a_black_frame_keeps_the_poster_before_it() -> TestResult {
        let dir = dir("noire");
        let project = ProjectPath::new(env::temp_dir().join("Noir.svarog"))?;
        keep(&dir, &project, &shot(200))?;
        let black = Shot {
            rgba: [0, 0, 0, 255].repeat(32 * 18),
            ..shot(0)
        };
        keep(&dir, &project, &black)?;
        let read = read(&dir, &project).ok_or("aucune affiche relue")?;
        assert_eq!(read.pixels[0].r(), 200);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn two_projects_have_two_posters() -> TestResult {
        let dir = dir("deux");
        let one = ProjectPath::new(env::temp_dir().join("Un.svarog"))?;
        let two = ProjectPath::new(env::temp_dir().join("Deux.svarog"))?;
        assert_ne!(file(&dir, &one), file(&dir, &two));
        assert_eq!(read(&dir, &one), None);
        Ok(())
    }
}
