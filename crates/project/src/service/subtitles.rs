//! Les sous-titres du projet ouvert : attacher une piste, relire la sienne.
//!
//! **L'index est dans le projet, le texte à côté.** Attacher écrit le
//! `.srt` dans `<projet>.svarog.d/subtitles/<langue>.srt`
//! (`io/sibling.rs`) puis range la piste sous sa langue ; relire rouvre ce
//! fichier. Le projet ne porte jamais le texte : il serait recopié à
//! chaque sauvegarde automatique, c'est-à-dire après chaque commande
//! d'édition.
//!
//! **Le texte est jugé, jamais réécrit.** Le lecteur `SubRip` du domaine
//! de la parole (SV-097) dit si c'en est, et la transcription qu'il rend
//! est jetée : `Transcript::from_srt` suivi de `Transcript::to_srt` n'est
//! pas l'identité — la marque d'ordre d'octets, les fins de ligne Windows,
//! les numéros et le repli à quarante-deux colonnes changeraient —, et une
//! relecture qui ne rend pas ce qu'on a donné n'est pas une relecture. Ce
//! qui est écrit est donc l'octet reçu ; ce qui est refusé ne touche pas
//! le disque.
//!
//! Jugé **ici** et non à la frontière qui appelle : le lecteur est déjà
//! une dépendance de ce crate, et un `.srt` que le rendu ne sait pas lire
//! échouerait des minutes plus tard, loin de l'appel fautif — pour la CLI
//! et pour une passe de localisation comme pour un outil MCP.
//!
//! **Aucune sauvegarde automatique ici.** Attacher n'est pas une commande
//! de montage : rien n'entre dans l'historique de l'[`Editor`], et
//! `Autosave::record` ne suit que ce qui y entre. La piste attachée est
//! dans le projet ouvert ; c'est `save` qui la met dans le fichier.

use std::fs;
use std::path::{Path, PathBuf};

use svarog_speech::{Error as SpeechError, LanguageTag, Transcript};

use crate::error::Error;
use crate::io::sibling;
use crate::subtitles::SubtitleTrack;

use super::{ProjectService, Session, advance};

impl ProjectService {
    /// Attache `srt` au projet ouvert sous `language` et `track`, et rend
    /// le fichier écrit.
    ///
    /// Le répertoire est créé s'il manque ; une piste déjà attachée à
    /// cette langue est remplacée, texte et mode. La révision du service
    /// avance à chaque attache, le texte étant réécrit même identique.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert ;
    /// [`Error::InvalidSubtitles`] si `srt` n'est pas du `SubRip`, rien
    /// n'étant alors écrit ; [`Error::Unwritable`] si le répertoire ou le
    /// fichier ne s'écrivent pas, la piste n'étant alors pas attachée.
    pub fn attach_subtitles(
        &mut self,
        language: LanguageTag,
        track: SubtitleTrack,
        srt: &str,
    ) -> Result<PathBuf, Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        // Avant le chemin comme avant l'écriture : un texte refusé ne doit
        // pas laisser de fichier derrière lui.
        check_srt(&language, srt)?;
        let path = sibling::subtitle_file(&session.project.path, &language);
        write_beside(&path, srt)?;
        // Après l'écriture : une piste dans l'index dont le fichier
        // n'existe pas ferait échouer le rendu des minutes plus tard.
        session.project.subtitles.insert(language, track);
        advance(&mut self.revision);
        Ok(path)
    }

    /// La piste attachée sous `language` ; `None` si aucune ne l'est.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn subtitles(&self, language: &LanguageTag) -> Result<Option<&SubtitleTrack>, Error> {
        Ok(self.session()?.project.subtitles.get(language))
    }

    /// Les langues attachées, dans l'ordre de leurs étiquettes.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn subtitle_languages(&self) -> Result<Vec<&LanguageTag>, Error> {
        Ok(self.session()?.project.subtitles.keys().collect())
    }

    /// Le fichier qui porte le `.srt` attaché sous `language` ; `None` si
    /// aucune piste ne l'est.
    ///
    /// Le chemin, et non le texte : un rendu incrusté donne le fichier à
    /// ffmpeg, et un rendu à côté le recopie. Le charger en mémoire pour
    /// le réécrire ailleurs serait un détour, et c'est le seul point par
    /// lequel ce chemin dérivé sorte du crate — il n'est écrit nulle part.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn subtitle_file(&self, language: &LanguageTag) -> Result<Option<PathBuf>, Error> {
        let session = self.session()?;
        Ok(session
            .project
            .subtitles
            .contains_key(language)
            .then(|| sibling::subtitle_file(&session.project.path, language)))
    }

    /// Le `.srt` attaché sous `language`, relu du disque ; `None` si
    /// aucune piste n'est attachée à cette langue.
    ///
    /// Relu à chaque appel, et non gardé en mémoire à l'attache : le
    /// fichier est dans le répertoire frère du projet, qu'une autre passe
    /// — la localisation, une correction à la main — peut réécrire.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert ;
    /// [`Error::Unreadable`] si la piste est attachée mais que son fichier
    /// ne se lit pas.
    pub fn subtitle_srt(&self, language: &LanguageTag) -> Result<Option<String>, Error> {
        let session = self.session()?;
        if !session.project.subtitles.contains_key(language) {
            return Ok(None);
        }
        let path = sibling::subtitle_file(&session.project.path, language);
        fs::read_to_string(&path)
            .map(Some)
            .map_err(|source| Error::Unreadable { path, source })
    }

    /// La session ouverte, ou [`Error::NoProject`].
    fn session(&self) -> Result<&Session, Error> {
        self.open.as_ref().ok_or(Error::NoProject)
    }
}

/// Refuse `srt` s'il n'est pas du `SubRip`.
///
/// La transcription lue est jetée : c'est le verdict qu'on veut, pas la
/// forme que le domaine réécrirait. La langue ne change rien à ce que le
/// lecteur accepte — SRT ne la dit pas — mais `Transcript` en porte une,
/// et c'est celle de la piste.
fn check_srt(language: &LanguageTag, srt: &str) -> Result<(), Error> {
    Transcript::from_srt(language.clone(), srt)
        .map(|_| ())
        .map_err(|refusal| match refusal {
            SpeechError::SubtitleSyntax { line, reason } => Error::InvalidSubtitles {
                line: Some(line),
                reason,
            },
            // Le lecteur bâtit aussi des segments, qui ont leurs propres
            // règles : leur refus ne situe pas de ligne, et sa phrase est
            // ce qu'il y a à dire.
            other => Error::InvalidSubtitles {
                line: None,
                reason: other.to_string(),
            },
        })
}

/// Écrit `srt` en `path`, son répertoire créé s'il manque.
///
/// Pas d'écriture atomique ici, à la différence du fichier de projet : ce
/// fichier-là n'a pas de version précédente à préserver, et un écrasement
/// à moitié fait se rejoue en rappelant l'outil.
fn write_beside(path: &Path, srt: &str) -> Result<(), Error> {
    let unwritable = |target: &Path| {
        let target = target.to_path_buf();
        move |source| Error::Unwritable {
            path: target,
            source,
        }
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(unwritable(dir))?;
    }
    fs::write(path, srt).map_err(unwritable(path))
}
