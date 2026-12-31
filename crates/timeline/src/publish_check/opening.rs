//! Les premières secondes et le texte : de quoi lire ou entendre dès la
//! première seconde, un message qui passe sans le son, et le mot-clé du
//! sujet tôt à l'écran.
//!
//! **La parole se lit dans les sous-titres** : le domaine ne transcrit
//! pas. Un mot-clé dit mais pas sous-titré n'est donc pas vu ; une voix
//! qui parle dès la première seconde se voit, elle, à son clip.

use crate::error::Error;
use crate::ids::ClipId;
use crate::mix_check::Role;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;

use super::{Brief, Cue, Text, Tip, Topic, Verdict, seconds, tip};

/// Le clip de voix actif, à sa place.
pub(super) struct Voice {
    clip: ClipId,
    span: TimeRange,
}

/// Les clips actifs des pistes de voix entendues, par début.
pub(super) fn voices(timeline: &Timeline) -> Result<Vec<Voice>, Error> {
    let mut voices = Vec::new();
    let tracks = timeline.tracks().iter();
    let cast = |track: &&crate::track::Track| {
        timeline.exported(track) && Role::of(timeline, track) == Some(Role::Voice)
    };
    for track in tracks.filter(cast) {
        for clip in track.clips().values().filter(|clip| clip.enabled) {
            voices.push(Voice {
                clip: clip.id,
                span: clip.timeline_range()?,
            });
        }
    }
    voices.sort_by_key(|voice| voice.span.start());
    Ok(voices)
}

/// Du texte ou de la voix avant la première seconde.
pub(super) fn opening(texts: &[Text<'_>], voices: &[Voice]) -> Tip {
    let second = Timecode::new(1, 1).unwrap_or(Timecode::ZERO);
    if let Some(text) = texts.iter().find(|text| text.start < second) {
        let mut found = tip(
            Topic::Opening,
            Verdict::Good,
            format!("Texte à l'écran dès {}", seconds(text.start)),
            text.start,
        );
        found.layers.extend(text.layer);
        return found;
    }
    if let Some(voice) = voices.iter().find(|voice| voice.span.start() < second) {
        let mut found = tip(
            Topic::Opening,
            Verdict::Good,
            format!("La voix parle dès {}", seconds(voice.span.start())),
            voice.span.start(),
        );
        found.clips.push(voice.clip);
        return found;
    }
    tip(
        Topic::Opening,
        Verdict::Review,
        "Rien à lire ni à entendre avant 1 s : l'image d'ouverture fait l'accroche, pas un logo \
         ni un écran titre"
            .to_owned(),
        Timecode::ZERO,
    )
}

/// Un message lisible sans le son : des sous-titres sur la voix, ou au
/// moins des titres.
pub(super) fn silent_text(timeline: &Timeline, cues: &[Cue], voices: &[Voice]) -> Tip {
    let titled = timeline
        .tracks()
        .iter()
        .any(|track| track.layers().next().is_some());
    let (verdict, note) = match (cues.is_empty(), voices.is_empty(), titled) {
        (false, _, _) => (Verdict::Good, "Sous-titres présents"),
        (true, true, true) => (Verdict::Good, "Pas de voix, des titres à l'écran"),
        (true, false, _) => (
            Verdict::Review,
            "La voix n'est pas sous-titrée : sans le son, la vidéo ne dit rien",
        ),
        (true, true, false) => (Verdict::Review, "Aucun texte à l'écran"),
    };
    let mut found = tip(Topic::SilentText, verdict, note.to_owned(), Timecode::ZERO);
    if let (Verdict::Review, Some(voice)) = (verdict, voices.first()) {
        found.at = voice.span.start();
        found.clips.push(voice.clip);
    }
    found
}

/// Le mot-clé du sujet écrit dans les trois premières secondes, et dans
/// la légende.
pub(super) fn keyword(texts: &[Text<'_>], brief: &Brief<'_>) -> Tip {
    let Some(keyword) = brief.keyword.map(str::trim).filter(|k| !k.is_empty()) else {
        return tip(
            Topic::Keyword,
            Verdict::Unknown,
            "Donne le mot-clé du sujet pour le vérifier".to_owned(),
            Timecode::ZERO,
        );
    };
    let wanted = keyword.to_lowercase();
    let three = Timecode::new(3, 1).unwrap_or(Timecode::ZERO);
    let early = texts
        .iter()
        .take_while(|text| text.start < three)
        .find(|text| text.words.to_lowercase().contains(&wanted));
    let captioned = brief
        .caption
        .map(|caption| caption.to_lowercase().contains(&wanted));
    let screen = early.map_or_else(
        || format!("« {keyword} » n'est pas écrit dans les 3 premières secondes"),
        |text| format!("« {keyword} » écrit dès {}", seconds(text.start)),
    );
    let legend = match captioned {
        None => "légende non donnée",
        Some(true) => "présent dans la légende",
        Some(false) => "absent de la légende",
    };
    let verdict = match (early.is_some(), captioned) {
        (false, _) | (_, Some(false)) => Verdict::Review,
        (true, Some(true)) => Verdict::Good,
        (true, None) => Verdict::Unknown,
    };
    let mut found = tip(
        Topic::Keyword,
        verdict,
        format!("{screen} ; {legend}"),
        early.map_or(Timecode::ZERO, |text| text.start),
    );
    found.layers.extend(early.and_then(|text| text.layer));
    found
}
