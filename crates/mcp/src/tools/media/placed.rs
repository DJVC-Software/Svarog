//! `media_import` qui pose aussi (SV-474) : le média importé, posé sur
//! une piste, et coupé en ses plans s'il porte `cuts`, un clip par plan,
//! bout à bout. Une suite d'images Blender rendue d'un seul tenant
//! demandait un import, une pose, puis une coupe par plan.
//!
//! **Par `timeline_edit`, pas à côté** : la pose et les coupes s'écrivent
//! comme un lot de cet outil (`overwrite`, puis `split` à la liste des
//! coupes), joué par son propre chemin. Le lot garde donc ses règles —
//! tout ou rien, un pas d'historique, `snap`, les refus du domaine sous
//! `batch_failed` (rang 0 la pose, 1 les coupes) — sans second appliqueur.
//! `default_transition` (SV-490) ajoute au même lot un `set_transition`
//! par coupe (`transition.rs`) : le même pas d'historique les défait.
//! L'import, lui, reste fait si le lot est refusé : le média est à
//! l'index, comme après un `media_import` seul.

use std::fs;

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use svarog_media::ImportReport;
use svarog_project::ProjectService;
use svarog_timeline::Timecode;

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, text, tool_error};
use crate::roots::Roots;
use crate::tools::paths::{self, ToolPath};
use crate::tools::rhythm::SnapTo;
use crate::tools::time;

use super::transition::{DefaultTransition, Shots};

/// Le plus gros fichier de coupes relu.
const MOST_BYTES: u64 = 64 * 1024;

/// Les coupes d'un média : une liste d'instants de sa source, ou le
/// chemin d'un fichier JSON qui la porte.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub(super) enum CutsParams {
    /// Les instants, dans la grammaire du temps (`"4"`, `"8.5"`).
    List(Vec<String>),
    /// Un fichier `cuts.json` : une liste d'instants, en chaînes ou en
    /// nombres de secondes, ou un objet qui la porte sous `cuts`.
    File(ToolPath),
}

/// Où poser le média importé, et comment le couper.
pub(super) struct Placement {
    /// La piste, par son nom exact.
    pub(super) track: String,
    /// L'instant de la pose ; zéro par défaut.
    pub(super) at: Option<String>,
    /// Les coupes, s'il en porte.
    pub(super) cuts: Option<CutsParams>,
    /// L'aimant de la pose et des coupes.
    pub(super) snap: Option<SnapTo>,
    /// La transition de chaque coupe, s'il en porte une (SV-490).
    pub(super) transition: Option<DefaultTransition>,
}

impl Placement {
    /// Le lot de `timeline_edit` qui pose le média que `report` décrit,
    /// le coupe, et pose la transition par défaut sur chaque coupe ; ce
    /// que la réponse dit de ces transitions, s'il y en a.
    ///
    /// # Errors
    ///
    /// `invalid_time` sur `at` ou une coupe ; `invalid_params` sur un
    /// fichier de coupes illisible ou mal formé ; `path_outside_roots` sur
    /// son chemin ; ceux de l'aimant pour les transitions.
    pub(super) fn batch(
        self,
        report: &ImportReport,
        roots: &Roots,
        service: &mut ProjectService,
    ) -> Result<Laid, ToolError> {
        let snap = self.snap;
        let at = self.at.unwrap_or_else(|| "0".to_owned());
        let start = time::read(&at, "at")?;
        let mut ops = vec![snapped(
            snap,
            json!({
                "op": "overwrite", "track": self.track, "at": at,
                "source": { "media_id": text(report.id) },
            }),
        )];
        let cuts = match self.cuts {
            Some(cuts) => read(cuts, roots)?,
            None => Vec::new(),
        };
        let instants = cuts
            .iter()
            .map(|cut| start.checked_add(*cut))
            .collect::<Result<Vec<Timecode>, svarog_timeline::Error>>()?;
        if !instants.is_empty() {
            let at: Vec<Value> = instants.iter().copied().map(time::compact).collect();
            ops.push(snapped(
                snap,
                json!({ "op": "split", "track": self.track, "at": at }),
            ));
        }
        let shots = Shots {
            start,
            cuts: &instants,
            length: report.info.duration,
            snap,
        };
        let transitions = match self.transition {
            Some(transition) => Some(transition.laid(&self.track, &shots, service)?),
            None => None,
        };
        Ok(Laid::new(ops, transitions))
    }
}

/// Le lot à jouer, et ce que la réponse dira des transitions qu'il pose.
pub(super) struct Laid {
    /// Les arguments de `timeline_edit`.
    pub(super) batch: Value,
    /// `transitions_set` et `transitions_clamped`, avec `default_transition`.
    pub(super) transitions: Option<Map<String, Value>>,
}

impl Laid {
    /// Le lot de `ops`, les transitions à sa fin.
    fn new(mut ops: Vec<Value>, transitions: Option<(Vec<Value>, Map<String, Value>)>) -> Self {
        let transitions = transitions.map(|(laid, said)| {
            ops.extend(laid);
            said
        });
        Self {
            batch: json!({ "op": "batch", "ops": ops }),
            transitions,
        }
    }
}

/// `op`, l'aimant `snap` posé s'il y en a un.
fn snapped(snap: Option<SnapTo>, mut op: Value) -> Value {
    if let Some(snap) = snap {
        op["snap"] = json!(snap.name());
    }
    op
}

/// Les instants que `cuts` donne, jugés.
fn read(cuts: CutsParams, roots: &Roots) -> Result<Vec<Timecode>, ToolError> {
    let written = match cuts {
        CutsParams::List(list) => list,
        CutsParams::File(path) => from_file(&path, roots)?,
    };
    written.iter().map(|cut| time::read(cut, "cuts")).collect()
}

/// Les instants que le fichier en `path` porte, en texte.
fn from_file(path: &ToolPath, roots: &Roots) -> Result<Vec<String>, ToolError> {
    let path = paths::checked(path, roots, "cuts")?;
    let size = fs::metadata(path.as_path()).map(|meta| meta.len());
    if size.as_ref().is_ok_and(|len| *len > MOST_BYTES) {
        return Err(refused(format!(
            "cuts : fichier de plus de {MOST_BYTES} octets"
        )));
    }
    let text = fs::read_to_string(path.as_path())
        .map_err(|why| refused(format!("cuts : fichier illisible ({why})")))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|why| refused(format!("cuts : JSON mal formé ({why})")))?;
    let list = match value {
        Value::Array(list) => list,
        Value::Object(mut fields) => listed(&mut fields)?,
        _ => {
            return Err(refused(
                "cuts : ni liste, ni objet qui porte cuts".to_owned(),
            ));
        }
    };
    list.into_iter()
        .map(|cut| match cut {
            Value::String(text) => Ok(text),
            Value::Number(seconds) => Ok(seconds.to_string()),
            _ => Err(refused(
                "cuts : un instant est une chaîne ou un nombre".to_owned(),
            )),
        })
        .collect()
}

/// La liste qu'un objet porte sous `cuts`.
fn listed(fields: &mut Map<String, Value>) -> Result<Vec<Value>, ToolError> {
    match fields.remove("cuts") {
        Some(Value::Array(list)) => Ok(list),
        _ => Err(refused(
            "cuts : l'objet ne porte pas de liste cuts".to_owned(),
        )),
    }
}

/// Le refus d'un fichier de coupes, qui nomme le paramètre.
fn refused(message: String) -> ToolError {
    tool_error(INVALID_PARAMS, message).with_details(json!({ "parameter": "cuts" }))
}

/// `answer`, la réponse de l'import, augmentée de celle du lot `edit`,
/// dont `created_clip_ids` rend chaque plan une fois (`edit/report.rs`).
pub(super) fn merged(answer: &mut Value, edit: Map<String, Value>) {
    if let Some(fields) = answer.as_object_mut() {
        fields.extend(edit);
    }
}
