//! Les deux outils par le protocole, sur une vraie session.
//!
//! Tout ce que ces outils font tient à l'état du service — le projet
//! ouvert, ce que l'historique porte —, et rien n'en est observable sur un
//! [`Editor`](svarog_timeline::Editor) bâti à la main : la pré-vérification
//! qui refuse sans écrire est justement ce qui a lieu *avant* la commande.
//! Les tests tournent donc en session, comme `edit/tests/session.rs`.
//!
//! Aucun média n'est importé : aucun processus n'est lancé, et ces tests
//! tournent sur un poste sans ffmpeg. `timeline_edit { op: "add_track" }`
//! et `{ op: "remove_track" }` sont les deux seules opérations qui n'en
//! demandent aucun, et elles suffisent : elles écrivent, elles se
//! distinguent l'une de l'autre dans `undone`, et `timeline_inspect` les
//! lit.

use std::collections::BTreeSet;

use rmcp::handler::server::tool::schema_for_input;
use serde_json::{Value, json};
use svarog_timeline::EditKind;

use crate::testing::{self, Session, TestResult, Workspace};
use crate::tools::timeline::edit::EDIT;

use super::params::StepsParams;
use super::{REDO, UNDO, kind};

mod carried;
mod session;
mod stepping;

/// Une session sur le serveur de production, dans `workspace`.
fn session(workspace: &Workspace) -> Result<Session, Box<dyn std::error::Error>> {
    Ok(Session::serve(testing::server(workspace.path())?))
}

/// Une session dont le projet est ouvert.
async fn opened(workspace: &Workspace) -> Result<Session, Box<dyn std::error::Error>> {
    let mut session = session(workspace)?;
    let path = workspace.path().join("projet.svarog");
    let params = json!({
        "path": path.to_string_lossy(),
        "name": "Montage",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let opened = session.call("project_new", params).await?;
    if opened["isError"] == json!(true) {
        return Err(format!("projet non ouvert : {opened}").into());
    }
    Ok(session)
}

/// Le contenu structuré d'un résultat, refus ou succès.
fn structured(result: &Value) -> Result<&Value, Box<dyn std::error::Error>> {
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Ajoute une piste `kind` nommée `name` et rend son identifiant.
async fn add_track(
    session: &mut Session,
    kind: &str,
    name: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let added = session
        .call(
            EDIT,
            json!({ "op": "add_track", "kind": kind, "name": name }),
        )
        .await?;
    if added["isError"] == json!(true) {
        return Err(format!("piste non ajoutée : {added}").into());
    }
    let created = structured(&added)?["created_track_ids"][0]
        .as_str()
        .ok_or_else(|| format!("aucune piste créée : {added}"))?;
    Ok(created.to_owned())
}

/// Retire la piste `track_id`.
async fn remove_track(
    session: &mut Session,
    track_id: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let removed = session
        .call(EDIT, json!({ "op": "remove_track", "track_id": track_id }))
        .await?;
    if removed["isError"] == json!(true) {
        return Err(format!("piste non retirée : {removed}").into());
    }
    Ok(())
}

/// La page que `timeline_inspect` rend de l'état courant, en entier : la
/// référence d'un retour en arrière est une lecture, par un autre outil qui
/// relit le domaine à neuf, jamais un littéral.
async fn inspect(session: &mut Session) -> Result<Value, Box<dyn std::error::Error>> {
    let read = session.call("timeline_inspect", json!({})).await?;
    if read["isError"] == json!(true) {
        return Err(format!("lecture refusée : {read}").into());
    }
    Ok(structured(&read)?.clone())
}

/// Les noms que la réponse porte sous `field`.
fn walked(response: &Value, field: &str) -> Vec<String> {
    response[field]
        .as_array()
        .map(|names| {
            names
                .iter()
                .map(|name| name.as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Le défaut que le schéma publie pour `steps`.
///
/// Le littéral attendu est écrit à la main : le relire de la constante que
/// l'outil applique ne garderait rien (elle ne peut pas différer d'elle-même),
/// et c'est le contrat publié à l'agent qui est éprouvé ici.
#[test]
fn the_published_schema_names_one_step_as_its_default() -> TestResult {
    let schema = schema_for_input::<StepsParams>()?;
    let steps = schema
        .get("properties")
        .and_then(|properties| properties.get("steps"))
        .ok_or_else(|| format!("champ steps absent : {schema:?}"))?;
    assert_eq!(steps.get("default"), Some(&json!(1)), "{steps}");
    // Zéro n'est pas un pas, et le schéma sait l'exclure : le refus vient
    // alors du routeur, non de l'outil. La borne est comparée à sa valeur,
    // non à sa présence : un `Option<u32>` ferait publier `"minimum": 0`,
    // et constater qu'une borne existe laisserait zéro légal.
    assert_eq!(steps.get("minimum"), Some(&json!(1)), "{steps}");
    Ok(())
}

/// Les variantes que chacune des vingt-trois opérations de `timeline_edit`
/// pousse dans l'historique, une ligne par forme. Les sept autres
/// nomment des opérations d'un autre outil ou qu'aucun outil n'atteint
/// encore.
const FORMS: [&[EditKind]; 26] = [
    &[EditKind::Insert],
    &[EditKind::Overwrite],
    &[EditKind::Split],
    &[EditKind::Trim],
    &[EditKind::MoveClip],
    &[EditKind::Slip],
    &[EditKind::Slide],
    &[EditKind::RippleDelete],
    &[EditKind::Lift],
    &[EditKind::Extract],
    &[EditKind::AddTrack],
    &[EditKind::RemoveTrack],
    &[EditKind::SetTransition],
    &[EditKind::RemoveTransition],
    &[
        EditKind::RenameTrack,
        EditKind::SetMuted,
        EditKind::SetLocked,
        EditKind::SetVolume,
        EditKind::SetSolo,
        EditKind::SetPan,
        EditKind::SetDuck,
    ],
    &[
        EditKind::SetEnabled,
        EditKind::SetSpeed,
        EditKind::SetSound,
        EditKind::SetTransform,
        EditKind::SetColor,
        EditKind::SetMotion,
        EditKind::SetReverse,
        EditKind::SetRamp,
        EditKind::SetExtensionEffects,
    ],
    &[EditKind::Link],
    &[EditKind::Unlink],
    &[EditKind::AddMarker],
    &[EditKind::RemoveMarker],
    &[EditKind::SplitAll],
    &[EditKind::RippleDeleteClips],
    &[EditKind::LiftClips],
    &[EditKind::Batch],
    &[EditKind::Nest],
    &[EditKind::Unnest],
];

/// Les vingt-trois opérations que `timeline_edit` expose sont nommées, dans
/// `undone` et `redone`, du mot même que son champ `op` — chacune des
/// variantes qu'une forme pousse, quand elle en pousse plusieurs.
///
/// Sans quoi l'agent lirait « `move_clip` » d'un `op: "move"` qu'il vient
/// d'écrire, et ne saurait pas qu'il parle de la même opération. La
/// référence est le schéma **publié** de l'autre outil, relu par le
/// protocole : ni une liste recopiée à la main, ni la table que ce module
/// applique. Les variantes sont groupées par forme, et chaque groupe doit
/// rendre un seul nom : un `SetMuted` nommé `set_clip`, nom publié,
/// passerait une comparaison des seuls ensembles.
#[tokio::test]
async fn the_reachable_names_are_the_op_values_timeline_edit_publishes() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let mut published = published_ops(&session.tools().await?, EDIT)?;
    // `add_sfx` (SV-476) se réécrit en `overwrite`, ou en lot avec la
    // création de la piste : l'historique le nomme de ce qu'il a joué, et
    // `docs/mcp/montage.md` le dit. L'écarter ici, mais seulement s'il est
    // bien publié : l'exception ne couvre pas un nom qui aurait disparu.
    assert!(published.remove("add_sfx"), "add_sfx n'est pas publié");
    // Une comparaison de deux ensembles vides ne garderait rien.
    assert_eq!(published.len(), FORMS.len(), "{published:?}");
    let mut named = BTreeSet::new();
    for form in FORMS {
        let of_form: BTreeSet<&str> = form.iter().map(|&kind| kind::name(kind)).collect();
        assert_eq!(
            of_form.len(),
            1,
            "une forme, un nom : {form:?} -> {of_form:?}"
        );
        named.extend(of_form.into_iter().map(str::to_owned));
    }
    assert_eq!(named, published);
    Ok(())
}

/// Les trois opérations de `text_layer_edit` sont nommées du nom de
/// l'outil sans `_edit`, suivi du mot que son champ `op` porte (SV-145) ;
/// son lot, `batch`, comme celui de `timeline_edit`.
///
/// La référence est encore le schéma publié : ajouter une opération à
/// l'outil sans son nom ici, ou renommer une valeur de `op`, fait tomber
/// ce test. Le nom de l'outil est écrit en littéral, non relu de sa
/// constante.
#[tokio::test]
async fn the_layer_names_are_the_op_values_text_layer_edit_publishes_behind_its_domain()
-> TestResult {
    const LAYERS: [EditKind; 3] = [
        EditKind::AddLayer,
        EditKind::UpdateLayer,
        EditKind::RemoveLayer,
    ];

    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let mut ops = published_ops(&session.tools().await?, "text_layer_edit")?;
    // Le lot (SV-441) n'a pas de nom à lui : son pas est celui du lot de
    // `timeline_edit`, `batch`, quel que soit l'outil qui l'a joué.
    assert!(ops.remove("batch"), "{ops:?}");
    assert_eq!(kind::name(EditKind::Batch), "batch");
    let published: BTreeSet<String> = ops
        .into_iter()
        .map(|op| format!("text_layer_{op}"))
        .collect();
    assert_eq!(published.len(), LAYERS.len(), "{published:?}");
    let named: BTreeSet<String> = LAYERS
        .into_iter()
        .map(|kind| kind::name(kind).to_owned())
        .collect();
    assert_eq!(named, published);
    Ok(())
}

/// Les valeurs de `op` que l'outil `name` publie, relues du schéma servi.
fn published_ops(
    tools: &[Value],
    name: &str,
) -> Result<BTreeSet<String>, Box<dyn std::error::Error>> {
    let tool = tools
        .iter()
        .find(|tool| tool["name"] == json!(name))
        .ok_or_else(|| format!("{name} n'est pas publié"))?;
    Ok(tool["inputSchema"]["oneOf"]
        .as_array()
        .ok_or_else(|| format!("formes de op absentes : {tool}"))?
        .iter()
        .filter_map(|form| form["properties"]["op"]["const"].as_str())
        .map(str::to_owned)
        .collect())
}
