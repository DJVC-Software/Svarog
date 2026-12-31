//! Le mix d'un bloc, sur des sources brutes écrites à la main : chaque
//! échantillon y vaut son rang, pour voir lequel est lu.

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use super::{Buffers, Mix};
use crate::domain::Voice;
use crate::player::pcm::Pcm;

type TestResult = Result<(), Box<dyn Error>>;

/// Une source brute de `frames` échantillons, le `n`-ième valant `n × step`
/// sur les deux canaux.
fn source(name: &str, frames: i16, step: i16) -> Result<Arc<Pcm>, Box<dyn Error>> {
    let path: PathBuf =
        std::env::temp_dir().join(format!("svarog-mix-{name}-{}.pcm", std::process::id()));
    let bytes: Vec<u8> = (0..frames)
        .flat_map(|n| {
            let sample = (n * step).to_le_bytes();
            [sample[0], sample[1], sample[0], sample[1]]
        })
        .collect();
    fs::write(&path, bytes)?;
    let pcm = Pcm::raw(&path)?;
    fs::remove_file(&path)?;
    Ok(Arc::new(pcm))
}

/// Une voix sur `[start, end)` lue de `offset`, à plein gain, sans fondu.
fn voice(start: i64, end: i64, offset: i64) -> Voice {
    Voice {
        source: String::new(),
        start,
        end,
        offset,
        gains: [1.0, 1.0],
        rise: 0,
        fall: 0,
    }
}

/// Les échantillons gauches écrits dans `buffers`.
fn left(buffers: &Buffers, bytes: usize) -> Vec<i16> {
    let out = buffers.out[..bytes].as_chunks::<4>().0.iter();
    out.map(|frame| i16::from_le_bytes([frame[0], frame[1]]))
        .collect()
}

/// Tue : une voix lue hors de son intervalle, son décalage de source
/// oublié, deux voix qui ne s'ajoutent pas, un gain par canal échangé.
#[test]
fn voices_add_within_their_intervals_from_their_offsets() -> TestResult {
    let one = source("un", 100, 10)?;
    let two = source("deux", 100, 1)?;
    let mut quiet = voice(2, 6, 0);
    quiet.gains = [1.0, 0.0];
    let mix = Mix {
        voices: vec![(voice(0, 4, 10), one), (quiet, two)],
        stem: None,
        gain: 0,
    };
    let mut buffers = Buffers::new(8);
    let bytes = mix.block(0, 8, &mut buffers);
    assert_eq!(left(&buffers, bytes), [100, 110, 120, 131, 2, 3, 0, 0]);
    let right = i16::from_le_bytes([buffers.out[14], buffers.out[15]]);
    assert_eq!(right, 130, "le canal droit de la seconde voix est tu");
    Ok(())
}

/// Tue : une rampe d'entrée ignorée, ou comptée depuis le bloc plutôt
/// que depuis le clip.
#[test]
fn a_fade_in_ramps_from_the_start_of_its_clip() -> TestResult {
    let flat = source("plat", 100, 0)?;
    let path = std::env::temp_dir().join(format!("svarog-mix-haut-{}.pcm", std::process::id()));
    fs::write(&path, [0x00, 0x40, 0x00, 0x40].repeat(100))?;
    let high = Arc::new(Pcm::raw(&path)?);
    fs::remove_file(&path)?;
    let mut rising = voice(10, 30, 0);
    rising.rise = 4;
    let mix = Mix {
        voices: vec![(rising, high), (voice(0, 100, 0), flat)],
        stem: None,
        gain: 0,
    };
    let mut buffers = Buffers::new(6);
    let bytes = mix.block(10, 6, &mut buffers);
    assert_eq!(
        left(&buffers, bytes),
        [0, 4_096, 8_192, 12_288, 16_384, 16_384]
    );
    Ok(())
}

/// Tue : une somme qui déborde et se replie au lieu de s'écrêter, une
/// tige lue depuis le bloc plutôt que depuis le début de la timeline.
#[test]
fn a_sum_past_full_scale_clips_and_the_stem_reads_at_its_instant() -> TestResult {
    let path = std::env::temp_dir().join(format!("svarog-mix-fort-{}.pcm", std::process::id()));
    fs::write(&path, [0x00, 0x60, 0x00, 0x60].repeat(10))?;
    let loud = Arc::new(Pcm::raw(&path)?);
    fs::remove_file(&path)?;
    let mix = Mix {
        voices: vec![(voice(0, 10, 0), Arc::clone(&loud))],
        stem: Some(source("tige", 10, 1)?),
        gain: 0,
    };
    let mut buffers = Buffers::new(2);
    let bytes = mix.block(8, 2, &mut buffers);
    assert_eq!(left(&buffers, bytes), [24_584, 24_585]);
    let both = Mix {
        voices: vec![
            (voice(0, 10, 0), Arc::clone(&loud)),
            (voice(0, 10, 0), loud),
        ],
        stem: None,
        gain: 0,
    };
    let bytes = both.block(0, 2, &mut buffers);
    assert_eq!(left(&buffers, bytes), [32_767, 32_767]);
    Ok(())
}

/// Tue : un gain du master oublié, ou posé avant le mix des voix.
#[test]
fn the_master_gain_scales_the_whole_mix() -> TestResult {
    let mix = Mix {
        voices: vec![(voice(0, 4, 0), source("gain", 4, 100)?)],
        stem: None,
        gain: 602,
    };
    let mut buffers = Buffers::new(2);
    let bytes = mix.block(0, 2, &mut buffers);
    assert_eq!(
        left(&buffers, bytes),
        [0, 200],
        "6,02 dB doublent l'amplitude"
    );
    Ok(())
}
