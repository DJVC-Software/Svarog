//! `metadata.svarog` : le seul coin d'un fichier OTIO qu'un tiers ne touche
//! pas.
//!
//! Mesuré (SV-117, obstacle 5) : notre export relu et réécrit par
//! `opentimelineio` 0.18.1 rend ses `Clip.1` en `Clip.2`, ses entiers en
//! flottants et ajoute `color` partout, mais `metadata.svarog.settings` et
//! `metadata.svarog.text` **se relisent directement** dans ce qu'il écrit. C'est
//! ce que la mesure dit, et c'est ce dont cette lecture dépend. Que la
//! métadonnée revienne octet pour octet est plus large et **n'a pas été
//! mesuré** : rien ici ne compare les octets de la métadonnée d'un fichier
//! tiers, et ce que `tests/otio_tiers.rs` éprouve est que son **contenu**
//! revient.
//!
//! C'est donc la seule partie du fichier dont la forme reste la nôtre à la
//! relecture, et c'est là que vit tout ce qu'OTIO n'a pas : la grille de temps,
//! les identifiants, la vitesse exacte, le calque entier d'un titre.
//!
//! **Deux formes disjointes pour un clip, et c'est le piège du ticket.** La
//! métadonnée d'un clip qui joue un média est `{id, media, speed}` ; celle d'un
//! clip qui porte un calque est `{text}`. Aucune n'est un sur-ensemble de
//! l'autre : un seul type, donc un seul `deny_unknown_fields`, ne peut pas les
//! lire toutes deux. Il y en a deux, et ce qui dit lequel lire n'est pas la
//! forme du bloc mais la **référence** du clip (`reference.rs`) — un
//! générateur, ou un fichier. Un `untagged` qui essaierait l'un puis l'autre
//! prendrait un calque pour un clip et lui inventerait un identifiant.
//!
//! **Ces blocs refusent un champ inconnu, là où les objets OTIO ne le font
//! jamais.** Les schémas OTIO grossissent sous une autre main que la nôtre —
//! mesuré, la bibliothèque de référence ajoute `color`, `enabled`,
//! `available_image_bounds` —, et une lecture stricte les refuserait tous. Nos
//! blocs, eux, ne grossissent que sous la nôtre, et ce qui les garde est
//! `metadata.svarog.schema_version` de la timeline, refusé dans les mots du
//! fichier projet ([`Error::SchemaTooNew`]) : ce n'est pas un `OTIO_SCHEMA`,
//! que `schema.rs` juge objet par objet, mais le schéma du `.svarog`. Un champ
//! inconnu dans un bloc à nous est donc un fichier écrit par un svarog plus
//! récent qui a oublié de monter sa version : le lire au mieux perdrait ce
//! qu'il a ajouté sans le dire.
//!
//! **Et sans `metadata.svarog` ?** Un fichier tiers n'en a pas, et rien dans
//! OTIO ne porte une résolution ni une base de temps ; le `rate` d'un
//! `RationalTime` est le dénominateur de **cet** instant, pas la cadence du
//! montage — un fichier peut écrire chaque objet au sien. Il n'y a donc rien à
//! déduire : la grille est celle que l'appelant donne ([`grid`]), et sans elle
//! c'est un refus. Un montage rebâti sur une cadence devinée sort au rendu à
//! une autre vitesse, et personne n'en est averti.
//!
//! [`Error::SchemaTooNew`]: crate::error::Error::SchemaTooNew

use serde::Deserialize;
use serde_json::Value;
use svarog_timeline::{
    ClipEffects, ClipId, ColorGrade, ExtensionEffect, MediaId, Motion, Pan, Ratio, Stabilization,
    TextLayer, Timecode, TimelineSettings, Transform, VideoEffects, Volume,
};

use crate::error::Error;
use crate::format;

/// La clé que ce logiciel s'attribue dans `metadata`, celle que l'export écrit
/// (`otio.rs`) et la seule que cette lecture regarde.
const KEY: &str = "svarog";

/// Ce qu'OTIO ne porte pas de la timeline : le schéma sous lequel tous les
/// blocs du fichier sont écrits, et la grille de temps.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TimelineMeta {
    /// La version du schéma svarog, celle du fichier `.svarog` : la même que
    /// [`Project::schema_version`](crate::Project::schema_version), et non la
    /// version d'un `OTIO_SCHEMA`.
    pub(super) schema_version: u32,
    /// Base de temps, cadence, résolution.
    pub(super) settings: TimelineSettings,
}

/// Ce qu'OTIO ne porte pas d'un clip qui joue un média : ses deux
/// identifiants, et sa vitesse exacte — le `time_scalar` d'un
/// `LinearTimeWarp.1` ne l'approche qu'en `f64`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ClipMeta {
    /// L'identifiant du clip dans le montage qui l'a écrit.
    pub(super) id: ClipId,
    /// Le média qu'il joue, dans l'index du montage qui l'a écrit : l'index
    /// lui-même ne traverse pas l'OTIO, seul cet identifiant le fait.
    pub(super) media: MediaId,
    /// Sa vitesse de lecture, en fraction.
    pub(super) speed: Ratio,
    /// Son volume (SV-391) ; absent d'un export d'avant lui, ou à 100 %.
    #[serde(default)]
    pub(super) volume: Volume,
    /// Son fondu d'entrée ; absent sans fondu.
    #[serde(default = "no_fade")]
    pub(super) fade_in: Timecode,
    /// Son fondu de sortie ; absent sans fondu.
    #[serde(default = "no_fade")]
    pub(super) fade_out: Timecode,
    /// Son panoramique (SV-413) ; absent d'un export d'avant lui, ou au
    /// centre.
    #[serde(default)]
    pub(super) pan: Pan,
    /// Ses effets (SV-414) ; absents d'un export d'avant eux, ou neutres.
    #[serde(default)]
    pub(super) effects: ClipEffects,
    /// Sa transformation (SV-396) ; absente d'un export d'avant elle, ou
    /// neutre.
    #[serde(default)]
    pub(super) transform: Transform,
    /// Sa correction de couleur (SV-397) ; absente d'un export d'avant
    /// elle, ou neutre.
    #[serde(default)]
    pub(super) color: ColorGrade,
    /// Ses mouvements de caméra (SV-431) ; absents d'un export d'avant
    /// eux, ou immobile.
    #[serde(default)]
    pub(super) motion: Motion,
    /// Les effets de son image (SV-446) ; absents d'un export d'avant
    /// eux, ou neutres.
    #[serde(default)]
    pub(super) video_effects: VideoEffects,
    /// Lu à l'envers (SV-428) ; absent d'un export d'avant, ou à l'endroit.
    #[serde(default)]
    pub(super) reverse: bool,
    /// Figé (SV-428) ; absent d'un export d'avant, ou non figé.
    #[serde(default)]
    pub(super) freeze: bool,
    /// Ses effets d'extension (SV-510) ; absents d'un export d'avant eux,
    /// ou sans effet.
    #[serde(default)]
    pub(super) extension_effects: Vec<ExtensionEffect>,
    /// Sa stabilisation (SV-522) ; absente d'un export d'avant elle, ou
    /// éteinte.
    #[serde(default)]
    pub(super) stabilization: Stabilization,
}

/// La durée d'un fondu que la métadonnée ne nomme pas.
const fn no_fade() -> Timecode {
    Timecode::ZERO
}

/// Ce qu'OTIO ne porte pas d'un clip qui porte un calque : le calque entier,
/// sa place comprise.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TextMeta {
    /// Le calque, tel que le fichier `.svarog` l'écrit.
    pub(super) text: TextLayer,
}

/// Le coin `svarog` de la `metadata` donnée, absent d'un fichier qui n'est pas
/// passé par ce logiciel.
///
/// Rendu en valeur libre : le bloc d'une transition n'y porte qu'une forme de
/// fondu, celui d'un clip deux formes disjointes, et aucun type ne les couvre
/// tous.
pub(super) fn svarog(metadata: &Value) -> Option<&Value> {
    metadata.get(KEY)
}

/// Le bloc `metadata.svarog` de l'objet lu à `at`, typé, ou `None` si l'objet
/// n'en porte pas.
///
/// Un bloc présent et incomplet est un refus, jamais une lecture au mieux :
/// c'est de là que viennent des valeurs que le reste du fichier n'a pas —
/// un identifiant, une vitesse, une grille —, et les remplacer d'office les
/// inventerait.
///
/// # Errors
///
/// [`Error::OtioField`] si le bloc n'a pas la forme de `T`, la place nommant
/// `metadata.svarog` sous l'objet.
pub(super) fn block<'a, T: Deserialize<'a>>(
    metadata: &'a Value,
    at: &str,
) -> Result<Option<T>, Error> {
    let Some(written) = svarog(metadata) else {
        return Ok(None);
    };
    let block = T::deserialize(written).map_err(|source| Error::OtioField {
        at: place(at),
        source,
    })?;
    Ok(Some(block))
}

/// Le bloc de la timeline lue à `at`, sa version de schéma vérifiée.
///
/// # Errors
///
/// [`Error::OtioField`] si le bloc n'est pas celui d'une timeline ;
/// [`Error::SchemaBeforeFirst`] et [`Error::SchemaTooNew`] si la version qu'il
/// déclare n'est pas une version que ce logiciel lit — le refus du fichier
/// projet, parce que ces blocs sont écrits dans le schéma du fichier projet.
///
/// [`Error::SchemaBeforeFirst`]: crate::error::Error::SchemaBeforeFirst
/// [`Error::SchemaTooNew`]: crate::error::Error::SchemaTooNew
pub(super) fn timeline(metadata: &Value, at: &str) -> Result<Option<TimelineMeta>, Error> {
    let Some(meta) = block::<TimelineMeta>(metadata, at)? else {
        return Ok(None);
    };
    format::check_schema(meta.schema_version)?;
    Ok(Some(meta))
}

/// La grille de temps du montage : celle du fichier quand il la porte, celle
/// que l'appelant donne sinon.
///
/// # Errors
///
/// [`Error::OtioField`] si le fichier n'a pas de `metadata.svarog` et que
/// l'appelant ne donne pas de grille : OTIO ne porte ni résolution ni base de
/// temps, il n'y a rien à en déduire.
pub(super) fn grid(
    meta: Option<TimelineMeta>,
    defaults: Option<TimelineSettings>,
    at: &str,
) -> Result<TimelineSettings, Error> {
    if let Some(meta) = meta {
        return Ok(meta.settings);
    }
    defaults.ok_or_else(|| {
        super::field_refusal(
            &place(at),
            "champ « settings » manquant, et aucune grille de temps donnée",
        )
    })
}

/// L'endroit du bloc sous l'objet lu à `at`.
///
/// La racine du document n'a pas de nom dans le document : ses champs s'y
/// nomment seuls, et `at` y est vide.
fn place(at: &str) -> String {
    if at.is_empty() {
        return format!("metadata.{KEY}");
    }
    format!("{at}.metadata.{KEY}")
}

#[cfg(test)]
mod tests;
