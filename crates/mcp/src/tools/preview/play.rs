//! L'op `play` (SV-366) : le montage entier rendu une fois pour être lu
//! par la fenêtre, et rendu tel quel tant qu'il ne change pas.
//!
//! **Le rendu passe par la file** de `render_start` (SV-080) : un seul à la
//! fois sur le serveur, un export compris, et l'appel n'attend jamais un
//! rendu. Tant que le fichier n'est pas fini, l'op dit où en est son rendu ;
//! la fenêtre la rappelle à son rythme, comme elle suit un export.
//!
//! **Chaque fichier se nomme par l'empreinte de ce qu'il montre**
//! (`take.rs`), dans le répertoire frère du projet : un fichier présent
//! est le rendu de ce montage-ci, rendu sans rien relancer, quelle que
//! soit la tête de lecture. Chaque rendu s'écrit sous un nom provisoire,
//! renommé à sa fin : un rendu interrompu, serveur tué compris, ne laisse
//! jamais un fichier qui se prendrait pour fini.
//!
//! **L'image et le son se rendent à part** (SV-412) : un geste qui ne
//! touche que le son — la musique, un volume, un fondu — ne rend que le
//! son ; l'image d'avant sert telle quelle.
//!
//! **L'image se rend par morceaux** (SV-449, `cuts.rs`) : une retouche de
//! l'image — la couleur d'un clip, un titre — ne rend que les morceaux
//! qu'elle touche.
//!
//! **La fenêtre lit les morceaux elle-même** (SV-454) : la réponse les
//! donne dans l'ordre du montage, chacun avec son intervalle et s'il est
//! prêt, et le son d'un seul tenant ; rien ne les assemble. Les rendus
//! qui manquent passent par la file dans l'ordre où la lecture les
//! demande : le morceau sous la tête de lecture (`from`), le son, les
//! morceaux qui suivent, puis ceux d'avant. Une lecture demandée
//! ailleurs remet en file, dans son ordre, ceux qui attendaient encore
//! (`order.rs`) ; un rendu commencé finit.
//!
//! **Les rendus d'avant s'effacent** (SV-375, `prune.rs`) : les plus
//! récents de chaque sorte restent, pour qu'une annulation retrouve les
//! siens ; les morceaux, dans une taille bornée.
//!
//! **Les rendus en cours se tiennent ici** ([`Reels`]), à tout le serveur :
//! deux sessions qui lisent le même montage ne le rendent qu'une fois.

mod answer;
mod captions;
mod cuts;
mod job;
mod letters;
mod live;
mod order;
mod piece;
mod print;
mod prune;
mod sound;
mod sources;
mod stem;
mod take;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use rmcp::model::{CallToolResult, ErrorData};
use svarog_render::{
    Error as RenderError, RenderFile, RenderId, RenderJob, RenderQueue, RenderStatus, Streams,
};
use svarog_timeline::Timecode;

use crate::error::{ToolError, ToolFailure};
use crate::server::SvarogServer;
use crate::tools::blocking::off_the_executor;
use crate::tools::render::subtitles::attached;

use self::order::Rendering;
use self::sources::Extracts;
use self::take::{Cut, Piece, Take};
use super::params::PlayParams;

/// Les rendus de lecture en cours sur le serveur, par fichier rendu.
#[derive(Debug, Default)]
pub(crate) struct Reels {
    rendering: Mutex<Rendering>,
    /// Les sources du mix en direct, décodées ou en décodage (SV-469).
    extracts: Extracts,
}

/// Où en est un fichier de la lecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Le fichier est fini.
    Ready,
    /// Il se rend, ou attend son tour.
    Rendering,
}

/// Où en sont les fichiers du montage lu.
struct Made {
    /// Chaque morceau de l'image, dans l'ordre du montage.
    pieces: Vec<Step>,
    /// Le son entier ; `None` quand la fenêtre le mixe (SV-469).
    sound: Option<Step>,
    /// La tige du mix en direct, s'il y en a une.
    stem: Option<Step>,
}

impl SvarogServer {
    /// `play` : les morceaux du montage et son son, rendus ou en rendu,
    /// ceux qui manquent lancés dans l'ordre que `params` demande.
    pub(super) async fn play(&self, params: &PlayParams) -> Result<CallToolResult, ToolFailure> {
        let from = params.from()?;
        let served = params.served()?;
        let block = params.block()?;
        let (cut, served) = {
            let service = self.project()?;
            let served = served
                .map(|(language, cues)| {
                    attached(&service, &language).map(|subtitles| (language, subtitles, cues))
                })
                .transpose()?;
            // Un clip stabilisé se lit stabilisé dès que son analyse est
            // là, tel quel avant (SV-522).
            let cut = Cut::taken(&service, block)?.with_media(self.steadied(&service, false));
            (cut, served)
        };
        let queue = self.renders().queue().await.map_err(ToolError::from)?;
        let live_text = params.live_text;
        let take = off_the_executor(move || cut.take(live_text, served)).await?;
        let made = self.reels().step(&queue, &take, (from, params.live))?;
        let sources = if params.live {
            Some(self.sources(&take.sources, &take.media)?)
        } else {
            None
        };
        Ok(answer::answer(&take, &made, sources.as_deref()))
    }
}

impl Reels {
    /// Ce que `take` demande à `queue` pour une lecture depuis `from` :
    /// rien pour ce qui est fini ou se rend, sinon les rendus qui
    /// manquent, le morceau de `from` d'abord, puis le son — sa tige
    /// seule si la fenêtre mixe en direct (`live`) —, les morceaux qui
    /// suivent, et ceux d'avant.
    fn step(
        &self,
        queue: &RenderQueue,
        take: &Take,
        (from, live): (Timecode, bool),
    ) -> Result<Made, ToolFailure> {
        let mut rendering = self.rendering.lock().map_err(|poison| poisoned(&poison))?;
        let head = take.head(from);
        let first = take.shards.get(head).map(|shard| &shard.piece.file);
        rendering.reorder(queue, &take.dir, first);
        let kept = take.files();
        let mut reel = Reel {
            rendering: &mut rendering.ids,
            queue,
            kept: &kept,
        };
        let count = take.shards.len();
        let mut made = Made {
            pieces: vec![Step::Rendering; count],
            sound: None,
            stem: None,
        };
        if count == 0 {
            reel.mix(take, live, &mut made)?;
        }
        for index in (head..count).chain(0..head) {
            let shard = &take.shards[index];
            let piece = &shard.piece;
            made.pieces[index] = reel.advance(piece, || {
                take.job(Streams::Picture, &piece.part, shard.range)
            })?;
            if index == head {
                reel.mix(take, live, &mut made)?;
            }
        }
        Ok(made)
    }
}

/// Les rendus en cours, tenus sous leur verrou, la file qui les rend, et
/// les fichiers du montage lu, qu'aucun élagage n'efface.
struct Reel<'a> {
    rendering: &'a mut HashMap<PathBuf, RenderId>,
    queue: &'a RenderQueue,
    kept: &'a [PathBuf],
}

impl Reel<'_> {
    /// Où en est le son de `take` dans `made` : sa tige si la fenêtre
    /// mixe en direct (`live`), le son entier sinon ; lancés s'ils
    /// manquent.
    fn mix(&mut self, take: &Take, live: bool, made: &mut Made) -> Result<(), ToolFailure> {
        if !live {
            made.sound = Some(self.sound(take)?);
        } else if let Some(stem) = &take.stem {
            made.stem = Some(self.advance(&stem.piece, || take.stem_job(stem))?);
        }
        Ok(())
    }

    /// Où en est le son de `take`, lancé s'il manque.
    fn sound(&mut self, take: &Take) -> Result<Step, ToolFailure> {
        self.advance(&take.sound, || {
            take.job(Streams::Sound, &take.sound.part, None)
        })
    }

    /// Où en est `piece` : fini, ou en rendu — lancé par `job` s'il ne
    /// tourne pas. Un rendu fini se renomme, et les plus anciens de sa
    /// sorte s'effacent.
    fn advance(
        &mut self,
        piece: &Piece,
        job: impl FnOnce() -> Result<RenderJob, ToolError>,
    ) -> Result<Step, ToolFailure> {
        if let Some(id) = self.rendering.get(&piece.file).copied() {
            match self.queue.status(id) {
                Some(RenderStatus::Queued | RenderStatus::Running(_)) => {
                    return Ok(Step::Rendering);
                }
                Some(RenderStatus::Done(_)) => {
                    self.rendering.remove(&piece.file);
                    fs::rename(&piece.part, &piece.file).map_err(|error| unwritable(&error))?;
                    if let Some(dir) = piece.file.parent() {
                        prune::prune(dir, self.kept, piece.budget);
                    }
                }
                Some(RenderStatus::Failed(error)) => {
                    self.rendering.remove(&piece.file);
                    return Err(ToolError::from(error).into());
                }
                // Arrêté par `render_cancel`, ou oublié de la file : rien
                // n'est fini, il se relance.
                Some(RenderStatus::Cancelled) | None => {
                    self.rendering.remove(&piece.file);
                }
            }
        }
        if piece.file.is_file() {
            return Ok(Step::Ready);
        }
        if let Some(dir) = piece.file.parent() {
            fs::create_dir_all(dir).map_err(|error| unwritable(&error))?;
        }
        let id = self.queue.submit(job()?);
        self.rendering.insert(piece.file.clone(), id);
        Ok(Step::Rendering)
    }
}

/// Le répertoire de lecture ne s'écrit pas : le refus d'un dossier de
/// rendu, sans son chemin, que le journal porte.
pub(super) fn unwritable(error: &std::io::Error) -> ToolFailure {
    let refused = RenderError::File {
        file: RenderFile::WorkDir,
        kind: error.kind(),
    };
    ToolError::from(refused).into()
}

/// Un appel est mort en tenant les rendus de lecture : le serveur est à
/// réparer (ADR 0007, `-32603`), comme pour le verrou du projet.
fn poisoned<T>(poison: &PoisonError<T>) -> ToolFailure {
    let _ = poison;
    ToolFailure::Broken(ErrorData::internal_error(
        "les rendus de lecture sont empoisonnés",
        None,
    ))
}
