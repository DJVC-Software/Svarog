//! Ce qui passe entre le modèle et l'adaptateur : l'appel que le modèle
//! rend, ce que l'adaptateur remet en réponse (voir l'en-tête de
//! `domain.rs`), et la réponse qu'aucun appel n'attend. Celle-ci vient de
//! `domain.rs`, que les sous-titres faisaient passer 300 lignes (SV-354).

use std::path::PathBuf;

use svarog_timeline::{MixThresholds, Timecode};

use super::{
    Aim, Checked, Described, Draft, Dropped, Edit, Exported, Followed, Glance, Hush, Hushed, Order,
    Played, Refusal, RenderId, Said, Scene, Served, Shot, Sight, Still, Subtitles,
};

/// Une requête de la fenêtre au serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    /// `tools/list`.
    ListTools,
    /// La création du projet neuf que l'accueil a choisi (SV-355) :
    /// `project_new`, `project_save`, puis `project_close`. Elle précède la
    /// lecture de l'attache, qui relit le fichier écrit.
    Create(Draft),
    /// La lecture entière du projet, celle de l'attache : sur le serveur
    /// partagé, elle ouvre le projet donné si le processus n'en tient
    /// aucun.
    Read,
    /// La relecture d'une scène montrée, demandée par la fenêtre : la même
    /// lecture, qui n'ouvre jamais rien sur le serveur partagé.
    Reread,
    /// Le repli, faute de notification (SV-276) : l'abonnement à la
    /// ressource du projet repris, puis la relecture.
    Fallback,
    /// Ce geste écrit dans le projet, puis le projet relu dans la même
    /// session.
    Write(Edit),
    /// `media_import` sur chacun de ces fichiers déposés qui a un chemin,
    /// l'un après l'autre, puis le projet relu dans la même session
    /// (SV-350). Une écriture comme un geste : elle en a la réponse.
    Import(Vec<Dropped>),
    /// `media_info` sur ce média, que le propriétaire vient de choisir.
    Describe(String),
    /// `subtitles_get` sur cette langue, que le propriétaire vient de
    /// valider (SV-354).
    Caption(String),
    /// `media_analyze` op `silences` : les silences de la voix d'un clip,
    /// pour « Couper les silences » (SV-429).
    Hush(Hush),
    /// `preview` : l'image composée de la timeline à cet instant, pour le
    /// moniteur (SV-357) ; celle du contenu du bloc ouvert, s'il en est
    /// un (SV-551).
    Frame(Timecode, Option<String>),
    /// `render_start` : l'export que le propriétaire lance (SV-352).
    Export(Order),
    /// `render_status` sur ce rendu : le suivi de l'export.
    Track(RenderId),
    /// `render_cancel` sur ce rendu : l'arrêt de l'export.
    Halt(RenderId),
    /// `preview` op `play` depuis cet instant : les morceaux du montage et
    /// son son, et ceux qui se rendent encore (SV-366, SV-454) ; les
    /// répliques que la fenêtre ne dessine pas incrustées (SV-479) ; le
    /// contenu du bloc ouvert à la place du projet (SV-551).
    Play(Timecode, Option<Served>, Option<String>),
    /// `preview` sur un média seul, ou `media_analyze` : ce que la timeline
    /// montre d'un média (SV-395).
    Glance(Glance),
    /// `preview` op `frame` avec `output` : l'image de la timeline à cet
    /// instant, au cadre entier du projet, écrite en PNG dans ce fichier
    /// (SV-448), avec les sous-titres que la fenêtre montre (SV-455).
    Still(Still),
    /// `timeline_inspect` avec `checks` : le contrôle du mix sous ces
    /// seuils (SV-450), et les conseils pour un réseau visé (SV-439).
    Check(MixThresholds, Option<Aim>),
}

/// Une réponse qu'aucun appel en vol n'attend.
///
/// L'adaptateur n'envoie un appel que lorsque
/// [`Review::deliver`](super::Review::deliver) le rend : cette erreur dit
/// qu'il a remis ce qu'on ne lui demandait pas, pas que le serveur s'est
/// trompé.
#[derive(Debug, thiserror::Error)]
#[error("réponse qu'aucun appel n'attend : {0:?}")]
pub struct Unsolicited(pub(super) Box<Delivery>);

/// Ce que `tools/list` a publié, toutes pages lues.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// Le nom de chaque outil.
    pub tools: Vec<String>,
    /// Les préréglages que le schéma de `render_start` accepte, dans son
    /// ordre (SV-352) ; vide s'il n'en publie aucun.
    pub presets: Vec<String>,
}

/// Ce que l'adaptateur remet : la réponse du serveur à l'appel en vol, ou
/// ce qui est arrivé au serveur lui-même.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// `initialize` a répondu : le serveur est là.
    Ready,
    /// `tools/list` a répondu.
    Listed(Listing),
    /// Le projet neuf est créé, écrit dans son fichier, et refermé.
    Created,
    /// Le fichier du projet neuf était déjà là quand sa création a pris son
    /// verrou : rien n'est écrit, et le projet est refermé.
    Exists,
    /// La lecture a donné cette scène.
    Read {
        /// Le nom que `project_open` rend, `None` s'il n'en rend pas — ce
        /// que fait `project_open` sur `main`, dont la réponse ne porte
        /// aucun nom (SV-342).
        name: Option<String>,
        /// Ce que la lecture donne à dessiner.
        scene: Scene,
    },
    /// L'écriture, ou l'import d'un dépôt, est passée par le serveur, et le
    /// projet a été relu dans la même session.
    Wrote {
        /// Ce qu'elle laisse à dire ; `None` si elle a abouti.
        said: Option<Said>,
        /// Ce que la relecture donne à dessiner.
        scene: Scene,
    },
    /// Une écriture qui a suivi un sujet (SV-502) : ce que le serveur a
    /// posé, puis ce que l'écriture rend.
    Followed {
        /// Ce que le suivi a posé.
        followed: Followed,
        /// Ce que l'écriture rend, sa relecture comprise.
        wrote: Box<Delivery>,
    },
    /// L'écriture est passée par le serveur, et la relecture qui la suit
    /// n'a rendu aucune scène : la scène reste la dernière lue, celle
    /// d'avant le geste ([`Desk::UNREAD`](super::Desk::UNREAD)).
    Unread {
        /// Ce que l'écriture laisse à dire ; `None` si elle a abouti, ou si
        /// la relecture dit la même chose.
        said: Option<Said>,
        /// Ce qui a empêché la relecture.
        reread: Said,
    },
    /// `media_info` a décrit le média demandé.
    Described(Described),
    /// Les silences de la voix d'un clip (SV-429).
    Hushed(Hushed),
    /// Les sous-titres d'une langue, lus, ou relus après la correction
    /// d'une réplique (SV-354).
    Captioned {
        /// Ce que la correction laisse à dire ; `None` si elle a abouti, et
        /// pour une lecture.
        said: Option<Said>,
        /// Ce que la lecture a rendu.
        subtitles: Subtitles,
    },
    /// La réponse d'une demande d'image : l'image, ou ce qui l'a empêchée.
    /// Elle ne répond pas à l'appel du bureau, qu'elle ne touche pas.
    Framed(Result<Shot, Said>),
    /// La réponse d'un appel d'export (SV-352), ou ce qui l'a empêchée ;
    /// hors de l'appel du bureau, comme une image.
    Exported(Result<Exported, Said>),
    /// La réponse d'un appel de lecture (SV-366), ou ce qui l'a empêchée ;
    /// hors de l'appel du bureau, comme l'export.
    Played(Result<Played, Said>),
    /// La réponse d'un coup d'œil (SV-395), ou ce qui l'a empêché ; hors de
    /// l'appel du bureau, comme une image.
    Glanced(Result<Sight, Said>),
    /// L'image demandée par [`Call::Still`] est écrite dans ce fichier.
    Saved(PathBuf),
    /// Le contrôle du mix demandé par [`Call::Check`] (SV-450).
    Checked(Checked),
    /// Un outil a refusé (`is_error`) ; pour une écriture, rien n'a été
    /// relu.
    Refused(Refusal),
    /// Ni la réponse attendue ni un refus : une erreur de protocole, ou une
    /// réponse qui ne se lit pas.
    Unexpected,
    /// La timeline a bougé pendant la lecture, à chaque reprise : ses pages
    /// ne portaient pas toutes le rang d'historique de la première
    /// (SV-269). Rien n'est assemblé.
    Moved,
    /// Le serveur n'est plus là : processus mort, transport fermé, ou
    /// jamais lancé.
    Lost,
    /// La porte du serveur partagé a refusé l'attache, avant `initialize` :
    /// le statut de sa réponse en code, son corps en message, tels qu'elle
    /// les écrit. La première réponse, et la dernière.
    Denied(Refusal),
    /// Le serveur a notifié qu'une autre session a changé le projet
    /// (SV-276). Elle ne répond à aucun appel.
    Changed,
}
