//! Ranger de vrais sons (SV-489), sur des sons tirés de `lavfi` par
//! ffmpeg : un la entouré de silence, et ce que la bibliothèque en garde.
//!
//! Sans ffmpeg, ces tests ne vérifient rien et passent ; sous
//! `SVAROG_REQUIRE_FFMPEG`, son absence est un échec.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use super::{TestResult, scratch};
use crate::sfx::{ShelfReport, Shelving, catalog, shelve, sources};

/// Ce qu'un dossier montre de chaque fichier : son chemin, ses octets et
/// sa date de modification.
type Seen = Vec<(PathBuf, Vec<u8>, SystemTime)>;

/// Un la de `level` (amplitude), d'une demi-seconde, entre une seconde de
/// silence avant et une après : trois secondes en tout, écrites en `path`.
/// Faux sans ffmpeg, s'il n'est pas exigé.
fn padded_tone(path: &Path, level: f32) -> Result<bool, Box<dyn StdError>> {
    let source = format!("aevalsrc='if(between(t,1,1.5),{level}*sin(2*PI*440*t),0)':s=48000:d=3");
    let run = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", &source])
        .arg(path)
        .stdin(Stdio::null())
        .status();
    match run {
        Ok(status) if status.success() => Ok(true),
        Ok(status) => Err(format!("ffmpeg : {status}").into()),
        Err(_) if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() => {
            Err("ffmpeg manque, et SVAROG_REQUIRE_FFMPEG est posée".into())
        }
        Err(_) => Ok(false),
    }
}

/// Un dossier source et une bibliothèque, sous `label` ; `None` sans
/// ffmpeg. Le dossier porte `porte.wav` et `choc.flac`.
fn workbench(label: &str) -> Result<Option<(PathBuf, PathBuf)>, Box<dyn StdError>> {
    let root = scratch(label)?;
    let (pack, library) = (root.join("pack"), root.join("Bruitages"));
    fs::create_dir_all(&pack)?;
    if !padded_tone(&pack.join("porte.wav"), 0.5)? {
        return Ok(None);
    }
    padded_tone(&pack.join("choc.flac"), 0.25)?;
    Ok(Some((pack, library)))
}

/// Le dossier `pack` rangé sous `name` dans `library`.
fn shelved(pack: &Path, library: &Path, name: &str) -> Result<ShelfReport, Box<dyn StdError>> {
    let request = Shelving {
        ffmpeg: Path::new("ffmpeg"),
        library,
        name,
        timeout: Duration::from_secs(60),
    };
    Ok(shelve(&request, &sources(pack)?)?)
}

/// La plus grande valeur absolue des échantillons 16 bits d'un WAV écrit
/// par la bibliothèque, son en-tête de 44 octets sauté.
fn peak_of(path: &Path) -> Result<u16, Box<dyn StdError>> {
    let bytes = fs::read(path)?;
    let (samples, _) = bytes.get(44..).ok_or("WAV tronqué")?.as_chunks::<2>();
    let peak = samples
        .iter()
        .map(|two| i16::from_le_bytes(*two).unsigned_abs());
    Ok(peak.max().unwrap_or(0))
}

/// LE CRITÈRE : un son entouré d'une seconde de silence de chaque côté
/// n'en garde que ses marges, quelques millisecondes.
#[test]
fn a_sound_with_silence_around_loses_that_silence() -> TestResult {
    let Some((pack, library)) = workbench("silence")? else {
        return Ok(());
    };
    let report = shelved(&pack, &library, "porte")?;
    let seconds: Vec<f64> = report
        .shelved
        .iter()
        .map(|kept| {
            kept.duration
                .to_string()
                .trim_start_matches("00:00:")
                .parse()
        })
        .collect::<Result<_, _>>()?;
    assert_eq!(seconds.len(), 2, "{report:?}");
    // Une demi-seconde de son, 25 ms de marges : rien de la seconde de
    // silence de chaque côté.
    assert!(
        seconds.iter().all(|s| (0.5..0.6).contains(s)),
        "{seconds:?}"
    );
    Ok(())
}

/// LE CRITÈRE : la crête d'une variante rangée est à -1 dBFS, et la
/// réponse dit celle de la source, -6 dB pour un la d'amplitude 0,5.
#[test]
fn the_peak_is_brought_to_minus_one_dbfs() -> TestResult {
    let Some((pack, library)) = workbench("crete")? else {
        return Ok(());
    };
    let report = shelved(&pack, &library, "porte")?;
    // -1 dBFS en 16 bits : 10^(-1/20) × 32 767, calculé ici, pas relu.
    let expected = 10_f64.powf(-1.0 / 20.0) * 32_767.0;
    for kept in &report.shelved {
        let peak = f64::from(peak_of(&kept.file)?);
        assert!((peak - expected).abs() <= 2.0, "{peak} pour {kept:?}");
    }
    let porte = report
        .shelved
        .iter()
        .find(|kept| kept.source.ends_with("porte.wav"))
        .ok_or("porte absente")?;
    assert!((porte.peak_db + 6.02).abs() < 0.1, "{porte:?}");
    Ok(())
}

/// LE CRITÈRE : le même dossier rangé deux fois sous le même nom numérote
/// à la suite, sans rien écraser.
#[test]
fn a_second_import_numbers_after_the_first() -> TestResult {
    let Some((pack, library)) = workbench("suite")? else {
        return Ok(());
    };
    let first = shelved(&pack, &library, "porte")?;
    let second = shelved(&pack, &library, "porte")?;
    let names = |report: &ShelfReport| -> Vec<String> {
        let files = report
            .shelved
            .iter()
            .filter_map(|kept| kept.file.file_name());
        files.map(|f| f.to_string_lossy().into_owned()).collect()
    };
    assert_eq!(names(&first), ["porte-001-choc.wav", "porte-002-porte.wav"]);
    assert_eq!(
        names(&second),
        ["porte-003-choc.wav", "porte-004-porte.wav"]
    );
    let ranks: Vec<usize> = second.shelved.iter().map(|kept| kept.variant).collect();
    assert_eq!(ranks, [3, 4]);
    let listed = catalog(&library)?;
    let porte = listed.iter().find(|sound| sound.name == "porte");
    assert_eq!(porte.map(|sound| sound.variants.len()), Some(4));
    Ok(())
}

/// LE CRITÈRE : le dossier source garde les mêmes fichiers, aux mêmes
/// octets et à la même date de modification.
#[test]
fn the_source_folder_is_left_untouched() -> TestResult {
    let Some((pack, library)) = workbench("intact")? else {
        return Ok(());
    };
    let state = |dir: &Path| -> Result<Seen, Box<dyn StdError>> {
        let mut seen = Vec::new();
        for path in sources(dir)? {
            seen.push((
                path.clone(),
                fs::read(&path)?,
                fs::metadata(&path)?.modified()?,
            ));
        }
        Ok(seen)
    };
    let before = state(&pack)?;
    shelved(&pack, &library, "porte")?;
    assert_eq!(state(&pack)?, before);
    Ok(())
}

/// LE CRITÈRE : un fichier qui n'est pas du son, ou qui en porte
/// l'extension sans l'être, est refusé avec sa raison, et les autres sont
/// rangés.
#[test]
fn a_file_that_is_not_audio_is_declined_without_breaking_the_batch() -> TestResult {
    let Some((pack, library)) = workbench("refus")? else {
        return Ok(());
    };
    fs::write(pack.join("notes.txt"), "pas un son")?;
    fs::write(pack.join("faux.wav"), "pas un son non plus")?;
    let report = shelved(&pack, &library, "porte")?;
    let declined: Vec<&str> = report
        .declined
        .iter()
        .filter_map(|refused| refused.source.file_name()?.to_str())
        .collect();
    assert_eq!(declined, ["faux.wav", "notes.txt"], "{report:?}");
    assert!(
        report
            .declined
            .iter()
            .all(|refused| !refused.reason.is_empty()),
        "{report:?}"
    );
    assert_eq!(report.shelved.len(), 2, "{report:?}");
    Ok(())
}

/// Un nom hors de la règle des identifiants est refusé avant toute
/// écriture.
#[test]
fn a_name_with_spaces_is_refused_before_writing() -> TestResult {
    let library = scratch("nom")?.join("Bruitages");
    let request = Shelving {
        ffmpeg: Path::new("ffmpeg"),
        library: &library,
        name: "Porte qui claque",
        timeout: Duration::from_secs(1),
    };
    assert!(shelve(&request, &[]).is_err());
    assert!(!library.exists());
    Ok(())
}
