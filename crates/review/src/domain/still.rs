//! Deux gestes pour publier (SV-448) : l'image de la timeline enregistrée
//! au cadre entier du projet, par `preview` avec `output`, et les
//! chapitres `YouTube` des marqueurs nommés, copiés pour la description de
//! la vidéo.
//!
//! **L'image est un appel du bureau**, comme la description d'un média :
//! elle attend son tour, et son refus se dit comme celui d'un geste.
//!
//! **L'image porte les sous-titres que la fenêtre montre** (SV-455) : la
//! langue lue en dernier part avec l'appel, et le serveur les incruste
//! comme l'export s'ils le sont, ou n'y touche pas s'ils sont livrés à
//! côté. La fenêtre ne sait pas quelles langues le projet porte
//! (`subtitles.rs`) : sans langue lue, l'image n'en porte aucune.
//!
//! **Les chapitres ne demandent rien au serveur** : la scène porte les
//! marqueurs et la durée, et la liste est celle que `timeline_inspect`
//! rend avec `chapters`, faite par la même fonction du domaine
//! ([`youtube_chapters`]). Ce qui empêcherait `YouTube` de l'afficher se dit
//! sans empêcher la copie.

use std::path::PathBuf;

use svarog_timeline::{ChapterWarning, Timecode, youtube_chapters};

use super::desk::Flight;
use super::{Call, Desk, Phase, Review};

/// L'image de la timeline à enregistrer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Still {
    /// L'instant de la tête de lecture.
    pub at: Timecode,
    /// Le fichier PNG à écrire.
    pub output: PathBuf,
    /// La langue des sous-titres que la fenêtre montre, s'il y en a.
    pub language: Option<String>,
}

/// Ce que le dernier enregistrement ou la dernière copie laissent à dire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// L'image est écrite dans ce fichier.
    Saved(PathBuf),
    /// Les chapitres sont copiés : combien, et ce que `YouTube` refuserait.
    Chapters {
        /// Le nombre de chapitres copiés.
        count: usize,
        /// Ce que `YouTube` refuserait de la liste.
        warnings: Vec<ChapterWarning>,
    },
}

impl Review {
    /// Fait écrire l'image de la timeline à `at` dans `output` : rend
    /// l'appel à envoyer, que la fenêtre tient désormais pour en vol.
    ///
    /// `None` sans scène montrée, ou tant qu'un appel attend sa réponse.
    #[must_use]
    pub fn save_still(&mut self, at: Timecode, output: PathBuf) -> Option<Call> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        let language = desk.subtitles().map(|shown| shown.language().to_owned());
        let still = Still {
            at,
            output,
            language,
        };
        let call = desk.start(Flight::Saving).then_some(Call::Still(still));
        self.follow.sent(call)
    }

    /// Les chapitres de la scène montrée, le texte à copier ; ce qu'ils
    /// laissent à dire est noté au bureau. `None` sans scène montrée.
    pub fn copy_chapters(&mut self) -> Option<String> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        let scene = desk.scene();
        let marks = scene.pins().iter().map(|pin| (pin.at, pin.label.as_str()));
        let listed = youtube_chapters(marks, scene.facts().duration);
        desk.aside.note = Some(Note::Chapters {
            count: listed.chapters.len(),
            warnings: listed.warnings,
        });
        Some(listed.text)
    }
}

impl Desk {
    /// Ce que le dernier enregistrement de l'image ou la dernière copie des
    /// chapitres laissent à dire ; `None` après tout autre appel.
    #[must_use]
    pub fn note(&self) -> Option<&Note> {
        self.aside.note.as_ref()
    }
}
