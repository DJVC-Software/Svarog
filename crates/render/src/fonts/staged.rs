//! Les polices d'un script ASS posées à côté de lui (SV-520), pour que
//! libass dessine le sous-titre dans le fichier même que l'index donne au
//! calque texte.
//!
//! libass ne lit pas l'index : il demande la famille au système
//! (fontconfig, DirectWrite), qui ne la connaît pas toujours. Sous
//! Windows, une police déclarée pour la session dans le registre se lit
//! dans l'index et reste inconnue de libass, qui se rabat sur Arial sans
//! rien dire. Le filtre `subtitles` lit donc d'abord le dossier
//! `fontsdir` (`compile/subtitles.rs`), et ce dossier ne contient que les
//! fichiers de la famille du style : y poser le dossier des polices du
//! système ferait lire à libass chacune d'elles en mémoire.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::compile::caption_fonts;

use super::FontIndex;

impl FontIndex {
    /// Copie les fichiers de `family`, sa graisse normale et son gras s'il
    /// en a un à part, dans le dossier où le filtre `subtitles` cherche
    /// les polices de `script`, et rend ce dossier.
    ///
    /// Une famille que l'index ne connaît pas ne pose rien : libass la
    /// demande alors au système, comme avant.
    ///
    /// # Errors
    ///
    /// Ce qui a empêché de créer le dossier ou d'y copier un fichier.
    pub fn stage(&self, family: &str, script: &Path) -> io::Result<PathBuf> {
        let dir = caption_fonts(script);
        let files = [self.resolve(family), self.resolve_bold(family)];
        let mut written: Vec<PathBuf> = Vec::new();
        for file in files.into_iter().flatten() {
            let Some(name) = file.file_name() else {
                continue;
            };
            let copy = dir.join(name);
            // Un gras du même nom de fichier, d'un autre dossier,
            // écraserait la graisse normale : libass garde celle-ci.
            if written.contains(&copy) {
                continue;
            }
            fs::create_dir_all(&dir)?;
            fs::copy(file, &copy)?;
            written.push(copy);
        }
        Ok(dir)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn scratch(name: &str) -> io::Result<PathBuf> {
        let dir =
            std::env::temp_dir().join(format!("svarog-polices-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// LE CRITÈRE : les fichiers de la famille, normal et gras, arrivent
    /// à l'octet près dans le dossier que le filtre lit, et rien d'autre.
    ///
    /// La mutation qu'elle tue : un script sans dossier de polices, que
    /// libass dessinait dans la police de repli du système (SV-520).
    #[test]
    fn the_regular_and_bold_files_of_the_family_land_beside_the_script() -> TestResult {
        let dir = scratch("famille")?;
        let (regular, bold) = (dir.join("Essai-Regular.ttf"), dir.join("Essai-Bold.ttf"));
        fs::write(&regular, b"normal")?;
        fs::write(&bold, b"gras")?;
        fs::write(dir.join("Autre.ttf"), b"autre")?;
        let index: FontIndex = [
            ("Essai", &regular),
            ("Essai Bold", &bold),
            ("Autre", &dir.join("Autre.ttf")),
        ]
        .into_iter()
        .collect();
        let script = dir.join("sous-titres.ass");
        let staged = index.stage("essai", &script)?;
        assert_eq!(staged, dir.join("sous-titres.fonts"));
        let mut names: Vec<_> = fs::read_dir(&staged)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<Result<_, _>>()?;
        names.sort();
        assert_eq!(names, ["Essai-Bold.ttf", "Essai-Regular.ttf"]);
        assert_eq!(fs::read(staged.join("Essai-Regular.ttf"))?, b"normal");
        assert_eq!(fs::read(staged.join("Essai-Bold.ttf"))?, b"gras");
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn an_unknown_family_stages_nothing() -> TestResult {
        let dir = scratch("inconnue")?;
        let staged = FontIndex::default().stage("Inconnue", &dir.join("sr.ass"))?;
        assert!(!staged.exists(), "{}", staged.display());
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
