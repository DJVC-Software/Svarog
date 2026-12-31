//! Le verrou d'un projet : un seul processus l'ouvre à la fois.
//!
//! Deux processus qui éditent le même projet partent chacun de l'état
//! qu'il avait à leur ouverture et réécrivent le fichier entier : le
//! dernier à sauvegarder efface le travail de l'autre sans rien dire. Le
//! verrou est un frère du fichier, `<nom>.svarog.lock`, nommé par lui et
//! jamais dans `<nom>.svarog.d/` (ADR 0005).
//!
//! Ce n'est pas le contenu du fichier qui exclut, c'est l'OS. Le fichier
//! reste ouvert tant que le [`ProjectLock`] vit, et l'OS refuse le même
//! accès à tout autre processus : `flock` sous Unix, le mode de partage de
//! `CreateFile` sous Windows. Un processus qui meurt sans rien rendre
//! ferme quand même ses fichiers : le verrou d'un mort n'existe plus. La
//! reprise d'un verrou périmé ne repose donc sur rien d'autre — jamais sur
//! un PID qu'on irait juger vivant, ce que ni `std` ni un OS ne disent
//! sans course. Ce que le fichier déclare — hôte, PID, instant — ne sert
//! qu'à nommer le tenant dans [`Error::Locked`] et dans le journal de
//! reprise ; il se lit pendant que le verrou est tenu, le `flock` d'Unix
//! étant consultatif et le mode de partage de Windows laissant passer les
//! lecteurs.
//!
//! À la libération, le fichier est vidé, pas effacé. Entre l'effacement et
//! la fermeture du descripteur, un deuxième processus prendrait le verrou
//! d'un fichier qui n'a plus de nom pendant qu'un troisième en créerait un
//! autre sous ce nom, et les deux se croiraient seuls. Un fichier vide dit
//! que le dernier tenant a rendu la main ; un fichier qui déclare encore
//! un tenant dit qu'il est mort sans la rendre, et c'est cette reprise-là
//! qui se journalise.
//!
//! **Un verrou vide encore tenu se libère dans l'instant** (SV-394). Le
//! `flock` appartient au fichier ouvert, et un processus lancé par un
//! autre fil juste avant la libération en garde une copie jusqu'à son
//! `exec` : le fichier ne déclare plus personne, mais l'OS refuse encore.
//! La prise réessaie donc, brièvement, tant que le fichier ne déclare
//! aucun tenant ; un tenant déclaré est refusé sans attendre.
//!
//! Un système de fichiers en réseau ne propage pas toujours ces refus
//! d'une machine à l'autre : `host` dit alors, à qui lit le fichier, quel
//! poste l'a écrit.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// Ce qui s'ajoute après l'extension du fichier pour nommer le verrou :
/// `projet.svarog.lock` (ADR 0005).
const LOCK_EXTENSION: &str = "lock";

/// L'attente entre deux essais sur un verrou vide encore tenu.
const RETRY: Duration = Duration::from_millis(10);

/// Les essais sur un verrou vide encore tenu : une demi-seconde en tout,
/// bien plus qu'il n'en faut à un enfant pour atteindre son `exec`.
const ATTEMPTS: u32 = 50;

/// Le verrou d'un projet, pris par [`ProjectLock::acquire`] et rendu à la
/// chute de la valeur — y compris quand le processus meurt, l'OS fermant
/// alors ses fichiers pour lui.
#[derive(Debug)]
pub struct ProjectLock {
    /// Le fichier tenu ouvert : c'est ce descripteur que l'OS refuse aux
    /// autres processus, et lui seul.
    file: File,
    /// `<nom>.svarog.lock`, pour le journal.
    path: PathBuf,
}

impl ProjectLock {
    /// Prend le verrou du projet en `path`, dans `<path>.lock` ; le verrou
    /// est tenu jusqu'à la chute de la valeur rendue.
    ///
    /// Un fichier de verrou laissé par un processus mort est repris et
    /// journalisé : ce qui décide n'est pas son contenu, c'est que l'OS
    /// accorde le fichier.
    ///
    /// # Errors
    ///
    /// [`Error::Locked`] si un autre processus le tient, nommant ce que
    /// son fichier déclare ; [`Error::Unreadable`] si `<path>.lock` ne se
    /// relit pas une fois accordé ; [`Error::Unwritable`] s'il ne s'ouvre
    /// pas, ne se vide pas, ne s'écrit pas ou ne se synchronise pas.
    pub fn acquire(path: &Path) -> Result<Self, Error> {
        let lock = path.with_added_extension(LOCK_EXTENSION);
        let unwritable = |source| Error::Unwritable {
            path: lock.clone(),
            source,
        };
        let Some(mut file) = hold_released(&lock).map_err(unwritable)? else {
            return Err(refuse(&lock));
        };
        let previous = read_all(&mut file).map_err(|source| Error::Unreadable {
            path: lock.clone(),
            source,
        })?;
        report_stale(&lock, &previous);
        declare(&mut file).map_err(unwritable)?;
        Ok(Self { file, path: lock })
    }
}

impl Drop for ProjectLock {
    /// Vide le fichier sans l'effacer (voir la doc du module) ; l'OS rend
    /// le verrou juste après, avec le descripteur.
    fn drop(&mut self) {
        if let Err(error) = self.file.set_len(0) {
            // Rien à remonter depuis un `drop` : le fichier gardera une
            // déclaration, et la prochaine prise la journalisera comme une
            // reprise de verrou périmé alors qu'elle n'en est pas une.
            tracing::warn!(
                path = %self.path.display(),
                %error,
                "verrou non vidé, sa reprise passera pour celle d'un verrou périmé"
            );
        }
    }
}

/// Ce qu'un fichier de verrou déclare de son tenant, clés dans l'ordre des
/// octets comme dans le fichier de projet (ADR 0005). Un champ inconnu est
/// refusé : le fichier est une entrée externe (docs/INGENIERIE.md § 7), et
/// une déclaration qui ne se lit pas laisse le refus sans nom plutôt que
/// de lui en donner un faux.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Holder {
    /// Le poste qui l'a écrit. Ni l'un ni l'autre des deux mécanismes de
    /// [`hold`] ne traverse toujours un partage réseau : c'est à qui lit
    /// le fichier de voir d'où il vient.
    host: String,
    /// Le processus tenant, sur ce poste.
    pid: u32,
    /// Secondes depuis l'époque Unix à la prise du verrou.
    since: u64,
}

/// Tient le fichier de verrou, ou rend `None` si un autre processus le
/// tient déjà.
///
/// Sous Unix, `flock` : consultatif, donc le fichier se lit pendant qu'il
/// est tenu, et rendu avec le descripteur — à la fermeture comme à la mort
/// du processus.
#[cfg(unix)]
fn hold(path: &Path) -> io::Result<Option<File>> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        // Le fichier porte la déclaration du tenant d'avant : elle se lit
        // avant d'être remplacée, c'est elle qui dit ce qui est repris.
        .truncate(false)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(source)) => Err(source),
    }
}

/// Tient le fichier de verrou, ou rend `None` si un autre processus le
/// tient déjà.
///
/// Sous Windows, le mode de partage de `CreateFile` : le tenant n'accorde
/// que la lecture, donc un processus qui demande à écrire est refusé et un
/// lecteur passe — c'est ce qui permet au refus de nommer le tenant. Le
/// verrou de `std` ne conviendrait pas ici : `LockFileEx` est impératif et
/// refuserait aussi la lecture.
#[cfg(windows)]
fn hold(path: &Path) -> io::Result<Option<File>> {
    use std::os::windows::fs::OpenOptionsExt;

    /// `FILE_SHARE_READ` : les autres processus lisent, aucun n'écrit ni
    /// n'efface.
    const SHARE_READ: u32 = 0x0000_0001;
    /// `ERROR_SHARING_VIOLATION`, le refus d'un mode de partage.
    /// [`io::ErrorKind`] ne le distingue pas (`Uncategorized`).
    const SHARING_VIOLATION: i32 = 32;

    let opened = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        // Le fichier porte la déclaration du tenant d'avant : elle se lit
        // avant d'être remplacée, c'est elle qui dit ce qui est repris.
        .truncate(false)
        .share_mode(SHARE_READ)
        .open(path);
    match opened {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.raw_os_error() == Some(SHARING_VIOLATION) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Tient le fichier de verrou comme [`hold`], en réessayant tant qu'il ne
/// déclare aucun tenant : un verrou vidé à la libération, que la copie
/// d'un descripteur garde encore un instant ; `None` sur un tenant déclaré,
/// ou passé la dernière tentative.
fn hold_released(path: &Path) -> io::Result<Option<File>> {
    for _ in 1..ATTEMPTS {
        if let Some(file) = hold(path)? {
            return Ok(Some(file));
        }
        if declared(path) {
            return Ok(None);
        }
        thread::sleep(RETRY);
    }
    hold(path)
}

/// Vrai si le fichier de verrou nomme un tenant.
fn declared(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| serde_json::from_slice::<Holder>(&bytes).is_ok())
}

/// Le refus, nommant le tenant tel que son fichier de verrou le déclare.
///
/// Sans nom si le fichier ne déclare rien : son tenant vient de le créer et
/// n'a pas fini de l'écrire, ou ce n'est pas un verrou de ce logiciel. Le
/// refus, lui, tient — c'est l'OS qui l'a prononcé.
fn refuse(path: &Path) -> Error {
    let holder = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Holder>(&bytes).ok());
    Error::Locked {
        by_pid: holder.as_ref().map(|holder| holder.pid),
        since: holder.map(|holder| holder.since),
    }
}

/// Ce que le fichier portait avant nous, lu par le descripteur qu'on vient
/// d'obtenir. En octets : un fichier qui n'est pas de nous n'a aucune
/// raison d'être de l'UTF-8, et il est remplacé, pas refusé.
fn read_all(file: &mut File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Dit ce qui a été repris. Le fichier n'étant vidé qu'à la libération, ce
/// qu'il déclare encore est un tenant mort sans rendre la main.
fn report_stale(path: &Path, previous: &[u8]) {
    if previous.iter().all(u8::is_ascii_whitespace) {
        return;
    }
    match serde_json::from_slice::<Holder>(previous) {
        Ok(holder) => tracing::info!(
            path = %path.display(),
            host = holder.host,
            pid = holder.pid,
            since = holder.since,
            "verrou périmé repris"
        ),
        Err(error) => tracing::warn!(
            path = %path.display(),
            %error,
            "fichier de verrou illisible, remplacé"
        ),
    }
}

/// Écrit ce processus dans le fichier, à la place de ce qu'il portait.
fn declare(file: &mut File) -> io::Result<()> {
    let holder = Holder {
        host: host(),
        pid: process::id(),
        since: unix_now(),
    };
    // Trois scalaires ne sont pas une valeur qui refuse de s'écrire en
    // JSON ; l'échec remonte quand même, comme un défaut d'écriture.
    let text = serde_json::to_string_pretty(&holder).map_err(io::Error::other)?;
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(text.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()
}

/// Le nom du poste, tel que l'OS le donne à ses processus. Un nom hors
/// UTF-8 se remplace caractère par caractère : il n'identifie que pour
/// l'œil qui lit le fichier.
fn host() -> String {
    gethostname::gethostname().to_string_lossy().into_owned()
}

/// Secondes depuis l'époque Unix, sur l'horloge du système. Une horloge
/// réglée avant 1970 rend `0` : c'est une horloge cassée, pas une raison
/// de refuser un verrou.
fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}
