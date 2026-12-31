//! Le nom d'une phrase et son rangement, sans serveur ni moteur.

use std::error::Error as StdError;
use std::num::{NonZeroU8, NonZeroU32};

use svarog_speech::{AudioSpec, VoiceId};
use svarog_timeline::{Ratio, Timecode};

use super::*;
use crate::testing::TestResult;

mod storing;

/// Une requête en WAV 48 kHz mono, la forme que l'outil demande.
fn request(text: &str, voice: &str, speed: Ratio) -> Result<SynthRequest, Box<dyn StdError>> {
    let spec = AudioSpec {
        sample_rate: NonZeroU32::new(48_000).ok_or("fréquence nulle")?,
        channels: NonZeroU8::MIN,
        format: AudioFormat::Wav,
    };
    Ok(SynthRequest::new(text, VoiceId::new(voice), speed, spec)?)
}

/// Le nom de la phrase, tel que l'étagère le donne.
fn named(provider: &Provider, request: &SynthRequest) -> String {
    Shelf::beside(Path::new("/projet.svarog"), provider, request).stem
}

/// Un fichier rendu par un moteur, sous `dir`, à la forme `format`.
fn rendered(dir: &Path, format: AudioFormat) -> Result<SynthOutput, Box<dyn StdError>> {
    fs::create_dir_all(dir)?;
    let path = dir.join("rendu.bin");
    fs::write(&path, b"une phrase")?;
    Ok(SynthOutput {
        path,
        spec: AudioSpec {
            sample_rate: NonZeroU32::new(44_100).ok_or("fréquence nulle")?,
            channels: NonZeroU8::MIN,
            format,
        },
        duration: Timecode::new(1, 1)?,
        cost: None,
    })
}

/// Le nom d'une phrase est la promesse de ne pas la repayer : il ne doit
/// changer ni d'une version de Rust à l'autre, ni d'une version du
/// serveur à l'autre.
///
/// La valeur attendue ne vient pas de ce code : elle a été calculée à
/// l'écriture de cette épreuve par une implémentation de BLAKE3 écrite à
/// part, d'après sa spécification, et vérifiée sur les vecteurs publiés
/// pour `""` et `"abc"`. Elle hache `svarog-voix-1`, puis chaque champ
/// précédé de sa longueur en `u64` petit-boutiste : `eleven_labs`,
/// `21m00Tcm4TlvDq8ikWAM`, `1/1`, `48000/1/wav`, `Dobar dan`.
///
/// Si elle tombe, chaque voix déjà rangée cesse d'être retrouvée et se
/// repaie : changer l'encodage demande de changer `ENCODING`, et cette
/// valeur avec, en le sachant.
#[test]
fn the_name_of_a_phrase_does_not_change_from_one_version_to_the_next() -> TestResult {
    let phrase = request("Dobar dan", "21m00Tcm4TlvDq8ikWAM", Ratio::default())?;
    assert_eq!(
        named(&Provider::ElevenLabs, &phrase),
        "cf0b4a3ca40736a96bca8c6456b48934"
    );
    Ok(())
}

/// Chaque part de ce qui fait dire la phrase change son nom ; la même
/// vitesse écrite autrement ne le change pas.
#[test]
fn each_part_of_the_request_changes_the_name() -> TestResult {
    let one = Ratio::default();
    let base = named(&Provider::ElevenLabs, &request("Dobar dan", "v", one)?);
    let others = [
        named(&Provider::GoogleTts, &request("Dobar dan", "v", one)?),
        named(&Provider::ElevenLabs, &request("Dobar dan.", "v", one)?),
        named(&Provider::ElevenLabs, &request("Dobar dan", "w", one)?),
        named(
            &Provider::ElevenLabs,
            &request("Dobar dan", "v", Ratio::new(11, 10)?)?,
        ),
        named(
            &Provider::Other("a".to_owned()),
            &request("Dobar dan", "v", one)?,
        ),
    ];
    for other in &others {
        assert_ne!(other, &base);
    }
    let same = named(
        &Provider::ElevenLabs,
        &request("Dobar dan", "v", Ratio::new(2, 2)?)?,
    );
    assert_eq!(same, base, "« 2/2 » est « 1/1 »");
    assert_eq!(base.len(), 32);
    assert!(base.bytes().all(|byte| byte.is_ascii_hexdigit()));
    Ok(())
}

/// Un champ ne déborde pas sur son voisin : la voix « ab » et le texte « c »
/// ne disent pas la phrase de la voix « a » et du texte « bc ».
#[test]
fn a_boundary_between_two_fields_cannot_be_shifted() -> TestResult {
    let one = Ratio::default();
    assert_ne!(
        named(&Provider::Piper, &request("c", "ab", one)?),
        named(&Provider::Piper, &request("bc", "a", one)?)
    );
    Ok(())
}
