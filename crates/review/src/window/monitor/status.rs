//! Ce que la barre du moniteur dit de la lecture : son rendu, ce qui l'a
//! empêchée, et les clips dont le son vient du serveur (SV-469) — ceux
//! que la fenêtre ne sait pas mixer, nommés avec leur raison ; et les
//! titres que l'image du serveur garde (SV-470), qu'elle ne dessine pas ;
//! et les répliques qu'il incruste (SV-479) ; et le morceau encore en
//! rendu que la lecture attend, plutôt qu'une image figée sans un mot
//! (SV-481).

use super::Tape;
use crate::domain::{Desk, Fallback, Reading, Said, Scene, Subtitles};

/// Ce que la lecture laisse à dire de la scène de `desk`.
pub(super) fn status(desk: &Desk, tape: &Tape<'_>) -> Option<String> {
    let scene = desk.scene();
    match tape.reading {
        Reading::Preparing(None) => Some("rendu de la lecture".to_owned()),
        Reading::Preparing(Some(percent)) => Some(format!("rendu de la lecture {percent} %")),
        Reading::Failed(Said::Refused(refusal)) => Some(refusal.message.clone()),
        Reading::Failed(said) => said.label().map(str::to_owned),
        Reading::Stopped => tape.trouble.map(str::to_owned),
        Reading::Rolling { reel, .. } => tape.trouble.map(str::to_owned).or_else(|| {
            if let Some(at) = tape.waiting {
                return Some(format!("image en attente : le morceau de {at} se rend"));
            }
            let clips = reel.stem.as_ref().map_or(&[][..], |stem| &stem.clips);
            let said: Vec<String> = [
                apart(scene, clips),
                titled(scene, reel.texts.as_deref().unwrap_or_default()),
                captioned(desk.subtitles(), &reel.captions),
            ]
            .into_iter()
            .flatten()
            .collect();
            (!said.is_empty()).then(|| said.join(" · "))
        }),
    }
}

/// Les calques de `texts`, que le serveur garde dans l'image (SV-470),
/// nommés par leur texte avec leur raison : `None` s'il n'y en a pas.
fn titled(scene: &Scene, texts: &[Fallback]) -> Option<String> {
    let lanes = scene.lanes().iter();
    let blocks: Vec<_> = lanes.flat_map(|lane| lane.layers.items()).collect();
    let named: Vec<_> = texts
        .iter()
        .map(|kept| {
            let block = blocks.iter().find(|block| block.id.0 == kept.clip);
            let label = block.map_or(kept.clip.as_str(), |block| block.label.as_str());
            format!("{label} ({})", reason(&kept.reason))
        })
        .collect();
    (!named.is_empty()).then(|| format!("titre rendu par le serveur : {}", named.join(", ")))
}

/// Les répliques de rangs `cues` des sous-titres lus, que le serveur
/// incruste (SV-479), nommées par leur numéro : `None` s'il n'y en a pas.
fn captioned(subtitles: Option<&Subtitles>, cues: &[usize]) -> Option<String> {
    let numbers: Vec<&str> = cues
        .iter()
        .filter_map(|rank| subtitles?.cues().get(*rank))
        .map(|cue| cue.number.as_str())
        .collect();
    (!numbers.is_empty()).then(|| {
        format!(
            "sous-titre rendu par le serveur : réplique {} (glyphes absents de la police)",
            numbers.join(", ")
        )
    })
}

/// Les clips de `clips` nommés comme `scene` les nomme, chacun avec sa
/// raison : `None` s'il n'y en a pas.
fn apart(scene: &Scene, clips: &[Fallback]) -> Option<String> {
    let lanes = scene.lanes().iter();
    let blocks: Vec<_> = lanes.flat_map(|lane| lane.clips.items()).collect();
    let named: Vec<_> = clips
        .iter()
        .map(|fallback| {
            let block = blocks.iter().find(|block| block.id.0 == fallback.clip);
            let label = block.map_or(fallback.clip.as_str(), |block| block.label.as_str());
            format!("{label} ({})", reason(&fallback.reason))
        })
        .collect();
    (!named.is_empty()).then(|| format!("son rendu par le serveur : {}", named.join(", ")))
}

/// La raison que le serveur donne, en français.
fn reason(reason: &str) -> &str {
    match reason {
        "effects" => "effets",
        "speed" => "vitesse",
        "reverse" => "à l'envers",
        "ducking" => "atténuation",
        "transition" => "transition",
        "typewriter" => "machine à écrire",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use super::apart;
    use crate::domain::Fallback;
    use crate::player::fixture::one_clip;

    /// Tue : la barre muette sur un clip rendu à part, le clip nommé par
    /// son identifiant quand la scène le connaît, la raison non traduite.
    #[test]
    fn a_clip_the_server_renders_is_named_with_its_reason() -> Result<(), Box<dyn Error>> {
        let (scene, _) = one_clip(2)?;
        let block = &scene.lanes()[0].clips.items()[0];
        let clips = [Fallback {
            clip: block.id.0.clone(),
            reason: "speed".to_owned(),
        }];
        let said = apart(&scene, &clips).ok_or("rien dit")?;
        assert_eq!(
            said,
            format!("son rendu par le serveur : {} (vitesse)", block.label)
        );
        assert_eq!(apart(&scene, &[]), None);
        Ok(())
    }

    /// Tue : la barre muette sur un titre que le serveur garde dans
    /// l'image, ou sa raison laissée en anglais.
    #[test]
    fn a_title_the_server_keeps_is_named_with_its_reason() -> Result<(), Box<dyn Error>> {
        let (scene, _) = one_clip(2)?;
        let texts = [Fallback {
            clip: "12".to_owned(),
            reason: "typewriter".to_owned(),
        }];
        assert_eq!(
            super::titled(&scene, &texts).as_deref(),
            Some("titre rendu par le serveur : 12 (machine à écrire)")
        );
        assert_eq!(super::titled(&scene, &[]), None);
        Ok(())
    }

    /// Tue : la barre muette sur une réplique que le serveur incruste, ou
    /// qui la nomme par son rang plutôt que par son numéro.
    #[test]
    fn a_cue_the_server_burns_is_named_by_its_number() -> Result<(), Box<dyn Error>> {
        let track = crate::domain::SubtitleTrack {
            mode: crate::domain::SubtitleMode::BurnIn,
            style: None,
        };
        let srt = "7\n00:00:00,000 --> 00:00:01,000\nA\n\n8\n00:00:01,000 --> 00:00:02,000\nЖ\n";
        let subtitles = crate::domain::Subtitles::read("fr".to_owned(), track, srt.to_owned())?;
        assert_eq!(
            super::captioned(Some(&subtitles), &[1]).as_deref(),
            Some("sous-titre rendu par le serveur : réplique 8 (glyphes absents de la police)")
        );
        assert_eq!(super::captioned(Some(&subtitles), &[]), None);
        Ok(())
    }
}
