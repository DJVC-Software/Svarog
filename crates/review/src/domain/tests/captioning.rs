//! Les sous-titres dans le modèle (SV-354, `domain/subtitles.rs`) : une
//! langue validée est un appel du bureau, dont la réponse remplace les
//! sous-titres lus sans toucher la scène ; une réplique corrigée est une
//! écriture, qui ne relit pas la scène et laisse donc à relire ce que
//! l'agent a notifié.

use std::path::PathBuf;
use std::time::Duration;

use svarog_timeline::Timecode;

use super::writing::desk;
use super::*;

/// Deux répliques, d'une à deux secondes puis de trois à quatre.
const SRT: &str = concat!(
    "1\n00:00:01,000 --> 00:00:02,000\nBonjour.\n\n",
    "2\n00:00:03,000 --> 00:00:04,000\nAu revoir.\n"
);

/// Un quart de seconde entre deux relectures, une minute avant le repli.
const PACE: Pace = Pace {
    spacing: Duration::from_millis(250),
    fallback: Duration::from_secs(60),
};

/// Les sous-titres français de `srt`, livrés à côté du rendu.
fn subtitles(srt: &str) -> Result<Subtitles, Box<dyn StdError>> {
    let track = SubtitleTrack {
        mode: SubtitleMode::Sidecar,
        style: None,
    };
    Ok(Subtitles::read("fr".to_owned(), track, srt.to_owned())?)
}

/// Une langue validée part en un seul `subtitles_get`, tenu en vol comme
/// tout appel du bureau ; sa réponse remplace les sous-titres lus, et ni
/// la scène ni sa génération ne bougent.
///
/// La mutation qu'elle tue, dans `domain/desk.rs` : les sous-titres lus
/// jamais gardés.
#[test]
fn a_validated_language_is_one_call_whose_answer_holds_the_subtitles() -> TestResult {
    let mut review = attached()?;
    assert_eq!(review.caption("fr"), Some(Call::Caption("fr".to_owned())));
    assert!(desk(&review)?.busy());
    assert_eq!(review.caption("sr-Latn"), None);
    let read = subtitles(SRT)?;
    let answer = Delivery::Captioned {
        said: None,
        subtitles: read.clone(),
    };
    assert_eq!(review.deliver(answer)?, None);
    let desk = desk(&review)?;
    assert_eq!(desk.subtitles(), Some(&read));
    assert_eq!((desk.scene(), desk.generation), (&scene()?, 0));
    Ok(())
}

/// Une réplique corrigée part en écriture, tenue en vol jusqu'à ses
/// sous-titres relus ; une notification arrivée avant elle attend toujours
/// sa relecture, la correction ne relisant pas la scène.
///
/// La mutation qu'elle tue, dans `domain/follow.rs` : la correction tenue
/// pour une lecture du projet, qui éteint la notification.
#[test]
fn a_correction_is_a_write_that_leaves_a_notification_to_reread() -> TestResult {
    let mut review = attached()?;
    let read = subtitles(SRT)?;
    assert!(review.caption("fr").is_some());
    review.deliver(Delivery::Captioned {
        said: None,
        subtitles: read.clone(),
    })?;
    review.deliver(Delivery::Changed)?;
    let salut = SRT.replacen("Bonjour.", "Salut.", 1);
    let rewrite = Rewrite {
        language: "fr".to_owned(),
        track: read.track.clone(),
        seen_track: Box::new(read.track.clone()),
        srt: salut.clone(),
        seen: SRT.to_owned(),
    };
    let edit = Edit {
        op: Op::Subtitles(rewrite),
        guard: Vec::new(),
    };
    assert_eq!(review.propose(edit.clone()), Some(Call::Write(edit)));
    assert!(desk(&review)?.writing());
    let reread = subtitles(&salut)?;
    review.deliver(Delivery::Captioned {
        said: None,
        subtitles: reread.clone(),
    })?;
    assert_eq!(desk(&review)?.subtitles(), Some(&reread));
    let now = Duration::from_secs(1);
    assert_eq!(review.follow(now, PACE, false), Some(Call::Reread));
    Ok(())
}

/// L'image enregistrée porte les sous-titres que la fenêtre montre
/// (SV-455) : avant toute lecture, aucune langue ne part ; une fois une
/// langue lue, c'est elle, et le serveur décide de l'incrustation selon
/// son mode, comme à l'export.
///
/// La mutation qu'elle tue, dans `domain/still.rs` : la langue lue
/// oubliée de l'appel.
#[test]
fn a_saved_image_names_the_language_of_the_subtitles_shown() -> TestResult {
    let mut review = attached()?;
    let output = PathBuf::from("vignette.png");
    let bare = Still {
        at: Timecode::ZERO,
        output: output.clone(),
        language: None,
    };
    assert_eq!(
        review.save_still(Timecode::ZERO, output.clone()),
        Some(Call::Still(bare))
    );
    review.deliver(Delivery::Saved(output.clone()))?;
    assert_eq!(review.caption("fr"), Some(Call::Caption("fr".to_owned())));
    let answer = Delivery::Captioned {
        said: None,
        subtitles: subtitles(SRT)?,
    };
    review.deliver(answer)?;
    let named = Still {
        at: Timecode::ZERO,
        output: output.clone(),
        language: Some("fr".to_owned()),
    };
    assert_eq!(
        review.save_still(Timecode::ZERO, output),
        Some(Call::Still(named))
    );
    Ok(())
}
