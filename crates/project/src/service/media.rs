//! Ce que le projet ouvert laisse lire de ses médias : l'index que le
//! service des médias porte, la vignette d'un de ses médias, sa forme
//! d'onde (SV-395), son rythme (SV-432) et sa piste audio (SV-451).
//!
//! Ces lectures ne changent pas le projet et ne posent donc pas de
//! sauvegarde automatique — ce qui importe est dans `edit.rs`. Le refus
//! qu'elles rendent est celui du domaine des médias, tel quel : c'est le
//! même que celui que [`ProjectService::media`] laisse déjà atteindre par
//! [`MediaService::info`], et l'envelopper dans [`Error::Media`] lui
//! mettrait « importer un média » devant une lecture.
//!
//! Sans projet ouvert, l'index servi est vide (`session.rs`) : une
//! vignette y est un média inconnu. C'est à l'appelant de dire qu'aucun
//! projet n'est ouvert s'il veut le dire — [`ProjectService::editor`] le
//! rend.

use std::path::PathBuf;

use svarog_media::{
    AudioSpec, Beats, Error as MediaError, MediaService, Peak, Sampling, Thumbnail,
};
use svarog_timeline::MediaId;

use super::ProjectService;

impl ProjectService {
    /// Le service des médias, en lecture : son index est celui du projet
    /// ouvert, vide quand il n'y en a pas.
    #[must_use]
    pub const fn media(&self) -> &MediaService {
        &self.media
    }

    /// La vignette du média `id`, par le cache du service — refaite s'il
    /// l'a évincée ; `None` quand le média n'a pas d'image.
    ///
    /// Bloque le fil appelant le temps de l'encodage quand le cache doit
    /// la refaire.
    ///
    /// # Errors
    ///
    /// Celles de [`MediaService::thumbnail`] :
    /// [`MediaError::UnknownMedia`] si l'index ne connaît pas `id`, celles
    /// du port et du cache si elle ne se refait pas.
    pub fn media_thumbnail(&mut self, id: MediaId) -> Result<Option<Thumbnail>, MediaError> {
        self.media.thumbnail(id)
    }

    /// Les pics audio du média `id` sur `sampling`, par le cache du
    /// service — écrits s'il ne les tient pas.
    ///
    /// Bloque le fil appelant le temps du décodage quand le cache doit les
    /// écrire.
    ///
    /// # Errors
    ///
    /// Celles de [`MediaService::waveform`] : [`MediaError::UnknownMedia`]
    /// si l'index ne connaît pas `id`, [`MediaError::Unsupported`] pour un
    /// média sans son, celles du port et du cache sinon.
    pub fn media_waveform(
        &mut self,
        id: MediaId,
        sampling: Sampling,
    ) -> Result<Vec<Peak>, MediaError> {
        self.media.waveform(id, sampling)
    }

    /// Le rythme de tout le média `id` (SV-432), par le cache du service —
    /// analysé s'il ne le tient pas.
    ///
    /// # Errors
    ///
    /// Celles de [`MediaService::beats`] : [`MediaError::UnknownMedia`]
    /// si l'index ne connaît pas `id`, [`MediaError::Unsupported`] pour un
    /// média sans son, celles du port et du cache sinon.
    pub fn media_beats(&mut self, id: MediaId) -> Result<Beats, MediaError> {
        self.media.beats(id)
    }

    /// Le fichier de la piste audio du média `id` sous la forme `spec`
    /// (SV-451), par le cache du service — extrait s'il ne le tient pas.
    ///
    /// # Errors
    ///
    /// Celles de [`MediaService::audio`] : [`MediaError::UnknownMedia`]
    /// si l'index ne connaît pas `id`, [`MediaError::Unsupported`] pour un
    /// média sans son, celles du port et du cache sinon.
    pub fn media_audio(&mut self, id: MediaId, spec: AudioSpec) -> Result<PathBuf, MediaError> {
        self.media.audio(id, spec)
    }
}
