//! Ce que `project_open` rend d'un fichier que sa timeline viole, de ses
//! médias absents et de la sauvegarde automatique qu'un arrêt brutal a
//! laissée — et ce qu'une réponse ne dépasse jamais.

use std::collections::BTreeSet;
use std::fs::File;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use svarog_project::{MissingMedia, OpenReport};
use svarog_timeline::{ClipId, FrameRate, IdGen, MediaId, Timecode, Violation, ViolationKind};

use crate::tools::project::report::open_report;

use super::*;

/// Une date d'il y a longtemps — 2023-11-14T22:13:20Z —, posée sur le
/// fichier pour que la sauvegarde automatique lui soit postérieure sans
/// dépendre de la finesse de l'horloge du système de fichiers.
const AGED: u64 = 1_700_000_000;

/// Une piste de deux clips qui partagent l'intervalle `[2, 4)`, telle qu'un
/// fichier écrit hors des opérations la porte. Le chargement la lit sans
/// ses règles et rapporte ce qu'elle viole, au lieu de refuser.
fn overlapping_track() -> Value {
    json!({
        "id": 0,
        "kind": "Video",
        "name": "V1",
        "muted": false,
        "locked": false,
        "clips": [
            {
                "id": 1, "media": 2, "position": "0/1", "speed": "1/1", "enabled": true,
                "source": { "start": "0/1", "duration": "4/1" },
            },
            {
                "id": 3, "media": 4, "position": "2/1", "speed": "1/1", "enabled": true,
                "source": { "start": "0/1", "duration": "4/1" },
            },
        ],
        "transitions": {},
        "layers": [],
    })
}

/// Un rapport d'ouverture sans rien à signaler, que chaque test remplit de
/// ce qu'il mesure.
fn empty_report() -> OpenReport {
    OpenReport {
        violations: Vec::new(),
        autosave_available: false,
        missing: Vec::new(),
    }
}

/// Un fichier que la timeline viole s'ouvre et se dit : c'est un état qui
/// existe, et c'est l'agent qui décide d'en faire quelque chose.
#[tokio::test]
async fn opening_a_file_reports_the_rules_its_timeline_breaks() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = session(&workspace)?;
    success(
        &session
            .call("project_new", new_params(&path, "Abîmé"))
            .await?,
    )?;
    success(&session.call("project_save", json!({})).await?)?;
    success(&session.call("project_close", json!({})).await?)?;

    let mut file = written(&path)?;
    file["timeline"]["tracks"] = json!([overlapping_track()]);
    file["timeline"]["ids"] = json!({ "next": 5 });
    fs::write(&path, serde_json::to_string(&file)?)?;

    let opened = session
        .call("project_open", json!({ "path": path.to_string_lossy() }))
        .await?;
    let report = success(&opened)?;
    assert_eq!(report["violations_total"], json!(1), "{report}");
    let first = &report["violations"][0];
    assert_eq!(first["kind"], json!("overlap"), "{report}");
    assert_eq!(first["track_id"], json!("0"), "{report}");
    assert_eq!(first["clip_ids"], json!(["1", "3"]), "{report}");
    assert_eq!(
        first["message"],
        json!("piste TrackId(0) : les clips ClipId(1) et ClipId(3) se chevauchent")
    );
    success(&session.call("project_close", json!({})).await?)?;
    session.end().await?;
    Ok(())
}

/// Une sauvegarde automatique plus récente que le fichier est ce qu'un
/// arrêt brutal a laissé : l'ouverture la signale, et le projet ouvert
/// reste celui du fichier.
#[tokio::test]
async fn an_autosave_newer_than_the_file_is_reported() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = session(&workspace)?;
    success(
        &session
            .call("project_new", new_params(&path, "Repris"))
            .await?,
    )?;
    success(&session.call("project_save", json!({})).await?)?;
    success(&session.call("project_close", json!({})).await?)?;

    fs::copy(&path, workspace.path().join("projet.autosave.svarog"))?;
    File::options()
        .write(true)
        .open(&path)?
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(AGED))?;

    let opened = session
        .call("project_open", json!({ "path": path.to_string_lossy() }))
        .await?;
    assert_eq!(success(&opened)?["autosave_available"], json!(true));
    success(&session.call("project_close", json!({})).await?)?;
    session.end().await?;
    Ok(())
}

/// Le plafond d'une réponse d'outil, en octets (ADR 0007).
const BUDGET: usize = 64 * 1024;

/// Un identifiant à cinq chiffres, celui qu'une timeline de dix mille clips
/// porte : la forme décimale la plus longue qu'un projet réel montre, et
/// donc la plus chère à rendre. Les identifiants se désérialisent depuis
/// l'entier qu'ils enveloppent (`#[serde(transparent)]`), ce qui les tire
/// ici sans faire tourner le générateur cent mille fois.
fn crowded<T: serde::de::DeserializeOwned>(raw: u64) -> Result<T, serde_json::Error> {
    serde_json::from_value(json!(raw))
}

/// Un nom de fichier de 255 octets : le plus long que les systèmes de
/// fichiers usuels acceptent, donc le pire que `file_name` puisse rendre.
fn longest_file_name() -> String {
    format!("{}.mp4", "p".repeat(251))
}

/// Le rang d'une règle dans [`worst_of_each_kind`] : un `match` sans joker,
/// pour qu'une règle nouvelle ne compile pas sans son gabarit, et que la
/// borne des 64 Kio ne se prouve jamais sur un échantillon de règles.
fn rank(kind: &ViolationKind) -> usize {
    match kind {
        ViolationKind::Overlap => 0,
        ViolationKind::LayerOverlap { .. } => 1,
        ViolationKind::ClipOutOfMedia { .. } => 2,
        ViolationKind::TransitionTooLong { .. } => 3,
        ViolationKind::TransitionWithoutCut { .. } => 4,
        ViolationKind::BrokenLink { .. } => 5,
        ViolationKind::IdAboveGenerator { .. } => 6,
        ViolationKind::DuplicateLayerId { .. } => 7,
        ViolationKind::OffFrame { .. } => 8,
    }
}

/// La phrase la plus longue que chaque règle sait écrire : ses identifiants
/// à cinq chiffres, et ses instants à l'extrême de [`Timecode`] — un
/// numérateur `i64::MAX` sur la base de temps d'un projet neuf, que la
/// réduction ne raccourcit pas.
fn worst_of_each_kind() -> Result<Vec<ViolationKind>, Box<dyn StdError>> {
    let at = Timecode::new(i64::MAX, 48_000)?;
    Ok(vec![
        ViolationKind::Overlap,
        ViolationKind::LayerOverlap {
            a: crowded(99_998)?,
            b: crowded(99_999)?,
        },
        ViolationKind::ClipOutOfMedia {
            media: crowded(99_999)?,
        },
        ViolationKind::TransitionTooLong { at, max: at },
        ViolationKind::TransitionWithoutCut { at },
        ViolationKind::BrokenLink {
            group: crowded(99_999)?,
        },
        ViolationKind::IdAboveGenerator {
            id: crowded::<ClipId>(99_999)?.into(),
        },
        ViolationKind::DuplicateLayerId {
            id: crowded(99_999)?,
        },
        ViolationKind::OffFrame {
            at,
            frame: at,
            // La cadence la plus longue à écrire de celles du domaine.
            rate: FrameRate::FPS_29_97,
            layer: Some(crowded(99_999)?),
        },
    ])
}

/// Dix mille constats de cette règle et dix mille médias absents, tous au
/// pire gabarit : une piste et deux clips à cinq chiffres — deux étant le
/// plus que le domaine mette dans un constat (`timeline/validate.rs`) — et
/// un nom de fichier de 255 octets.
fn worst_report(kind: &ViolationKind) -> Result<OpenReport, Box<dyn StdError>> {
    let violation = Violation {
        track: Some(crowded(99_997)?),
        clips: vec![crowded::<ClipId>(99_998)?, crowded::<ClipId>(99_999)?],
        kind: kind.clone(),
    };
    let absent = MissingMedia {
        id: crowded(99_999)?,
        last_path: PathBuf::from(longest_file_name()),
        candidates: Vec::new(),
    };
    Ok(OpenReport {
        violations: vec![violation; 10_000],
        missing: vec![absent; 10_000],
        ..empty_report()
    })
}

/// Aucune règle n'est absente du gabarit ni comptée deux fois : c'est ce
/// qui fait que la borne se mesure sur toutes, et pas sur un échantillon.
#[test]
fn every_rule_has_its_worst_case_template() -> TestResult {
    let kinds = worst_of_each_kind()?;
    let ranks: BTreeSet<usize> = kinds.iter().map(rank).collect();
    let expected: BTreeSet<usize> = (0..kinds.len()).collect();
    assert_eq!(kinds.len(), 9, "une règle sans gabarit");
    assert_eq!(ranks, expected, "un gabarit en double");
    Ok(())
}

/// Une réponse tient en 64 Kio (ADR 0007). Un fichier peut violer une règle
/// par clip : la liste est bornée, et ce qui n'y est pas est compté, jamais
/// passé sous silence.
///
/// La borne se mesure sur le pire gabarit de **chaque** règle, pas sur la
/// moins chère : la plus coûteuse, `TransitionTooLong`, pèse 49 302 octets,
/// soit un quart du plafond en réserve.
#[test]
fn a_report_of_ten_thousand_faults_stays_under_the_budget_whatever_the_rule() -> TestResult {
    for kind in worst_of_each_kind()? {
        let rendered = open_report(&worst_report(&kind)?);
        let bytes = serde_json::to_vec(&rendered)?.len();
        assert!(bytes <= BUDGET, "{kind:?} : {bytes} octets");
        assert_eq!(rendered["violations_total"], json!(10_000), "{kind:?}");
        assert_eq!(rendered["missing_total"], json!(10_000), "{kind:?}");
        let counted = |name: &str| rendered[name].as_array().map(Vec::len);
        assert_eq!(counted("violations"), Some(100), "{kind:?}");
        assert_eq!(counted("missing"), Some(100), "{kind:?}");
    }
    Ok(())
}

/// Les noms des champs d'un objet JSON, dans l'ordre où il les porte.
fn field_names(value: &Value) -> Vec<String> {
    value
        .as_object()
        .map(|fields| fields.keys().cloned().collect())
        .unwrap_or_default()
}

/// Tout champ qui désigne une entité par son identifiant se nomme
/// `<famille>_id` (ADR 0007) : c'est ce qui fait qu'un champ de rapport se
/// recopie tel quel dans le paramètre d'un outil d'écriture. Les noms sont
/// figés en entier, pas un par un : un champ ajouté sous un autre nom — le
/// raccourci `track`, que seuls les `details` d'un refus admettent — tombe
/// ici.
#[test]
fn every_field_that_names_an_entity_carries_the_family_and_id() -> TestResult {
    let rendered = open_report(&worst_report(&ViolationKind::Overlap)?);
    assert_eq!(
        field_names(&rendered),
        [
            "autosave_available",
            "missing",
            "missing_total",
            "violations",
            "violations_total"
        ],
        "{rendered}"
    );
    assert_eq!(
        field_names(&rendered["violations"][0]),
        ["clip_ids", "kind", "message", "track_id"]
    );
    assert_eq!(
        field_names(&rendered["missing"][0]),
        ["file_name", "media_id"]
    );
    Ok(())
}

/// Un média introuvable est nommé par son fichier, jamais par son chemin.
/// Les racines sont déclarées depuis SV-164, mais un média introuvable est
/// justement celui dont rien ne garantit qu'il tombe sous l'une d'elles :
/// rien ne dit encore à quoi un chemin rendu serait relatif
/// (docs/INGENIERIE.md § 7, ADR 0007).
#[test]
fn a_missing_medium_is_named_by_its_file_and_never_by_its_directory() -> TestResult {
    let mut ids = IdGen::new();
    let id: MediaId = ids.fresh()?;
    let report = OpenReport {
        missing: vec![MissingMedia {
            id,
            last_path: PathBuf::from("/srv/tournage/rushes/plan-01.mp4"),
            candidates: vec![PathBuf::from("/srv/tournage/projets")],
        }],
        ..empty_report()
    };
    let rendered = open_report(&report);
    assert_eq!(
        rendered["missing"][0],
        json!({ "media_id": "0", "file_name": "plan-01.mp4" })
    );
    let written = rendered.to_string();
    for part in ["srv", "tournage", "rushes", "projets"] {
        assert!(!written.contains(part), "« {part} » dans {written}");
    }
    Ok(())
}
