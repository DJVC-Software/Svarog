//! La file de rendu du poste, et l'exécuteur qui la porte.
//!
//! Le pendant de `cmd/svarog-mcp/src/render.rs`, sans sa paresse : là-bas
//! la file naît au premier `render_start`, parce que la sonde du poste ne
//! doit pas passer devant `initialize` ; ici, la seule raison d'être du
//! processus est de rendre, et rien n'est gagné à retarder ce qu'il
//! faudra de toute façon.
//!
//! **L'exécuteur est à plusieurs fils, et c'est une condition, pas un
//! réglage.** L'attente d'une `RenderHandle` bloque le fil qui l'appelle —
//! un fil `std` de la file —, la tâche de suivi de l'adaptateur doit
//! avancer pendant ce temps, et le fil principal, lui, interroge la file
//! au lieu de piloter l'exécuteur. Un exécuteur `current_thread`, celui
//! que `ffmpeg.rs` construit le temps d'une détection, gèlerait la file en
//! silence (`render/queue.rs`, « Ce que la file ne possède pas »).
//!
//! **Ctrl-C.** `tokio::signal::ctrl_c` pose le gestionnaire du système :
//! le processus ne meurt plus de lui-même, et la tâche qui l'attend
//! demande l'arrêt du rendu à la file. `RenderQueue::cancel` ne bloque sur
//! rien, ce que sa doc promet à ce ticket. Ce que l'arrêt devient se lit
//! dans la boucle d'attente, seule à en tirer un code de sortie.
//!
//! **Le guetteur est posé avant qu'il n'y ait quoi que ce soit à
//! arrêter.** [`start`] le lance dès l'exécuteur construit, avant la sonde
//! du poste — jusqu'à cinq secondes par encodeur candidat
//! (`render/ffmpeg.rs`) — et avant la soumission ; [`Engine::watch`] ne
//! fait ensuite que lui nommer le rendu par un canal. Sans cela, tout ce
//! temps se passerait sans gestionnaire, et une interruption y tuerait le
//! processus par l'action par défaut du système, sortie partielle
//! comprise. Reste la fenêtre entre `spawn` et le premier sondage de la
//! tâche par un fil de l'exécuteur, que le journal des tickets porte.
//!
//! **Le guetteur ne retient pas la file**, il en reçoit un [`Weak`] : une
//! tâche qui en garderait un `Arc` survivrait au champ et reporterait le
//! `Drop` de la file après l'arrêt de l'exécuteur, quand plus personne ne
//! peut l'observer.

use std::num::NonZeroUsize;
use std::sync::{Arc, Weak};

use svarog_media::{FfmpegBinaries, ProxyPolicy};
use svarog_platform::config::Config;
use svarog_render::{FfmpegRenderer, RenderId, RenderQueue, Renderer};
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

use crate::error::Error;

/// Combien de rendus tournent à la fois.
///
/// Un seul : la commande n'en soumet qu'un, et un fil de plus n'aurait
/// rien à prendre.
const CONCURRENCY: NonZeroUsize = match NonZeroUsize::new(1) {
    Some(concurrency) => concurrency,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// Le rendu à arrêter, tel que le guetteur l'apprend : la file qui le
/// tient, sans la retenir, et son nom.
type Watched = (Weak<RenderQueue>, RenderId);

/// La file de rendu et l'exécuteur sur lequel ses tâches vivent.
pub(super) struct Engine {
    /// L'ordre des champs est celui de leur destruction : la file part la
    /// première — son `Drop` demande l'arrêt de ce qui tourne —, puis
    /// l'exécuteur, dont la mort tuerait les processus qu'elle vient
    /// d'arrêter. Le guetteur n'en tient qu'un `Weak`, sans quoi cet
    /// ordre-là ne serait qu'une intention.
    queue: Arc<RenderQueue>,
    /// Par où le rendu soumis est nommé au guetteur, une fois. Abandonné
    /// sans avoir servi, il ferme le canal et le guetteur s'arrête.
    named: Option<oneshot::Sender<Watched>>,
    /// Tenu pour sa destruction seule : l'exécuteur doit tomber **après**
    /// la file, dont le `Drop` vient de demander l'arrêt des processus
    /// qu'il porte.
    #[expect(dead_code, reason = "tenu pour l'ordre de destruction")]
    runtime: Runtime,
}

impl Engine {
    /// La file, pour soumettre et pour interroger.
    pub(super) fn queue(&self) -> &RenderQueue {
        &self.queue
    }

    /// Nomme au guetteur le rendu dont il demandera l'arrêt.
    ///
    /// Une fois : le guetteur n'attend qu'un identifiant, et la commande
    /// ne soumet qu'un rendu.
    pub(super) fn watch(&mut self, id: RenderId) {
        if let Some(named) = self.named.take() {
            // Le guetteur est tombé avec l'exécuteur : il n'y a plus
            // d'interruption à attendre.
            let _ = named.send((Arc::downgrade(&self.queue), id));
        }
    }
}

/// Demande l'arrêt du rendu `id` à la file, si elle vit encore.
///
/// Ce que le gestionnaire de signal fait, et rien d'autre : l'état qui en
/// résulte est celui que la boucle d'attente lira. Une file déjà tombée
/// n'a plus de rendu à arrêter — son `Drop` l'a fait.
fn stop(queue: &Weak<RenderQueue>, id: RenderId) {
    let Some(queue) = queue.upgrade() else {
        return;
    };
    tracing::info!("interruption reçue : arrêt du rendu demandé");
    drop(queue.cancel(id));
}

/// Attend la première interruption, puis arrête le rendu qu'on lui nomme.
///
/// Une seule : les suivantes n'auraient rien à demander de plus, et
/// sortir avant que le rendu ne se soit arrêté laisserait sur le disque la
/// sortie partielle que l'adaptateur s'apprête à effacer.
///
/// L'ordre des deux attentes est celui des deux fenêtres à fermer : le
/// signal d'abord, parce que le gestionnaire du système se pose au premier
/// sondage de cette tâche et qu'il doit l'être avant la sonde du poste ;
/// le rendu ensuite, parce qu'une interruption tombée avant la soumission
/// doit arrêter le rendu dès qu'il est lancé, non être perdue.
async fn watcher(named: oneshot::Receiver<Watched>) {
    // Un signal qui ne s'écoute pas — aucune console — laisse le rendu
    // aller à son terme, ce que le code de sortie dira.
    if tokio::signal::ctrl_c().await.is_err() {
        return;
    }
    stop_named(named).await;
}

/// Arrête le rendu que `named` désigne, dès qu'il est nommé.
///
/// Séparé de [`watcher`] pour que tout ce que le guetteur fait d'un
/// signal se juge : `engine/tests.rs` l'éprouve avec [`Engine::watch`] sur
/// un rendu réel du moteur d'épreuve, et il ne reste hors de portée d'un
/// test que l'attente du signal elle-même.
async fn stop_named(named: oneshot::Receiver<Watched>) {
    // Le canal fermé sans avoir servi : la commande a échoué avant de
    // soumettre, il n'y a rien à arrêter.
    if let Ok((queue, id)) = named.await {
        stop(&queue, id);
    }
}

/// Cherche ffmpeg, sonde le poste, et démarre la file.
///
/// # Errors
///
/// [`Error::Runtime`] si l'exécuteur ne démarre pas ; [`Error::Binaries`]
/// avec ce que `media` a trouvé à redire ; [`Error::Render`] si le système
/// refuse le fil de la file.
pub(super) fn start(config: &Config) -> Result<Engine, Error> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|source| Error::Runtime { source })?;
    let (named, awaited) = oneshot::channel();
    // Avant la sonde du poste : c'est la fenêtre la plus longue.
    runtime.spawn(watcher(awaited));
    let queue = Arc::new(RenderQueue::new(renderer(&runtime, config)?, CONCURRENCY)?);
    Ok(Engine {
        queue,
        named: Some(named),
        runtime,
    })
}

/// Le moteur ffmpeg du poste, sondé une fois.
fn renderer(runtime: &Runtime, config: &Config) -> Result<Arc<dyn Renderer>, Error> {
    let binaries = runtime.block_on(FfmpegBinaries::discover(config))?;
    let handle = runtime.handle().clone();
    // SV-287 : la politique de proxy du poste, celle que `media` écrit.
    let renderer = runtime.block_on(FfmpegRenderer::new(
        binaries,
        handle,
        ProxyPolicy::default().max_height,
    ));
    Ok(Arc::new(renderer))
}

#[cfg(test)]
mod tests;
