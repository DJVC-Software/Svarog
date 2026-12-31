//! Ce qui empêche d'écrire ou de relire un projet, dans son fichier ou en
//! JSON, de l'exporter en OTIO ou d'en relire un (docs/INGENIERIE.md § 2.4).

use std::io;
use std::path::PathBuf;

use svarog_timeline::{MediaId, Timecode, TrackId};

use crate::domain::FIRST_SCHEMA;

#[cfg(test)]
mod tests;

/// Ce qui empêche d'écrire un projet en JSON ou dans son fichier, de l'en
/// relire, de l'exporter en OTIO ou de monter un projet sur un texte OTIO.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Le fichier ne se lit pas : absent, inaccessible, ou pas de l'UTF-8.
    /// Ce qu'il contient n'est pas jugé ici, c'est [`Error::Json`] et les
    /// variantes de schéma qui le font.
    #[error("lire {} : {source}", path.display())]
    Unreadable {
        /// Fichier demandé.
        path: PathBuf,
        /// Détail du système.
        source: io::Error,
    },
    /// Le fichier ne s'écrit pas : le provisoire à côté de lui ne se crée
    /// pas, ne se remplit pas ou ne se synchronise pas — droits, disque
    /// plein —, ou un renommage échoue. `path` nomme ce qui a été refusé,
    /// provisoire, sauvegarde ou fichier ; l'ancien fichier garde son
    /// contenu.
    #[error("écrire {} : {source}", path.display())]
    Unwritable {
        /// Chemin refusé.
        path: PathBuf,
        /// Détail du système.
        source: io::Error,
    },
    /// La sauvegarde automatique ne s'efface pas alors qu'une sauvegarde
    /// explicite l'a rendue caduque : le fichier reste à côté du projet et
    /// fait croire à un travail que le projet ne porterait pas.
    #[error("effacer {} : {source}", path.display())]
    Unremovable {
        /// Fichier qui résiste.
        path: PathBuf,
        /// Détail du système.
        source: io::Error,
    },
    /// Le projet est déjà ouvert : un autre processus tient son fichier de
    /// verrou, `<nom>.svarog.lock` (`io/lock.rs`). Deux processus sur un
    /// même projet réécrivent chacun le fichier entier depuis l'état qu'il
    /// avait à leur ouverture, et le dernier à sauvegarder efface le
    /// travail de l'autre sans rien dire.
    ///
    /// Les deux champs valent `Some` ensemble ou `None` ensemble : la
    /// déclaration du fichier se lit d'un bloc, et elle manque quand son
    /// tenant vient de le créer sans avoir fini de l'écrire, ou quand ce
    /// n'est pas un verrou de ce logiciel. Le refus, lui, tient : c'est
    /// l'OS qui l'a prononcé, pas cette déclaration.
    #[error("projet déjà ouvert par {}", holder(*by_pid, *since))]
    Locked {
        /// Le processus tenant, tel que son fichier de verrou le déclare.
        by_pid: Option<u32>,
        /// Secondes depuis l'époque Unix à la prise du verrou, telles que
        /// son fichier les déclare.
        since: Option<u64>,
    },
    /// Aucun projet n'est ouvert dans le service : il n'a ni fichier où
    /// écrire ni éditeur à qui parler. Une création
    /// ([`ProjectService::new_project`]) ou une ouverture
    /// ([`ProjectService::open`]) précède toute édition.
    ///
    /// [`ProjectService::new_project`]: crate::ProjectService::new_project
    /// [`ProjectService::open`]: crate::ProjectService::open
    #[error("aucun projet ouvert")]
    NoProject,
    /// Un projet est déjà ouvert dans ce service, qui n'en sert qu'un à la
    /// fois : le verrou, la sauvegarde automatique et l'index des médias
    /// sont les siens. En ouvrir un second sans fermer le premier rendrait
    /// son verrou et perdrait ce qui n'a pas été sauvegardé, sans rien
    /// dire.
    #[error("projet déjà ouvert dans ce service : {}", path.display())]
    AlreadyOpen {
        /// Le fichier du projet ouvert.
        path: PathBuf,
    },
    /// Une commande de montage a été refusée par le domaine : une règle de
    /// la timeline, ou un historique qui n'a plus rien à défaire ni à
    /// refaire. Rien n'est écrit sur refus, pas même la sauvegarde
    /// automatique.
    #[error("commande refusée : {source}")]
    Command {
        /// La règle violée, dans les mots du domaine.
        source: svarog_timeline::Error,
    },
    /// Un média ne s'importe pas : la sonde, l'empreinte, le proxy, la
    /// vignette ou le cache. Le projet ne change pas.
    #[error("importer un média : {source}")]
    Media {
        /// Ce qui l'a empêché, avec le chemin demandé.
        source: svarog_media::Error,
    },
    /// Le fichier nomme un média que l'appelant n'autorise pas à ouvrir
    /// ([`PathGuard`](crate::PathGuard)). La lecture s'arrête là, avant toute
    /// sonde : un fichier `.svarog` comme un texte OTIO est une entrée externe
    /// (docs/INGENIERIE.md § 7), et le chemin qu'il nomme ne vaut pas plus que
    /// celui d'un appel.
    ///
    /// **Aucun champ, et c'est la règle du refus.** Nommer le média, son chemin
    /// ou leur nombre ferait de la lecture une sonde du disque de celui qui
    /// sert. C'est aussi pourquoi il ne dit **pas** si le chemin existe, là où
    /// un chemin autorisé mais introuvable est un simple constat de rapport.
    #[error("le fichier nomme un média hors des chemins autorisés")]
    MediaOutsideBounds,
    /// Le texte à attacher en sous-titres n'est pas du `SubRip` (SV-097) :
    /// un numéro, un horodatage `HH:MM:SS,mmm --> HH:MM:SS,mmm`, une ou
    /// deux lignes de texte, une ligne vide. Rien n'est écrit et aucune
    /// piste n'est attachée : un fichier que le rendu ne saura pas lire
    /// ferait échouer un rendu des minutes plus tard, loin de l'appel
    /// fautif.
    ///
    /// **Le refus du domaine de la parole n'est pas enveloppé tel quel.**
    /// Sa table de codes appartient au ticket de ses outils, et un refus
    /// enveloppé se rend à trois champs, code compris (ADR 0007) : ce qui
    /// remonte ici est ce que le lecteur a dit, sa ligne et sa phrase, et
    /// le code est celui de cette variante.
    #[error("sous-titres : {reason}")]
    InvalidSubtitles {
        /// La première ligne fautive, à partir de 1 ; `None` quand le refus
        /// du lecteur ne situe aucune ligne.
        line: Option<usize>,
        /// Ce que le lecteur attendait, dans ses mots.
        reason: String,
    },
    /// Le texte n'est pas un projet : JSON malformé, champ inconnu ou
    /// manquant, valeur qu'une règle d'un domaine refuse — un clip qui en
    /// chevauche un autre, un terme de glossaire en double. Le détail vient
    /// de `serde_json`, qui porte aussi le refus du domaine.
    #[error("projet en JSON : {source}")]
    Json {
        /// Détail, de l'analyseur ou du domaine qui a refusé.
        source: serde_json::Error,
    },
    /// La racine du texte n'est pas un objet — un tableau, un scalaire, ou
    /// pas du JSON du tout. Rien à y lire, pas même une version.
    #[error("projet en JSON : la racine n'est pas un objet")]
    NotAnObject,
    /// Le fichier porte une version qu'aucun schéma n'a jamais eue : la
    /// numérotation commence à 1 (ADR 0005). Ce n'est pas un fichier ancien
    /// à migrer, et le typer comme le schéma courant le ferait passer pour
    /// un fichier de ce logiciel.
    #[error("projet au schéma {found}, le premier schéma est {}", FIRST_SCHEMA)]
    SchemaBeforeFirst {
        /// `schema_version` du fichier.
        found: u32,
    },
    /// Le fichier vient d'un logiciel plus récent : son schéma n'est pas
    /// connu, et le lire comme le schéma courant en perdrait ou en
    /// déformerait une part sans le dire.
    #[error("projet au schéma {found}, ce logiciel lit jusqu'au schéma {supported}")]
    SchemaTooNew {
        /// `schema_version` du fichier.
        found: u32,
        /// Le plus haut schéma que ce logiciel lit :
        /// [`CURRENT_SCHEMA`](crate::CURRENT_SCHEMA).
        supported: u32,
    },
    /// Le fichier se dit d'un schéma passé, `from`, mais n'en a pas la
    /// forme : la migration vers le schéma `to` n'y trouve pas ce qu'elle
    /// devait transformer, ou pas du type attendu. Le détail vient de la
    /// migration, sous la forme d'une erreur `serde_json` : un champ
    /// manquant, un type inattendu.
    #[error("projet au schéma {from}, migration vers le schéma {to} : {source}")]
    Migration {
        /// Le schéma que la migration lit.
        from: u32,
        /// Le schéma qu'elle écrit.
        to: u32,
        /// Ce qui manque ou n'a pas le type attendu.
        source: serde_json::Error,
    },
    /// Un instant du montage ne se traduit pas en temps OTIO : l'intervalle
    /// d'un clip sur sa piste — vitesse nulle, débordement —, la moitié
    /// d'une transition, un trou entre deux items ou le nombre de ticks
    /// sur la grille de la cadence sort de l'étendue de `Timecode`. Le
    /// détail vient de `timeline`.
    #[error("export OTIO : {source}")]
    OtioTime {
        /// Le calcul qui a échoué.
        source: svarog_timeline::Error,
    },
    /// Une piste OTIO est une suite d'items : un item qui commence avant la
    /// fin du précédent, ou avant zéro, n'y a pas de place. Sur une piste
    /// valide, seul un clip posé sur une piste `Text` peut chevaucher un
    /// calque.
    #[error("export OTIO : piste {track:?}, l'item en {at:?} chevauche le précédent")]
    OtioMisplaced {
        /// La piste.
        track: TrackId,
        /// Le début de l'item qui n'a pas de place.
        at: Timecode,
    },
    /// Une URL `file://` désigne un chemin absolu : celui du média, résolu
    /// contre le répertoire du projet, ne l'est toujours pas — le
    /// répertoire donné était lui-même relatif.
    #[error("export OTIO : média {id:?}, chemin {} relatif, aucune URL file:// possible", .path.display())]
    OtioRelativeMedia {
        /// Le média.
        id: MediaId,
        /// Son chemin, tel que l'index le tient.
        path: PathBuf,
    },
    /// Une URL `file://` s'écrit sur des octets UTF-8 : le chemin du média
    /// n'en est pas, et remplacer ce qui n'en est pas désignerait un autre
    /// fichier.
    #[error("export OTIO : média {id:?}, chemin {} hors UTF-8, aucune URL file:// possible", .path.display())]
    OtioMediaPath {
        /// Le média.
        id: MediaId,
        /// Son chemin, résolu contre le répertoire du projet.
        path: PathBuf,
    },
    /// La racine du texte n'est pas une timeline : un `Stack.1`, un `Clip.1`,
    /// ou la `SerializableCollection.1` qu'`otiotool` écrit d'une sélection.
    /// Rien ne se déduit d'un tel objet : la cadence, la base de temps et la
    /// résolution vivent dans la timeline, et en bâtir une d'office autour
    /// d'un morceau de montage rendrait un projet que personne n'a monté.
    ///
    /// Un `OTIO_SCHEMA` absent de la racine, ou d'un autre type que la
    /// chaîne, relève de [`Error::OtioField`] : ce refus-ci suppose un schéma
    /// lu.
    #[error("import OTIO : la racine est un {found}, pas une timeline")]
    OtioNotATimeline {
        /// Le schéma de la racine, `Nom.version`, tel que le texte l'écrit.
        found: String,
    },
    /// Un objet du fichier se dit d'une version de schéma plus haute que
    /// celle que cette lecture connaît. Le refus est prononcé **objet par
    /// objet**, là où [`Error::SchemaTooNew`] le prononce pour le fichier
    /// entier : OTIO versionne chaque schéma séparément, et un fichier n'a
    /// aucune version d'ensemble à opposer.
    ///
    /// Le plafond est celui de cette lecture, non celui de la bibliothèque de
    /// référence : `opentimelineio` 0.18.1 réécrit nos `Clip.1` en `Clip.2`
    /// (SV-117, obstacle 4), donc `Clip.2` se lit, et `Clip.3` est refusé tant
    /// que personne n'a dit ce qu'il porte de plus — le lire comme la version
    /// connue en perdrait une part sans le dire.
    #[error("import OTIO : {at}, schéma {schema}.{found}, lu jusqu'au {schema}.{supported}")]
    OtioSchemaTooNew {
        /// L'endroit dans le document (voir [`Error::OtioField`]).
        at: String,
        /// Le nom du schéma, sans sa version : `Clip`, `Marker`, `Track`.
        schema: String,
        /// La version que l'objet déclare.
        found: u32,
        /// La plus haute version de ce schéma que cette lecture lit.
        supported: u32,
    },
    /// Un objet du fichier n'a pas un champ que sa lecture exige, ou l'a d'un
    /// autre type. Un texte OTIO est une entrée externe, jugée à la frontière
    /// (docs/INGENIERIE.md § 7) : ce qui manque est nommé, jamais remplacé par
    /// une valeur d'office — une durée supposée déplace tout ce qui suit sans le
    /// dire.
    ///
    /// **`at` est un endroit dans le document, jamais un chemin du disque.** Il
    /// se construit à la descente — `tracks.children[0].children[2]` — et ne
    /// nomme pas le fichier `.otio` : le lui renvoyer ferait de l'import une
    /// sonde du disque de celui qui sert. Les trois refus d'un texte OTIO qui
    /// portent un `at` le portent à ces conditions-là.
    #[error("import OTIO : {at} : {source}")]
    OtioField {
        /// L'endroit dans le document, de la racine à l'objet fautif.
        at: String,
        /// Ce qui manque ou n'a pas le type attendu, dans les mots de
        /// `serde_json` — la forme de [`Error::Migration`].
        source: serde_json::Error,
    },
    /// Un nombre d'un temps OTIO relu n'est la fraction exacte d'aucun
    /// dénominateur raisonnable. `rate` et `value` arrivent en nombres JSON
    /// quelconques — la bibliothèque de référence réécrit `"rate":25.0`
    /// jusque sous `--downgrade OTIO_CORE:0.14.0` —, et les cadences NTSC
    /// s'y retrouvent en `n/1001` exact. Ce qui n'y revient pas est refusé,
    /// jamais arrondi : un temps arrondi déplace un plan sans le dire
    /// (ADR 0003).
    #[error("import OTIO : {at} : {number} n'est pas un temps rationnel exact")]
    OtioInexactTime {
        /// L'endroit du **nombre** dans le document, `rate` ou `value` compris
        /// (voir [`Error::OtioField`]) : un fichier à cinquante clips en porte
        /// cinquante fois deux, et le nombre seul ne dit pas lequel corriger.
        at: String,
        /// Le nombre lu, tel que le fichier l'écrit.
        number: f64,
    },
    /// Le domaine du temps refuse un temps du fichier : une cadence nulle ou
    /// négative, une fraction dont le quotient déborde, un intervalle de
    /// durée nulle là où le montage en exige une. Le détail vient de
    /// `timeline` ; [`Error::OtioTime`] est le même refus dans l'autre
    /// direction.
    #[error("import OTIO : {at} : {source}")]
    OtioImportTime {
        /// L'endroit de l'instant dans le document (voir [`Error::OtioField`]).
        at: String,
        /// La règle violée, dans les mots du domaine.
        source: svarog_timeline::Error,
    },
}

/// Le tenant d'un verrou, dans le message de [`Error::Locked`] : nommé
/// quand son fichier le déclare, anonyme sinon — le refus ne dépend pas de
/// ce qu'on a pu en lire.
fn holder(by_pid: Option<u32>, since: Option<u64>) -> String {
    match (by_pid, since) {
        (Some(pid), Some(since)) => format!("le processus {pid} depuis {since}"),
        _ => "un autre processus".to_owned(),
    }
}
