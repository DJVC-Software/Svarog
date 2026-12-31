//! D'où vient la vidéo : un filigrane d'une autre plateforme, un contenu
//! généré. La publication déjà faite est dans `repost.rs`.
//!
//! **Les métadonnées et les noms, pas les images.** Le domaine ne lit
//! aucune image : un média téléchargé depuis une plateforme se reconnaît
//! aux traces que l'adaptateur lit dans ses métadonnées ([`Mark`]), puis
//! au nom que les outils de téléchargement lui donnent, et le conseil
//! dit qu'il n'a pas regardé l'image.
//! Une voix de synthèse se reconnaît au dossier où `speech_synthesize`
//! la range, un média généré au marquage que l'adaptateur lit à côté de
//! lui ; l'adaptateur le juge, le domaine reçoit le constat. Une piste
//! marquée synthétique (SV-474), le domaine la lit lui-même.

use std::collections::BTreeSet;

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, MediaId};
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::Track;

use super::{Brief, Mark, Network, Source, Tip, Topic, Verdict, tip};

/// Les mots d'un nom de fichier qui trahissent un outil de montage
/// mobile, dont les modèles finissent sur leur logo.
const EDITORS: [&str; 1] = ["capcut"];

/// Aucun média dont les métadonnées ou le nom trahissent une autre
/// plateforme que celle visée ; les métadonnées passent devant, le nom
/// n'est qu'un indice.
///
/// # Errors
///
/// [`Error::Overflow`] si une borne de clip sort de l'étendue des
/// instants.
pub(super) fn watermark(timeline: &Timeline, brief: &Brief<'_>) -> Result<Tip, Error> {
    let used = used(timeline);
    let sources = || brief.sources.iter().filter(|s| used.contains(&s.media));
    let foreign = |mark: &Mark| mark.network != Some(brief.network);
    let marked = sources().find_map(|source| {
        let mark = source.mark.as_ref().filter(|mark| foreign(mark))?;
        Some((
            source,
            format!(
                "Les métadonnées de « {} » évoquent {}",
                source.name, mark.trace
            ),
        ))
    });
    let named = || {
        sources()
            .find(|source| named_after_another(&source.name, brief.network))
            .map(|source| {
                let said = format!("« {} » vient peut-être d'une autre plateforme", source.name);
                (source, said)
            })
    };
    let Some((source, said)) = marked.or_else(named) else {
        return Ok(tip(
            Topic::Watermark,
            Verdict::Good,
            "Ni le nom ni les métadonnées d'aucun média n'évoquent une autre plateforme ; l'image \
             elle-même n'est pas lue"
                .to_owned(),
            Timecode::ZERO,
        ));
    };
    let note = format!(
        "{said} : un filigrane d'une autre plateforme fait déclasser la vidéo ; regarde l'image, \
         Svarog ne la lit pas"
    );
    let mut found = tip(Topic::Watermark, Verdict::Review, note, Timecode::ZERO);
    place(timeline, &mut found, |_, clip| clip.media == source.media)?;
    Ok(found)
}

/// Vrai si `name` porte le nom d'une autre plateforme que `network`, ou
/// d'un outil de montage mobile.
fn named_after_another(name: &str, network: Network) -> bool {
    let name = name.to_lowercase();
    let mut traces = Network::ALL
        .into_iter()
        .filter(|other| *other != network)
        .flat_map(Network::traces)
        .chain(EDITORS.iter());
    traces.any(|trace| name.contains(trace))
}

/// Un contenu généré dans le montage demande la déclaration IA : un
/// média que l'adaptateur dit synthétique (voix de synthèse, média
/// marqué), ou un clip d'une piste marquée synthétique (SV-474).
///
/// # Errors
///
/// [`Error::Overflow`] si une borne de clip sort de l'étendue des
/// instants.
pub(super) fn ai_label(timeline: &Timeline, sources: &[Source]) -> Result<Tip, Error> {
    let synthesized: Vec<MediaId> = sources
        .iter()
        .filter(|source| source.synthesized)
        .map(|source| source.media)
        .collect();
    let mut found = tip(
        Topic::AiLabel,
        Verdict::Review,
        "Contenu généré dans le montage (voix de synthèse, média ou piste marqués synthétiques) : \
         coche la déclaration de contenu IA en publiant"
            .to_owned(),
        Timecode::ZERO,
    );
    let generated =
        |track: &Track, clip: &Clip| track.synthetic || synthesized.contains(&clip.media);
    place(timeline, &mut found, generated)?;
    if found.clips.is_empty() {
        return Ok(tip(
            Topic::AiLabel,
            Verdict::Good,
            "Aucun contenu marqué généré dans le montage ; l'origine des autres médias n'est pas \
             connue"
                .to_owned(),
            Timecode::ZERO,
        ));
    }
    Ok(found)
}

/// Les médias que montre au moins un clip actif, hors des pistes guide,
/// qui ne partent pas au rendu (SV-485).
pub(super) fn used(timeline: &Timeline) -> BTreeSet<MediaId> {
    timeline
        .tracks()
        .iter()
        .filter(|track| !track.guide)
        .flat_map(|track| track.clips().values())
        .filter(|clip| clip.enabled)
        .map(|clip| clip.media)
        .collect()
}

/// Les clips actifs que `chosen` retient hors des pistes guide, et
/// l'instant du premier.
pub(super) fn place(
    timeline: &Timeline,
    found: &mut Tip,
    chosen: impl Fn(&Track, &Clip) -> bool,
) -> Result<(), Error> {
    let mut clips: Vec<(Timecode, ClipId)> = Vec::new();
    for track in timeline.tracks().iter().filter(|track| !track.guide) {
        let used = track.clips().values().filter(|clip| clip.enabled);
        for clip in used.filter(|clip| chosen(track, clip)) {
            clips.push((clip.timeline_range()?.start(), clip.id));
        }
    }
    clips.sort();
    if let Some((at, _)) = clips.first() {
        found.at = *at;
    }
    found.clips = clips.into_iter().map(|(_, id)| id).collect();
    Ok(())
}
