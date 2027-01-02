//! Ce que le **bloc de chaîne** coûte, mesuré par le port lui-même —
//! le banc qui produit les tables de `docs/perf/render.md` § « Le bloc
//! de chaîne d'un fondu » (SV-289, SV-331).
//!
//! **Il est versé au dépôt et il est `#[ignore]`.** Une table de coût
//! qu'aucun fichier ne produit n'est pas rejouable : le lecteur ne peut
//! ni la contredire ni la reprendre sur son poste. Mais elle dure des
//! minutes, elle mesure un **poste** et non un contrat, et la mettre
//! dans la barrière en ferait une épreuve instable. `just check` la
//! saute ; on la joue à la main :
//!
//! ```text
//! cargo nextest run -p svarog-render --release \
//!     -E 'test(chain_cost)' --run-ignored all --test-threads 1 --nocapture
//! ```
//!
//! **Les deux origines sont entrelacées dans la même exécution** —
//! source puis proxy, cellule par cellule —, comme `preview/latency.rs`
//! le fait pour SV-287 : la dérive du poste frappe alors les deux
//! colonnes pareil, et c'est leur écart qui se lit. Sans cela, comparer
//! un coût lu de la source au budget de SV-149, qui se dit « depuis
//! proxy », compare deux populations (§ 4.2 de `docs/INGENIERIE.md`).
//!
//! **La profondeur va jusqu'au délai du port.** `ffmpeg/frame.rs`
//! borne le processus d'aperçu à 30 s, au-delà desquelles l'aperçu ne
//! rend pas une trame lente mais `Error::Spawn { TimedOut }` : une
//! **absence** de trame, et non une latence. [`DEEP`] cherche cette
//! falaise, et une cellule qui la franchit s'écrit au lieu de faire
//! tomber le banc.

#![allow(clippy::print_stdout)]

use std::num::NonZeroU32;
use std::time::Instant;

use svarog_media::MediaIndex;
use svarog_timeline::{
    Clip, FrameRate, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackId, TrackKind,
    Transition, TransitionKind,
};

use super::latency::{FIXTURE, clip_of, fixture};
use super::proxy::with_proxy;
use super::{FrameScale, Lab, StdError, TestResult, request};

/// Répétitions par cellule : le min et la médiane s'en tirent.
const REPS: usize = 5;

/// Les profondeurs de chaîne **ininterrompue** de la table principale.
const LINKS: [i64; 5] = [1, 2, 5, 10, 20];

/// Les profondeurs où l'on cherche le délai de `ffmpeg/frame.rs`.
///
/// Un montage entièrement fondu de 141 clips d'une seconde fait 2 min
/// 21 s : une géométrie de diaporama, pas un cas de laboratoire.
const DEEP: [i64; 5] = [40, 60, 100, 140, 180];

/// Les longueurs de montage de la table « fondus espacés ».
const SPACED: [i64; 4] = [6, 12, 22, 42];

/// La largeur d'aperçu mesurée : le `small` que SV-149 publie.
const NARROW: u32 = 480;

/// La forme d'un montage : des clips d'une seconde, et une coupe sur
/// `every` qui porte un fondu — `every = 0` pour le **plancher**, qui
/// n'en porte aucun.
#[derive(Clone, Copy)]
struct Shape {
    clips: i64,
    every: i64,
}

/// `shape.clips` clips d'une seconde lisant leur source **depuis 1 s**,
/// et un fondu de `D = 1/2` s sur une coupe sur `shape.every`.
///
/// Le point d'entrée tardif donne au fondu ses poignées des deux côtés,
/// ce que le domaine vérifie en le posant.
fn montage(on: (&MediaIndex, MediaId), shape: Shape) -> Result<Timeline, Box<dyn StdError>> {
    let (index, media) = on;
    let settings = TimelineSettings::new(48_000.try_into()?, FrameRate::FPS_25, (1_920, 1_080))?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let reference = index.media_ref(media).ok_or("média absent de l'index")?;
    for rank in 0..shape.clips {
        let source = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(1, 1)?)?;
        let clip = Clip::new(
            timeline.fresh()?,
            &reference,
            source,
            Timecode::new(rank, 1)?,
        )?;
        timeline.add_clip(track, clip)?;
    }
    faded(&mut timeline, track, shape)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Pose les fondus de `shape` sur la piste `track` de `timeline`.
fn faded(timeline: &mut Timeline, track: TrackId, shape: Shape) -> TestResult {
    if shape.every == 0 {
        return Ok(());
    }
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    let piste = timeline.track_mut(track).ok_or("piste absente")?;
    let mut cut = shape.every;
    while cut < shape.clips {
        piste.set_transition(Timecode::new(cut, 1)?, fade.clone())?;
        cut += shape.every;
    }
    Ok(())
}

/// Le min et la médiane de [`REPS`] aperçus de `on.0` à `instant`, en
/// millisecondes — ou le refus du port, écrit tel quel.
fn timed(
    lab: &Lab,
    on: (&Timeline, &MediaIndex),
    instant: Timecode,
) -> Result<(u128, u128), String> {
    let size = FrameScale::Width(NonZeroU32::new(NARROW).ok_or("largeur nulle")?);
    let mut taken = Vec::with_capacity(REPS);
    for _ in 0..REPS {
        let started = Instant::now();
        lab.frame(request(on, instant, size))
            .map_err(|refusal| refusal.to_string())?;
        taken.push(started.elapsed().as_millis());
    }
    taken.sort_unstable();
    let first = taken.first().copied().ok_or("aucune répétition")?;
    let middle = taken.get(REPS / 2).copied().ok_or("aucune médiane")?;
    Ok((first, middle))
}

/// Une cellule écrite : « min/médiane » ou le refus.
fn cell(lab: &Lab, on: (&Timeline, &MediaIndex), instant: Timecode) -> String {
    match timed(lab, on, instant) {
        Ok((first, middle)) => format!("{first}/{middle}"),
        Err(refusal) => format!("REFUS : {refusal}"),
    }
}

/// La ligne d'une profondeur : plancher, bloc depuis la source, bloc
/// depuis le proxy.
///
/// L'instant mesuré est celui de la **dernière coupe** — la plus
/// profonde de la chaîne —, et le plancher est la même géométrie sans
/// aucun fondu, mesurée dans la même exécution.
fn row(lab: &Lab, on: (&MediaIndex, &MediaIndex, MediaId), links: i64) -> TestResult {
    let (index, proxied, media) = on;
    let instant = Timecode::new(links, 1)?;
    let shape = Shape {
        clips: links + 1,
        every: 1,
    };
    let floor = montage((index, media), Shape { every: 0, ..shape })?;
    let block = montage((index, media), shape)?;
    println!(
        "| {links} | {} | {} | {} |",
        cell(lab, (&floor, index), instant),
        cell(lab, (&block, index), instant),
        cell(lab, (&block, proxied), instant),
    );
    Ok(())
}

/// LE BANC de la table « montage entièrement fondu », et de la falaise
/// que le délai du port creuse au-delà.
///
/// Il n'asserte qu'une chose — que le plancher se rende —, parce que
/// c'est tout ce qui est un contrat ici : les nombres sont ceux d'un
/// poste, et ils vont au document, jamais dans un `assert`.
#[test]
#[ignore = "banc : plusieurs minutes, et il mesure un poste"]
fn le_cout_du_bloc_par_profondeur_de_chaine() -> TestResult {
    let Some(lab) = Lab::open("bloc-cout")? else {
        return Ok(());
    };
    let (index, media) = fixture(&lab, FIXTURE)?;
    let proxied = with_proxy(&lab, &index, media)?;
    println!("\n### Montage entièrement fondu — {REPS} répétitions, min/médiane en ms");
    println!("| N fondus enchaînés | plancher | bloc, depuis source | bloc, depuis proxy |");
    println!("|---|---|---|---|");
    for links in LINKS {
        row(&lab, (&index, &proxied, media), links)?;
    }
    println!("\n### Profondeur — où le délai de 30 s de `ffmpeg/frame.rs` tombe");
    println!("| N fondus enchaînés | plancher | bloc, depuis source | bloc, depuis proxy |");
    println!("|---|---|---|---|");
    for links in DEEP {
        row(&lab, (&index, &proxied, media), links)?;
    }
    Ok(())
}

/// LE BANC de la table « fondus espacés », et la seule géométrie qui
/// distingue une piste vidéo fondue d'une piste **audio** fondue.
///
/// Un fondu une coupe sur deux sur la piste **image** laisse le bloc à
/// deux secondes. Le même fondu sur une piste **son** fait dégénérer le
/// bloc **image** jusqu'au montage entier, parce que `Chain::of` juge
/// les emprises de toutes les pistes non muettes — et il le doit
/// (`compile/single/chain.rs`). La colonne « son fondu » chiffre ce que
/// cette pose ordinaire coûte.
#[test]
#[ignore = "banc : plusieurs minutes, et il mesure un poste"]
fn le_cout_du_bloc_sur_un_montage_a_fondus_espaces() -> TestResult {
    let Some(lab) = Lab::open("bloc-cout-espace")? else {
        return Ok(());
    };
    let (index, media) = fixture(&lab, FIXTURE)?;
    println!("\n### Fondus espacés — {REPS} répétitions, min/médiane en ms");
    println!(
        "| clips | plancher | bloc, image fondue une coupe sur deux | bloc, son fondu à chaque coupe |"
    );
    println!("|---|---|---|---|");
    for clips in SPACED {
        spaced_row(&lab, (&index, media), clips)?;
    }
    Ok(())
}

/// La ligne de [`le_cout_du_bloc_sur_un_montage_a_fondus_espaces`].
///
/// **L'instant est la dernière coupe que l'IMAGE fond**, et les trois
/// colonnes le partagent : mesurer la colonne « image fondue » sur un
/// instant qu'aucune emprise d'image ne touche redonnerait le plancher
/// et ne dirait rien du bloc.
fn spaced_row(lab: &Lab, on: (&MediaIndex, MediaId), clips: i64) -> TestResult {
    let instant = Timecode::new((clips - 1) / 2 * 2, 1)?;
    let floor = montage(on, Shape { clips, every: 0 })?;
    let picture = montage(on, Shape { clips, every: 2 })?;
    let sound = with_faded_sound(on, clips)?;
    println!(
        "| {clips} | {} | {} | {} |",
        cell(lab, (&floor, on.0), instant),
        cell(lab, (&picture, on.0), instant),
        cell(lab, (&sound, on.0), instant),
    );
    Ok(())
}

/// Le montage de [`spaced_row`] dont l'**image** ne porte aucun fondu et
/// dont le **son** en porte un sur chaque coupe.
fn with_faded_sound(on: (&MediaIndex, MediaId), clips: i64) -> Result<Timeline, Box<dyn StdError>> {
    let (index, media) = on;
    let mut timeline = montage(on, Shape { clips, every: 0 })?;
    let track = timeline.add_track(TrackKind::Audio, "A1")?;
    let reference = index.media_ref(media).ok_or("média absent de l'index")?;
    for rank in 0..clips {
        let source = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(1, 1)?)?;
        let clip = Clip::new(
            timeline.fresh()?,
            &reference,
            source,
            Timecode::new(rank, 1)?,
        )?;
        timeline.add_clip(track, clip)?;
    }
    faded(&mut timeline, track, Shape { clips, every: 1 })?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Le plancher de SV-082, pour que le banc ne mesure pas un poste mort :
/// la fixture se monte et se rend.
#[test]
fn le_banc_monte_sa_fixture_et_rend_une_trame() -> TestResult {
    let Some(lab) = Lab::open("bloc-cout-etalon")? else {
        return Ok(());
    };
    let (index, media) = fixture(&lab, FIXTURE)?;
    let timeline = clip_of((&index, media), (1_920, 1_080), 10)?;
    let size = FrameScale::Width(NonZeroU32::new(NARROW).ok_or("largeur nulle")?);
    let frame = lab.frame(request((&timeline, &index), Timecode::new(1, 1)?, size))?;
    assert_eq!((frame.width, frame.height), (480, 270));
    Ok(())
}
