//! La voix de test au texte connu : chaque mot dit à part par flite, la
//! synthèse vocale que `lavfi` porte dans ffmpeg, rogné à son premier et
//! à son dernier échantillon audible, puis mis bout à bout avec des
//! pauses courtes. Le vrai début de chaque mot est donc connu à
//! l'échantillon : c'est là qu'il est posé. Rien n'est dans le dépôt, la
//! voix s'écrit sous la cible.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::process::Command;

/// La fréquence de la voix écrite.
const RATE: usize = 16_000;
/// Ce qu'un échantillon doit dépasser pour être entendu : −35 dBFS.
const AUDIBLE: u16 = 600;

/// Un texte d'une minute dite, de mots courants.
pub const TEXT: &str = "Every morning the old baker opens his small shop before the sun \
    rises over the hills. He lights the oven, mixes flour with water and salt, and waits for \
    the dough to grow. The first customers are usually fishermen coming back from the harbor, \
    tired and hungry after a long night at sea. They buy warm bread, talk about the weather, \
    and laugh at the same stories every day. Later, children stop by on their way to school, \
    hoping for a sweet roll or a piece of cake. The baker knows every name in the village, and \
    every family knows his bread. When the evening comes, he cleans the tables, counts the \
    coins, and goes home to rest.";

/// La voix de [`TEXT`] écrite en WAV 16 kHz mono à `output`, et le vrai
/// début de chaque mot, en secondes ; sa durée en secondes.
pub fn write(output: &Path) -> Result<(Vec<f64>, f64), Box<dyn StdError>> {
    let mut samples = vec![0_i16; RATE / 2];
    let mut starts = Vec::new();
    for (rank, word) in TEXT.split_whitespace().enumerate() {
        let spoken = spoken(word, output)?;
        let said = audible(&spoken);
        #[expect(clippy::cast_precision_loss, reason = "une mesure")]
        starts.push(samples.len() as f64 / RATE as f64);
        samples.extend_from_slice(said);
        // Une respiration après une ponctuation, une pause de 100 à
        // 200 ms entre deux mots.
        let pause = if word.ends_with([',', '.']) {
            RATE * 35 / 100
        } else {
            RATE / 10 + rank % 3 * RATE / 20
        };
        samples.extend(std::iter::repeat_n(0, pause));
    }
    fs::write(output, wav(&samples))?;
    #[expect(clippy::cast_precision_loss, reason = "une mesure")]
    let seconds = samples.len() as f64 / RATE as f64;
    Ok((starts, seconds))
}

/// `word` dit par flite, en échantillons 16 bits à 16 kHz.
fn spoken(word: &str, beside: &Path) -> Result<Vec<i16>, Box<dyn StdError>> {
    let letters: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
    let raw = beside.with_extension("raw");
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!("flite=text={letters}:voice=slt"))
        .args(["-ar", "16000", "-ac", "1", "-f", "s16le"])
        .arg(&raw)
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg (flite) a refusé « {letters} » : {status}").into());
    }
    let bytes = fs::read(&raw)?;
    Ok(bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect())
}

/// `samples` du premier au dernier échantillon audible.
fn audible(samples: &[i16]) -> &[i16] {
    let loud = |sample: &i16| sample.unsigned_abs() > AUDIBLE;
    let first = samples.iter().position(loud).unwrap_or(0);
    let last = samples.iter().rposition(loud).map_or(first, |at| at + 1);
    &samples[first..last]
}

/// Un WAV PCM 16 bits mono à 16 kHz.
fn wav(samples: &[i16]) -> Vec<u8> {
    let data = u32::try_from(samples.len() * 2).unwrap_or(u32::MAX);
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&16_000_u32.to_le_bytes());
    bytes.extend_from_slice(&32_000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}
