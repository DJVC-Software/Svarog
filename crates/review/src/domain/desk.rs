//! Ce que la fenêtre tient d'un projet lu : la scène, ce que le serveur a
//! dit du dernier appel, et l'appel en vol, lecture ou écriture (SV-242,
//! SV-240).
//!
//! **Un appel en vol à la fois**, lecture comme écriture : tant que la
//! réponse n'est pas là, la fenêtre ne propose rien d'autre
//! ([`Review::propose`](super::Review::propose)) et ne relit pas
//! ([`Review::reread`](super::Review::reread)). Un geste qui suivrait dans
//! la file serait calculé sur une scène que l'appel en vol va remplacer.
//!
//! **Sauf derrière une relecture de suivi, qui cède la place** au geste
//! (SV-531, `desk/yielded.rs`).
//!
//! **La scène est celle du serveur.** Une écriture répond par la scène
//! relue dans la même session (`client/write.rs`, `client/shared.rs`),
//! qu'elle ait abouti ou non, et une relecture par la scène lue ; l'une
//! comme l'autre remplace la précédente en entier : l'aperçu d'un geste
//! n'en fait jamais partie. Un appel qui ne rend aucune scène — un refus,
//! une réponse illisible, une timeline qui bouge pendant la lecture —
//! laisse la dernière lue.
//!
//! **Ce qui est dit** ([`Said`]). Un refus du serveur, tel qu'il l'écrit ;
//! deux constats pour ce qui ne vient pas de lui : le projet qui a bougé —
//! depuis la lecture, ce que la garde a vu et sur quoi rien n'est écrit, ou
//! pendant une relecture —, et une réponse qui ne se lit pas. Un appel qui
//! aboutit ne dit rien : la scène parle.
//!
//! **Une écriture que sa relecture n'a pas suivie le dit**
//! ([`Desk::UNREAD`]). Sur le serveur partagé, l'opération peut aboutir et
//! sa relecture échouer : l'agent ferme le projet entre les deux, ou écrit
//! sous chaque reprise de la lecture. Le refus de la relecture, montré seul
//! au-dessus de la dernière scène, ferait d'un geste écrit un geste refusé,
//! le clip revenu à sa place d'avant. La fenêtre dit donc ce que
//! l'écriture laisse à dire, puis « non relu » et ce qui a empêché la
//! relecture ; « Relire » montre ensuite l'état du serveur.
//!
//! **Une relecture de suivi ne tait pas ce qu'un geste a dit** (SV-276,
//! `follow.rs`). Elle part d'elle-même, sur une notification de l'agent :
//! sous un agent qui écrit sans pause, elle suivrait chaque geste refusé de
//! si près que son refus ne resterait pas une image à l'écran. Ce qu'un
//! geste a laissé à dire reste donc jusqu'à l'appel suivant du
//! propriétaire. Ce qu'une lecture a dit, elle, est un état du serveur —
//! `no_project`, une réponse illisible — que la relecture qui lit remplace ;
//! et « non relu » se tait dès qu'une relecture a lu.
//!
//! **Décrire un média est un appel comme un autre** (SV-349) : il attend
//! son tour, et rien d'autre ne part avant sa réponse. Il ne touche pas la
//! scène ; sa réponse reste jusqu'à la description suivante.
//!
//! **Lire les sous-titres d'une langue aussi** (SV-354), et les corriger
//! est une écriture : l'une et l'autre répondent par les sous-titres lus,
//! qui remplacent les précédents, sans toucher la scène. Une lecture qui
//! n'a rien rendu laisse les derniers lus, comme une relecture laisse la
//! dernière scène.

use super::check::Checked;
use super::monitor::Monitor;
use super::still::Note;
use super::{Delivery, Described, Followed, Hushed, Said, Scene, Subtitles};

mod yielded;

/// La scène d'un projet lu, et l'appel qui la concerne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Desk {
    scene: Scene,
    said: Option<Said>,
    /// Vrai si `said` est ce que le dernier geste a laissé à dire.
    gestured: bool,
    /// Ce qui a empêché la relecture de la dernière écriture.
    unread: Option<Said>,
    flight: Option<Flight>,
    /// Vrai si une relecture de suivi a cédé la place à `flight` : sa
    /// réponse arrive la première (SV-531).
    yielded: bool,
    /// Ce qui se lit à côté de la scène ; en boîte, pour que la phase qui
    /// tient le bureau ne pèse ni une description ni des sous-titres dans
    /// chacune de ses autres formes. Les deux dans une seule boîte : une
    /// boîte de plus faisait passer la phase au seuil de
    /// `clippy::large_enum_variant` (SV-354).
    pub(super) aside: Box<Aside>,
    /// Le moniteur (`monitor.rs`), en boîte pour la même raison.
    pub(super) monitor: Box<Monitor>,
    /// Le nombre de scènes qui ont remplacé la première : une image visée
    /// sur une scène se redemande sur la suivante (`monitor.rs`).
    pub(super) generation: u64,
}

/// Ce que le bureau lit à côté de la scène, sans la toucher.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Aside {
    /// Le dernier média décrit (`described.rs`).
    pub(super) described: Option<Described>,
    /// Les derniers sous-titres lus (`subtitles.rs`).
    pub(super) subtitles: Option<Subtitles>,
    /// Les silences du dernier clip demandé (`hush.rs`).
    pub(super) hushed: Option<Hushed>,
    /// Ce que le dernier enregistrement de l'image ou la dernière copie
    /// des chapitres laissent à dire (`still.rs`).
    pub(super) note: Option<Note>,
    /// Le dernier contrôle du mix (`check.rs`).
    pub(super) checked: Option<Checked>,
    /// Ce que le dernier suivi a posé (`edit/subject.rs`).
    pub(super) followed: Option<Followed>,
}

/// L'appel que le bureau attend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flight {
    /// La lecture entière du projet, demandée par la fenêtre.
    Reading,
    /// Un geste, puis la relecture qui le suit.
    Writing,
    /// La relecture qu'une notification ou le repli fait partir.
    Following,
    /// La description d'un média.
    Describing,
    /// La lecture des sous-titres d'une langue.
    Captioning,
    /// Les silences de la voix d'un clip (SV-429).
    Hushing,
    /// L'image de la timeline, enregistrée (SV-448).
    Saving,
    /// Le contrôle du mix (SV-450).
    Checking,
}

impl Desk {
    /// Le constat d'une écriture dont la relecture n'a rendu aucune scène :
    /// la scène montrée est celle d'avant le geste.
    pub const UNREAD: &'static str = "non relu";

    /// La scène d'une lecture, sans rien à dire ni appel en vol.
    pub(super) fn new(scene: Scene) -> Self {
        Self {
            scene,
            said: None,
            gestured: false,
            unread: None,
            flight: None,
            yielded: false,
            aside: Box::default(),
            monitor: Box::default(),
            generation: 0,
        }
    }

    /// La scène que le serveur a rendue en dernier.
    #[must_use]
    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Ce que le dernier appel laisse à dire, `None` s'il a abouti, si
    /// aucun n'est parti, ou si un autre est en vol.
    #[must_use]
    pub const fn said(&self) -> Option<&Said> {
        self.said.as_ref()
    }

    /// Ce qui a empêché la relecture de la dernière écriture, que la
    /// fenêtre dit sous [`Desk::UNREAD`] ; `None` si elle a rendu sa scène,
    /// ou si le dernier appel n'était pas une écriture.
    #[must_use]
    pub const fn unread(&self) -> Option<&Said> {
        self.unread.as_ref()
    }

    /// Vrai tant qu'une écriture attend sa réponse.
    #[must_use]
    pub const fn writing(&self) -> bool {
        matches!(self.flight, Some(Flight::Writing))
    }

    /// Vrai tant qu'un appel du propriétaire attend sa réponse, lecture ou
    /// écriture : un geste n'a pas à partir. Une relecture de suivi n'en
    /// est pas un ; elle cède la place au geste (SV-531).
    #[must_use]
    pub const fn busy(&self) -> bool {
        matches!(self.flight, Some(flight) if !matches!(flight, Flight::Following))
    }

    /// Vrai tant qu'un appel attend sa réponse, relecture de suivi
    /// comprise.
    #[must_use]
    pub(crate) const fn flying(&self) -> bool {
        self.flight.is_some()
    }

    /// `flight` part : ce qui était dit concernait l'appel d'avant, sauf
    /// pour une relecture de suivi, qui n'en tait rien avant d'avoir lu.
    /// Un appel du propriétaire part derrière une relecture de suivi en
    /// vol, qui lui cède la place.
    ///
    /// `false` si un autre appel est en vol, et rien ne change.
    pub(super) fn start(&mut self, flight: Flight) -> bool {
        match self.flight {
            None => {}
            Some(Flight::Following) if flight != Flight::Following => self.yielded = true,
            Some(_) => return false,
        }
        self.flight = Some(flight);
        if flight != Flight::Following {
            self.said = None;
            self.unread = None;
            self.aside.note = None;
        }
        if flight == Flight::Writing {
            self.aside.followed = None;
        }
        true
    }

    /// La réponse de l'appel en vol, et le nom qu'une relecture a rendu ;
    /// rendue telle quelle si aucun appel n'est en vol ou si elle ne lui
    /// répond pas.
    ///
    /// En boîte, comme dans [`Review`](super::Review) : la scène qu'elle
    /// porte n'a pas à alourdir chaque `Result`.
    pub(super) fn answer(&mut self, delivery: Delivery) -> Result<Option<String>, Box<Delivery>> {
        let Some(flight) = self.flight else {
            return Err(Box::new(delivery));
        };
        if self.yielded {
            return self.answer_yielded(delivery);
        }
        let followed = flight == Flight::Following && matches!(delivery, Delivery::Read { .. });
        let named = self.take(flight, delivery)?;
        self.flight = None;
        if followed {
            self.unread = None;
            if !self.gestured {
                self.said = None;
            }
        } else {
            self.gestured = flight == Flight::Writing;
        }
        Ok(named)
    }

    /// La scène qu'une lecture a rendue, à la place de la dernière.
    fn read(&mut self, scene: Scene) {
        self.aside.hushed = None;
        self.scene = scene;
        self.generation += 1;
    }

    /// Ce que `delivery` remplace au bureau, en réponse à `flight`, et le
    /// nom qu'une relecture a rendu ; rendue telle quelle si elle ne lui
    /// répond pas.
    fn take(
        &mut self,
        flight: Flight,
        delivery: Delivery,
    ) -> Result<Option<String>, Box<Delivery>> {
        match (flight, delivery) {
            (Flight::Writing, Delivery::Wrote { said, scene }) => {
                self.aside.hushed = None;
                self.scene = scene;
                self.generation += 1;
                self.said = said;
            }
            (Flight::Writing, Delivery::Followed { followed, wrote }) => {
                let named = self.take(flight, *wrote)?;
                self.aside.followed = Some(followed);
                return Ok(named);
            }
            (Flight::Writing, Delivery::Unread { said, reread }) => {
                self.said = said;
                self.unread = Some(reread);
            }
            (Flight::Reading | Flight::Following, Delivery::Read { name, scene }) => {
                self.read(scene);
                return Ok(name);
            }
            (Flight::Describing, Delivery::Described(described)) => {
                self.aside.described = Some(described);
            }
            (Flight::Hushing, Delivery::Hushed(hushed)) => self.aside.hushed = Some(hushed),
            (Flight::Captioning | Flight::Writing, Delivery::Captioned { said, subtitles }) => {
                self.aside.subtitles = Some(subtitles);
                self.said = said;
            }
            (Flight::Saving, Delivery::Saved(path)) => self.aside.note = Some(Note::Saved(path)),
            (Flight::Checking, Delivery::Checked(checked)) => self.keep_checked(checked),
            (_, Delivery::Refused(refusal)) => self.said = Some(Said::Refused(refusal)),
            (_, Delivery::Unexpected) => self.said = Some(Said::Unexpected),
            (_, Delivery::Moved) => self.said = Some(Said::Stale),
            (_, unsolicited) => return Err(Box::new(unsolicited)),
        }
        Ok(None)
    }
}
