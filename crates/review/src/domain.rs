//! Le modèle de la fenêtre : où elle en est avec son serveur, et ce qu'elle
//! lui demande ensuite (SV-240, SV-242).
//!
//! Pur : ni egui, ni rmcp, ni tokio. L'adaptateur traduit chaque réponse du
//! serveur en [`Delivery`], la remet à [`Review::deliver`], et envoie
//! l'appel que celle-ci rend, s'il y en a un. La fenêtre dessine
//! [`Review::phase`] et [`Review::title`].
//!
//! **Un appel en vol à la fois**, tenu par la forme : la phase d'attache
//! porte l'appel qu'elle attend, dans une seule case. Une réponse n'est
//! acceptée que si elle répond à cet appel, et l'appel suivant n'existe
//! qu'une fois cette réponse reçue.
//!
//! **L'attache suit un seul ordre** : `initialize`, fait par l'adaptateur
//! et remis comme [`Delivery::Ready`], puis `tools/list`, puis une
//! lecture du projet, [`Call::Read`]. La fenêtre n'ouvre aucun `.svarog` :
//! elle demande au serveur de le faire. Le modèle ne connaît pas le chemin
//! du projet : il ne sert qu'à composer les requêtes, ce que fait
//! l'adaptateur, qui le reçoit à l'attache (`ChildServer`, `client/child.rs` ;
//! `HttpServer`, `client/http.rs`). Un projet neuf choisi sur l'accueil
//! (SV-355) est créé entre `tools/list` et la lecture, par
//! [`Call::Create`] : le serveur l'écrit, et la lecture le relit du disque
//! comme tout autre. Un fichier que la création trouve à sa place
//! ([`Delivery::Exists`]) n'est jamais recréé : la reprise le lit.
//!
//! **Une porte refusée est finale.** Le serveur partagé, joint en HTTP,
//! peut refuser le jeton avant `initialize` : [`Delivery::Denied`] le remet
//! au lieu de [`Delivery::Ready`], et la fenêtre montre le refus tel que la
//! porte l'écrit. Rien n'est relu ensuite : le jeton est celui de
//! l'environnement de la fenêtre, et une relecture le présenterait tel quel.
//!
//! **Une lecture est un seul appel du modèle.** En attache enfant,
//! l'adaptateur y enchaîne `project_open`, les pages de `timeline_inspect`
//! et de `media_list`, puis `project_close`, sans repasser par la fenêtre
//! (`client/read.rs`) : si le modèle menait chacun de ces appels, chacun
//! attendrait l'image suivante pour partir, et le serveur tiendrait le
//! verrou du projet d'image en image. Sur le serveur partagé, il lit les
//! mêmes pages sans ouvrir ni fermer (`client/shared.rs`). Les règles
//! d'ouverture et de fermeture vivent donc avec la lecture, et le modèle ne
//! voit que ce qu'elle a donné.
//!
//! **La scène est lue une fois, puis à chaque écriture, et quand la
//! fenêtre le demande.** Aucune réponse ne rend un second [`Call::Read`] :
//! une fois la scène là, défiler et zoomer ne coûtent aucun appel. Un geste
//! de la fenêtre est un [`Call::Write`], que [`Review::propose`] rend, un
//! seul à la fois : l'adaptateur y enchaîne l'ouverture, la garde,
//! l'opération, la sauvegarde, la relecture entière et la fermeture, sous
//! un seul verrou, en attache enfant (`client/write.rs`) ; la garde,
//! l'opération et la relecture sur le serveur partagé
//! (`client/shared.rs`). La scène relue remplace la précédente ([`Desk`]).
//! Ce que l'agent écrit entre-temps se voit à la relecture que
//! [`Review::reread`] rend, sur demande du propriétaire, [`Call::Reread`],
//! et, sur le serveur partagé, à celle que [`Review::follow`] rend quand
//! le serveur notifie ([`Delivery::Changed`], SV-276) ; rien ne le sonde,
//! hors du repli (`follow.rs`).
//!
//! **Un serveur perdu l'est pour de bon.** [`Delivery::Lost`] est accepté
//! dans toute phase, et plus rien ne change ensuite. Le piège : la réponse
//! d'un appel et l'avis de la mort du serveur arrivent par deux chemins de
//! l'adaptateur, sans ordre entre eux ; une réponse partie avant la mort
//! peut arriver après l'avis. Refusée, elle ferait une erreur de ce qui
//! n'en est pas une ; acceptée, elle relancerait l'attache vers un serveur
//! qui n'est plus là. Elle est donc absorbée.

mod advice;
mod ask;
mod attach;
mod call;
mod check;
mod choice;
mod described;
mod desk;
mod draft;
mod edit;
mod export;
mod film;
mod follow;
mod glance;
mod grip;
mod hush;
mod import;
mod live;
mod monitor;
mod outlook;
mod path;
mod phase;
mod playback;
mod pulse;
mod recent;
mod route;
mod said;
mod scene;
mod shelf;
mod shuttle;
mod snap;
mod still;
mod subtitles;
#[cfg(test)]
mod tests;
mod view;

pub use advice::{Aim, Origin, Tip, Verdict};
pub use call::{Call, Delivery, Listing, Unsolicited};
pub use check::{Checked, Concern, Flag};
pub use choice::{Choice, ChoiceError};
pub use described::{Described, Probe, Stream};
pub use desk::Desk;
pub use draft::{Cadence, Draft, Format};
pub use edit::{
    ADDABLE, Cast, Copied, Dress, Edit, FREEZE_HOLD, Followed, Gap, Glide, LayerChange, LayerOp,
    Looks, MOST_CUTS, Op, Placed, Plate, Preview, PunchIn, Seen, Stroke, Styling, TARGETS,
    TimeField, Times, Toward, TrackSetting, Tracking, Tune, Watch, kind_name, loud_volume, nested,
    read_seconds, shown_seconds, shown_speed,
};
pub use export::{
    CoverOrder, Export, Exported, Launched, Order, Output, OutputError, RenderId, Rendering,
    Report, Sound,
};
pub use film::{Filming, cells};
use follow::Follow;
pub use follow::Pace;
pub use glance::{Glance, Glanced, Peak, Sight};
pub use grip::{Carry, Gesture, Grip, Hold, Readout, Spot, Stage};
pub use hush::{Hush, Hushed, LEVELS, Proposal, Reason, SHORTEST, proposals};
pub use import::{Dropped, Unimported};
pub use live::{RATE, Voice, samples, voices};
pub use monitor::Shot;
pub use outlook::{Forecast, Lever, Outlook, Slot};
pub use path::{PathError, ProjectPath};
pub use phase::{Phase, Refusal};
pub use playback::{Fallback, Piece, Playback, Played, Reading, Reel, Served, Source, Stem};
pub use pulse::{MusicSnap, bars_on};
pub use recent::{Recent, Start};
pub use route::Route;
pub use said::Said;
pub use scene::{
    Analysis, Block, Ducking, Facts, Fade, Generation, ItemId, Knobs, Lane, LinkId, Making,
    MediaPage, Medium, Page, Pin, Resolution, Row, Scene, SceneError, Spanned, Steadying, Title,
    TrackId,
};
pub(crate) use scene::{Current, Paged, ShapeName};
pub use shelf::{Shelf, Shelved};
pub use shuttle::Shuttle;
pub use snap::Magnet;
pub use still::{Note, Still};
pub use subtitles::{
    Cue, CueField, Height, Highlight, Rewrite, SubtitleMode, SubtitleStyle, SubtitleTrack,
    Subtitles, preset_name,
};
pub use view::{Extent, Viewport, ZoomStep};

use attach::opening;

/// Le titre tant que le serveur n'a nommé aucun projet.
const UNNAMED: &str = "Svarog";

/// La fenêtre face à son serveur : la phase, le nom que le serveur a donné
/// au projet, ce que ses notifications font relire, le projet neuf qu'elle
/// doit encore faire créer, et l'export, préréglages compris (SV-352).
#[derive(Debug)]
pub struct Review {
    phase: Phase,
    name: Option<String>,
    follow: Follow,
    /// `None` une fois le projet créé, ou son fichier trouvé : une reprise
    /// de l'attache ne le recrée pas.
    draft: Option<Draft>,
    presets: Vec<String>,
    export: Export,
    /// La lecture du montage (SV-366).
    playback: Playback,
    /// Ce que la timeline montre des médias (SV-395).
    glances: glance::Glances,
}

impl Default for Review {
    fn default() -> Self {
        Self::new()
    }
}

impl Review {
    /// Une fenêtre qu'aucun serveur n'a encore rejointe.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            phase: Phase::Detached,
            name: None,
            follow: Follow::new(),
            draft: None,
            presets: Vec::new(),
            export: Export::new(),
            playback: Playback::new(),
            glances: glance::Glances::new(),
        }
    }

    /// Une fenêtre qui fera créer `draft` par son serveur, puis le lira
    /// (SV-355).
    #[must_use]
    pub fn creating(draft: Draft) -> Self {
        Self {
            draft: Some(draft),
            ..Self::new()
        }
    }

    /// Où en est la fenêtre.
    #[must_use]
    pub const fn phase(&self) -> &Phase {
        &self.phase
    }

    /// Le titre de la fenêtre : le dernier nom qu'une lecture a rendu —
    /// celui de `project_open` —, sinon « Svarog ».
    ///
    /// Jamais le nom du fichier : un projet porte son nom dans son contenu,
    /// qui n'a pas à être celui de son fichier (« Vidéo de test » dans
    /// `test.svarog`). Un titre tiré du chemin serait un nom que le serveur
    /// n'a pas dit. Il reste après la perte du serveur : c'est ce projet-là
    /// que la fenêtre regardait.
    #[must_use]
    pub fn title(&self) -> &str {
        self.name.as_deref().unwrap_or(UNNAMED)
    }

    /// Remet une réponse du serveur, et rend l'appel à lui adresser
    /// ensuite, que la fenêtre tient désormais pour en vol.
    ///
    /// Après [`Phase::Lost`], toute réponse est absorbée et rien n'est
    /// rendu (voir l'en-tête du module). [`Delivery::Changed`] est accepté
    /// dans toute autre phase, et ne rend rien : c'est [`Review::follow`]
    /// qui dit quand relire. [`Delivery::Framed`] va au moniteur, hors de
    /// l'appel du bureau, et rend la demande d'image suivante s'il en reste
    /// une (`monitor.rs`) ; [`Delivery::Exported`] à l'export, de même, et
    /// rend l'arrêt demandé pendant son vol (`export.rs`) ;
    /// [`Delivery::Played`] à la lecture, sans rien rendre (`playback.rs`).
    ///
    /// # Errors
    ///
    /// [`Unsolicited`] si la réponse ne répond pas à l'appel en vol ; la
    /// phase ne change pas.
    pub fn deliver(&mut self, delivery: Delivery) -> Result<Option<Call>, Unsolicited> {
        if self.phase == Phase::Lost {
            return Ok(None);
        }
        if matches!(delivery, Delivery::Changed) {
            self.follow.changed();
            return Ok(None);
        }
        if let Delivery::Framed(framed) = delivery {
            return Ok(self.framed(framed));
        }
        if let Delivery::Exported(exported) = delivery {
            return self.exported(exported).map_err(Unsolicited);
        }
        if let Delivery::Glanced(seen) = delivery {
            return Ok(self.looked(seen));
        }
        if let Delivery::Played(played) = delivery {
            return self.played(played).map(|()| None).map_err(Unsolicited);
        }
        self.advance(delivery).map_err(Unsolicited)?;
        Ok(self.follow.sent(self.phase.in_flight()))
    }
}
