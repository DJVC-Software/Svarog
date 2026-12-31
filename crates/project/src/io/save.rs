//! L'écriture atomique : le provisoire, sa synchronisation, la sauvegarde
//! de la version précédente, le renommage.
//!
//! Deux moitiés. La première, [`write_temp`], produit `<path>.tmp` dans le
//! dossier de `path` — un renommage n'est atomique que sur un même système
//! de fichiers — avec le JSON canonique du projet, et attend que ses
//! octets soient sur le disque (`sync_all`) : sans cela, le nom peut
//! atteindre le disque avant le contenu, et une coupure de courant laisse
//! un fichier au nom final et au contenu vide. La seconde, `commit`,
//! renomme `path` en `<path>.bak` s'il existe — la sauvegarde précédente
//! est remplacée, il n'y en a qu'une — puis `<path>.tmp` en `path`. Entre
//! les deux renommages, `path` n'existe pas : un processus qui tombe là
//! laisse la version précédente entière en `.bak` et la nouvelle entière
//! en `.tmp`, rien de corrompu ; un renommage qui échoue là remet l'ancien
//! en `path`. Un échec à n'importe quelle étape efface le provisoire et
//! laisse `path` tel qu'il était.
//!
//! La première moitié est visible du crate pour que le test de
//! l'interruption (`io/tests.rs`) s'arrête exactement entre l'écriture et
//! le renommage, sans simuler une panne par un chemin impossible.
//!
//! Ce qu'elle écrit n'est pas tout à fait ce que
//! [`Project::to_json`](crate::Project::to_json) rend : les chemins de
//! l'index y sont relatifs au répertoire du fichier quand ils peuvent
//! l'être (`paths.rs`), puisque c'est ici seulement qu'on sait où le
//! projet est posé.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::domain::ProjectParts;
use crate::error::Error;
use crate::io::paths;

/// Ce qui s'ajoute après l'extension du fichier pour nommer le
/// provisoire : `projet.svarog.tmp`.
const TEMP_EXTENSION: &str = "tmp";

/// Ce qui s'ajoute après l'extension du fichier pour nommer la sauvegarde
/// de la version précédente : `projet.svarog.bak` (ADR 0005).
const BACKUP_EXTENSION: &str = "bak";

/// Écrit `project` en `path`, par `<path>.tmp` synchronisé puis renommé,
/// la version précédente de `path` gardée en `<path>.bak`, ses chemins de
/// médias relatifs au répertoire de `path` quand ils peuvent l'être (ADR
/// 0005, « Les chemins »).
///
/// Un [`Project`](crate::Project) se passe tel quel ; un projet ouvert,
/// dont la timeline vit dans un `Editor` et l'index dans le service des
/// médias, passe ses pièces ([`ProjectParts`]).
///
/// # Errors
///
/// [`Error::Json`] si le projet ne s'écrit pas en JSON ; aucune valeur du
/// domaine n'est dans ce cas. [`Error::Unwritable`] si le provisoire ne se
/// crée pas, ne se remplit pas ou ne se synchronise pas, si `path` ne se
/// renomme pas en `<path>.bak`, ou si le provisoire ne se renomme pas en
/// `path` ; `path` garde alors son contenu précédent et le provisoire est
/// effacé. Un seul cas laisse `path` absent : le provisoire ne se renomme
/// pas en `path`, et `<path>.bak` n'y revient pas non plus ; le contenu
/// précédent est alors entier en `<path>.bak`.
pub fn save<'a>(project: impl Into<ProjectParts<'a>>, path: &Path) -> Result<(), Error> {
    let temp = write_temp(project, path)?;
    let committed = commit(&temp, path);
    if committed.is_err() {
        discard(&temp);
    }
    committed
}

/// La première moitié de [`save`] : `<path>.tmp`, dans le dossier de
/// `path`, avec le JSON canonique de `project`, ses octets sur le disque.
/// Rend le chemin du provisoire, que `commit` renomme — et que la
/// sauvegarde automatique (`autosave.rs`) renomme sans garder de `.bak`.
///
/// # Errors
///
/// [`Error::Json`] si le projet ne s'écrit pas en JSON ;
/// [`Error::Unwritable`] sur le provisoire s'il ne se crée pas, ne se
/// remplit pas ou ne se synchronise pas, et il est effacé.
pub(crate) fn write_temp<'a>(
    project: impl Into<ProjectParts<'a>>,
    path: &Path,
) -> Result<PathBuf, Error> {
    // Un fichier nommé sans répertoire est dans le répertoire courant, que
    // le projet ne connaît pas : ses chemins s'écrivent alors absolus,
    // faute de racine commune à quoi que ce soit.
    let project_dir = path.parent().unwrap_or(Path::new(""));
    let text = paths::to_json_in(project.into(), project_dir)?;
    let temp = path.with_added_extension(TEMP_EXTENSION);
    let written = File::create(&temp).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    if let Err(source) = written {
        discard(&temp);
        return Err(unwritable(&temp, source));
    }
    Ok(temp)
}

/// La seconde moitié : `path` devient `<path>.bak` s'il existe, `temp`
/// devient `path`. Si le second renommage échoue après le premier,
/// l'ancien fichier est remis en `path`.
fn commit(temp: &Path, path: &Path) -> Result<(), Error> {
    let backup = path.with_added_extension(BACKUP_EXTENSION);
    let had_previous = match fs::rename(path, &backup) {
        Ok(()) => true,
        Err(source) if source.kind() == io::ErrorKind::NotFound => false,
        Err(source) => return Err(unwritable(&backup, source)),
    };
    if let Err(source) = fs::rename(temp, path) {
        if had_previous {
            // L'erreur rapportée est celle du renommage du provisoire. Si
            // l'ancien ne revient pas en `path`, il est encore entier en
            // `.bak` : rien n'est perdu, et rien de plus ne peut se dire.
            let _ = fs::rename(&backup, path);
        }
        return Err(unwritable(path, source));
    }
    Ok(())
}

/// Efface le provisoire. L'échec qui remonte est celui de l'écriture ; un
/// provisoire qui résiste à l'effacement ne le remplace pas, et le
/// chargement ne le prend pas pour le projet.
pub(crate) fn discard(temp: &Path) {
    // Voir la doc : l'erreur rapportée est celle de l'écriture.
    let _ = fs::remove_file(temp);
}

fn unwritable(path: &Path, source: io::Error) -> Error {
    Error::Unwritable {
        path: path.to_path_buf(),
        source,
    }
}
