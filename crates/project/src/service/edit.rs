//! Ce qui change le projet ouvert : une commande de montage, un import de
//! média — et la sauvegarde automatique qui suit l'une comme l'autre.
//!
//! Une commande passe par une fermeture plutôt que par un accès en
//! écriture à l'[`Editor`] : la sauvegarde automatique doit suivre *chaque*
//! commande (SV-114), et un éditeur prêté en écriture laisserait cette
//! obligation à la discipline de l'appelant. Ce qui est refusé n'écrit
//! rien — la timeline ne garde rien d'une opération refusée, et il n'y a
//! donc rien de neuf à garder.
//!
//! L'import tire son identifiant du générateur de la timeline
//! (`Editor::ids_mut`) : c'est le seul du projet, et l'index le rend sans
//! en consommer quand il reconnaît le contenu.
//!
//! **La révision du service se juge sur ce qui a changé, pas sur ce que
//! l'appel rend.** Une commande peut écrire puis refuser — un parcours
//! d'historique entamé —, et un import peut indexer le média puis échouer
//! sur son proxy ou sa vignette : les deux ont changé ce que le service
//! sert. À l'inverse, une commande qui aboutit sans rien écrire, ou le
//! réimport d'un contenu déjà indexé au même chemin, n'ont rien changé.
//! D'où la révision de l'[`Editor`] et l'index comparés avant et après,
//! succès ou refus.

use std::path::Path;
use std::time::Instant;

use svarog_media::{ImportReport, MediaIndex, is_sequence};
use svarog_timeline::{Editor, Error as TimelineError, FrameRate};

use crate::error::Error;

use super::{ProjectService, Session, advance};

impl ProjectService {
    /// Applique `run` au montage du projet ouvert, puis pose la sauvegarde
    /// automatique si son intervalle est écoulé.
    ///
    /// `run` reçoit l'[`Editor`] : chaque opération de montage y a sa
    /// méthode, et [`Editor::undo`] et [`Editor::redo`] les défont et les
    /// refont.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert ;
    /// [`Error::Command`] si le domaine refuse l'opération, rien n'étant
    /// alors écrit par elle ; [`Error::Json`] et [`Error::Unwritable`] si
    /// la sauvegarde automatique ne s'écrit pas, l'opération étant alors
    /// faite et la commande suivante réessayant.
    ///
    /// La révision du service avance si `run` a écrit, refus ou non : une
    /// fermeture qui enchaîne plusieurs opérations peut refuser après en
    /// avoir fait une. Elle avance avant la sauvegarde automatique, dont
    /// l'échec n'efface pas l'écriture.
    pub fn command<T>(
        &mut self,
        run: impl FnOnce(&mut Editor) -> Result<T, TimelineError>,
    ) -> Result<T, Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        let editor = &mut session.project.editor;
        let before = editor.revision();
        let done = run(editor);
        if editor.revision() != before {
            advance(&mut self.revision);
        }
        let done = done.map_err(|source| Error::Command { source })?;
        record(session, self.media.index())?;
        Ok(done)
    }

    /// Importe le média en `path` dans le projet ouvert — sonde,
    /// empreinte, entrée dans l'index, proxy et vignette selon la
    /// politique du service des médias —, puis pose la sauvegarde
    /// automatique.
    ///
    /// L'identifiant vient du générateur de la timeline ; un contenu déjà
    /// indexé garde le sien et n'en consomme pas, et prend ce chemin.
    ///
    /// Bloque le fil appelant le temps de la sonde et des encodages.
    ///
    /// La révision du service avance si l'index a changé, refus ou non :
    /// un média indexé dont le proxy ou la vignette échoue reste dans
    /// l'index. Le réimport d'un contenu déjà indexé, au chemin qu'il
    /// porte déjà, ne change rien et ne l'avance pas.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert ;
    /// [`Error::Media`] sur tout échec de l'import, le média restant
    /// indexé si l'échec suit la sonde et l'empreinte ; [`Error::Json`] et
    /// [`Error::Unwritable`] si la sauvegarde automatique ne s'écrit pas,
    /// le média étant alors importé.
    pub fn import_media(&mut self, path: &Path) -> Result<ImportReport, Error> {
        self.import_media_at(path, None)
    }

    /// [`ProjectService::import_media`], une suite d'images (SV-433) lue
    /// à `frame_rate` — à la cadence de la timeline sans elle, celle où
    /// un rendu Blender du projet a été fait. `frame_rate` est sans effet
    /// sur un fichier, dont la cadence est dans le conteneur.
    ///
    /// `path` est une suite quand [`svarog_media::is_sequence`] le dit :
    /// un motif `…/%05d.png`, ou un dossier.
    ///
    /// # Errors
    ///
    /// Celles de [`ProjectService::import_media`].
    pub fn import_media_at(
        &mut self,
        path: &Path,
        frame_rate: Option<FrameRate>,
    ) -> Result<ImportReport, Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        // Une copie de l'index par import : des dizaines d'entrées, à côté
        // d'une sonde qui lance un processus.
        let before = self.media.index().clone();
        let editor = &mut session.project.editor;
        let rate = frame_rate.unwrap_or_else(|| editor.timeline().settings().frame_rate());
        let imported = if is_sequence(path) {
            self.media.import_sequence(editor.ids_mut(), path, rate)
        } else {
            self.media.import(editor.ids_mut(), path)
        };
        if *self.media.index() != before {
            advance(&mut self.revision);
        }
        let report = imported.map_err(|source| Error::Media { source })?;
        record(session, self.media.index())?;
        Ok(report)
    }
}

/// La sauvegarde automatique après une commande, à l'instant où elle vient
/// de passer : l'horloge est à l'appelant (ADR 0005), et l'appelant, ici,
/// c'est le service. Un [`Instant`] monotone, non une date du système :
/// un intervalle mesuré sur une horloge qui recule figerait les écritures
/// ou les ferait toutes partir d'un coup.
///
/// Les deux champs de la session s'empruntent séparément : la sauvegarde
/// automatique s'écrit pendant qu'elle lit les pièces du projet.
pub(super) fn record(session: &mut Session, media: &MediaIndex) -> Result<(), Error> {
    session
        .autosave
        .record(session.project.parts(media), Instant::now())
}
