//! Ce que la fenêtre fait du projet, selon le serveur auquel elle
//! s'attache (SV-240, ADR 0016).
//!
//! **Son propre serveur** n'a qu'elle pour client, et n'a aucun projet
//! ouvert entre deux échanges : chaque lecture, chaque écriture ouvre le
//! projet et le referme (`read.rs`, `write.rs`), pour que le verrou du
//! fichier ne reste jamais à ce processus et que l'agent puisse ouvrir le
//! projet dans le sien.
//!
//! **Le serveur de l'agent, partagé**, tient un projet pour toutes ses
//! sessions : la fenêtre en est une de plus, et le projet ouvert est celui
//! du processus. Elle le lit et l'écrit sans l'ouvrir, et ne le ferme
//! jamais : `project_close` fermerait le projet de l'agent (`shared.rs`).
//!
//! **Seule l'attache partagée suit le serveur** ([`Tenure::pace`], SV-276).
//! L'agent y écrit, le serveur le notifie à la fenêtre, et elle relit.
//! Son propre serveur n'a rien à lui notifier, personne d'autre n'y
//! écrivant ; et un repli y rouvrirait le fichier à chaque intervalle, en
//! prenant le verrou que le `project_open` de l'agent attend.
//!
//! Une énumération, pas un trait : les deux attaches sont connues et
//! fermées, et ce qui les distingue est la suite des outils appelés, rien
//! du transport, qui reste générique (`client.rs`) ; l'attache partagée
//! s'éprouve donc sur le tube en mémoire du bouchon. Un trait asynchrone
//! demanderait en outre d'emballer chaque futur pour la tâche de l'attache,
//! qui doit être `Send`.

use std::time::Duration;

use rmcp::service::{Peer, RoleClient};

use svarog_timeline::{MixThresholds, Timecode};

use super::{
    caption, check, create, describe, export, frame, glance, held, hush, import, play, read,
    shared, still, write,
};
use crate::domain::{
    Aim, Delivery, Draft, Dropped, Edit, Glance, Hush, Op, Order, Pace, ProjectPath, Said, Served,
    Still,
};

/// Le rythme de la fenêtre sur le serveur partagé.
///
/// Une relecture sur notification un quart de seconde au moins après la
/// réponse de la précédente : relire à chaque notification d'un agent qui
/// écrit sans pause tiendrait le verrou du projet sans le rendre, pour des
/// états que personne n'a le temps de voir. Le serveur n'en envoie pas
/// plus vite (`crates/mcp/src/notify/relay.rs`). Le banc du suivi
/// (`cmd/svarog-mcp/tests/review/contention.rs`) mène le vrai modèle à ce
/// rythme sur `fixtures::large(1_000)` : 56 ou 57 relectures en 15 s, et
/// le p95 du `timeline_inspect` de l'agent au plus 0,06 ms au-dessus de
/// celui de l'agent seul dans la même passe, en profil `release`, sur
/// quatre passes ; ses tours, que le poste fait varier d'une passe à
/// l'autre de 25 231 à 30 144 sans fenêtre, en ont perdu de 0,7 à 12,4 %
/// (Écarts de SV-276). Le repli au bout d'une minute sans
/// nouvelle : sous le bail de 180 s au-delà duquel le serveur retire un
/// abonné resté sans appel, et sous les 300 s au bout desquelles il ferme
/// une session inactive (ADR 0017).
const SHARED: Pace = Pace {
    spacing: Duration::from_millis(250),
    fallback: Duration::from_secs(60),
};

/// Le rythme sur le serveur de la fenêtre, où rien ne se notifie : la
/// seule relecture qui parte d'elle-même est celle d'un média qui se
/// génère (SV-513, `domain/follow.rs`). Le repli, qu'aucun abonnement
/// perdu n'appelle ici, recule d'un jour : une échéance sans fin
/// déborderait l'horloge du réveil de la fenêtre.
const CHILD: Pace = Pace {
    spacing: Duration::from_millis(250),
    fallback: Duration::from_hours(24),
};

/// Ce que chaque lecture et chaque écriture font du projet.
pub(crate) enum Tenure {
    /// Le serveur que la fenêtre a lancé : chaque échange ouvre ce projet,
    /// puis le referme.
    Own(ProjectPath),
    /// Le serveur que la fenêtre a lancé, le projet gardé ouvert tant
    /// qu'elle l'est, et sauvegardé après chaque écriture (`held.rs`).
    Held(ProjectPath),
    /// Le serveur de l'agent : le projet est celui que le processus tient,
    /// jamais fermé par la fenêtre. Celui-ci, s'il est donné, est ouvert
    /// par la lecture de l'attache qui n'en trouve aucun ; ni une relecture
    /// ni une écriture n'ouvrent jamais. C'est l'attache HTTP qui la donne
    /// (`http.rs`).
    Shared(Option<ProjectPath>),
    /// Le serveur que la fenêtre a lancé en HTTP pour ses extensions
    /// (SV-407, ADR 0019) : le projet gardé ouvert comme [`Tenure::Held`],
    /// et suivi comme [`Tenure::Shared`], parce que les extensions y
    /// écrivent. Une relecture sauvegarde ce qu'elles ont écrit (`held.rs`).
    Served(ProjectPath),
}

impl Tenure {
    /// Le rythme auquel la fenêtre suit ce que le serveur lui notifie, ou,
    /// sur son propre serveur, une génération en cours.
    pub(super) const fn pace(&self) -> Pace {
        match self {
            Self::Own(_) | Self::Held(_) => CHILD,
            Self::Shared(_) | Self::Served(_) => SHARED,
        }
    }

    /// Crée le projet neuf `draft` en attache enfant, sous le chemin de
    /// l'attache (SV-355).
    pub(super) async fn create(&self, peer: &Peer<RoleClient>, draft: &Draft) -> Delivery {
        match self {
            Self::Own(path) | Self::Held(path) | Self::Served(path) => {
                create::own(peer, path, draft).await
            }
            // L'accueil ne lance que le serveur de la fenêtre : un projet
            // neuf demandé au serveur de l'agent s'ouvrirait pour toutes
            // ses sessions, à la place du sien.
            Self::Shared(_) => Delivery::Unexpected,
        }
    }

    /// La lecture de l'attache : rend la scène ou ce qui l'a empêchée.
    pub(super) async fn read(&self, peer: &Peer<RoleClient>) -> Delivery {
        match self {
            Self::Own(path) => read::read(peer, path).await,
            Self::Held(path) => held::read(peer, path).await,
            Self::Shared(project) => shared::read(peer, project.as_ref()).await,
            Self::Served(path) => held::followed(peer, path).await,
        }
    }

    /// La relecture que la fenêtre demande : en attache enfant, la même
    /// lecture, qui ouvre et referme ; sur le serveur partagé, sans rien
    /// ouvrir.
    pub(super) async fn reread(&self, peer: &Peer<RoleClient>) -> Delivery {
        match self {
            Self::Own(path) => read::read(peer, path).await,
            Self::Held(path) => held::read(peer, path).await,
            Self::Shared(_) => shared::reread(peer).await,
            Self::Served(path) => held::saved(peer, held::read(peer, path).await).await,
        }
    }

    /// Écrit `edit`, puis relit le projet ; une réplique corrigée, puis
    /// relit ses sous-titres (SV-354).
    pub(super) async fn write(&self, peer: &Peer<RoleClient>, edit: &Edit) -> Delivery {
        if let Op::Subtitles(rewrite) = &edit.op {
            let written = caption::write(self, peer, rewrite).await;
            return match self {
                Self::Held(_) | Self::Served(_) => held::saved(peer, written).await,
                Self::Own(_) | Self::Shared(_) => written,
            };
        }
        match self {
            Self::Own(path) => write::write(peer, path, edit).await,
            Self::Held(_) | Self::Served(_) => held::write(peer, edit).await,
            Self::Shared(_) => shared::write(peer, edit).await,
        }
    }

    /// Importe les fichiers déposés `files`, puis relit le projet : en
    /// attache enfant, dans la session d'une écriture, sauvegarde comprise ;
    /// sur le serveur partagé, sans rien ouvrir ni sauvegarder.
    pub(super) async fn import(&self, peer: &Peer<RoleClient>, files: &[Dropped]) -> Delivery {
        match self {
            Self::Own(path) => import::own(peer, path, files).await,
            Self::Held(_) | Self::Served(_) => held::import(peer, files).await,
            Self::Shared(_) => import::shared(peer, files).await,
        }
    }

    /// Décrit le média `media` : en attache enfant, le projet ouvert puis
    /// refermé autour de `media_info` ; sur le serveur partagé, sans rien
    /// ouvrir.
    pub(super) async fn describe(&self, peer: &Peer<RoleClient>, media: &str) -> Delivery {
        match self {
            Self::Own(path) => describe::own(peer, path, media).await,
            Self::Held(_) | Self::Shared(_) | Self::Served(_) => {
                describe::shared(peer, media).await
            }
        }
    }

    /// Les silences que `hush` demande (SV-429), ouvert et refermé en
    /// attache enfant comme une description.
    pub(super) async fn hush(&self, peer: &Peer<RoleClient>, hush: &Hush) -> Delivery {
        match self {
            Self::Own(path) => hush::own(peer, path, hush).await,
            Self::Held(_) | Self::Shared(_) | Self::Served(_) => hush::shared(peer, hush).await,
        }
    }

    /// Le contrôle du mix sous `thresholds` (SV-450), et les conseils pour
    /// le réseau d'`aim` (SV-439), ouvert et refermé en
    /// attache enfant comme les silences.
    pub(super) async fn check(
        &self,
        peer: &Peer<RoleClient>,
        thresholds: &MixThresholds,
        aim: Option<&Aim>,
    ) -> Delivery {
        match self {
            Self::Own(path) => check::own(peer, path, (thresholds, aim)).await,
            Self::Held(_) | Self::Shared(_) | Self::Served(_) => {
                check::shared(peer, (thresholds, aim)).await
            }
        }
    }

    /// L'image composée de la timeline à l'instant `at`, pour le moniteur,
    /// ouverte et refermée en attache enfant comme une lecture.
    pub(super) async fn frame(&self, peer: &Peer<RoleClient>, at: Timecode) -> Delivery {
        match self {
            Self::Own(path) => frame::own(peer, path, at).await,
            Self::Held(_) | Self::Shared(_) | Self::Served(_) => frame::shared(peer, at).await,
        }
    }

    /// L'export `order` lancé (SV-352) : en attache enfant, le projet
    /// ouvert puis refermé autour de `render_start`, qui en fige
    /// l'instantané ; sur le serveur partagé, sans rien ouvrir. Vers un
    /// chemin déjà occupé, rien ne part (`export.rs`).
    pub(super) async fn export(&self, peer: &Peer<RoleClient>, order: &Order) -> Delivery {
        if export::taken(order) {
            return Delivery::Exported(Err(Said::Exists));
        }
        match self {
            Self::Own(path) => export::own(peer, path, order).await,
            Self::Held(_) | Self::Shared(_) | Self::Served(_) => export::shared(peer, order).await,
        }
    }

    /// Les morceaux du montage à lire depuis `from`, et ceux qui se
    /// rendent encore (SV-366, SV-454) : en attache enfant, le projet
    /// ouvert puis refermé autour de `preview`, comme une image ; sur le
    /// serveur partagé, sans rien ouvrir.
    pub(super) async fn play(
        &self,
        peer: &Peer<RoleClient>,
        from: Timecode,
        served: Option<Served>,
    ) -> Delivery {
        let asked = (from, served);
        match self {
            Self::Own(path) => play::own(peer, path, asked).await,
            Self::Held(_) | Self::Shared(_) | Self::Served(_) => play::shared(peer, asked).await,
        }
    }

    /// L'image `still` de la timeline écrite dans son fichier (SV-448),
    /// ouverte et refermée en attache enfant comme une description.
    pub(super) async fn still(&self, peer: &Peer<RoleClient>, still: Still) -> Delivery {
        match self {
            Self::Own(path) => still::own(peer, path, still).await,
            Self::Held(_) | Self::Shared(_) | Self::Served(_) => still::shared(peer, &still).await,
        }
    }

    /// Ce que la timeline montre d'un média (SV-395), ouvert et refermé en
    /// attache enfant comme une image.
    pub(super) async fn glance(&self, peer: &Peer<RoleClient>, glance: &Glance) -> Delivery {
        match self {
            Self::Own(path) => glance::own(peer, path, glance).await,
            Self::Held(_) | Self::Shared(_) | Self::Served(_) => glance::shared(peer, glance).await,
        }
    }
}
