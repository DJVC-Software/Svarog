//! Ce que l'op `play` lit : le montage copié sous le verrou du projet, ses
//! empreintes et ses rendus, hors de lui.
//!
//! **Deux empreintes, une par côté** (SV-412, `print.rs`) : celle de
//! l'image et celle du son, chacune tirée de ce que son côté lit de la
//! timeline écrite — réglages, pistes, durée — et de l'index des médias.
//! Un geste, un média réimporté ailleurs, un autre encodage donnent un
//! autre nom au côté qu'ils touchent ; un retour en arrière redonne celui
//! d'avant, et son fichier se relit sans rendu. Les marqueurs, les
//! régions, les liens et le compteur d'identifiants n'y entrent pas : le
//! rendu ne les lit pas, et le compteur, qu'une annulation ne recule pas,
//! changerait le nom d'un montage revenu tel quel. Un média réécrit en
//! place sous le même chemin ne change rien : le serveur ne relit pas les
//! sources pour une lecture.
//!
//! **L'image en morceaux** (SV-449, `cuts.rs`) : chacun de quelques
//! secondes, rendu seul sous `picture/` et nommé par l'empreinte de ce
//! qui touche son intervalle (`print/piece.rs`). Le son reste d'un seul
//! tenant sous `sound/` : un mélange se rend vite, et coupé il
//! s'entendrait aux jointures. La fenêtre lit les morceaux elle-même,
//! bout à bout, sous ce son (SV-454) : rien ne les assemble. Un geste
//! sur le son ne rend que le son ; une retouche de l'image, que les
//! morceaux qu'elle touche.
//!
//! **Léger, pas fidèle à l'octet** : H.264 à CRF 28 et AAC 128 kbit/s, à
//! la résolution du projet. La fenêtre réduit l'image à la lecture ; un
//! moniteur n'a pas besoin de la qualité d'un envoi. L'encodeur va à
//! l'allure d'un brouillon ([`Pace::Draft`], SV-449) : un morceau de deux
//! secondes se rend en une fraction du temps du réglage par défaut, pour
//! un fichier plus lourd.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rmcp::model::ErrorData;
use serde_json::Value;
use svarog_media::MediaIndex;
use svarog_project::LanguageTag;
use svarog_project::ProjectService;
use svarog_render::{RenderJob, Streams, Subtitles};
use svarog_timeline::{LayerId, MediaId, TimeRange, Timecode, Timeline};

use crate::error::{ToolError, ToolFailure};

use super::captions::{self, Captions};
use super::cuts::pieces;
pub(super) use super::job::job_of;
use super::letters::picture;
use super::live::split;
use super::print::{Montage, Side, fingerprint, piece_print};
use super::prune::{Budget, PIECES, WHOLE};
use super::stem::{Stem, stemmed};

/// La langue des répliques que la fenêtre ne dessine pas, ses
/// sous-titres tels que le projet les attache, et leurs rangs.
pub(super) type Served = (LanguageTag, Subtitles, Vec<usize>);

/// Ce qui se copie sous le verrou du projet.
pub(super) struct Cut {
    written: Value,
    media: MediaIndex,
    dir: PathBuf,
}

/// Un fichier de la lecture : fini, et provisoire tant qu'il se rend.
pub(super) struct Piece {
    /// Le fichier fini.
    pub(super) file: PathBuf,
    /// Le fichier que le rendu écrit, renommé à sa fin.
    pub(super) part: PathBuf,
    /// Ce que son répertoire garde des rendus d'avant.
    pub(super) budget: Budget,
}

impl Piece {
    /// `<dir>/<key>.mp4`, et son provisoire, sous `budget`.
    pub(super) fn named(dir: &Path, key: &str, budget: Budget) -> Self {
        Self {
            file: dir.join(format!("{key}.mp4")),
            part: dir.join(format!("{key}.part")),
            budget,
        }
    }
}

/// Un morceau de l'image : son fichier, et l'intervalle qu'il rend ;
/// `None`, la timeline entière.
pub(super) struct Shard {
    /// Le fichier du morceau.
    pub(super) piece: Piece,
    /// L'intervalle rendu.
    pub(super) range: Option<TimeRange>,
}

/// Le montage à lire : ses fichiers, et ce qui les rend.
pub(super) struct Take {
    /// Les morceaux de l'image, dans l'ordre de lecture.
    pub(super) shards: Vec<Shard>,
    /// Le son seul.
    pub(super) sound: Piece,
    /// Les médias que la fenêtre mixe en direct.
    pub(super) sources: Vec<MediaId>,
    /// Le son de ce qu'elle ne mixe pas ; `None` si elle mixe tout.
    pub(super) stem: Option<Stem>,
    /// Le répertoire de lecture du projet.
    pub(super) dir: PathBuf,
    /// La durée du montage.
    pub(super) duration: Timecode,
    /// La largeur et la hauteur de l'image rendue.
    pub(super) resolution: (u32, u32),
    /// Les calques que la fenêtre ne dessine pas, quand elle dessine les
    /// autres (SV-470) ; `None` quand l'image les rend tous.
    pub(super) letters: Option<Vec<LayerId>>,
    /// Les répliques que la fenêtre ne dessine pas, incrustées (SV-479).
    pub(super) captions: Option<Captions>,
    timeline: Arc<Timeline>,
    /// La timeline dont l'image se rend : sans les titres que la fenêtre
    /// dessine.
    picture: Arc<Timeline>,
    pub(super) media: Arc<MediaIndex>,
}

impl Cut {
    /// Ce que `service` sert du projet ouvert, copié.
    ///
    /// # Errors
    ///
    /// `no_project` sans projet ouvert ; [`ToolFailure::Broken`] si la
    /// timeline ne s'écrit pas.
    pub(super) fn taken(service: &ProjectService) -> Result<Self, ToolFailure> {
        let editor = service.editor().map_err(ToolError::from)?;
        Ok(Self {
            written: serde_json::to_value(editor.timeline()).map_err(|error| broken(&error))?,
            media: service.media().index().clone(),
            dir: service.playback_dir().map_err(ToolError::from)?,
        })
    }

    /// La même copie, dont l'index des médias est `media` : celui qui
    /// nomme les analyses de stabilisation finies (SV-522).
    pub(super) fn with_media(self, media: MediaIndex) -> Self {
        Self { media, ..self }
    }

    /// La timeline copiée, relue de sa forme écrite.
    fn timeline(&self) -> Result<Timeline, ToolFailure> {
        serde_json::from_value(self.written.clone()).map_err(|error| broken(&error))
    }

    /// Le montage relu, et ses empreintes : à jouer hors de l'exécuteur,
    /// la relecture croissant avec la timeline.
    ///
    /// # Errors
    ///
    /// [`ToolFailure::Broken`] si la timeline copiée ne se relit pas.
    pub(super) fn take(self, live_text: bool, served: Option<Served>) -> Result<Take, ToolFailure> {
        let timeline = self.timeline()?;
        let letters =
            picture(&timeline, &self.written, live_text).map_err(|error| broken(&error))?;
        let (written, shown) = letters
            .as_ref()
            .map_or((&self.written, &timeline), |it| (&it.written, &it.timeline));
        let montage = Montage {
            written,
            duration: timeline.duration(),
            media: &self.media,
        };
        let captions = captions::burnt(served, &self.dir)?;
        let shards = shards(&montage, (shown, captions.as_ref()), &self.dir)?;
        let montage = Montage {
            written: &self.written,
            ..montage
        };
        let sound = fingerprint(&montage, Side::Sound).map_err(|error| broken(&error))?;
        let live =
            split((&timeline, &self.written), &self.media).map_err(|error| broken(&error))?;
        let stem = live
            .stem
            .map(|stem| stemmed(stem, live.fallback, (&self.media, &self.dir)))
            .transpose()?;
        let timeline = Arc::new(timeline);
        Ok(Take {
            shards,
            sound: Piece::named(&self.dir.join("sound"), &sound, WHOLE),
            sources: live.sources,
            stem,
            dir: self.dir,
            duration: timeline.duration(),
            resolution: timeline.settings().resolution(),
            letters: letters.as_ref().map(|it| it.kept.clone()),
            captions,
            picture: letters.map_or_else(|| Arc::clone(&timeline), |it| Arc::new(it.timeline)),
            timeline,
            media: Arc::new(self.media),
        })
    }
}

impl Take {
    /// Les fichiers finis du montage : ses morceaux, son son et sa tige.
    pub(super) fn files(&self) -> Vec<PathBuf> {
        let shards = self.shards.iter().map(|shard| shard.piece.file.clone());
        let stem = self.stem.iter().map(|stem| stem.piece.file.clone());
        shards
            .chain([self.sound.file.clone()])
            .chain(stem)
            .collect()
    }

    /// Le rang du morceau qui montre l'instant `at` ; le premier si aucun
    /// ne le montre, `at` au bout du montage ou au-delà.
    pub(super) fn head(&self, at: Timecode) -> usize {
        self.shards
            .iter()
            .position(|shard| shard.range.is_some_and(|range| at < range.end()))
            .unwrap_or(0)
    }

    /// L'intervalle que montre le morceau `shard` : le sien, ou le
    /// montage entier.
    pub(super) fn span(&self, shard: &Shard) -> (Timecode, Timecode) {
        shard
            .range
            .map_or((Timecode::ZERO, self.duration), |range| {
                (range.start(), range.end())
            })
    }

    /// Le rendu de `streams` du montage, sur `range` ou en entier, vers
    /// le fichier provisoire `part`.
    ///
    /// # Errors
    ///
    /// Les refus de [`RenderJob::new`] : une timeline vide, notamment.
    pub(super) fn job(
        &self,
        streams: Streams,
        part: &Path,
        range: Option<TimeRange>,
    ) -> Result<RenderJob, ToolError> {
        let (timeline, subtitles) = match streams {
            Streams::Picture => (&self.picture, self.burnt(range)),
            _ => (&self.timeline, None),
        };
        job_of(timeline, &self.media, (streams, part), (range, subtitles))
    }

    /// Les répliques à incruster dans le morceau de `range`, ou dans
    /// l'image entière, si l'une d'elles s'y montre.
    fn burnt(&self, range: Option<TimeRange>) -> Option<Subtitles> {
        let captions = self.captions.as_ref()?;
        range
            .is_none_or(|range| captions.touch(range))
            .then(|| captions.subtitles.clone())
    }
}

/// Les morceaux de l'image de `montage`, sous `picture` dans `dir`, ceux
/// que des répliques incrustées touchent sous une clé à part. Une timeline hors
/// de la grille se rend d'un seul morceau, nommé par l'empreinte de
/// l'image entière.
fn shards(
    montage: &Montage<'_>,
    (timeline, captions): (&Timeline, Option<&Captions>),
    dir: &Path,
) -> Result<Vec<Shard>, ToolFailure> {
    let dir = &dir.join("picture");
    let Some(ranges) = pieces(timeline).map_err(ToolError::from)? else {
        let whole = fingerprint(montage, Side::Picture).map_err(|error| broken(&error))?;
        let whole = captions::captioned(whole, captions.map(|it| it.print.as_str()));
        let piece = Piece::named(dir, &whole, PIECES);
        return Ok(vec![Shard { piece, range: None }]);
    };
    ranges
        .into_iter()
        .map(|range| {
            let key = piece_print(montage, timeline, range).map_err(|error| broken(&error))?;
            let touched = captions.filter(|it| it.touch(range));
            let key = captions::captioned(key, touched.map(|it| it.print.as_str()));
            let piece = Piece::named(dir, &key, PIECES);
            Ok(Shard {
                piece,
                range: Some(range),
            })
        })
        .collect()
}

/// La timeline ne fait pas l'aller-retour de sa forme écrite : le serveur
/// est à réparer (ADR 0007, `-32603`), comme pour `render_start`.
pub(super) fn broken(error: &serde_json::Error) -> ToolFailure {
    // `rmcp` journalise l'erreur rendue ; le détail ne dirait rien à
    // l'agent.
    let _ = error;
    ToolFailure::Broken(ErrorData::internal_error(
        "l'instantané de la timeline ne se relit pas",
        None,
    ))
}
