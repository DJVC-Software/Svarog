//! De quoi rendre `fixtures::multitrack()` pour de vrai : des médias
//! derrière les identifiants qu'elle nomme, et une police que le poste
//! porte.
//!
//! La fixture ne porte que des identifiants de médias ; aucun fichier
//! n'existe derrière eux (docs/INGENIERIE.md § 3.5). On leur donne ceux
//! de `just fixtures`, un par identifiant nommé — trois fichiers
//! distincts, parce que deux fichiers de même contenu ne feraient qu'un
//! média : l'index identifie par empreinte. La piste vidéo prend les
//! deux vidéos, la piste audio le WAV.
//!
//! **Les polices.** La fixture nomme `DejaVu Sans`, qu'un Windows nu n'a
//! pas : `FontIndex::detect` ne la résoudrait pas et le rendu serait
//! refusé par `Error::FontNotFound` avant même ffmpeg. On choisit donc la
//! première famille que le poste porte vraiment, parmi une courte liste,
//! et on la donne aux calques de la timeline rendue ; la fixture, elle,
//! ne bouge pas — ce que SV-255 décidera d'une police embarquée vaudra
//! pour les deux.

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FontIndex, OutputPreset, RenderJob, RenderOutput};
use svarog_timeline::{IdGen, MediaId, TextLayer, Timeline, TrackKind, fixtures};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les médias des clips de la piste vidéo, dans l'ordre : deux contenus
/// distincts, donc deux médias.
const PICTURES: [&str; 2] = ["testsrc-1080p-10s.mp4", "testsrc-2audio-5s.mp4"];

/// Le média des clips des pistes audio : la voix de la fixture.
const SOUNDS: [&str; 1] = ["sine-440-10s.wav"];

/// Les familles qu'on essaie, de la plus portable à la plus locale.
const FAMILIES: [&str; 6] = [
    "DejaVu Sans",
    "Liberation Sans",
    "Noto Sans",
    "Arial",
    "Helvetica",
    "Verdana",
];

/// Une famille que le poste porte vraiment, s'il y en a une.
///
/// `None` quand il n'y en a aucune, et une **erreur** sous
/// `SVAROG_REQUIRE_FFMPEG` : le garde-fou de `common::ffmpeg`, pour la
/// même raison et sur le même interrupteur. Un critère d'acceptation qui
/// se mesure avec une police — celui de SV-082 — ne doit pas rendre
/// `Ok(())` en silence là où l'on croit le mesurer, et le profil `ci` de
/// nextest ne pose pas `success-output` : un poste nu verrait un `PASS`
/// muet.
///
/// # Errors
///
/// Aucune des six familles sur ce poste, la variable posée.
pub fn installed_family() -> Result<Option<String>, Box<dyn StdError>> {
    let fonts = FontIndex::detect();
    let found = FAMILIES
        .into_iter()
        .find(|family| fonts.resolve(family).is_some())
        .map(str::to_owned);
    if found.is_none() && std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err(format!(
            "aucune des polices {FAMILIES:?} sur ce poste, et SVAROG_REQUIRE_FFMPEG est posée"
        )
        .into());
    }
    Ok(found)
}

/// Les médias que les clips nomment, avec la nature de leur piste, dans
/// l'ordre où la timeline les présente et sans doublon.
fn named_media(timeline: &Timeline) -> Result<Vec<(TrackKind, MediaId)>, Box<dyn StdError>> {
    let mut named: Vec<(TrackKind, MediaId)> = Vec::new();
    for segment in timeline.segments()? {
        let playing: Vec<(TrackKind, MediaId)> = timeline
            .clips_at(segment.range.start())
            .map(|(track, clip)| (track.kind(), clip.media))
            .collect();
        for entry in playing {
            if !named.contains(&entry) {
                named.push(entry);
            }
        }
    }
    Ok(named)
}

/// Le générateur positionné pour que son prochain identifiant soit `id` :
/// c'est par lui que l'import donne au fichier l'identifiant que le clip
/// nomme. `IdGen` se relit de `{"next": n}`, et `MediaId` s'écrit comme
/// l'entier qu'il enveloppe.
fn generator_at(id: MediaId) -> Result<IdGen, Box<dyn StdError>> {
    let next = serde_json::to_string(&id)?;
    Ok(serde_json::from_str(&format!(r#"{{"next":{next}}}"#))?)
}

/// L'index qui dit où sont les médias que `timeline` nomme.
fn index_for(
    binaries: &FfmpegBinaries,
    timeline: &Timeline,
) -> Result<MediaIndex, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let dir = super::fixtures_dir();
    let mut pictures = PICTURES.into_iter();
    let mut sounds = SOUNDS.into_iter();
    let mut index = MediaIndex::default();
    for (kind, id) in named_media(timeline)? {
        let name = match kind {
            TrackKind::Video => pictures.next(),
            _ => sounds.next(),
        }
        .ok_or("plus de média de test pour cette timeline")?;
        let imported = index.import(&prober, &mut generator_at(id)?, &dir.join(name))?;
        assert_eq!(imported, id, "{name} n'a pas pris l'identifiant du clip");
    }
    Ok(index)
}

/// Donne `family` à chaque calque de la piste texte de `timeline`.
///
/// Les calques se reposent sur une piste neuve : rien ne modifie un
/// calque déjà posé, et c'est toute la piste qui se remplace.
fn retarget_fonts(timeline: &mut Timeline, family: &str) -> TestResult {
    let text = timeline
        .tracks()
        .iter()
        .find(|track| track.kind() == TrackKind::Text)
        .ok_or("aucune piste texte dans la fixture")?;
    let (id, name) = (text.id(), text.name.clone());
    let layers: Vec<TextLayer> = text.layers().cloned().collect();
    timeline.remove_track(id).ok_or("piste texte absente")?;
    let fresh = timeline.add_track(TrackKind::Text, name)?;
    for mut layer in layers {
        family.clone_into(&mut layer.style.font_family);
        timeline.add_layer(fresh, layer)?;
    }
    timeline.check_invariants()?;
    Ok(())
}

/// La tâche : `fixtures::multitrack()` en 1080p vers `output`, sur les
/// médias de `just fixtures` et la police `family`.
pub fn job(
    binaries: &FfmpegBinaries,
    output: &Path,
    family: &str,
) -> Result<RenderJob, Box<dyn StdError>> {
    let mut timeline = fixtures::multitrack()?;
    retarget_fonts(&mut timeline, family)?;
    let index = index_for(binaries, &timeline)?;
    assert_eq!(timeline.settings().resolution(), (1_920, 1_080));
    let job = RenderJob::new(
        Arc::new(timeline),
        Arc::new(index),
        RenderOutput {
            path: output.to_path_buf(),
            preset: OutputPreset::YouTube1080p,
            prefer_hardware: false,
            subtitles: None,
            fit: svarog_render::Fit::Exact,
        },
        None,
    )?;
    Ok(job)
}
