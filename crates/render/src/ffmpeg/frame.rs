//! L'adaptateur ffmpeg du port [`FramePreview`] : une trame de la
//! timeline montée, en RGBA brut, sur la sortie standard d'un processus.
//!
//! ```text
//! ffmpeg -hide_banner -nostdin -v error -i a.mp4 -/filter_complex …/filters.txt
//!   -map [v10] -frames:v 1 -f rawvideo -pix_fmt rgba pipe:1
//!   -map [a1] -frames:a 1 -f null -
//! ```
//!
//! Le graphe est celui de [`compile()`], **tel quel**, sur la fenêtre que
//! `compile/single.rs` calcule — le segment entier : aucune ligne du
//! compilateur ne change, et c'est ce qui fait que l'aperçu montre ce que
//! le rendu produira. Deux nœuds s'y ajoutent derrière la sortie vidéo —
//! `select` pour ne garder que la trame voulue, `scale` quand une largeur
//! moindre est demandée —, et `select` vient **avant** `scale` : mesuré
//! sur la fixture 1080p du dépôt à `t = 9 s` en 480 × 270, 370 ms contre
//! 423 dans l'autre ordre (`docs/perf/render.md`).
//!
//! **Les deux sorties sont obligatoires, ce n'est pas un choix.** Sans
//! `-map [a1]`, ffmpeg sort en 127 sur « Filter 'anullsrc:default' has
//! output 1 (a1) unconnected / Error binding filtergraph inputs/outputs » :
//! le graphe du compilateur écrit toujours ses deux sorties, et une sortie
//! de graphe que rien ne consomme refuse le lancement.
//!
//! **Et les deux sont bornées à une trame.** ffmpeg ne s'arrête qu'une
//! fois toutes ses sorties finies : sans `-frames:a 1`, la sortie audio
//! jetée tire le son du segment entier, le démultiplexeur lit tout le
//! fichier et le décodeur vidéo décode tout avec lui. Mesuré sur un
//! segment de dix secondes : 625 ms à `t = 1 s` sans, 196 avec.
//!
//! **Le pont synchrone** est celui de `blocking.rs` : [`FfmpegRenderer`]
//! tient le `Handle` d'un exécuteur multi-fils, et le lancement se fait
//! sur un fil à lui, avec un exécuteur `current_thread` construit pour
//! lui. Il se construit en microsecondes quand le processus coûte des
//! centaines de millisecondes.
//!
//! **La latence est consignée** : une ligne `info` par appel, à la
//! frontière et nulle part ailleurs, et `docs/perf/render.md` porte la
//! table. Elle croît avec `t` et non avec la trame — c'est le décodage
//! depuis la dernière image clé qui domine (SV-288).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use svarog_media::{Frame, FrameLayout};
use svarog_platform::process::Command;
use svarog_timeline::Timeline;

use crate::compile::{Assets, compile, single};
use crate::domain::{Error, Subtitles};
use crate::fonts::FontIndex;
use crate::preview::{FramePreview, FrameRequest, Previewed};

use self::graph::{arguments, previewed, script_of};
use self::proxies::Presented;
use super::blocking::{block_on, millis};
use super::workdir::WorkDir;
use super::{FfmpegRenderer, spawn_error};

mod graph;
mod proxies;

/// Au-delà, le processus est tué et l'aperçu rend [`Error::Spawn`] sous
/// [`std::io::ErrorKind::TimedOut`] : le délai des adaptateurs par processus de
/// `media`, pour un travail du même ordre.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Ce qu'il y a à rendre : la fenêtre et l'index que `single.rs` calcule,
/// et la disposition demandée.
struct Wanted {
    /// La fenêtre à compiler, l'index de la trame et l'instant calé.
    single: single::Single,
    /// Ce que la trame rendue doit peser et mesurer.
    layout: FrameLayout,
    /// Le cadre du projet : ce à quoi la disposition se compare pour
    /// savoir s'il y a une mise à l'échelle à poser.
    resolution: (u32, u32),
    /// Le script ASS à incruster sur la trame, s'il y en a un (SV-455).
    burn_in: Option<PathBuf>,
}

impl FramePreview for FfmpegRenderer {
    /// Bloque le fil appelant le temps du processus, au plus trente
    /// secondes.
    ///
    /// Depuis une tâche tokio, passer par `spawn_blocking` : ce fil-ci
    /// bloque son appelant.
    ///
    /// # Errors
    ///
    /// Celles du port.
    fn render_frame(&self, request: FrameRequest<'_>) -> Result<Previewed, Error> {
        let started = Instant::now();
        let resolution = request.timeline.settings().resolution();
        let single = single::at(request.timeline, request.at)?;
        let layout = request.size.layout(resolution)?;
        // Le dossier du script vit jusqu'au bout des deux lectures, le
        // proxy puis la source : chacune le relit.
        let captions = captions(request.subtitles, resolution, &self.fonts)?;
        let wanted = Wanted {
            single,
            layout,
            resolution,
            burn_in: captions.as_ref().map(|(_, ass)| ass.clone()),
        };
        let previewed = self.answered(&request, &wanted)?;
        tracing::info!(
            at = %wanted.single.at,
            width = wanted.layout.width,
            height = wanted.layout.height,
            ms = millis(started.elapsed()),
            read = %previewed.read,
            "trame d'aperçu"
        );
        Ok(previewed)
    }
}

impl FfmpegRenderer {
    /// La trame, et le fichier qui a répondu : le proxy d'abord, la
    /// source s'il n'a pas répondu.
    ///
    /// Le choix du fichier se fait **avant** `compile()`, et c'est tout
    /// ce que SV-287 change : le compilateur reçoit un index, comme
    /// toujours, et ne sait rien d'un usage (`proxies.rs`).
    ///
    /// **Le repli n'est pas une précaution.** `proxy_view` lit un
    /// `Path::is_file()` avant la compilation, et le cache évince sous
    /// son plafond pendant ce temps-là : entre les deux, le fichier peut
    /// disparaître. ffmpeg sort alors en erreur sur un chemin absent et
    /// l'appelant reçoit [`Error::Ffmpeg`], qui ne nomme aucun fichier —
    /// un aperçu perdu là où la source répondait. La relecture se fait
    /// sur l'index **nu**, donc elle ne peut pas retomber dans le même
    /// trou ; elle n'a lieu que si un proxy avait bien été substitué, et
    /// elle rend [`Read::Source`](crate::Read::Source) par construction.
    fn answered(&self, request: &FrameRequest<'_>, wanted: &Wanted) -> Result<Previewed, Error> {
        let presented =
            proxies::presented((request.timeline, request.media), wanted, self.proxy_height);
        match self.decode((request.timeline, &presented), wanted) {
            Err(Error::Ffmpeg { status }) if presented.substituted() => {
                tracing::warn!(%status, "aperçu : le proxy n'a pas répondu, relecture des sources");
                let naked = Presented::naked(request.media);
                self.decode((request.timeline, &naked), wanted)
            }
            outcome => outcome,
        }
    }

    /// Compile la fenêtre, écrit son script, lance ffmpeg et lit sa trame.
    fn decode(&self, on: (&Timeline, &Presented<'_>), wanted: &Wanted) -> Result<Previewed, Error> {
        let (timeline, presented) = on;
        let assets = Assets {
            media: presented.index(),
            fonts: &self.fonts,
            effects: &self.effects,
        };
        let window = Some(wanted.single.window);
        let mut graph = compile(timeline, assets, window, None)?;
        graph.validate()?;
        // L'origine se lit sur le graphe compilé, jamais sur l'index.
        let read = presented.read_by(&graph);
        let image = previewed(&mut graph, wanted)?;
        let dir = WorkDir::preview()?;
        let script = script_of(&graph, dir.path())?;
        let mut line = Command::new(
            self.binaries.ffmpeg(),
            arguments(&graph, &script, image),
            TIMEOUT,
        );
        // La capture est bornée à la longueur de la trame, comme celle de
        // `media/src/ffmpeg_frames/extract.rs` ; `Frame::new` juge le
        // compte reçu.
        line.capture_limit = wanted.layout.byte_len();
        let frame = framed(wanted, read_frame(&line)?)?;
        Ok(Previewed {
            frame: Arc::new(frame),
            read,
        })
    }
}

/// Le script ASS des sous-titres à incruster, écrit dans un dossier
/// d'aperçu à lui, et ce dossier, qui l'efface en mourant.
///
/// Écrit par le chemin du rendu (`subtitles.rs`), à la résolution du
/// projet : c'est ce qui fait la trame identique, au pixel, à celle de
/// l'export. `None` sans sous-titres ou en mode sidecar.
///
/// # Errors
///
/// Celles de la conversion du `.srt` et de l'écriture du script.
fn captions(
    subtitles: Option<&Subtitles>,
    resolution: (u32, u32),
    fonts: &FontIndex,
) -> Result<Option<(WorkDir, PathBuf)>, Error> {
    let Some(subtitles) = subtitles else {
        return Ok(None);
    };
    let dir = WorkDir::preview()?;
    let ass = super::subtitles::burn_in(Some(subtitles), resolution, fonts, dir.path())?;
    Ok(ass.map(|ass| (dir, ass)))
}

/// La trame de `wanted` faite de `data`, ou le refus qui nomme les deux
/// comptes — **attendu d'abord, reçu ensuite**.
///
/// L'instant posé est l'instant **calé**, celui que `single.rs` a trouvé,
/// et non celui que l'appelant a demandé : c'est lui qui fait du calage
/// une réponse et non un silence.
///
/// `Frame::new` ne refuse que la longueur du tampon, et ses deux comptes
/// se relisent ici : `Error` ne porte rien qui ait un destructeur, donc
/// pas l'erreur de `media` (`domain/error.rs`).
fn framed(wanted: &Wanted, data: Bytes) -> Result<Frame, Error> {
    let found = data.len();
    Frame::new(wanted.layout, data, wanted.single.at).map_err(|_| Error::FrameSize {
        expected: wanted.layout.byte_len(),
        found,
    })
}

/// Lance ffmpeg et rend les octets de sa sortie standard.
fn read_frame(line: &Command) -> Result<Bytes, Error> {
    let output = block_on(line.run())?.map_err(|source| spawn_error(&source))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::warn!(status = %output.status, %stderr, "aperçu : ffmpeg a échoué");
        return Err(Error::Ffmpeg {
            status: output.status,
        });
    }
    Ok(Bytes::from(output.stdout))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Timecode, fixtures};

    use crate::preview::FrameScale;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Ce qu'on attend d'une trame de `simple_cut` à `instant`, en pleine
    /// résolution.
    fn wanted(instant: Timecode) -> Result<Wanted, Box<dyn StdError>> {
        let timeline = fixtures::simple_cut()?;
        let resolution = timeline.settings().resolution();
        Ok(Wanted {
            single: single::at(&timeline, instant)?,
            layout: FrameScale::Full.layout(resolution)?,
            resolution,
            burn_in: None,
        })
    }

    #[test]
    fn a_short_buffer_is_refused_with_the_expected_count_first() -> TestResult {
        let wanted = wanted(Timecode::new(1, 1)?)?;
        let refused = framed(&wanted, Bytes::from(vec![0_u8; 30]));
        assert_eq!(
            refused.err().map(|error| error.to_string()),
            Some("trame d'aperçu : 8294400 octets attendus, 30 reçus".to_owned()),
            "l'ordre des deux comptes est celui du message"
        );
        Ok(())
    }

    #[test]
    fn the_frame_carries_the_aligned_instant_not_the_asked_one() -> TestResult {
        // 1,02 s est entre la trame 25, à 1 s, et la 26 : c'est 1 s que la
        // trame porte. L'intégration le mesure aussi, sur de vrais pixels
        // (`tests/preview.rs`) ; ici, sans ffmpeg.
        let wanted = wanted(Timecode::new(51, 50)?)?;
        let data = Bytes::from(vec![0_u8; wanted.layout.byte_len()]);
        assert_eq!(framed(&wanted, data)?.pts, Timecode::new(1, 1)?);
        Ok(())
    }
}
