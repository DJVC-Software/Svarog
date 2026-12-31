//! Le chemin absolu qu'une chaîne désigne, points d'analyse résolus, sans
//! exiger qu'il existe déjà.
//!
//! **Pourquoi la résolution ne canonicalise pas le chemin entier.** Mesuré
//! sur ce poste : `fs::canonicalize` échoue sur tout ce qui n'existe pas
//! encore — `os error 2` quand le parent est là, `os error 3` quand il ne
//! l'est pas. Or `project_new` écrit un fichier qui n'existe pas et
//! `render_start` une sortie qui n'existe pas : une canonicalisation naïve
//! refuserait toute création. [`resolve`] remonte donc jusqu'au premier
//! ancêtre qui se canonicalise et rattache la queue.
//!
//! **Un ancêtre qui existe sans se résoudre arrête la remontée.** C'est la
//! règle qui fait tenir l'invariant, et elle a été mesurée : une jonction
//! NTFS pendante — `mklink /J` vers une cible absente, créable **sans
//! privilège** — rend `os error 2` à `fs::canonicalize`, le même code qu'un
//! nom qui n'existe pas. Empiler son nom la traiterait comme un composant
//! neuf et rendrait un chemin sous la racine, alors que l'OS, lui, suivra
//! le point d'analyse dehors dès que la cible existera — mesuré :
//! `Set-Content` à travers la jonction réparée écrit dans la cible. Avant
//! d'empiler, on demande donc `fs::symlink_metadata` : l'entrée existe
//! (`is_symlink = true` sur la jonction pendante) alors que
//! `canonicalize` a échoué, c'est un point d'analyse qu'on ne sait pas
//! résoudre, et le chemin est refusé.
//!
//! **Un échec qui n'est pas `NotFound` refuse aussi.** Accès refusé, nom
//! invalide, partage injoignable : rien de tout cela ne dit « ce composant
//! n'existe pas encore ». Mesuré, c'est ce qui ferme le puits des noms de
//! périphérique DOS sans aucune liste noire : `<racine>\NUL` rend
//! `InvalidInput` (`os error 87`) et se refuse, là où `<racine>\NUL.mp4`,
//! `<racine>\CON` et `<racine>\com1.mp4` sont des fichiers ordinaires —
//! `File::create`, `read_dir` et `read_to_string` les voient — et passent.
//!
//! **Un `..` ne survit jamais à la résolution.** Windows le collapse
//! lexiquement avant de toucher le disque — mesuré, `<racine>/absent/../f`
//! résout alors qu'`absent` n'existe pas — et si aucun ancêtre ne se
//! canonicalise, la remontée bute sur `Path::file_name` de `..`, qui rend
//! `None`, et le chemin est refusé. Il n'y a donc pas de garde-fou écrit à
//! la main pour le `..` : il serait du code mort, et son test ne pourrait
//! pas échouer.
//!
//! **La remontée est plafonnée.** Chaque niveau qui ne se résout pas coûte
//! deux appels système, et la durée dit jusqu'où le disque existe (canal
//! mesuré, le journal des tickets). [`MAX_CLIMB`] borne le travail qu'un
//! seul appel d'outil peut demander ; au-delà, le chemin est refusé comme
//! tous les autres.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
#[cfg(windows)]
use std::path::Component;
use std::path::{Path, PathBuf};

/// Combien de niveaux inexistants la remontée traverse au plus.
///
/// Un chemin que l'agent crée en a un ou deux ; mille composants ne sont
/// pas une création, c'est une demande de travail. Mesuré sur ce poste :
/// 92 ms pour mille résolutions d'un chemin existant, 126 ms à un niveau
/// absent, 196 ms à trois, 2,7 s à soixante-quatre — un plafond au-delà
/// duquel le refus est immédiat (41 ms pour mille chemins de cinq mille
/// composants).
const MAX_CLIMB: usize = 64;

/// Le chemin absolu que `raw` désigne, points d'analyse résolus.
///
/// `None` dès que la remontée épuise les ancêtres ou son plafond — un
/// volume inexistant, un hôte réseau inconnu, un `..` que rien n'a
/// collapsé —, qu'un ancêtre existe sans se résoudre, ou que `raw` n'est
/// pas absolu.
pub(crate) fn resolve(raw: &Path) -> Option<PathBuf> {
    // Une forme relative n'est pas re-ancrée sur le répertoire courant du
    // processus : l'agent ne le connaît pas, la description publiée ne le
    // nomme pas, et le verdict deviendrait une sonde de sa position.
    if !raw.is_absolute() || names_a_stream(raw) {
        return None;
    }
    let mut tail: Vec<OsString> = Vec::new();
    let mut head = raw;
    for _ in 0..MAX_CLIMB {
        match fs::canonicalize(head) {
            Ok(base) => return Some(rejoined(base, &tail)),
            Err(error) if climbable(&error, head) => {}
            Err(_) => return None,
        }
        tail.push(head.file_name()?.to_os_string());
        head = head.parent()?;
    }
    None
}

/// Vrai si l'échec de `head` dit seulement « ce composant n'existe pas
/// encore ».
fn climbable(error: &std::io::Error, head: &Path) -> bool {
    error.kind() == ErrorKind::NotFound && fs::symlink_metadata(head).is_err()
}

/// La base canonique et la queue accumulée, dans l'ordre du chemin.
fn rejoined(base: PathBuf, tail: &[OsString]) -> PathBuf {
    let mut resolved = base;
    for name in tail.iter().rev() {
        resolved.push(name);
    }
    resolved
}

/// Vrai si un composant nomme un flux de données alternatif.
///
/// Mesuré : `<racine>/sortie.mp4:flux` est **un seul composant**, tombe sous
/// la racine, s'écrit sans erreur, et n'apparaît dans aucun listage de
/// répertoire — la taille du fichier porteur ne bouge pas. Ce n'est pas une
/// évasion, c'est une écriture invisible, et `:` étant interdit dans un nom
/// de fichier Windows, la règle n'a pas de faux positif. Sur les autres
/// systèmes `:` est un caractère de nom comme un autre.
#[cfg(windows)]
fn names_a_stream(path: &Path) -> bool {
    path.components().any(|component| {
        matches!(component, Component::Normal(name) if name.to_string_lossy().contains(':'))
    })
}

#[cfg(not(windows))]
fn names_a_stream(path: &Path) -> bool {
    let _ = path;
    false
}
