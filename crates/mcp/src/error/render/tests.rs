//! Chaque variante de [`Error`] passée par la table (`fixtures::errors`) :
//! un code non vide en `snake_case`, unique sur tout le serveur, le
//! message tel quel ; et ce que `details` a le droit de porter.
//!
//! Le `rank` que SV-260 tenait ici en attendant la table reste : ce que le
//! compilateur garde, c'est que `code` et `details` traitent chaque
//! variante ; ce qu'il ne garde pas, c'est que `fixtures::errors` en porte
//! une. Sans le rang, une variante nouvelle traverserait la suite entière
//! sans y entrer.

use std::collections::BTreeSet;
use std::error::Error as StdError;

use serde_json::{Map, Value, json};
use svarog_media::fixtures as media_fixtures;
use svarog_project::fixtures as project_fixtures;
use svarog_render::fixtures;
use svarog_timeline::fixtures as timeline_fixtures;

use super::*;
use crate::testing::is_snake_case;

type TestResult = Result<(), Box<dyn StdError>>;

/// Combien de variantes la table porte. Le littéral est le garde-fou : le
/// dériver de ce que le code sous test lit ne garderait rien.
const VARIANTS: usize = 31;

/// Le rang d'une variante dans la table, par un `match` sans joker.
fn rank(error: &Error) -> usize {
    match error {
        Error::RangeOutsideTimeline { .. } => 0,
        Error::RangeOffFrame { .. } => 1,
        Error::EmptyOutputPath => 2,
        Error::PresentedMediaIndex => 3,
        Error::CrfOutOfRange { .. } => 4,
        Error::IncompatibleContainer { .. } => 5,
        Error::PercentOutOfRange { .. } => 6,
        Error::EmptyGraph => 7,
        Error::UnproducedOutput { .. } => 8,
        Error::Unsupported { .. } => 9,
        Error::EmptyTimeline => 10,
        Error::NoVideoTrack => 11,
        Error::UnknownMedia { .. } => 12,
        Error::FontNotFound { .. } => 13,
        Error::SpeedOutOfRange { .. } => 14,
        Error::TransitionWithoutHandle { .. } => 15,
        Error::TransitionOutsideTimeline { .. } => 16,
        Error::TransitionShorterThanAFrame { .. } => 17,
        Error::TimeOverflow { .. } => 18,
        Error::Srt { .. } => 19,
        Error::SubtitleFontName => 20,
        Error::SubtitlePathNotUtf8 => 21,
        Error::FrameTooNarrow { .. } => 22,
        Error::File { .. } => 23,
        Error::Spawn { .. } => 24,
        Error::FrameSize { .. } => 25,
        Error::Follow { .. } => 26,
        Error::Ffmpeg { .. } => 27,
        Error::Worker { .. } => 28,
        Error::Cancelled => 29,
        Error::FrameMismatch { .. } => 30,
    }
}

/// Les codes des trois tables écrites avant celle-ci.
fn written_first() -> Result<BTreeSet<String>, Box<dyn StdError>> {
    let mut codes = BTreeSet::new();
    for error in timeline_fixtures::errors()? {
        codes.insert(ToolError::from(error).code.to_owned());
    }
    for error in project_fixtures::errors()? {
        codes.insert(ToolError::from(error).code.to_owned());
    }
    for error in media_fixtures::errors()? {
        codes.insert(ToolError::from(error).code.to_owned());
    }
    Ok(codes)
}

/// La table se prouve exhaustive sur les exemplaires, et pas seulement sur
/// les `match` de `code` et de `details` : `fixtures::errors` porte chaque
/// variante, une fois, et rien d'autre.
#[test]
fn the_samples_carry_every_variant_exactly_once() -> TestResult {
    let ranks: Vec<usize> = fixtures::errors()?.iter().map(rank).collect();
    let distinct: BTreeSet<usize> = ranks.iter().copied().collect();
    assert_eq!(ranks.len(), VARIANTS, "{ranks:?}");
    let expected: BTreeSet<usize> = (0..VARIANTS).collect();
    assert_eq!(
        distinct, expected,
        "une variante en double ou absente : {ranks:?}"
    );
    Ok(())
}

/// Un exemplaire par variante, donc un code par exemplaire : deux
/// exemplaires sous le même code seraient deux refus que l'agent ne
/// distinguerait pas.
#[test]
fn every_variant_has_its_own_snake_case_code_and_keeps_its_message() -> TestResult {
    let mut codes = BTreeSet::new();
    for error in fixtures::errors()? {
        let name = fixtures::variant_name(&error);
        let message = error.to_string();
        let refusal = ToolError::from(error);
        assert!(is_snake_case(refusal.code), "« {name} » : {}", refusal.code);
        assert_eq!(refusal.message, message, "« {name} »");
        assert!(codes.insert(refusal.code), "« {name} » : code déjà pris");
    }
    Ok(())
}

/// Un code est unique sur tout le serveur, tous domaines confondus
/// (ADR 0007) : `timeline`, `project` et `media` ont écrit leurs tables
/// avant celle-ci, qui ne leur reprend aucun mot.
#[test]
fn no_code_is_shared_with_the_tables_written_first() -> TestResult {
    let taken = written_first()?;
    // Une boucle sur une liste vide n'affirme rien : les deux côtés sont
    // peuplés avant d'être comparés.
    assert!(!taken.is_empty());
    for error in fixtures::errors()? {
        let code = ToolError::from(error).code;
        assert!(
            !taken.contains(code),
            "code « {code} » déjà pris par une table écrite avant"
        );
    }
    Ok(())
}

/// Les deux variantes dont une table écrite avant porte déjà le nom
/// s'écrivent avec leur domaine devant, et elles seules : un code qualifié
/// sans nécessité coûterait sept caractères à chaque refus, et la règle ne
/// se lirait plus.
#[test]
fn only_the_variants_named_by_an_earlier_table_carry_their_domain() -> TestResult {
    let taken = written_first()?;
    for error in fixtures::errors()? {
        let code = ToolError::from(error).code;
        match code.strip_prefix("render_") {
            Some(bare) => assert!(
                taken.contains(bare),
                "« {code} » qualifié sans homonyme écrit avant"
            ),
            None => assert!(
                !taken.contains(&format!("render_{code}")),
                "« {code} » qualifié et nu à la fois"
            ),
        }
    }
    Ok(())
}

/// Ce que `details` porte est ce que l'ADR 0007 y admet : un nombre,
/// `null`, un identifiant en chiffres, une valeur `snake_case` des quatre
/// énumérations auxiliaires, ou une vitesse en `"num/den"`. Aucun chemin,
/// aucun message, aucune forme de `Debug`.
#[test]
fn details_carry_only_admitted_shapes() -> TestResult {
    for error in fixtures::errors()? {
        let name = fixtures::variant_name(&error);
        let Some(details) = ToolError::from(error).details else {
            continue;
        };
        let fields = details
            .as_object()
            .ok_or_else(|| format!("« {name} » : détails hors objet : {details}"))?;
        for (field, value) in fields {
            assert!(admitted(value), "« {name} » : {field} = {value}");
        }
    }
    Ok(())
}

/// Un champ de `details` dans une des formes admises ici. Un identifiant
/// en chiffres passe par `is_snake_case`, qui admet les chiffres ; la
/// chaîne vide, elle, n'est l'écriture de rien.
fn admitted(value: &Value) -> bool {
    match value {
        Value::Null | Value::Number(_) => true,
        Value::String(text) => is_snake_case(text) || is_rational(text),
        Value::Bool(_) | Value::Array(_) | Value::Object(_) => false,
    }
}

/// `"num/den"` : deux entiers, un seul `/`, un dénominateur non nul, et
/// rien d'autre — ni décimal, ni espace, ni fraction vide.
fn is_rational(text: &str) -> bool {
    let Some((num, den)) = text.split_once('/') else {
        return false;
    };
    let signed = num.strip_prefix('-').unwrap_or(num);
    let digits = |field: &str| !field.is_empty() && field.bytes().all(|byte| byte.is_ascii_digit());
    digits(signed) && digits(den) && den.parse::<u64>().is_ok_and(|den| den > 0)
}

/// Le garde-fou lui-même, sur ce qu'il laisserait passer sans ses deux
/// prédicats : une chaîne vide, un chemin, un message, une forme de
/// `Debug`, un dénominateur nul. Un audit qui n'attrape rien n'audite
/// rien.
#[test]
fn the_guard_refuses_a_path_a_message_and_a_malformed_rational() {
    assert!(admitted(&json!(12)));
    assert!(admitted(&json!(null)));
    assert!(admitted(&json!("3")));
    assert!(admitted(&json!("subtitle_source")));
    assert!(admitted(&json!("9/2")));
    assert!(admitted(&json!("-1/25")));
    assert!(!admitted(&json!("")));
    assert!(!admitted(&json!("rendus/final.mp4")));
    assert!(!admitted(&json!("chemin de sortie vide")));
    assert!(!admitted(&json!("ProResProxy")));
    assert!(!admitted(&json!("9/0")));
    assert!(!admitted(&json!("2.5")));
    assert!(!admitted(&json!("1/2/3")));
    assert!(!admitted(&json!(true)));
    assert!(!admitted(&json!(["3"])));
}

/// Les quinze valeurs des quatre énumérations auxiliaires, écrites en
/// clair : un `match` sans joker tient qu'une valeur nouvelle soit nommée,
/// pas qu'elle garde le nom que l'agent lit. C'est le trou que SV-260
/// signalait, et cette liste le ferme.
#[test]
fn the_fifteen_auxiliary_values_keep_the_names_the_agent_reads() {
    use svarog_render::{GraphOutput, RenderFile, SrtDefect, Unsupported};

    assert_eq!(values::output(GraphOutput::Video), "video");
    assert_eq!(values::output(GraphOutput::Audio), "audio");
    assert_eq!(values::file(RenderFile::WorkDir), "work_dir");
    assert_eq!(values::file(RenderFile::FilterScript), "filter_script");
    assert_eq!(values::file(RenderFile::SubtitleSource), "subtitle_source");
    assert_eq!(values::file(RenderFile::SubtitleScript), "subtitle_script");
    assert_eq!(values::file(RenderFile::Sidecar), "sidecar");
    assert_eq!(
        values::unsupported(Unsupported::TransitionAcrossWindow),
        "transition_across_window"
    );
    assert_eq!(values::unsupported(Unsupported::Subtitles), "subtitles");
    assert_eq!(values::defect(SrtDefect::Number), "number");
    assert_eq!(values::defect(SrtDefect::Timing), "timing");
    assert_eq!(values::defect(SrtDefect::Range), "range");
    assert_eq!(values::defect(SrtDefect::Text), "text");
}

/// Un ffmpeg en échec nomme son code de sortie, et rien de la forme de
/// plateforme d'un `ExitStatus`.
#[test]
fn a_failed_ffmpeg_publishes_its_exit_code_alone() -> TestResult {
    let failed = fixtures::errors()?
        .into_iter()
        .find(|error| matches!(error, Error::Ffmpeg { .. }))
        .ok_or("aucun exemplaire d'échec ffmpeg")?;
    let refusal = ToolError::from(failed);
    assert_eq!(refusal.code, "ffmpeg");
    let details = refusal.details.ok_or("détails absents")?;
    let fields: &Map<String, Value> = details.as_object().ok_or("détails hors objet")?;
    assert_eq!(
        fields.keys().collect::<Vec<_>>(),
        ["exit_code"],
        "{details}"
    );
    Ok(())
}
