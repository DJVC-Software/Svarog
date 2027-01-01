//! Les polices du poste, d'un nom de famille vers le fichier que
//! `drawtext` ouvre par `fontfile=`.
//!
//! Un calque texte nomme sa police comme le système la nomme —
//! `DejaVu Sans` —, et le graphe veut un fichier. Le compilateur ne cherche
//! rien : il lit cet index, ce qui le laisse pur et fixé par instantané
//! (`compile/text.rs`). Qui construit l'index décide de ce qu'il contient
//! — le poste par [`FontIndex::detect`], ou des couples nommés
//! (`FromIterator`) quand l'appelant tient déjà ses fichiers.
//!
//! L'option `font=` de `drawtext`, qui confierait le nom à fontconfig,
//! n'est pas une solution : sur ce poste (ffmpeg 9.0.1, construction
//! gyan.dev, `--enable-fontconfig`) toute option de police échoue par
//! « Fontconfig error: Cannot load default config file: File not found »,
//! et ffmpeg s'arrête. Sous Windows, les polices installées se lisent
//! donc dans le registre (`windows.rs`) ; ailleurs, dans `fc-list`
//! (`fontconfig.rs`), qui rend ce que la bibliothèque du poste connaît.
//!
//! Adaptateur, pas domaine (docs/INGENIERIE.md § 2.1), sur le modèle de
//! `hardware.rs` : [`FontIndex::detect`] lit le poste une fois, et ce qui
//! suit n'est plus qu'une table.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[cfg(not(windows))]
mod fontconfig;
mod metrics;
mod staged;
#[cfg(windows)]
mod windows;

/// Les polices du poste, par nom de famille.
///
/// La recherche ignore la casse et les blancs de bord : `DejaVu Sans`,
/// `dejavu sans` et le même nom entouré d'espaces désignent la même
/// police. La valeur par défaut est vide — aucun calque texte ne s'y
/// résout —, ce que veut un appelant qui ne lit pas le poste.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontIndex {
    // Clé : la famille repliée par `key`, jamais le nom tel qu'il a été
    // donné, pour que la recherche n'ait rien à replier de son côté.
    files: BTreeMap<String, PathBuf>,
}

impl FontIndex {
    /// Lit les polices installées sur ce poste.
    ///
    /// Jamais d'erreur : un poste dont les polices ne se lisent pas —
    /// registre fermé, `fc-list` absent — rend un index vide, et c'est le
    /// compilateur qui refuse le calque par
    /// [`Error::FontNotFound`](crate::Error::FontNotFound). Ce qui a été
    /// trouvé se lit en `debug`.
    ///
    /// Bloquant : une lecture du registre sous Windows, un processus
    /// `fc-list` ailleurs. Un appelant asynchrone l'appelle hors du fil de
    /// l'exécuteur (`tokio::task::spawn_blocking`).
    #[must_use]
    pub fn detect() -> Self {
        #[cfg(windows)]
        let found = windows::installed();
        #[cfg(not(windows))]
        let found = fontconfig::installed();
        let index: Self = found.into_iter().collect();
        tracing::debug!(families = index.files.len(), "polices du poste");
        index
    }

    /// Le fichier de `family`, s'il y en a un.
    #[must_use]
    pub fn resolve(&self, family: &str) -> Option<&Path> {
        self.files.get(&key(family)).map(PathBuf::as_path)
    }

    /// Les mesures de la police de `family` (SV-478), l'avance des
    /// caractères de `text` comprise ; `None` si la famille est inconnue ou
    /// si son fichier ne se lit pas. Bloquant : le fichier se lit.
    #[must_use]
    pub fn metrics(&self, family: &str, text: &str) -> Option<crate::FaceMetrics> {
        metrics::read(self.resolve(family)?, text)
    }

    /// Les mesures de la police `family` des sous-titres `srt` (SV-479) :
    /// celles de leurs caractères, et de leurs capitales, qu'un karaoké en
    /// capitales écrit sans que le `.srt` les porte. Sans police, des
    /// mesures vides : libass mesure seul. Bloquant : le fichier se lit.
    #[must_use]
    pub fn caption_face(&self, family: &str, srt: &str) -> crate::FaceMetrics {
        let glyphs = format!("{srt}{}", srt.to_uppercase());
        self.metrics(family, &glyphs).unwrap_or_default()
    }

    /// Le fichier gras de `family` (SV-423), s'il est **un autre** que
    /// celui de la famille.
    ///
    /// Le poste le nomme `<famille> Bold` : fontconfig par le style qu'il
    /// déclare (`fontconfig.rs`), le registre de Windows dans le nom de la
    /// police. Une police variable déclare son gras sur le fichier de sa
    /// graisse normale, que `drawtext` ouvre à sa valeur par défaut :
    /// ce fichier-là ne dessinerait pas plus gras, et `None` le dit.
    #[must_use]
    pub fn resolve_bold(&self, family: &str) -> Option<&Path> {
        let bold = self.resolve(&format!("{} Bold", family.trim()))?;
        (self.resolve(family) != Some(bold)).then_some(bold)
    }
}

/// Deux noms de famille désignent la même police s'ils ne diffèrent que
/// par la casse ou les blancs de bord ; le registre écrit « Arial », un
/// projet peut porter « arial ».
fn key(family: &str) -> String {
    family.trim().to_lowercase()
}

impl<F, P> FromIterator<(F, P)> for FontIndex
where
    F: AsRef<str>,
    P: Into<PathBuf>,
{
    /// Le premier fichier donné pour une famille est celui qu'elle garde :
    /// les polices de la machine passent avant celles de la session
    /// (`windows.rs`), et un appelant qui pose les siennes les pose
    /// d'abord.
    fn from_iter<I: IntoIterator<Item = (F, P)>>(families: I) -> Self {
        let mut files = BTreeMap::new();
        for (family, path) in families {
            files
                .entry(key(family.as_ref()))
                .or_insert_with(|| path.into());
        }
        Self { files }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> FontIndex {
        [
            ("DejaVu Sans", "/usr/share/fonts/DejaVuSans.ttf"),
            ("Arial", r"C:\Windows\Fonts\arial.ttf"),
        ]
        .into_iter()
        .collect()
    }

    #[test]
    fn a_family_resolves_to_the_file_it_was_given() {
        assert_eq!(
            index().resolve("Arial"),
            Some(Path::new(r"C:\Windows\Fonts\arial.ttf"))
        );
    }

    #[test]
    fn the_case_and_the_edge_blanks_of_a_family_do_not_matter() {
        let index = index();
        for asked in [
            "DejaVu Sans",
            "dejavu sans",
            "DEJAVU SANS",
            "  DejaVu Sans\t",
        ] {
            assert_eq!(
                index.resolve(asked),
                Some(Path::new("/usr/share/fonts/DejaVuSans.ttf")),
                "{asked:?}"
            );
        }
    }

    #[test]
    fn an_unknown_family_resolves_to_nothing() {
        assert_eq!(index().resolve("Comic Sans MS"), None);
        assert_eq!(index().resolve(""), None);
        assert_eq!(FontIndex::default().resolve("Arial"), None);
    }

    #[test]
    fn a_bold_face_resolves_when_its_file_differs() {
        let index: FontIndex = [
            ("Carlito", "Carlito-Regular.ttf"),
            ("Carlito Bold", "Carlito-Bold.ttf"),
            ("Noto Sans", "NotoSans[wght].ttf"),
            ("Noto Sans Bold", "NotoSans[wght].ttf"),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            index.resolve_bold("carlito "),
            Some(Path::new("Carlito-Bold.ttf"))
        );
        assert_eq!(index.resolve_bold("Noto Sans"), None, "une police variable");
        assert_eq!(index.resolve_bold("Arial"), None);
    }

    #[test]
    fn the_first_file_of_a_family_is_the_one_kept() {
        let index: FontIndex = [("Arial", "premier.ttf"), ("arial", "second.ttf")]
            .into_iter()
            .collect();
        assert_eq!(index.resolve("Arial"), Some(Path::new("premier.ttf")));
    }
}
