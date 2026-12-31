use std::error::Error as StdError;

use crate::fixtures;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le serveur MCP rend le message du domaine tel quel (ADR 0007), et un
/// message de refus s'y écrit sans point final. La règle vaut pour chaque
/// variante, quand les tests qui suivent ne fixent qu'une famille à la
/// fois.
#[test]
fn every_variant_has_a_message_without_a_final_period() -> TestResult {
    for error in fixtures::errors()? {
        let message = error.to_string();
        assert!(!message.is_empty(), "{error:?} : message vide");
        assert!(!message.ends_with('.'), "« {message} » : point final");
    }
    Ok(())
}

#[test]
fn job_messages_name_the_range_and_the_duration() -> TestResult {
    let range = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(4, 1)?)?;
    assert_eq!(
        Error::RangeOutsideTimeline {
            range,
            duration: Timecode::new(5, 1)?,
        }
        .to_string(),
        "intervalle [2/1, 6/1) hors de la timeline de 5/1 s"
    );
    assert_eq!(Error::EmptyOutputPath.to_string(), "chemin de sortie vide");
    Ok(())
}

#[test]
fn the_encoding_message_names_the_bound() {
    assert_eq!(
        Error::CrfOutOfRange { value: 60 }.to_string(),
        "CRF 60 : attendu au plus 51"
    );
}

#[test]
fn the_container_message_names_the_pair() {
    assert_eq!(
        Error::IncompatibleContainer {
            codec: VideoCodec::ProResProxy,
            container: Container::Mp4,
        }
        .to_string(),
        "codec ProResProxy en conteneur Mp4 : ffmpeg ne l'écrit pas"
    );
}

#[test]
fn the_graph_messages_name_the_rule_and_the_output() {
    assert_eq!(Error::EmptyGraph.to_string(), "graphe de filtres vide");
    assert_eq!(
        Error::UnproducedOutput {
            output: GraphOutput::Audio,
        }
        .to_string(),
        "sortie audio du graphe écrite par aucun nœud"
    );
}

/// Ce qu'un fondu sans poignée refuse : combien de source manque, **et
/// de quel côté**. Sans le côté, les deux directions sortaient la même
/// chaîne, et le monteur ne savait pas quel point déplacer — avancer le
/// point d'entrée de l'entrant et reculer le point de sortie du sortant
/// sont deux gestes différents.
#[test]
fn the_missing_handle_message_names_the_side_of_the_cut() -> TestResult {
    let refusal = |side| {
        Ok::<String, svarog_timeline::Error>(
            Error::TransitionWithoutHandle {
                at: Timecode::new(2, 1)?,
                side,
                missing: Timecode::new(1, 4)?,
            }
            .to_string(),
        )
    };
    assert_eq!(
        refusal(Handle::Tail)?,
        "transition en 2/1 s : 1/4 s de source manquante en queue du sortant"
    );
    assert_eq!(
        refusal(Handle::Head)?,
        "transition en 2/1 s : 1/4 s de source manquante en tête de l'entrant"
    );
    assert_ne!(refusal(Handle::Tail)?, refusal(Handle::Head)?);
    Ok(())
}

/// Ce qu'un fondu refuse d'autre — une emprise hors de la timeline, une
/// durée sous la trame — et ce qu'une vitesse refuse : des refus qui
/// nomment une valeur du montage, non un manque du compilateur.
///
/// `TransitionOutsideTimeline` ne parle **pas** d'intervalle : c'est tout
/// son intérêt face à `Unsupported::TransitionAcrossWindow`, qui, lui,
/// nomme une fenêtre — et ne se prononce donc que s'il y en a une.
#[test]
fn the_fade_and_speed_messages_name_the_cut_and_the_bound() -> TestResult {
    assert_eq!(
        Error::TransitionOutsideTimeline {
            at: Timecode::new(2, 1)?,
        }
        .to_string(),
        "transition en 2/1 s : son emprise sort de la timeline"
    );
    assert_eq!(
        Error::TransitionShorterThanAFrame {
            at: Timecode::new(2, 1)?,
            frame: Timecode::new(1, 25)?,
        }
        .to_string(),
        "transition en 2/1 s : durée sous la trame de 1/25 s"
    );
    assert_eq!(
        Error::SpeedOutOfRange {
            speed: Ratio::new(9, 2)?,
        }
        .to_string(),
        "vitesse 9/2 : attendue entre 1/4 et 4"
    );
    Ok(())
}

#[test]
fn the_compilation_messages_name_what_is_missing_the_media_and_the_calculation() -> TestResult {
    assert_eq!(
        Error::Unsupported {
            what: Unsupported::TransitionAcrossWindow,
        }
        .to_string(),
        "le compilateur ne prend pas encore en charge une transition coupée \
         par la borne de l'intervalle"
    );
    assert_eq!(
        Error::EmptyTimeline.to_string(),
        "timeline vide : rien à rendre"
    );
    assert_eq!(
        Error::NoVideoTrack.to_string(),
        "aucune piste vidéo dans la timeline"
    );
    let mut ids = svarog_timeline::IdGen::new();
    let id: MediaId = ids.fresh()?;
    assert_eq!(
        Error::UnknownMedia { id }.to_string(),
        "média MediaId(0) inconnu de l'index"
    );
    let widest = Timecode::new(i64::MAX, 1)?;
    assert_eq!(
        Error::TimeOverflow {
            operation: Operation::Add(widest, Timecode::new(1, 1)?),
        }
        .to_string(),
        format!(
            "compilation : {}/1 + 1/1 : résultat hors de l'étendue de Timecode",
            i64::MAX
        )
    );
    Ok(())
}

#[test]
fn the_subtitle_messages_name_the_line_and_what_the_script_could_not_take() {
    assert_eq!(
        Error::Srt {
            line: 12,
            defect: SrtDefect::Text,
        }
        .to_string(),
        "sous-titres : ligne 12 : texte attendu"
    );
    assert_eq!(
        Error::SubtitleFontName.to_string(),
        "style de sous-titre : virgule ou saut de ligne dans le nom de police"
    );
    assert_eq!(
        Error::SubtitlePathNotUtf8.to_string(),
        "chemin du script de sous-titres : pas de l'UTF-8"
    );
}

#[test]
fn the_cancellation_message_names_the_outcome() {
    assert_eq!(Error::Cancelled.to_string(), "rendu annulé");
}

#[test]
fn the_adapter_messages_name_the_file_the_system_answer_and_the_exit() {
    assert_eq!(
        Error::File {
            file: RenderFile::FilterScript,
            kind: std::io::ErrorKind::PermissionDenied,
        }
        .to_string(),
        "script de filtres : permission denied"
    );
    assert_eq!(
        Error::File {
            file: RenderFile::SubtitleSource,
            kind: std::io::ErrorKind::NotFound,
        }
        .to_string(),
        "fichier de sous-titres de la demande : entity not found"
    );
    assert_eq!(
        Error::Spawn {
            kind: std::io::ErrorKind::NotFound,
        }
        .to_string(),
        "lancer ffmpeg : entity not found"
    );
    assert_eq!(
        Error::Follow {
            kind: std::io::ErrorKind::BrokenPipe,
        }
        .to_string(),
        "suivre ffmpeg : broken pipe"
    );
}

#[test]
fn the_queue_message_names_the_system_answer() {
    assert_eq!(
        Error::Worker {
            kind: std::io::ErrorKind::OutOfMemory,
        }
        .to_string(),
        "fil de rendu : out of memory"
    );
}

/// La file mémorise l'issue d'un rendu et la rend à chaque `status` ;
/// l'attente d'une `RenderHandle`, elle, ne se fait qu'une fois.
#[test]
fn a_remembered_failure_is_read_again_by_cloning_it() -> TestResult {
    let kept = Error::Ffmpeg {
        status: fixtures::failed_exit(),
    };
    assert_eq!(kept.clone().to_string(), kept.to_string());
    let range = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(4, 1)?)?;
    let refused = Error::RangeOutsideTimeline {
        range,
        duration: Timecode::new(5, 1)?,
    };
    assert_eq!(refused.clone().to_string(), refused.to_string());
    Ok(())
}

#[test]
fn every_render_file_is_named_in_french() {
    let named: Vec<String> = [
        RenderFile::WorkDir,
        RenderFile::FilterScript,
        RenderFile::SubtitleSource,
        RenderFile::SubtitleScript,
        RenderFile::Sidecar,
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    assert_eq!(
        named,
        [
            "dossier provisoire du rendu",
            "script de filtres",
            "fichier de sous-titres de la demande",
            "script de sous-titres à incruster",
            "sous-titres à livrer à côté de la sortie",
        ]
    );
}
