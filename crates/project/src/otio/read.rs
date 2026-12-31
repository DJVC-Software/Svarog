//! L'import `OpenTimelineIO` (SV-117) : un texte OTIO relu en projet.
//!
//! Le miroir de l'export (`otio.rs`), fichier par fichier, mais pas sa
//! réciproque : `to_otio` n'est pas injective, et quatre couples d'états du
//! montage rendent le même texte au caractère près. Ne reviennent donc
//! jamais d'un fichier OTIO, quoi que la lecture fasse : le générateur
//! d'identifiants, les régions, les groupes de liens, une note vide
//! distinguée de l'absence de note, les dates du projet, le glossaire, les
//! langues, tout l'index des médias et celui des pistes de sous-titres
//! (SV-147), que l'export n'écrit pas (`otio.rs`). Ce que le format porte
//! revient exact ; ce qu'il ne porte pas est signalé, jamais deviné.
//!
//! Le temps se lit ici (`time.rs`, `number.rs`) : c'est la seule partie du
//! fichier dont la forme dépend de qui l'a écrit — des entiers sous notre
//! plume, des flottants dès qu'`opentimelineio` est passé par là — et donc
//! celle qui juge le type avant tout le reste.
//!
//! Ce que le fichier porte et que le montage ne porte pas se **nomme**
//! (`dropped.rs`) au lieu de se deviner, et chaque objet est jugé sur
//! l'`OTIO_SCHEMA` qu'il déclare (`schema.rs`) : aucune structure de cette
//! lecture n'est `untagged`, et aucune ne refuse un champ inconnu — la
//! bibliothèque de référence en ajoute à tout ce qu'elle réécrit.
//!
//! Ce qu'OTIO n'a pas du tout — la grille de temps, les identifiants, la
//! vitesse exacte, le calque d'un titre, l'identifiant d'un marqueur — ne vit
//! que dans `metadata.svarog` (`meta.rs`), et c'est le seul coin du fichier que
//! la bibliothèque de référence rend verbatim. Un fichier tiers n'en a pas : la
//! grille est alors celle que l'appelant donne, faute de quoi la lecture
//! refuse — OTIO ne porte ni résolution ni base de temps.
//!
//! **Les places se déduisent, elles ne se lisent pas** : OTIO n'écrit aucune
//! position, une piste y est une suite d'items. La règle que cette lecture
//! suit pour les poser — il y en a deux, et elles divergent dès qu'une vitesse
//! s'en mêle — est écrite dans l'en-tête de `track.rs`.
//!
//! **Un média ne revient pas d'un fichier, il se résout.** OTIO nomme un
//! chemin, `metadata.svarog` nomme une identité d'index, et l'index ne
//! traverse pas le format : `url.rs` juge ce qu'un `target_url` désigne et
//! `media.rs` en demande l'identité au port de l'appelant
//! ([`MediaResolver`](crate::MediaResolver)), qui seul tient cet index. Rien
//! n'est téléchargé, rien n'est sondé hors des bornes de l'appelant — opposées
//! au texte entier avant la moindre lecture —, et un média qui ne se résout pas
//! est nommé dans `dropped` sans que rien ne dise pourquoi.
//!
//! **L'ordre de l'assemblage**, et c'est le seul ordre qui tienne : le
//! générateur d'identifiants est relevé sur le texte entier avant la moindre
//! lecture (`ids.rs`), parce qu'un identifiant neuf ne doit tomber sur aucun de
//! ceux que le document nomme, même sur un objet que le montage ne portera pas.
//! La racine donne ensuite la grille et le nom du projet (`root.rs`), la pile
//! ses pistes, chaque piste ses clips et ses calques (`mount.rs`, `clip.rs`).
//! Le montage n'entre dans le domaine que par une porte, sa **forme écrite**
//! relue (`stored.rs`) : les écritures du domaine tireraient des identifiants
//! neufs, et c'est précisément ceux du fichier qu'il faut rendre.

use std::path::Path;

use serde::de::Error as _;
use serde_json::Value;
use svarog_timeline::TimelineSettings;

use self::ids::Ids;
use self::media::Medias;
use self::mount::Mount;
use crate::domain::{Project, ProjectMeta};
use crate::error::Error;
use crate::port::{MediaResolver, PathGuard};

mod child;
mod clip;
mod dropped;
mod effect;
mod fade;
mod ids;
mod marker;
mod media;
mod meta;
mod mount;
mod number;
mod played;
mod reference;
mod root;
mod schema;
mod stack;
mod stored;
#[cfg(test)]
mod tests;
mod text;
mod time;
mod track;
mod url;

pub use self::dropped::{Dropped, DroppedKind};

/// Ce que l'import exige de son appelant.
///
/// Une structure plutôt que six paramètres nus (docs/INGENIERIE.md § 3.2), et
/// les trois premiers champs sont ce que la lecture ne peut pas tenir
/// elle-même : où le fichier a été lu, ce qu'elle a le droit d'ouvrir, et qui
/// donne une identité à un média.
pub struct OtioDeps<'a> {
    /// Le répertoire du fichier OTIO, contre lequel une URL relative se lit.
    /// Un chemin absolu, comme celui d'un projet (ADR 0005).
    pub otio_dir: &'a Path,
    /// Ce que l'appelant autorise à ouvrir : les chemins qu'un texte OTIO
    /// nomme sont une entrée externe, et c'est l'appelant qui dit lesquels lui
    /// appartiennent. [`Anywhere`](crate::Anywhere) pour qui ne borne rien.
    pub bounds: &'a dyn PathGuard,
    /// Qui donne à un chemin son identité dans l'index des médias : l'import
    /// n'en tient pas un.
    pub media: &'a mut dyn MediaResolver,
    /// La grille de temps pour un fichier qui n'en porte pas — OTIO n'a ni
    /// résolution ni base de temps, et il n'y a rien à en déduire (`meta.rs`).
    /// `None` : un tel fichier est refusé.
    pub defaults: Option<TimelineSettings>,
    /// L'instant de l'import, en secondes Unix : les deux dates du projet le
    /// prennent. Un montage venu d'ailleurs naît ici — le format ne porte ni
    /// date de création ni date de modification (`otio.rs`), et l'horloge
    /// appartient à l'appelant, comme pour [`ProjectMeta`].
    pub imported_at: u64,
    /// La version du logiciel qui importe : le projet la porte, indicative.
    pub app_version: &'a str,
}

/// Le projet qu'un texte OTIO donne, et tout ce que ce texte portait sans que
/// le projet le porte.
///
/// Les deux vont ensemble, comme pour [`LoadReport`](crate::LoadReport) : un
/// projet pris sans son rapport serait un montage dont on ne sait pas ce qu'il
/// a perdu.
pub struct ImportReport {
    /// Le projet : le montage du fichier, son nom, aucun média dans l'index —
    /// l'index appartient à qui tient le port —, aucune piste de sous-titres.
    pub project: Project,
    /// Ce que le fichier portait et que le montage ne porte pas, dans l'ordre
    /// où la lecture l'a rencontré, chaque entrée nommant sa place dans le
    /// document. Vide pour un fichier que cet export a écrit.
    pub dropped: Vec<Dropped>,
}

/// Le projet que `json` porte, ses médias résolus par le port de `deps`.
///
/// Ne reviennent d'aucun texte OTIO, et c'est une propriété du format, non de
/// cette lecture (en-tête de ce module) : le générateur d'identifiants, les
/// régions, les groupes de liens, une note vide distinguée de l'absence de
/// note, les dates du projet, le glossaire, les langues, l'index des médias et
/// celui des pistes de sous-titres. Le générateur reprend au-delà de tout ce
/// que le texte nomme (`ids.rs`).
///
/// # Errors
///
/// [`Error::Json`] si `json` n'est pas du JSON ; [`Error::OtioNotATimeline`] si
/// sa racine n'est pas une timeline ; [`Error::OtioSchemaTooNew`] si un objet se
/// dit d'une version plus récente que celle qui est lue ;
/// [`Error::SchemaBeforeFirst`] et [`Error::SchemaTooNew`] si sa métadonnée
/// déclare un schéma svarog que ce logiciel ne lit pas ; [`Error::OtioField`] si
/// un champ manque, n'a pas le type attendu, ou si le domaine refuse le montage
/// monté ; [`Error::OtioInexactTime`] si un de ses nombres n'est la fraction
/// exacte d'aucun dénominateur raisonnable ; [`Error::OtioImportTime`] si le
/// domaine du temps refuse un de ses instants ; [`Error::MediaOutsideBounds`] si
/// `bounds` refuse le chemin qu'une de ses URL désigne — jugé sur le texte
/// entier, avant toute lecture et avant toute sonde.
///
/// [`Error::SchemaBeforeFirst`]: crate::error::Error::SchemaBeforeFirst
/// [`Error::SchemaTooNew`]: crate::error::Error::SchemaTooNew
pub fn from_otio(json: &str, deps: OtioDeps<'_>) -> Result<ImportReport, Error> {
    let OtioDeps {
        otio_dir,
        bounds,
        media,
        defaults,
        imported_at,
        app_version,
    } = deps;
    let document: Value = serde_json::from_str(json).map_err(|source| Error::Json { source })?;
    media::bounded(&document, otio_dir, bounds)?;
    let mut mount = Mount::new(Ids::of(&document), Medias::new(otio_dir, media));
    let montage = root::montage(&document, defaults, &mut mount)?;
    let metadata = ProjectMeta {
        name: montage.name,
        created_at: imported_at,
        modified_at: imported_at,
        app_version: app_version.to_owned(),
    };
    Ok(ImportReport {
        project: Project::new(metadata, montage.timeline),
        dropped: mount.dropped,
    })
}

/// Le refus d'un champ absent ou d'un autre type, à l'endroit `at` du
/// document.
///
/// `serde` ne sait pas dire **où** : il ne voit que la valeur qu'on lui a
/// passée, et sur un fichier à cinquante clips le nom du champ seul ne dit pas
/// lequel corriger. Les refus de champ de cette lecture passent donc tous par
/// ici, et `at` est un endroit dans le document, jamais un chemin du disque.
fn field_refusal(at: &str, detail: &str) -> Error {
    Error::OtioField {
        at: at.to_owned(),
        source: serde_json::Error::custom(detail),
    }
}

/// Les enfants de la composition lue à `at`, tels que le document les porte.
///
/// Une pile et une piste se descendent de la même façon, et leurs enfants sont
/// lus **sur l'objet** plutôt que recopiés par `serde` : un clip garde ainsi
/// celui dont il vient, pour la passe qui résout son média. Une composition
/// sans `children` n'en a aucun ; un `children` qui n'est pas une liste est un
/// refus.
///
/// # Errors
///
/// [`Error::OtioField`] si `children` n'est pas une liste.
fn children<'a>(object: &'a Value, at: &str) -> Result<&'a [Value], Error> {
    match object.get("children") {
        None => Ok(&[]),
        Some(Value::Array(children)) => Ok(children),
        Some(_) => Err(field_refusal(at, "champ « children » n'est pas une liste")),
    }
}
