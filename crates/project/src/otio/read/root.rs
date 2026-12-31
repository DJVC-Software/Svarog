//! La racine du texte : un `Timeline.1`, et rien d'autre.
//!
//! **Ce que la racine n'est pas est un refus, non une lecture au mieux.** Un
//! `Stack.1`, un `Clip.1`, la `SerializableCollection.1` qu'`otiotool` écrit
//! d'une sélection : rien ne s'en déduit, parce que la cadence, la base de temps
//! et la résolution vivent dans la timeline, et bâtir une timeline d'office
//! autour d'un morceau de montage rendrait un projet que personne n'a monté
//! ([`Error::OtioNotATimeline`]).
//!
//! Ce que la racine porte et que le projet ne porte pas : `global_start_time`,
//! l'instant que le montage commence à compter — le montage compte depuis zéro,
//! et décaler tous ses items de cette valeur changerait ce que chaque piste
//! joue. Nommé quand le fichier en écrit un.
//!
//! Ce que la racine porte et que le projet porte : son `name`, le nom du
//! projet. Les dates et le logiciel qui écrit ne traversent pas l'OTIO
//! (`otio.rs`) : ils viennent de l'appelant (`read.rs`).

use serde::Deserialize;
use serde_json::Value;
use svarog_timeline::{Timeline, TimelineSettings};

use super::dropped;
use super::fade;
use super::meta;
use super::mount::Mount;
use super::schema::Schema;
use super::stack::Stack;
use super::stored;
use crate::error::Error;

/// Le seul nom qu'une racine porte.
const NAME: &str = "Timeline";

/// La plus haute version de timeline que cette lecture lit.
const READ_VERSION: u32 = 1;

/// L'endroit de la racine dans le document : elle n'a pas de nom, ses champs
/// s'y nomment seuls.
const AT: &str = "";

/// L'endroit de la pile des pistes.
const STACK: &str = "tracks";

/// Les champs de la racine dont la lecture dépend.
#[derive(Debug, Deserialize)]
struct Fields {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: String,
    #[serde(default)]
    metadata: Value,
    /// Le nom du projet ; vide si le fichier n'en donne pas.
    #[serde(default)]
    name: String,
    /// L'instant d'où le montage compte : le montage compte depuis zéro.
    #[serde(default)]
    global_start_time: Value,
}

/// Ce qu'un texte OTIO donne au projet : le montage, et le nom qu'il porte.
#[derive(Debug)]
pub(super) struct Montage {
    /// Le montage, tel que le domaine l'accepte.
    pub(super) timeline: Timeline,
    /// Le nom que la racine écrit.
    pub(super) name: String,
}

/// Le montage que `document` porte, sa grille prise du fichier ou de
/// `defaults`.
///
/// # Errors
///
/// [`Error::OtioNotATimeline`] si la racine n'est pas une timeline ;
/// [`Error::OtioSchemaTooNew`] si elle, sa pile, une de ses pistes ou un de
/// leurs enfants se dit d'une version plus récente que celle qui est lue ;
/// [`Error::SchemaBeforeFirst`] et [`Error::SchemaTooNew`] si sa métadonnée
/// déclare un schéma svarog que ce logiciel ne lit pas ; [`Error::OtioField`]
/// si un champ manque, n'a pas le type attendu, ou si le domaine refuse le
/// montage ; [`Error::OtioInexactTime`] et [`Error::OtioImportTime`] pour ses
/// instants ; [`Error::MediaOutsideBounds`] si l'appelant refuse le chemin d'un
/// média.
///
/// [`Error::SchemaBeforeFirst`]: crate::error::Error::SchemaBeforeFirst
/// [`Error::SchemaTooNew`]: crate::error::Error::SchemaTooNew
pub(super) fn montage(
    document: &Value,
    defaults: Option<TimelineSettings>,
    mount: &mut Mount<'_>,
) -> Result<Montage, Error> {
    let fields = root(document)?;
    let settings = meta::grid(meta::timeline(&fields.metadata, AT)?, defaults, AT)?;
    dropped::note_if_set(
        AT,
        "global_start_time",
        &fields.global_start_time,
        &mut mount.dropped,
    );
    let stack = Stack::read(pile(document)?, STACK)?;
    let read = stack.tracks(STACK, &mut mount.dropped)?;
    let mut tracks = Vec::with_capacity(read.len());
    let mut fades = Vec::with_capacity(read.len());
    for laid in &read {
        tracks.push(mount.track(laid)?);
        fades.push(laid.transitions.clone());
    }
    let mut markers = Vec::new();
    for marked in stack.markers(STACK, &mut mount.dropped)? {
        markers.push(mount.marker(marked)?);
    }
    let mut timeline = stored::timeline(settings, tracks, markers, mount.ids.next())?;
    // Les fondus se posent après la porte du domaine, jamais avec le montage :
    // un seul qu'il refuse ferait refuser tout le fichier (`fade.rs`).
    fade::set(&mut timeline, fades, &mut mount.dropped);
    Ok(Montage {
        timeline,
        name: fields.name,
    })
}

/// Les champs de la racine, son schéma jugé.
fn root(document: &Value) -> Result<Fields, Error> {
    let fields = Fields::deserialize(document).map_err(|source| Error::OtioField {
        at: AT.to_owned(),
        source,
    })?;
    let schema = Schema::read(&fields.schema, AT)?;
    if schema.name != NAME {
        return Err(Error::OtioNotATimeline {
            found: fields.schema,
        });
    }
    schema.at_most(READ_VERSION, AT)?;
    Ok(fields)
}

/// La pile des pistes du document.
///
/// L'endroit nommé est celui où la pile devait être, non la racine : une racine
/// sans nom dans le document donnerait un refus qui ne se lit pas.
fn pile(document: &Value) -> Result<&Value, Error> {
    document
        .get(STACK)
        .ok_or_else(|| super::field_refusal(STACK, "pile des pistes absente"))
}

#[cfg(test)]
mod tests;
