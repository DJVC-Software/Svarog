//! L'adaptateur ffmpeg du port [`Renderer`] : assembler le graphe,
//! lancer le processus, suivre la progression, permettre l'annulation.
//!
//! ffmpeg est un processus (docs/INGENIERIE.md § 2.5, premier temps),
//! lancé par `platform::process` : un tableau d'arguments, jamais de
//! shell, et une ligne de commande journalisée et rejouable. Le graphe
//! de filtres ne passe pas par cette ligne — il ferait des milliers de
//! caractères — mais par un fichier que `-/filter_complex` lit
//! (`prepare.rs`).
//!
//! Le port est synchrone et tout cela ne l'est pas. [`FfmpegRenderer`]
//! tient donc le [`Handle`] de l'exécuteur du binaire :
//! [`Renderer::start`] compile, écrit, lance — ce qui est court et peut
//! encore refuser —, puis confie le suivi à une tâche (`follow.rs`) et
//! rend une [`RenderHandle`] dont l'attente bloque sur un canal.
//! L'appelant attend hors de l'exécuteur, comme le port le dit.
//!
//! Deux lectures du poste sont bloquantes, et [`FfmpegRenderer::new`] les
//! fait une fois pour toutes, hors du fil de l'exécuteur
//! (`spawn_blocking`) : les encodeurs matériels ([`HardwareEncoders`],
//! jusqu'à cinq secondes par candidat) et les polices installées
//! ([`FontIndex`]). Chaque rendu y prend ensuite ses arguments
//! d'encodage ([`HardwareEncoders::args_for`]) et la résolution des
//! polices de ses calques texte, sans rien sonder.
//!
//! Ce qui reste à faire ici : les variantes nommées que SV-088 tirera des
//! messages de ffmpeg — police introuvable, codec absent, disque plein —
//! et le refus d'une sortie déjà là, qui appartient au même ticket ; d'ici
//! là `-y` l'écrase. Le muxage des sous-titres en `mov_text`, que le
//! ticket nomme en option, n'est pas fait non plus (`subtitles.rs`).
//!
//! L'intervalle à rendre ([`RenderJob::range`]) traverse cet adaptateur
//! **sans rien lui coûter** depuis SV-081 : il part tel quel au
//! compilateur (`prepare.rs`), et `follow.rs` calculait déjà l'attendu
//! sur sa durée. Aucun `-ss` ni `-t` n'est construit — la fenêtre est
//! faite dans le graphe, par les bornes de `trim`. Ce qui reste : le
//! seek d'entrée, qui poserait `-ss` devant le `-i` d'un clip lu
//! tardivement (mesuré : un rendu de fenêtre deux fois plus court sur
//! une source d'une minute), et qui demande qu'une [`Input`](crate::Input)
//! porte un décalage. Et l'intervalle n'est publié **par aucune
//! interface** : ni le paramètre `range` de `render_start` (SV-152), ni
//! `--range` (SV-172) — leur publication appartient aux tickets qui les
//! portent, non à celui qui a rendu la fenêtre possible.

use std::io;
use std::path::Path;

use svarog_media::FfmpegBinaries;
use svarog_platform::process;
use tokio::runtime::Handle;
use tokio::sync::oneshot;

use crate::domain::{Error, RenderFile, RenderId, RenderJob};
use crate::effect_book::EffectBook;
use crate::fonts::FontIndex;
use crate::hardware::HardwareEncoders;
use crate::port::{Cancel, Launch, RenderHandle, Renderer};

use self::master::Bench;
use self::prepare::Prepared;

pub use self::picture::FfmpegFrameEncoder;

// Le pont synchrone des deux processus courts : la trame d'aperçu et
// l'image qui l'encode.
mod blocking;
mod command;
mod follow;
mod frame;
mod master;
mod picture;
mod prepare;
mod stems;
mod subtitles;
mod tail;
mod workdir;

/// Le rendu par le ffmpeg du poste.
///
/// Construit une fois, partagé en `Arc<dyn Renderer>` : la sonde des
/// encodeurs et la lecture des polices sont dans la construction, pas
/// dans le rendu.
#[derive(Debug)]
pub struct FfmpegRenderer {
    binaries: FfmpegBinaries,
    hardware: HardwareEncoders,
    fonts: FontIndex,
    /// Les effets des extensions actives (SV-510) ; aucun par défaut.
    effects: EffectBook,
    handle: Handle,
    proxy_height: u32,
}

impl FfmpegRenderer {
    /// Le rendu sur `binaries`, dont les tâches vivront sur `handle`.
    ///
    /// `proxy_height` est la hauteur de la
    /// [`ProxyPolicy`](svarog_media::ProxyPolicy) du moteur, celle-là même
    /// qui a été donnée au générateur de proxys : l'aperçu (SV-287) s'en
    /// sert pour reconnaître un proxy écrit sous cette politique-là et
    /// savoir ce qu'il montre. Le câblage tient le nombre une fois, et
    /// rien ne le recopie ici ; s'il ne correspondait pas, aucun proxy ne
    /// serait reconnu et l'aperçu lirait les sources — lent, jamais faux.
    /// Le rendu final, lui, n'ouvre jamais qu'une source (`prepare.rs`).
    ///
    /// Sonde les encodeurs matériels du poste et lit ses polices, l'un et
    /// l'autre hors du fil de l'exécuteur. Jamais d'erreur : un poste
    /// sans encodeur matériel rend en logiciel, et un poste dont les
    /// polices ne se lisent pas fait refuser les calques texte
    /// ([`Error::FontNotFound`]), rendu par rendu.
    pub async fn new(binaries: FfmpegBinaries, handle: Handle, proxy_height: u32) -> Self {
        Self::sounding(binaries, handle, proxy_height, HardwareEncoders::detect).await
    }

    /// Le même rendu, dont les encodeurs matériels viennent de `sound`
    /// plutôt que d'une sonde : un appelant qui a gardé la sonde d'un
    /// lancement passé la rend sans relancer ffmpeg (SV-417). `sound`
    /// tourne hors du fil de l'exécuteur, comme la sonde.
    pub async fn sounding(
        binaries: FfmpegBinaries,
        handle: Handle,
        proxy_height: u32,
        sound: impl FnOnce(&FfmpegBinaries) -> HardwareEncoders + Send + 'static,
    ) -> Self {
        let probed = binaries.clone();
        let detected = handle
            .spawn_blocking(move || (sound(&probed), FontIndex::detect()))
            .await;
        let (hardware, fonts) = detected.unwrap_or_else(|error| {
            tracing::warn!(%error, "sonde du poste interrompue : logiciel, et sans police");
            (HardwareEncoders::default(), FontIndex::default())
        });
        Self {
            binaries,
            hardware,
            fonts,
            effects: EffectBook::new(),
            handle,
            proxy_height,
        }
    }

    /// Le même rendu, qui applique les effets d'extension de `effects`
    /// (SV-510) au rendu comme à l'aperçu.
    #[must_use]
    pub fn with_effects(self, effects: EffectBook) -> Self {
        Self { effects, ..self }
    }
}

impl FfmpegRenderer {
    /// Le graphe et le script de `job`, sous le master du projet s'il en
    /// porte un (SV-475) : mesuré, puis réécrit avec son gain et son
    /// limiteur. Les pistes séparées (SV-484) s'écrivent avant.
    fn prepared(
        &self,
        job: &RenderJob,
        id: RenderId,
        cancel: &dyn Cancel,
    ) -> Result<Prepared, Error> {
        let mut prepared = Prepared::new(job, (&self.fonts, &self.effects), id)?;
        let bench = Bench {
            job,
            fonts: &self.fonts,
            effects: &self.effects,
            binaries: &self.binaries,
            dir: prepared.dir(),
        };
        bench.stems(cancel)?;
        if let Some(stage) = bench.settle(cancel)? {
            prepared.master(stage)?;
        }
        Ok(prepared)
    }
}

impl Renderer for FfmpegRenderer {
    fn start(&self, launch: Launch) -> Result<RenderHandle, Error> {
        let Launch {
            id,
            job,
            sink,
            cancel,
        } = launch;
        let prepared = self.prepared(&job, id, cancel.as_ref())?;
        let command = command::of(&self.binaries, &prepared, &job, &self.hardware);
        tracing::info!(
            render = id.0,
            command = %command,
            dir = %prepared.dir().display(),
            "rendu lancé"
        );
        let child = {
            // `tokio::process` enregistre l'enfant auprès de l'exécuteur,
            // et `start` est appelé d'un fil qui n'est pas le sien.
            let _guard = self.handle.enter();
            command.start()
        }
        .map_err(|source| spawn_error(&source))?;
        let (done, outcome) = oneshot::channel();
        let render = follow::Render {
            id,
            child,
            prepared,
            job,
            sink,
            cancel,
        };
        self.handle.spawn(render.run(done));
        Ok(RenderHandle::new(move || {
            // Un canal fermé sans issue : l'exécuteur est tombé avant que
            // le rendu ne rende la sienne, et le processus est mort avec
            // lui (`kill_on_drop`).
            outcome.blocking_recv().unwrap_or(Err(Error::Follow {
                kind: io::ErrorKind::Interrupted,
            }))
        }))
    }
}

/// Le fichier en cause au journal, sa nature dans l'erreur : [`Error`]
/// ne porte ni chemin ni message (voir `domain/error.rs`).
fn file_error(file: RenderFile, path: &Path, source: &io::Error) -> Error {
    tracing::warn!(what = %file, path = %path.display(), error = %source, "fichier du rendu");
    Error::File {
        file,
        kind: source.kind(),
    }
}

/// ffmpeg n'a pas démarré : la ligne de commande est déjà au journal, le
/// message du système y va aussi.
fn spawn_error(source: &process::Error) -> Error {
    tracing::warn!(error = %source, "ffmpeg n'a pas démarré");
    let kind = match source {
        // `Command::start` ne rend que `Spawn` ; les deux autres sont
        // celles de `run`, nommées pour que ce choix reste exhaustif.
        process::Error::Spawn { source, .. } | process::Error::Capture { source, .. } => {
            source.kind()
        }
        process::Error::Timeout { .. } => io::ErrorKind::TimedOut,
    };
    Error::Spawn { kind }
}
