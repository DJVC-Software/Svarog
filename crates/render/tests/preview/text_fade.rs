//! L'aperçu joue l'entrée d'un calque (SV-427) : la trame d'une fenêtre
//! qui ne commence pas à zéro montre le fondu là où le rendu le montre.
//!
//! Le calque de `text.rs` — blanc, sur la seconde moitié d'une timeline
//! coupée en une seconde — entre en fondu d'une demi-seconde. À 1,04 s,
//! dans la fenêtre du second segment, le fondu commence : le blanc le
//! plus vif reste sombre ; à 1,6 s, le fondu fini, il est plein. Un geste
//! laissé à ses instants absolus (non rebasé sur la fenêtre) donnerait
//! deux trames pleines.

use svarog_media::Frame;
use svarog_timeline::{Animation, AnimationKind, Timecode};

use super::text::{blackness, titled};
use super::{FrameScale, Lab, TestResult, at, request};

/// Le canal le plus vif de la trame.
fn brightest(frame: &Frame) -> u8 {
    frame
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[0].max(pixel[1]).max(pixel[2]))
        .max()
        .unwrap_or(0)
}

#[test]
fn a_preview_frame_shows_the_fade_of_a_text_entrance() -> TestResult {
    let Some(lab) = Lab::open("trame-fondu")? else {
        return Ok(());
    };
    let Some(family) = super::common::multitrack::installed_family()? else {
        eprintln!("trame-fondu : aucune police connue sur ce poste, non joué");
        return Ok(());
    };
    let (index, media) = blackness(&lab)?;
    let mut timeline = titled(&index, media, "AAAA", &family)?;
    let fade = Animation::new(AnimationKind::Fade, Timecode::new(1, 2)?)?;
    let mut layer = timeline
        .tracks()
        .iter()
        .flat_map(svarog_timeline::Track::layers)
        .next()
        .ok_or("aucun calque")?
        .clone();
    layer.motion.entrance = Some(fade);
    timeline.replace_layer(layer)?;
    let early = lab.frame(request((&timeline, &index), at(26)?, FrameScale::Full))?;
    let late = lab.frame(request((&timeline, &index), at(40)?, FrameScale::Full))?;
    let (early, late) = (brightest(&early), brightest(&late));
    eprintln!("trame-fondu : {early} à 1,04 s, {late} à 1,6 s");
    assert!(early < 128, "le fondu n'a pas commencé : {early}");
    assert!(late > 200, "le fondu n'a pas fini : {late}");
    Ok(())
}
