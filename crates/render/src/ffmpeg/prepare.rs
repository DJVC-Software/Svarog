//! Tout ce qui se fait avant de lancer ffmpeg, et qui peut encore
//! refuser le rendu : le dossier provisoire, les sous-titres
//! (`subtitles.rs`), la compilation du graphe, et l'écriture du script de
//! filtres.
//!
//! Le graphe passe par un fichier que `-/filter_complex` lit, jamais par
//! la ligne de commande : un rendu de quelques dizaines de clips écrit
//! des milliers de caractères, et la ligne a une longueur maximale.
//! `-filter_complex_script`, qui nommait ce cas, a été retiré de
//! ffmpeg 8.0 et ffmpeg 9 le refuse (« Unrecognized option ») ; la forme
//! générale `-/<option> <fichier>` de ffmpeg 7.0 le remplace, mesurée par
//! SV-072.
//!
//! Ce qui est écrit ici est effacé si le rendu échoue ou s'annule : le
//! dossier provisoire par son destructeur (`workdir.rs`), le `.srt`
//! livré avec la sortie partielle (`follow.rs`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::compile::{Assets, Mixing, Shot, compile_shot};
use crate::domain::{Error, GraphOutput, RenderFile, RenderId, RenderJob, Streams};
use crate::effect_book::EffectBook;
use crate::fonts::FontIndex;
use crate::graph::{FilterGraph, Stage};

use super::file_error;
use super::workdir::WorkDir;

/// Ce qu'un rendu a posé sur le disque avant son lancement, et ce que la
/// ligne de commande en tire.
#[derive(Debug)]
pub(super) struct Prepared {
    /// Le dossier provisoire ; il s'efface quand la tâche de suivi tombe.
    dir: WorkDir,
    /// Ce que ffmpeg exécute.
    work: Work,
    /// Le `.srt` livré à côté de la sortie, s'il y en a un : à effacer
    /// avec elle quand le rendu n'aboutit pas.
    sidecar: Option<PathBuf>,
}

/// Ce que ffmpeg exécute : le graphe, élagué aux flux que la tâche
/// écrit ; ses entrées deviennent les `-i`, ses sorties gardées les
/// `-map`.
#[derive(Debug)]
pub(super) struct Work {
    /// Le script que `-/filter_complex` lit, dans le dossier.
    pub(super) script: PathBuf,
    /// Le graphe compilé.
    pub(super) graph: FilterGraph,
}

/// Les polices du poste et les effets d'extension.
pub(super) type Shelf<'a> = (&'a FontIndex, &'a EffectBook);

impl Prepared {
    /// Prépare le rendu `id` de `job`, les polices du poste et les effets
    /// d'extension dans `shelf`.
    ///
    /// # Errors
    ///
    /// [`Error::File`] pour ce qui ne se lit ou ne s'écrit pas ; ce que
    /// la conversion des sous-titres refuse (`subtitles.rs`) ; ce que
    /// [`compile()`] et [`FilterGraph::validate`] refusent de la
    /// timeline.
    pub(super) fn new(job: &RenderJob, shelf: Shelf<'_>, id: RenderId) -> Result<Self, Error> {
        let dir = WorkDir::new(id)?;
        let sidecar = super::subtitles::sidecar(&job.output)?;
        let work = compiled(job, shelf, dir.path(), id)?;
        Ok(Self { dir, work, sidecar })
    }

    /// Ce que ffmpeg exécute.
    pub(super) const fn work(&self) -> &Work {
        &self.work
    }

    /// Le `.srt` livré, à effacer avec une sortie qui n'aboutit pas.
    pub(super) fn sidecar(&self) -> Option<&Path> {
        self.sidecar.as_deref()
    }

    /// Le graphe passé par l'étage du master (SV-475, `master.rs`), son
    /// script réécrit.
    ///
    /// # Errors
    ///
    /// [`Error::File`] si le script ne se réécrit pas.
    pub(super) fn master(&mut self, stage: Stage) -> Result<(), Error> {
        let graph = self.work.graph.clone().mastered(stage);
        fs::write(&self.work.script, graph.to_string())
            .map_err(|error| file_error(RenderFile::FilterScript, &self.work.script, &error))?;
        self.work.graph = graph;
        Ok(())
    }

    /// Le dossier provisoire, pour le journal.
    pub(super) fn dir(&self) -> &Path {
        self.dir.path()
    }
}

/// Le graphe de `job` compilé, réduit aux flux qu'il écrit, et son
/// script écrit dans `dir`.
fn compiled(job: &RenderJob, shelf: Shelf<'_>, dir: &Path, id: RenderId) -> Result<Work, Error> {
    let (fonts, effects) = shelf;
    let resolution = job.timeline.settings().resolution();
    let burn_in = super::subtitles::burn_in(job.output.subtitles.as_ref(), resolution, fonts, dir)?;
    let assets = Assets {
        media: &job.media_index,
        fonts,
        effects,
    };
    let shot = Shot {
        range: job.range,
        burn_in: burn_in.as_deref(),
        mixing: Mixing::Without(&job.mixdown.silenced),
        audition: job.mixdown.audition,
        clear: job.output.preset.encoding().video().keeps_alpha(),
    };
    let graph = compile_shot(&job.timeline, assets, shot)?;
    // Les bandes après le graphe entier : calques et sous-titres sont
    // placés dans le cadre du projet (`graph/letterbox.rs`).
    let graph = match job.output.letterbox(job.timeline.settings().resolution()) {
        Some(frame) => graph.letterboxed(frame),
        None => graph,
    };
    graph.validate()?;
    let graph = match job.streams {
        Streams::Picture => graph.keeping(GraphOutput::Video),
        Streams::Sound => graph.keeping(GraphOutput::Audio),
        Streams::Both => graph,
    };
    let script = dir.join("filters.txt");
    let text = graph.to_string();
    fs::write(&script, &text)
        .map_err(|error| file_error(RenderFile::FilterScript, &script, &error))?;
    tracing::debug!(render = id.0, script = %script.display(), graph = %text, "graphe compilé");
    Ok(Work { script, graph })
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::sync::Arc;

    use svarog_media::{CacheCategory, CacheKey, MediaIndex};
    use svarog_timeline::{MediaId, fixtures};

    use crate::compile::tests::media::index_sized;
    use crate::domain::{OutputPreset, RenderOutput};
    use crate::graph::Input;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// L'index des deux médias de `simple_cut`, dont le premier porte un
    /// proxy **présent sur le disque, nommé comme le cache le nomme et
    /// assez haut pour être lu** : tout ce que l'aperçu exige
    /// (`frame/proxies.rs`).
    ///
    /// Les sources sont sondées en 1920 × 1080, et non aux 320 × 240 que
    /// `index()` donne par défaut : c'est la hauteur de la **source** qui
    /// décide de celle du proxy (`media/src/index/proxy_view.rs`), et
    /// d'une source de 240 lignes on tire un proxy de 240 lignes, qu'un
    /// aperçu n'ouvrirait jamais. L'épreuve mesurerait alors un index
    /// que le chemin d'aperçu refuse lui aussi, et ne garderait rien.
    fn index_with_a_usable_proxy(
        dir: &Path,
        medias: &[MediaId],
    ) -> Result<MediaIndex, Box<dyn StdError>> {
        let named: Vec<(MediaId, &str, u8)> = medias
            .iter()
            .zip(["a.mp4", "b.mp4"])
            .map(|(id, name)| (*id, name, 0))
            .collect();
        let mut media = index_sized(&named, (1_920, 1_080))?;
        let first = *medias.first().ok_or("aucun média")?;
        let entry = media.entry(first).ok_or("entrée absente")?;
        let key = CacheKey {
            fingerprint: entry.fingerprint,
            category: CacheCategory::Proxy { max_height: 540 },
        };
        let proxy = dir.join(key.to_string());
        if let Some(parent) = proxy.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&proxy, b"x")?;
        media.set_proxy(first, proxy)?;
        Ok(media)
    }

    /// Les médias des clips de `timeline`, dans l'ordre des segments.
    fn medias_of(timeline: &svarog_timeline::Timeline) -> Result<Vec<MediaId>, Box<dyn StdError>> {
        let mut medias = Vec::new();
        for segment in timeline.segments()? {
            medias.extend(
                timeline
                    .clips_at(segment.range.start())
                    .map(|(_, clip)| clip.media),
            );
        }
        Ok(medias)
    }

    /// LE RENDU FINAL N'OUVRE JAMAIS UN PROXY.
    ///
    /// Le même index que l'aperçu lirait par son proxy — fichier présent,
    /// nom du cache, hauteur couvrante —, poussé par le chemin du rendu
    /// entier : les entrées du graphe sont les **sources**, et elles
    /// seules. C'est ce que SV-056 promet (« seul le rendu final touche la
    /// source »), et c'est la seule épreuve du dépôt dont le sujet soit ce
    /// chemin-là.
    ///
    /// Mutation qui la fait tomber : **substituer les chemins de proxy**
    /// dans ce que le rendu final ouvre — `compile/clip.rs` lisant
    /// `entry.proxy` quand il y en a un, ou les `Assets` d'ici bâtis sur
    /// un index proxifié. Rien d'autre ne la verrait : le défaut est
    /// silencieux, et un rendu livré d'un proxy 540p ne se rattrape pas.
    ///
    /// Ce n'est **pas** « appeler `presented` d'ici », que la visibilité
    /// de module interdit déjà — `frame::proxies` est `pub(super)` dans
    /// `ffmpeg::frame`, dont `ffmpeg::prepare` est un module frère. Ce
    /// que cette épreuve garde est l'autre moitié : que ce fichier-ci ne
    /// proxifie rien de son propre chef. Un index **déjà** présenté,
    /// reçu du dehors, est refusé plus tôt et par son nom
    /// (`domain.rs::new_refuses_a_media_index_presented_elsewhere`).
    #[test]
    fn the_final_render_never_opens_a_proxy() -> TestResult {
        let dir = std::env::temp_dir().join("svarog-rendu-final-proxy");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        let timeline = fixtures::simple_cut()?;
        let media = index_with_a_usable_proxy(&dir, &medias_of(&timeline)?)?;
        let output = RenderOutput {
            path: dir.join("out.mp4"),
            preset: OutputPreset::YouTube1080p,
            prefer_hardware: false,
            subtitles: None,
            fit: crate::Fit::Exact,
        };
        let job = RenderJob::new(Arc::new(timeline), Arc::new(media), output, None)?;
        let prepared = Prepared::new(
            &job,
            (&FontIndex::default(), EffectBook::none()),
            RenderId(1),
        )?;
        let Work { graph, .. } = prepared.work();
        assert_eq!(
            graph.inputs,
            vec![
                Input::File(PathBuf::from("a.mp4")),
                Input::File(PathBuf::from("b.mp4")),
            ],
            "le rendu final a ouvert autre chose que les sources"
        );
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
