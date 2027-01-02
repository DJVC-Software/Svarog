//! Le son du montage, rendu et attendu (SV-450) : ce que le contrôle du
//! mix mesure.
//!
//! **Le même fichier que la lecture** : le son seul de `play`, nommé par
//! l'empreinte de ce que le mix lit, sous `playback/sound/`. Un montage
//! que la fenêtre a déjà lu se mesure sans rien rendre ; sinon, le son se
//! rend par la file, comme pour `play`, et la lecture qui suit le trouve
//! fini. C'est le vrai mix — volumes, fondus, effets, ducking —, encodé
//! comme la lecture l'entend.
//!
//! **L'appel attend la fin du rendu**, en interrogeant la file à
//! [`POLL`] : l'agent veut ses alertes en une réponse, et le son d'un
//! épisode court se rend en une ou deux secondes.

use std::path::PathBuf;
use std::time::Duration;

use svarog_render::RenderQueue;

use crate::error::{ToolError, ToolFailure};
use crate::server::SvarogServer;
use crate::tools::blocking::off_the_executor;

use super::take::{Cut, Take};
use super::{Reel, Reels, Step, poisoned};

/// L'intervalle entre deux regards sur la file.
const POLL: Duration = Duration::from_millis(100);

impl SvarogServer {
    /// Le fichier du son du montage ouvert, rendu s'il ne l'est pas.
    ///
    /// # Errors
    ///
    /// `no_project` sans projet ouvert ; `no_ffmpeg` si la file ne naît
    /// pas ; le refus du rendu, une timeline vide comprise.
    pub(crate) async fn mixed_sound(&self) -> Result<PathBuf, ToolFailure> {
        let cut = {
            let service = self.project()?;
            Cut::taken(&service, None)?
        };
        let queue = self.renders().queue().await.map_err(ToolError::from)?;
        let take = off_the_executor(move || cut.take(false, None)).await?;
        while self.reels().sound(&queue, &take)? == Step::Rendering {
            tokio::time::sleep(POLL).await;
        }
        Ok(take.sound.file.clone())
    }
}

impl Reels {
    /// Où en est le son de `take` : fini, ou en rendu, lancé s'il ne
    /// tourne pas.
    fn sound(&self, queue: &RenderQueue, take: &Take) -> Result<Step, ToolFailure> {
        let mut rendering = self.rendering.lock().map_err(|poison| poisoned(&poison))?;
        let kept = take.files();
        let mut reel = Reel {
            rendering: &mut rendering.ids,
            queue,
            kept: &kept,
        };
        reel.sound(take)
    }
}
