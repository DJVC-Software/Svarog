//! Les sous-titres d'une langue (SV-354, `client/caption.rs`) : leur
//! lecture, et la correction d'une réplique, gardée, écrite, puis relue ; en
//! attache enfant entre `project_open` et `project_close`, sur le serveur
//! partagé sans rien ouvrir ni fermer.
//!
//! Le bouchon rend, sous `fr`, deux répliques en fins de ligne Windows,
//! incrustées dans un style ; puis, une fois `subtitles_set` reçu, la
//! première corrigée en « Salut. ». Chaque attendu est écrit à la main.

use serde_json::{Value, json};

use super::bench::{Bench, TestResult, like_main, outcome};
use super::stub::{Answers, Reply};
use super::writing::after;
use crate::domain::{
    Call, Delivery, Edit, Op, Refusal, Rewrite, Said, SubtitleMode, SubtitleStyle, SubtitleTrack,
    Subtitles,
};

/// Les sous-titres français que l'agent a attachés.
pub(crate) const SRT: &str = concat!(
    "1\r\n00:00:01,000 --> 00:00:02,000\r\nBonjour.\r\n\r\n",
    "2\r\n00:00:03,000 --> 00:00:04,000\r\nAu revoir.\r\n"
);

/// Les mêmes, la première réplique corrigée.
pub(crate) const CORRECTED: &str = concat!(
    "1\r\n00:00:01,000 --> 00:00:02,000\r\nSalut.\r\n\r\n",
    "2\r\n00:00:03,000 --> 00:00:04,000\r\nAu revoir.\r\n"
);

/// Le style de l'incrustation, tel que le fil l'écrit, son modèle
/// compris (SV-423) : une correction le renvoie tel quel.
fn style() -> Value {
    json!({ "font": "Noto Sans", "size": 48, "margin": 40, "preset": "tiktok" })
}

/// La piste que le bouchon rend : incrustée, dans [`style`].
fn burnt() -> SubtitleTrack {
    SubtitleTrack {
        mode: SubtitleMode::BurnIn,
        style: Some(SubtitleStyle {
            positions: Vec::new(),
            font: "Noto Sans".to_owned(),
            size: 48,
            margin: 40,
            preset: Some("tiktok".to_owned()),
            karaoke: None,
        }),
    }
}

/// Les sous-titres de `srt`, tels que le modèle doit les recevoir.
pub(crate) fn subtitles(srt: &str) -> Result<Subtitles, Box<dyn std::error::Error>> {
    Ok(Subtitles::read("fr".to_owned(), burnt(), srt.to_owned())?)
}

/// La réponse de `subtitles_get` qui rend `srt`.
pub(crate) fn got(srt: &str) -> Reply {
    let read = json!({ "language": "fr", "mode": "burn_in", "style": style(), "srt": srt });
    outcome(&read, false)
}

/// `subtitles_get` rend [`SRT`], puis [`CORRECTED`] une fois
/// `subtitles_set` reçu, qui aboutit.
pub(crate) fn subtitled(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    match params["name"].as_str() {
        Some("subtitles_get") if after(seen, "subtitles_set") => got(CORRECTED),
        Some("subtitles_get") => got(SRT),
        Some("subtitles_set") => {
            let attached = json!({
                "language": "fr", "mode": "burn_in", "style": style(), "languages": ["fr"],
            });
            outcome(&attached, false)
        }
        _ => like_main(method, params),
    }
}

/// « Salut. » à la place de « Bonjour. », la correction que l'épreuve
/// propose, écrite à la main : [`SRT`] lu, [`CORRECTED`] à écrire.
fn salut() -> Edit {
    let rewrite = Rewrite {
        language: "fr".to_owned(),
        track: burnt(),
        seen_track: Box::new(burnt()),
        srt: CORRECTED.to_owned(),
        seen: SRT.to_owned(),
    };
    Edit {
        op: Op::Subtitles(rewrite),
        guard: Vec::new(),
    }
}

/// En attache enfant, une langue se lit entre `project_open` et
/// `project_close`, telle que le propriétaire l'a tapée ; le modèle reçoit
/// les sous-titres que le serveur rend, sous sa langue à lui.
///
/// La mutation qu'elle tue, dans `client/caption.rs` : la lecture sans
/// ouvrir le projet, que `subtitles_get` refuserait par `no_project`.
#[test]
fn a_language_is_read_between_open_and_close_in_child_attach() -> TestResult {
    let mut bench = Bench::seeing(subtitled)?;
    let read = bench.ask(Call::Caption("FR".to_owned()))?;
    let expected = Delivery::Captioned {
        said: None,
        subtitles: subtitles(SRT)?,
    };
    assert_eq!(read, expected);
    let asked = ["project_open", "subtitles_get", "project_close"];
    assert_eq!(bench.asked(), asked);
    assert_eq!(
        bench.arguments("subtitles_get"),
        [json!({ "language": "FR" })]
    );
    Ok(())
}

/// En attache enfant, une correction se garde, s'écrit puis se relit d'un
/// seul tenant, sans sauvegarde : `subtitles_set` porte tout le texte en
/// clair, sous la langue, le mode et le style lus.
///
/// La mutation qu'elle tue, dans `client/write/request.rs` : le style d'une
/// incrustation jamais écrit, que le serveur refuserait en
/// `missing_style`.
#[test]
fn a_correction_guards_writes_and_rereads_between_open_and_close() -> TestResult {
    let mut bench = Bench::seeing(subtitled)?;
    let wrote = bench.ask(Call::Write(salut()))?;
    let expected = Delivery::Captioned {
        said: None,
        subtitles: subtitles(CORRECTED)?,
    };
    assert_eq!(wrote, expected);
    let asked = [
        "project_open",
        "subtitles_get",
        "subtitles_set",
        "subtitles_get",
        "project_close",
    ];
    assert_eq!(bench.asked(), asked);
    let set = json!({ "language": "fr", "mode": "burn_in", "style": style(), "srt": CORRECTED });
    assert_eq!(bench.arguments("subtitles_set"), [set]);
    Ok(())
}

/// Sur le serveur partagé, rien ne s'ouvre ni ne se ferme : la lecture est
/// un seul `subtitles_get`.
///
/// La mutation qu'elle tue, dans `client/caption.rs` : la lecture partagée
/// refermée comme en attache enfant, qui fermerait le projet de l'agent.
#[test]
fn a_language_is_read_alone_on_the_shared_server() -> TestResult {
    let mut bench = Bench::shared(Answers::Seeing(subtitled), None)?;
    let read = bench.ask(Call::Caption("fr".to_owned()))?;
    let expected = Delivery::Captioned {
        said: None,
        subtitles: subtitles(SRT)?,
    };
    assert_eq!(read, expected);
    assert_eq!(bench.asked(), ["subtitles_get"]);
    Ok(())
}

/// L'agent a changé le texte depuis la lecture de la fenêtre : la garde le
/// voit, rien n'est écrit, la fenêtre dit « projet modifié » au-dessus de
/// ce que l'agent a écrit.
///
/// La mutation qu'elle tue, dans `client/caption.rs` : la garde jamais
/// jugée, et la correction de l'agent effacée.
#[test]
fn a_correction_on_a_text_changed_since_writes_nothing() -> TestResult {
    fn changed(method: &str, params: &Value, _: &[(String, Value)]) -> Reply {
        match params["name"].as_str() {
            Some("subtitles_get") => got(CORRECTED),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::shared(Answers::Seeing(changed), None)?;
    let wrote = bench.ask(Call::Write(salut()))?;
    let expected = Delivery::Captioned {
        said: Some(Said::Stale),
        subtitles: subtitles(CORRECTED)?,
    };
    assert_eq!(wrote, expected);
    assert_eq!(bench.asked(), ["subtitles_get", "subtitles_get"]);
    Ok(())
}

/// Un `subtitles_set` refusé se dit tel que le serveur l'écrit, au-dessus
/// des sous-titres relus, qu'il n'a pas changés.
///
/// La mutation qu'elle tue, dans `client/caption.rs` : le refus de
/// l'écriture tu, la correction montrée comme aboutie.
#[test]
fn a_refused_correction_is_said_over_the_unchanged_subtitles() -> TestResult {
    fn refused(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        match params["name"].as_str() {
            Some("subtitles_set") => outcome(&invalid(), true),
            Some("subtitles_get") => got(SRT),
            _ => subtitled(method, params, seen),
        }
    }
    let mut bench = Bench::shared(Answers::Seeing(refused), None)?;
    let wrote = bench.ask(Call::Write(salut()))?;
    let refusal = Refusal {
        code: "invalid_subtitles".to_owned(),
        message: "sous-titres : la fin ne suit pas le début".to_owned(),
    };
    let expected = Delivery::Captioned {
        said: Some(Said::Refused(refusal)),
        subtitles: subtitles(SRT)?,
    };
    assert_eq!(wrote, expected);
    let asked = ["subtitles_get", "subtitles_set", "subtitles_get"];
    assert_eq!(bench.asked(), asked);
    Ok(())
}

/// Le refus d'un texte dont une fin précède son début, tel que le serveur
/// l'écrit.
fn invalid() -> Value {
    json!({
        "code": "invalid_subtitles",
        "details": { "line": 6 },
        "message": "sous-titres : la fin ne suit pas le début",
    })
}
