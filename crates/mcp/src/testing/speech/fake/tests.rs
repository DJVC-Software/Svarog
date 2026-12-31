//! Le faux lui-même, jugé par ce qu'un autre que lui en lit : la taille et
//! l'en-tête du WAV comptés à la main, le catalogue par la règle du
//! domaine, la durée par ffprobe.

use std::process;
use std::time::Duration;

use svarog_media::{FfprobeProber, Prober};
use svarog_timeline::Ratio;

use super::*;
use crate::testing::{TestResult, Workspace, synth_dir};

fn fake(workspace: &Workspace) -> Result<Arc<FakeSynthesizer>, Box<dyn StdError>> {
    FakeSynthesizer::new(synth_dir(workspace.path()))
}

fn request(text: &str) -> Result<SynthRequest, Box<dyn StdError>> {
    let spec = AudioSpec {
        sample_rate: NonZeroU32::new(48_000).ok_or("fréquence nulle")?,
        channels: NonZeroU8::MIN,
        format: AudioFormat::Wav,
    };
    Ok(SynthRequest::new(
        text,
        VoiceId::new("faux-sr"),
        Ratio::default(),
        spec,
    )?)
}

/// Le faux écrit ce qu'il annonce : un WAV de 44 octets d'en-tête et une
/// demi-seconde de PCM 16 bits mono à 48 kHz, soit 48 000 octets de
/// données — compté ici à la main, pas relu des constantes du faux.
#[test]
fn the_fake_writes_the_wav_it_announces_and_counts_its_calls() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let output = fake.synthesize(request("Dobar dan")?)?;
    let bytes = fs::read(&output.path)?;
    assert_eq!(bytes.len(), 44 + 48_000);
    assert_eq!(bytes.get(..4), Some(&b"RIFF"[..]));
    assert_eq!(bytes.get(8..16), Some(&b"WAVEfmt "[..]));
    assert_eq!(bytes.get(24..28), Some(&48_000_u32.to_le_bytes()[..]));
    assert_eq!(output.duration, Timecode::new(1, 2)?);
    assert_eq!(output.cost.map(|cost| cost.units), Some(9));
    assert!(!output.path.starts_with(workspace.path()), "hors racines");
    fake.synthesize(request("Dobar dan")?)?;
    assert_eq!(fake.synthesized(), 2);
    Ok(())
}

/// Le catalogue du faux répond par la règle du domaine : `sr` rend la voix
/// `sr-Latn-RS`, pas la française.
#[test]
fn the_fake_catalog_answers_by_the_domain_rule() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let voices = fake.voices(&LanguageTag::parse("sr")?)?;
    let ids: Vec<&str> = voices.iter().map(|voice| voice.id.as_str()).collect();
    assert_eq!(ids, ["faux-sr"]);
    assert_eq!(fake.listed(), 1);
    Ok(())
}

/// Un décodeur qui n'est pas le faux lit le fichier du faux, à la durée
/// annoncée : c'est ce que `media_import` fera de la voix. Sans ffprobe,
/// rien n'est affirmé — sauf si `SVAROG_REQUIRE_FFMPEG` est posée, où le
/// saut est une erreur, comme pour les épreuves du rendu.
#[test]
fn ffprobe_reads_the_fake_wav_at_the_duration_it_announces() -> TestResult {
    let ffprobe = PathBuf::from("ffprobe");
    if process::Command::new(&ffprobe)
        .arg("-version")
        .output()
        .is_err()
    {
        if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
            return Err("ffprobe absent, et SVAROG_REQUIRE_FFMPEG est posée".into());
        }
        return Ok(());
    }
    let workspace = Workspace::new()?;
    let output = fake(&workspace)?.synthesize(request("Zdravo")?)?;
    let info = FfprobeProber::new(ffprobe, Duration::from_secs(30)).probe(&output.path)?;
    assert_eq!(info.duration, Timecode::new(1, 2)?);
    assert_eq!(info.streams.len(), 1, "{:?}", info.streams);
    Ok(())
}
