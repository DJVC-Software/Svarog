//! Ce que Diffusion garde d'une ouverture à l'autre (SV-416) : la dernière
//! relève des chiffres et le dernier bureau (comptes reliés, file
//! d'attente), chacun avec son heure, dans un fichier du cache. À
//! l'ouverture, la page les montre aussitôt, et ne relit Buffer que s'ils
//! ont plus de [`FRESH`] secondes.
//!
//! L'histoire des posts et leurs liens aux projets (SV-435) s'y gardent
//! aussi : un cache d'avant elle se relit, sans histoire.
//!
//! **Aucune clé n'y entre** : le fichier dit à quel jeu de clés il
//! appartient par une empreinte SHA-256, que rien ne renverse. Un autre
//! jeu de clés ne le lit pas : changer de clés ne montre jamais les
//! chiffres d'un autre compte.
//!
//! **Un fichier qui ne se lit pas est un absent** : illisible, d'une autre
//! version ou d'autres clés, il est ignoré sans erreur, et la page relit
//! Buffer comme à la première ouverture.

use std::fmt::{self, Write as _};
use std::io;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::buffer::{Account, Post, Survey};
use crate::connector::{BUFFER, Keychain};
use crate::insight::Archive;
use crate::publish::Desk;

/// La version du format ; un fichier d'une autre est ignoré.
const VERSION: u32 = 1;
/// L'âge, en secondes, au-delà duquel ce qui est gardé se relit à la
/// visite : quinze minutes. Buffer ne rafraîchit ses chiffres qu'une fois
/// par jour ; la file d'attente, elle, bouge quand on publie ailleurs.
const FRESH: i64 = 15 * 60;

/// Le fichier où Diffusion garde ce qu'elle a vu. Le binaire le loge dans
/// le cache de Svarog, lisible de son seul propriétaire ; les épreuves, en
/// mémoire.
pub trait Stash: fmt::Debug {
    /// Ce que le fichier porte ; rien s'il manque ou ne se lit pas.
    fn read(&self) -> Vec<u8>;

    /// Réécrit le fichier avec `bytes`.
    ///
    /// # Errors
    ///
    /// Celle du disque, si le fichier ne s'écrit pas.
    fn write(&self, bytes: &[u8]) -> io::Result<()>;
}

/// Ce que le fichier garde pour les clés du poste.
#[derive(Debug, Default)]
pub(super) struct Kept {
    pub survey: Option<Survey>,
    /// Le bureau, et l'heure de sa lecture.
    pub desk: Option<(Desk, i64)>,
    pub archive: Archive,
}

/// Ce que Diffusion a vu, à garder.
pub(super) struct Seen<'a> {
    pub survey: Option<&'a Survey>,
    /// Le bureau, et l'heure de sa lecture.
    pub desk: Option<(&'a Desk, i64)>,
    pub archive: &'a Archive,
}

/// Ce que le fichier porte.
#[derive(Serialize, Deserialize)]
struct Written {
    version: u32,
    /// L'empreinte des clés : jamais les clés.
    keys: String,
    #[serde(default)]
    survey: Option<Figures>,
    #[serde(default)]
    desk: Option<Queue>,
    #[serde(default)]
    archive: Archive,
}

/// Une relève, sans ses échecs : ils disent la dernière tentative, pas
/// les chiffres.
#[derive(Serialize, Deserialize)]
struct Figures {
    at: i64,
    accounts: Vec<Account>,
    posts: Vec<Post>,
}

/// Un bureau, et l'heure de sa lecture.
#[derive(Serialize, Deserialize)]
struct Queue {
    at: i64,
    desk: Desk,
}

/// Ce qui dit qu'un contenu a changé : l'heure de la relève, celle du
/// bureau, et le compte des changements des liens et des étiquettes.
type Stamps = (Option<i64>, Option<i64>, u64);

/// Le fichier, et les heures de ce qu'il porte : rien ne se réécrit qui
/// n'a pas changé.
#[derive(Debug)]
pub(super) struct Memo {
    stash: Box<dyn Stash>,
    written: Stamps,
}

impl Memo {
    pub(super) fn new(stash: Box<dyn Stash>) -> Self {
        Self {
            stash,
            written: (None, None, 0),
        }
    }

    /// Ce que le fichier garde pour `keys` ; rien s'il ne se lit pas, ou
    /// s'il est à d'autres clés.
    pub(super) fn load(&mut self, keys: &Keychain) -> Kept {
        let read = serde_json::from_slice::<Written>(&self.stash.read());
        let Some(written) = read
            .ok()
            .filter(|written| written.version == VERSION && written.keys == fingerprint(keys))
        else {
            return Kept::default();
        };
        self.written = (
            written.survey.as_ref().map(|figures| figures.at),
            written.desk.as_ref().map(|queue| queue.at),
            written.archive.revision,
        );
        Kept {
            survey: written.survey.map(|figures| Survey {
                accounts: figures.accounts,
                posts: figures.posts,
                failures: Vec::new(),
                at: figures.at,
            }),
            desk: written.desk.map(|queue| (queue.desk, queue.at)),
            archive: written.archive,
        }
    }

    /// Écrit ce que `seen` porte pour `keys`, s'il a changé depuis la
    /// dernière écriture.
    pub(super) fn save(&mut self, keys: &Keychain, seen: &Seen<'_>) {
        let stamps = (
            seen.survey.map(|survey| survey.at),
            seen.desk.map(|(_, at)| at),
            seen.archive.revision,
        );
        if stamps == self.written || keys.is_empty() {
            return;
        }
        let written = Written {
            version: VERSION,
            keys: fingerprint(keys),
            survey: seen.survey.map(|survey| Figures {
                at: survey.at,
                accounts: survey.accounts.clone(),
                posts: survey.posts.clone(),
            }),
            desk: seen.desk.map(|(desk, at)| Queue {
                at,
                desk: desk.clone(),
            }),
            archive: seen.archive.clone(),
        };
        // Un fichier qui ne s'écrit pas n'empêche rien : la prochaine
        // ouverture relira Buffer, et la prochaine relève réessaiera.
        let saved = serde_json::to_vec(&written).map_err(io::Error::other);
        if saved.and_then(|bytes| self.stash.write(&bytes)).is_ok() {
            self.written = stamps;
        }
    }
}

/// Vrai si ce qui a été relu à `at` n'a pas à l'être de nouveau à `now`.
pub(in crate::tabs) const fn fresh(at: i64, now: i64) -> bool {
    now.saturating_sub(at) < FRESH
}

/// L'empreinte de `keys`, dans leur ordre : les rangs des comptes en
/// dépendent. Celles de Buffer s'y lisent comme avant SV-495, celles des
/// autres connecteurs sous leur identifiant : un cache de Buffer seul
/// reste le sien.
fn fingerprint(keys: &Keychain) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"svarog-diffusion");
    for (id, set) in keys.sets() {
        for key in set {
            hasher.update(b"\n");
            if id != BUFFER {
                hasher.update(id.as_bytes());
                hasher.update(b":");
            }
            hasher.update(key.expose_secret().as_bytes());
        }
    }
    hasher
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            // Écrire dans une `String` n'échoue pas.
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}
