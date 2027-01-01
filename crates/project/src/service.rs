//! Le cas d'usage du projet : le créer ou l'ouvrir, l'éditer, le
//! sauvegarder, le fermer.
//!
//! Ce que les tickets précédents ont livré ne se rencontre nulle part
//! ailleurs : `save` écrit le projet qu'on lui donne (SV-112), `load` le
//! relit avec ce qu'il viole et ce qui manque (SV-112, SV-113),
//! [`Autosave`] pose ce qui n'est pas encore sauvegardé (SV-114),
//! [`ProjectLock`] réserve l'ouverture à un processus (SV-115), et
//! `svarog_media` importe les médias sous l'index d'un projet (SV-064).
//! [`ProjectService`] est l'endroit où tout cela tient ensemble, et il est
//! le seul à connaître le fichier ouvert.
//!
//! **Le projet ouvert n'est pas un [`Project`](crate::Project).** Sa
//! timeline vit dans l'[`Editor`] (SV-039), qui la possède pour en garder
//! l'historique, et son index dans le [`MediaService`], qui l'interroge à
//! chaque import ; les rassembler demanderait de copier la timeline, que
//! le domaine refuse de copier — elle porte le générateur d'identifiants.
//! Ce qui s'écrit est donc une vue empruntée,
//! [`ProjectParts`](crate::ProjectParts), que `save` et [`Autosave`]
//! prennent aussi bien qu'un projet rassemblé.
//!
//! **Le générateur d'identifiants du projet est celui de sa timeline.** Il
//! n'y en a qu'un : la timeline le porte, le fichier l'écrit avec elle
//! sous `timeline.ids`, et elle le prête (`Editor::ids_mut`) à l'import
//! d'un média, qui ne sait qu'après coup s'il en consommera un — un
//! contenu déjà indexé garde le sien. Un second compteur, dans le service
//! ou dans le projet, servirait les mêmes valeurs ; l'écrire à la racine
//! du fichier demanderait une clé de plus, donc une version de schéma et
//! sa migration (SV-111), pour un compteur que la timeline porte déjà.
//!
//! **Ce que le fichier dit de sa dernière écriture se pose ici.** Le
//! domaine n'a ni dépendance calendaire ni idée du logiciel qui l'écrit
//! (ADR 0005) : [`ProjectService::new_project`] pose `created_at`,
//! `modified_at` et `app_version`, et [`ProjectService::save`] remet les
//! deux derniers — l'instant du système et la version que le service
//! annonce — juste avant d'écrire, sans quoi un projet créé par une
//! version et sauvegardé par une autre annoncerait la première. L'horloge
//! de la sauvegarde automatique est d'une autre nature : un [`Instant`]
//! monotone, que `edit.rs` lit à chaque commande.
//!
//! **La révision dit que ce que le service sert a changé.** Elle avance
//! quand le montage a été écrit — ce que la révision de l'[`Editor`] dit,
//! et non son rang —, quand l'index des médias a changé, quand une piste de
//! sous-titres s'attache, et quand un projet s'ouvre, se crée ou se ferme ;
//! jamais sur une lecture, un refus qui n'a rien écrit ou une sauvegarde,
//! qui écrit le fichier sans rien changer de ce qui est servi. Un refus qui
//! a tiré un identifiant avant de refuser n'a avancé que le générateur de
//! la timeline : la révision ne bouge pas, alors que la forme sérialisée
//! de la timeline, qui le porte, a changé (`Editor::revision`). C'est ce
//! qu'un serveur partagé entre plusieurs sessions (ADR 0016) compare avant
//! et après avoir tenu le service, pour dire aux autres qu'elles ont à
//! relire (SV-276).
//!
//! Les cas d'usage vivent dans les sous-modules, par responsabilité :
//! `session` crée, ouvre et ferme, `persist` sauvegarde, `edit` applique
//! une commande et importe un média, `media` laisse lire ce que le service
//! des médias porte du projet ouvert, `subtitles` attache et relit les
//! pistes de sous-titres.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use svarog_media::{MediaIndex, MediaService};
use svarog_speech::{Glossary, LanguageTag};
use svarog_timeline::Editor;

use crate::domain::{ProjectMeta, ProjectParts, ProjectSettings};
use crate::error::Error;
use crate::io::{Autosave, ProjectLock};
use crate::port::PathGuard;
use crate::subtitles::SubtitleTrack;

mod block;
mod edit;
mod generated;
mod media;
mod nest;
mod opening;
mod persist;
mod playback;
mod session;
mod steady;
mod subtitles;

pub use self::block::is_block_note;
pub use self::session::{NewProject, OpenReport};

/// Ce que le service reçoit à la construction.
///
/// Une structure plutôt que quatre paramètres nus (docs/INGENIERIE.md
/// § 3.2) : trois réglages du même type primitif se donnent dans le
/// désordre sans que le compilateur s'en aperçoive.
pub struct ProjectDeps {
    /// Le service des médias : il importe, et il porte l'index du projet
    /// ouvert.
    pub media: MediaService,
    /// Combien d'opérations l'[`Editor`] remonte ; au-delà, la plus
    /// ancienne est oubliée.
    pub history: NonZeroUsize,
    /// Ce qui doit s'écouler entre deux sauvegardes automatiques.
    pub autosave_interval: Duration,
    /// La version du logiciel qui écrit : le fichier la porte
    /// ([`ProjectMeta::app_version`]) à la création comme à chaque
    /// sauvegarde, puisqu'elle dit qui l'a écrit *en dernier*. Indicative :
    /// c'est `schema_version` qui dit ce que le fichier contient.
    pub app_version: String,
    /// Ce que l'appelant autorise le chargement à ouvrir : les chemins de
    /// médias qu'un fichier `.svarog` nomme sont une entrée externe
    /// (docs/INGENIERIE.md § 7), et c'est l'appelant qui dit lesquels lui
    /// appartiennent. [`Anywhere`](crate::Anywhere) pour qui ne borne rien.
    pub bounds: Arc<dyn PathGuard>,
}

/// Le service du projet : un projet ouvert à la fois, son verrou, sa
/// sauvegarde automatique et ses médias.
///
/// Se construit par [`ProjectService::new`]. Un projet s'ouvre par
/// [`ProjectService::new_project`] ou [`ProjectService::open`], s'édite par
/// [`ProjectService::command`] et [`ProjectService::import_media`], s'écrit
/// par [`ProjectService::save`] et se rend par [`ProjectService::close`].
pub struct ProjectService {
    media: MediaService,
    history: NonZeroUsize,
    autosave_interval: Duration,
    app_version: String,
    bounds: Arc<dyn PathGuard>,
    open: Option<Session>,
    revision: u64,
}

impl ProjectService {
    /// Le service sur `deps`, sans projet ouvert.
    #[must_use]
    pub fn new(deps: ProjectDeps) -> Self {
        Self {
            media: deps.media,
            history: deps.history,
            autosave_interval: deps.autosave_interval,
            app_version: deps.app_version,
            bounds: deps.bounds,
            open: None,
            revision: 0,
        }
    }

    /// Ce qui avance à chaque changement de ce que le service sert : le
    /// montage écrit, l'index des médias changé, une piste de sous-titres
    /// attachée, un projet créé, ouvert ou fermé.
    ///
    /// Elle ne recule jamais : deux lectures égales disent que rien n'a
    /// changé entre elles, deux lectures différentes qu'au moins une chose
    /// a changé, sans dire laquelle. Elle survit à la fermeture : la
    /// révision d'un projet rouvert ne repasse pas par celles du premier.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Le montage et son historique, en lecture.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn editor(&self) -> Result<&Editor, Error> {
        Ok(&self.open.as_ref().ok_or(Error::NoProject)?.project.editor)
    }

    /// Rien, ou le refus d'un service qui ne sert aucun projet.
    ///
    /// Pour une frontière qui lit un fichier, lance un processus ou paie
    /// quoi que ce soit **avant** d'appeler ce service : sans elle, son
    /// refus dirait ce qu'elle a échoué à faire en chemin — un `.srt`
    /// introuvable — plutôt que ce qu'il faut corriger, qui est qu'aucun
    /// projet n'est ouvert (`mcp/tools/subtitles.rs`). Le refus reste
    /// celui du domaine : une seconde phrase pour le même état finirait
    /// par diverger de la sienne.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn require_open(&self) -> Result<(), Error> {
        self.open.as_ref().map(|_| ()).ok_or(Error::NoProject)
    }

    /// Le fichier du projet ouvert, tel que l'ouverture l'a reçu.
    ///
    /// Ce que l'appelant range **à côté** du projet — une voix rendue
    /// (SV-148) — se place par lui, pour voyager avec le fichier : le
    /// projet écrit ses chemins de médias relatifs à son répertoire quand
    /// il le peut.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn path(&self) -> Result<&Path, Error> {
        Ok(&self.open.as_ref().ok_or(Error::NoProject)?.project.path)
    }
}

/// Le projet ouvert : ce qui s'écrit dans le fichier, et ce qui le tient
/// ouvert.
///
/// Les deux sont séparés pour qu'ils s'empruntent séparément : la
/// sauvegarde automatique s'écrit (`&mut`) pendant qu'elle lit les pièces
/// du projet, ce qu'un emprunt d'un seul bloc interdirait.
struct Session {
    /// Ce que le fichier portera, l'index des médias excepté.
    project: OpenProject,
    /// Ce qu'un plantage laisserait à côté du fichier, entre deux
    /// sauvegardes explicites.
    autosave: Autosave,
    /// Le verrou du fichier, tenu tant que la session vit et rendu à sa
    /// chute comme à la mort du processus (`io/lock.rs`).
    #[expect(
        dead_code,
        reason = "le verrou tient par sa durée de vie, pas par sa valeur"
    )]
    lock: ProjectLock,
}

/// Le projet ouvert, moins son index de médias : le fichier qui le porte,
/// ce qu'il dit de lui-même, son montage avec l'historique de ce qu'on lui
/// a fait, ses pistes de sous-titres, ses réglages.
struct OpenProject {
    path: PathBuf,
    editor: Editor,
    metadata: ProjectMeta,
    glossary: Option<Glossary>,
    subtitles: BTreeMap<LanguageTag, SubtitleTrack>,
    settings: ProjectSettings,
}

impl OpenProject {
    /// Les pièces du projet, prêtes à s'écrire. L'index vient du service
    /// des médias, qui le porte tant que le projet est ouvert.
    fn parts<'a>(&'a self, media: &'a MediaIndex) -> ProjectParts<'a> {
        ProjectParts {
            metadata: &self.metadata,
            timeline: self.editor.timeline(),
            media,
            glossary: self.glossary.as_ref(),
            subtitles: &self.subtitles,
            settings: &self.settings,
        }
    }
}

/// Compte un changement de ce que le service sert.
///
/// Une fonction du champ, et non une méthode du service : les cas d'usage
/// l'appellent pendant qu'ils tiennent la session ouverte en écriture, ce
/// qu'un emprunt de tout le service interdirait. `wrapping_add` plutôt
/// qu'un `+`, qui paniquerait en profil de test au bout de `2^64`
/// changements : aucun processus ne les atteint.
fn advance(revision: &mut u64) {
    *revision = revision.wrapping_add(1);
}

/// Secondes depuis l'époque Unix, sur l'horloge du système : ce que les
/// dates du fichier comptent (ADR 0005), comme
/// [`MediaEntry::imported_at`](svarog_media::MediaEntry::imported_at). Une
/// horloge réglée avant 1970 rend `0` : c'est une horloge cassée, pas une
/// raison de refuser une écriture.
fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}
