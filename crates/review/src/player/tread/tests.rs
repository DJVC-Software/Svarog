//! Le son le long du chemin, sur une source brute où chaque échantillon
//! vaut son rang : on lit, à la sortie, quel échantillon du montage a été
//! joué à quel instant.

use std::error::Error;
use std::fs;
use std::sync::Arc;

use super::Tread;
use crate::domain::{Route, Shuttle, Voice};
use crate::player::mix::Mix;
use crate::player::pcm::Pcm;

type TestResult = Result<(), Box<dyn Error>>;

/// Les échantillons d'un bloc.
const BLOCK: usize = 480;

/// Le mix d'une seule voix sur `[0, frames)`, l'échantillon `n` valant
/// `n` sur les deux canaux, au gain `gain`.
fn ramp(name: &str, frames: i16, gain: f32) -> Result<Mix, Box<dyn Error>> {
    let path = std::env::temp_dir().join(format!("svarog-tread-{name}-{}.pcm", std::process::id()));
    let bytes: Vec<u8> = (0..frames)
        .flat_map(|n| {
            let sample = n.to_le_bytes();
            [sample[0], sample[1], sample[0], sample[1]]
        })
        .collect();
    fs::write(&path, bytes)?;
    let pcm = Arc::new(Pcm::raw(&path)?);
    fs::remove_file(&path)?;
    let voice = Voice {
        source: String::new(),
        start: 0,
        end: i64::from(frames),
        offset: 0,
        gains: [gain, gain],
        rise: 0,
        fall: 0,
    };
    Ok(Mix {
        voices: vec![(voice, pcm)],
        stem: None,
        gain: 0,
    })
}

/// Les échantillons gauches de `blocks` blocs de `tread`, faits de `mix`,
/// tels que le haut-parleur les reçoit.
fn heard(tread: &mut Tread, mix: &Mix, (written, blocks): (u64, usize)) -> Vec<i16> {
    let mut out = vec![0; BLOCK * 4];
    let mut left = Vec::new();
    for block in 0..blocks {
        let at = written + u64::try_from(block * BLOCK).unwrap_or(0);
        let sum = tread.block(mix, at, BLOCK);
        let bytes = mix.finished(sum, &mut out);
        let frames = out[..bytes].as_chunks::<4>().0;
        left.extend(
            frames
                .iter()
                .map(|frame| i16::from_le_bytes([frame[0], frame[1]])),
        );
    }
    left
}

/// LE CRITÈRE du raccord de boucle, mesuré : de l'entrée à la sortie
/// puis de nouveau l'entrée, chaque échantillon du montage est joué une
/// fois, dans l'ordre, sans un échantillon de silence ni de décalage au
/// tour — 0 ms. Et un mix changé pendant la boucle s'entend au bloc
/// suivant, bien avant le tour d'après.
///
/// Tue : un tour qui saute ou répète un échantillon, un bloc coupé au
/// tour (le reste en silence), le mix d'avant gardé jusqu'au tour.
#[test]
fn the_loop_joint_has_no_silent_or_shifted_sample() -> TestResult {
    let mix = ramp("boucle", 2_000, 1.0)?;
    let route = Route::new(250, false, Some((100, 700)), 2_000);
    let mut tread = Tread::new(route, Shuttle::FORWARD, BLOCK);
    let left = heard(&mut tread, &mix, (0, 4));
    let lap = || 100..700;
    let expected: Vec<i16> = (250..700).chain(lap()).chain(lap()).chain(lap()).collect();
    assert_eq!(left, expected[..left.len()]);
    // 1 920 échantillons écrits : 450 jusqu'à la sortie, puis 1 470,
    // soit deux tours et 270 dans le troisième.
    let quieter = ramp("boucle-douce", 2_000, 0.5)?;
    let after = heard(&mut tread, &quieter, (1_920, 1));
    assert_eq!(after[..2], [185, 186]);
    Ok(())
}

/// LE CRITÈRE du son en arrière à ×1 : le mix lu à l'envers, depuis
/// l'échantillon d'avant la tête de lecture, jusqu'au début ; puis plus
/// rien à écrire.
#[test]
fn backward_at_one_plays_the_mix_reversed() -> TestResult {
    let mix = ramp("envers", 2_000, 1.0)?;
    let mut tread = Tread::new(
        Route::new(700, true, None, 2_000),
        Shuttle::toward(true),
        BLOCK,
    );
    let left = heard(&mut tread, &mix, (0, 2));
    let expected: Vec<i16> = (0..700).rev().chain(std::iter::repeat_n(0, 260)).collect();
    assert_eq!(left, expected);
    assert_eq!(tread.total(), Some(700));
    Ok(())
}

/// LE CRITÈRE du son en arrière au-delà de ×2 : coupé, comme dans les
/// monteurs usuels, mais l'horloge court : la sortie compte autant
/// d'échantillons que le chemin, divisé par la vitesse.
#[test]
fn backward_beyond_two_is_muted_while_the_clock_runs() -> TestResult {
    let mix = ramp("coupe", 2_000, 1.0)?;
    let fast = Shuttle::toward(true).faster(true).faster(true);
    let mut tread = Tread::new(Route::new(1_000, true, None, 2_000), fast, BLOCK);
    assert!(
        heard(&mut tread, &mix, (0, 1))
            .iter()
            .all(|sample| *sample == 0)
    );
    assert_eq!(tread.total(), Some(250));
    Ok(())
}

/// LE CRITÈRE de l'allocation, gardé par la forme : après mille blocs de
/// chaque façon de lire — ×1, ×4 étiré, ×2 en arrière étiré, coupé, en
/// boucle —, aucun tampon du fil du mix n'a changé de place ni de taille.
/// Un tampon qui grandirait dans la boucle s'y réallouerait.
#[test]
fn the_sound_buffers_never_move_while_mixing() -> TestResult {
    let mix = ramp("tampons", 30_000, 1.0)?;
    let shuttles = [
        Shuttle::FORWARD,
        Shuttle::FORWARD.faster(false).faster(false),
        Shuttle::toward(true).faster(true),
        Shuttle::toward(true).faster(true).faster(true),
    ];
    for shuttle in shuttles {
        let route = Route::new(20_000, shuttle.backward(), Some((5_000, 25_000)), 30_000);
        let mut tread = Tread::new(route, shuttle, BLOCK);
        let before = tread.footprint();
        heard(&mut tread, &mix, (0, 1_000));
        assert_eq!(tread.footprint(), before, "{}", shuttle.label());
    }
    Ok(())
}

/// Le coût du fil du mix à ×4, tout compris sauf l'écriture au tube : le
/// mix lu d'un fichier par position, l'étirement, la conversion en
/// 16 bits, pour une seconde de sortie. La PR rapporte la mesure en
/// release ; l'épreuve, jouée sans optimisation, ne garde qu'une borne
/// large : moins que le temps réel.
#[test]
#[allow(clippy::print_stderr)]
fn the_sound_thread_at_four_costs_far_less_than_real_time() -> TestResult {
    let mix = ramp("cout", 30_000, 1.0)?;
    let fast = Shuttle::FORWARD.faster(false).faster(false);
    let route = Route::new(0, false, Some((0, 30_000)), 30_000);
    let mut tread = Tread::new(route, fast, BLOCK);
    let began = std::time::Instant::now();
    let left = heard(&mut tread, &mix, (0, 100));
    let spent = began.elapsed();
    assert_eq!(left.len(), 48_000);
    eprintln!("SV-481 : fil du mix à ×4, une seconde de son en {spent:?}");
    assert!(spent.as_millis() < 1_000, "{spent:?} pour une seconde");
    Ok(())
}
