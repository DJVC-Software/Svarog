//! Ce que `project_open` rend du rapport de chargement : ce que la timeline
//! du fichier viole, les médias introuvables, la sauvegarde automatique
//! qu'un plantage a laissée.
//!
//! Un constat n'est pas un refus (`timeline/violation.rs`) : le projet est
//! ouvert, et c'est l'agent qui décide de réparer, de montrer ou d'ignorer.
//! Chaque constat porte sa règle en `snake_case` — ce à quoi l'agent réagit
//! — et la phrase du domaine, qui dit le reste : les instants d'une
//! transition, le calque ou le groupe en cause.
//!
//! **Aucun chemin ne sort d'ici**, et SV-164 n'y change rien. Les racines
//! sont déclarées désormais, mais « un chemin rendu est relatif à la racine
//! qui le contient » (ADR 0007) n'est pas livré : un média introuvable est
//! justement celui dont rien ne garantit qu'il tombe sous une racine, et le
//! rendre relatif à une racine qui ne le contient pas serait un mensonge.
//! D'un média introuvable ne sort donc que le nom de son fichier, ce qu'il
//! faut pour le retrouver et le déposer.

use serde_json::{Value, json};
use svarog_project::{MissingMedia, OpenReport};
use svarog_timeline::{Violation, ViolationKind};

use crate::error::text;

/// Combien de constats et de médias manquants une réponse porte au plus.
///
/// Une réponse d'outil tient en 64 Kio (ADR 0007), et un fichier relu sans
/// ses règles peut violer une règle par clip : la timeline de référence
/// `fixtures::large(10_000)` en porterait dix mille. La liste est donc
/// bornée, et `violations_total` dit ce qu'elle vaut en entier — une
/// troncature qui ne se dit pas serait une réponse fausse que l'agent lit
/// comme complète. Cent constats tiennent sous le plafond avec de la marge,
/// et un test le mesure sur la forme la plus coûteuse.
///
/// **C'est un écart à l'ADR 0007**, qui impose de paginer ou de rendre un
/// chemin, et écarte nommément la troncature. Les deux issues qu'il prévoit
/// sont fermées ici, et ce n'est pas une préférence :
///
/// - *rendre un chemin ou une ressource* : aucun chemin ne sort de cet
///   adaptateur. SV-164 déclare les racines mais ne livre pas la forme
///   relative de l'ADR, et un média introuvable est précisément celui dont
///   rien ne dit qu'il tombe sous une racine — il n'y a donc toujours rien
///   à quoi le rendre relatif. Un test le garde
///   (`a_missing_medium_is_named_by_its_file_and_never_by_its_directory`).
///   La seule ressource que le serveur sert, celle du projet ouvert
///   (SV-156, `resources.rs`), dit l'état du projet, pas ce que son
///   ouverture a constaté ;
/// - *paginer* : `limit` et `cursor` sont des paramètres que le ticket ne
///   donne pas à `project_open`, et un curseur suppose un état stable entre
///   deux appels — ici le rapport n'existe que le temps du chargement, et
///   `open` refuse le second appel par `already_open`. Paginer demanderait
///   donc un second outil, qui est SV-143 (`timeline_inspect`).
///
/// La borne est donc tenue pour le ticket qui ouvrira l'une des deux :
/// au-delà du centième constat, l'agent n'a que `violations_total` pour
/// savoir qu'il lui en manque.
const REPORTED: usize = 100;

/// Le rapport d'ouverture, dans la forme que l'agent lit.
pub(super) fn open_report(report: &OpenReport) -> Value {
    let violations: Vec<Value> = report
        .violations
        .iter()
        .take(REPORTED)
        .map(violation)
        .collect();
    let missing: Vec<Value> = report.missing.iter().take(REPORTED).map(missing).collect();
    json!({
        "violations": violations,
        "violations_total": report.violations.len(),
        "missing": missing,
        "missing_total": report.missing.len(),
        "autosave_available": report.autosave_available,
    })
}

/// Un constat : la piste et les clips qu'il nomme, en chaîne décimale, sa
/// règle, et la phrase du domaine.
///
/// `track_id` et `clip_ids` portent la grammaire de l'ADR 0007 : un champ
/// qui désigne une entité par son identifiant se nomme `<famille>_id`.
/// C'est la même valeur, sous le même nom, que le `track_id` qu'un
/// `timeline_edit` (SV-144) attend en paramètre — l'agent recopie un champ
/// de rapport sans le traduire. Le raccourci `track`, lui, n'est admis que
/// dans les `details` d'un refus, qui nomment les champs de la variante.
fn violation(violation: &Violation) -> Value {
    let clip_ids: Vec<Value> = violation.clips.iter().map(|clip| text(*clip)).collect();
    json!({
        "track_id": violation.track.map(text),
        "clip_ids": clip_ids,
        "kind": kind(&violation.kind),
        "message": violation.to_string(),
    })
}

/// La règle violée, en `snake_case` : un `match` sans joker, pour qu'une
/// règle nouvelle ne compile pas sans son nom.
fn kind(kind: &ViolationKind) -> &'static str {
    match kind {
        ViolationKind::Overlap => "overlap",
        ViolationKind::LayerOverlap { .. } => "layer_overlap",
        ViolationKind::ClipOutOfMedia { .. } => "clip_out_of_media",
        ViolationKind::TransitionTooLong { .. } => "transition_too_long",
        ViolationKind::TransitionWithoutCut { .. } => "transition_without_cut",
        ViolationKind::BrokenLink { .. } => "broken_link",
        ViolationKind::IdAboveGenerator { .. } => "id_above_generator",
        ViolationKind::DuplicateLayerId { .. } => "duplicate_layer_id",
        ViolationKind::OffFrame { .. } => "off_frame",
    }
}

/// Un média introuvable : son identifiant, et le nom du fichier que l'index
/// garde de lui — déposer ce fichier dans le répertoire du projet ou son
/// `media/` suffit à ce que la prochaine ouverture le retrouve.
fn missing(media: &MissingMedia) -> Value {
    json!({
        "media_id": text(media.id),
        "file_name": media.last_path.file_name().map(|name| name.to_string_lossy()),
    })
}
