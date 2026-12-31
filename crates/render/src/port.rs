//! Ce que le moteur veut du rendu : le lancer, le suivre, l'annuler, en
//! attendre l'issue. Les traits appartiennent à l'appelant
//! (docs/INGENIERIE.md § 2.2) : l'outil qui encode est un adaptateur
//! (SV-079), et rien de sa forme interne ne remonte ici — ni son exécuteur,
//! ni ses canaux, ni son processus.
//!
//! Le rendu est asynchrone, observable, annulable ; le port le dit avec
//! trois traits synchrones. [`Renderer::start`] rend dès que le rendu est
//! lancé ; [`ProgressSink`] reçoit chaque bloc de progression ; [`Cancel`]
//! répond quand l'adaptateur demande s'il doit s'arrêter. Les types tokio
//! — `watch` pour la progression, `CancellationToken`, `oneshot` pour
//! l'issue — vivent derrière, dans l'adaptateur : il pousse dans le puits,
//! interroge l'annulation entre deux blocs, et rend une [`RenderHandle`]
//! dont l'attente bloque sur ce qu'il veut. Les entités et les erreurs
//! vivent dans `domain.rs` ; ce fichier ne porte que les contrats.
//!
//! C'est l'appelant qui nomme le rendu ([`Launch::id`], SV-080) : la file
//! rend un identifiant à qui soumet, avant que rien ne soit lancé, et
//! l'adaptateur le reçoit avec la tâche. Un seul espace d'identifiants,
//! donc une ligne de journal qui nomme le rendu que l'appelant connaît.
//!
//! Conséquence assumée : hors du crate, [`Launch`] ne se construit que
//! par la relecture serde d'un [`RenderId`], dont le champ ne s'ouvre
//! qu'au crate. Le seul appelant légitime de [`Renderer::start`] est la
//! file, qui vit ici ; les tests d'intégration, eux, passent par cette
//! relecture — la même porte que le serveur MCP (`mcp/src/tools/ids.rs`).
//! Un constructeur public de [`RenderId`] rendrait nommable un rendu que
//! la file n'a pas émis. SV-152 l'a tranché : non. Le serveur MCP relit
//! l'identifiant que l'agent lui recopie par la même porte serde, et il
//! n'implémente pas [`Renderer`] — un moteur d'épreuve *reçoit* un
//! [`Launch`], dont les quatre champs sont publics, il n'en construit
//! aucun.

use std::sync::Arc;

use crate::domain::{Error, Progress, RenderId, RenderJob, RenderResult};

/// Reçoit la progression d'un rendu, un bloc à la fois, dans l'ordre.
///
/// `Send + Sync` : le puits se partage en `Arc<dyn ProgressSink>` entre
/// l'appelant qui le lit et l'adaptateur qui l'alimente depuis le fil qui
/// lit ffmpeg. L'appel ne bloque pas : ce fil ne doit rien attendre.
pub trait ProgressSink: Send + Sync {
    /// Un bloc de plus. Le dernier porte `percent` à 100 quand la durée
    /// est connue ; aucun bloc ne suit l'issue.
    fn progress(&self, progress: Progress);
}

/// Dit si l'appelant a demandé l'arrêt.
///
/// L'adaptateur l'interroge entre deux blocs de progression ; `true` une
/// fois ne redevient pas `false`. Sur `true`, le processus est arrêté, la
/// sortie partielle effacée, et l'attente rend [`Error::Cancelled`].
///
/// Interrogé entre deux blocs, et non au lancement : un `Cancel` déjà
/// armé ne retient pas [`Renderer::start`]. L'appelant s'en acquitte à la
/// prise — la file retire la tâche de son attente sous son verrou, en un
/// seul point —, et la fenêtre qui reste, entre cette prise et le
/// lancement, est fermée par l'adaptateur au premier sondage : le
/// processus naît, puis meurt, et l'attente rend [`Error::Cancelled`].
pub trait Cancel: Send + Sync {
    /// `true` dès que l'arrêt est demandé.
    fn is_cancelled(&self) -> bool;
}

/// Un rendu à lancer : son nom, ce qu'il rend, et ce qui l'observe.
///
/// Une structure et non quatre paramètres de plus : `start` en porterait
/// cinq avec `self`, au-delà de la limite de docs/INGENIERIE.md § 3.2.
pub struct Launch {
    /// Le nom du rendu, donné par l'appelant. L'adaptateur le porte au
    /// journal et au dossier provisoire ; il n'en forge pas.
    pub id: RenderId,
    /// Ce qu'il y a à rendre.
    pub job: RenderJob,
    /// Où va chaque bloc de progression.
    pub sink: Arc<dyn ProgressSink>,
    /// Ce qu'on interroge entre deux blocs.
    pub cancel: Arc<dyn Cancel>,
}

/// Lance un rendu.
///
/// `Send + Sync` : le port se partage en `Arc<dyn Renderer>` depuis les
/// binaires asynchrones, qui appellent `start` — court — et attendent la
/// [`RenderHandle`] hors de l'exécuteur.
pub trait Renderer: Send + Sync {
    /// Lance `launch.job` sous le nom `launch.id` ; `launch.sink` reçoit
    /// sa progression, `launch.cancel` est interrogé entre deux blocs.
    /// Rend dès que le rendu est lancé, sans attendre sa fin.
    ///
    /// Court, mais pas instantané : l'adaptateur compile le graphe et
    /// écrit ses scripts sur le fil de l'appelant.
    ///
    /// # Errors
    ///
    /// Ce qui empêche de lancer, sous les variantes que l'adaptateur nomme
    /// (SV-088) : une timeline qui ne se compile pas, une sortie déjà là,
    /// un ffmpeg qui ne démarre pas. Ce qui arrive ensuite se lit dans
    /// [`RenderHandle::wait`].
    fn start(&self, launch: Launch) -> Result<RenderHandle, Error>;
}

/// Un rendu lancé : l'attente de son issue, et rien d'autre.
///
/// Pas d'identifiant : depuis SV-080 c'est l'appelant qui nomme son rendu
/// ([`Launch::id`]), donc le lui réémettre ici ne lui apprendrait rien.
///
/// L'attente est une fermeture que l'adaptateur construit : elle bloque
/// sur son canal, son processus ou son exécuteur, et le port n'en sait
/// rien.
pub struct RenderHandle {
    wait: Box<dyn FnOnce() -> Result<RenderResult, Error> + Send>,
}

impl RenderHandle {
    /// Poignée d'un rendu lancé, dont `wait` bloque jusqu'à l'issue.
    pub fn new(wait: impl FnOnce() -> Result<RenderResult, Error> + Send + 'static) -> Self {
        Self {
            wait: Box::new(wait),
        }
    }

    /// Bloque jusqu'à la fin du rendu et rend son issue.
    ///
    /// À appeler hors d'un exécuteur asynchrone (`spawn_blocking`) : c'est
    /// l'appelant qui sait où bloquer, pas le port.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] si [`Cancel::is_cancelled`] a répondu `true` ;
    /// sinon, ce que l'adaptateur reconnaît dans l'échec du processus
    /// (SV-088).
    pub fn wait(self) -> Result<RenderResult, Error> {
        (self.wait)()
    }
}

#[cfg(test)]
mod tests;
