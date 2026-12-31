//! La bibliothèque sur le disque : ce que [`fill`] écrit, ce que
//! [`catalog`] lit, et ce qu'un son déposé y change. Ce que chaque son
//! vaut à l'oreille, mesuré, est dans `tests/sound.rs`.

use std::error::Error as StdError;
use std::fs;
use std::path::PathBuf;

use super::{catalog, fill, generated};

mod shelving;
mod sound;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les quinze noms que le ticket demande, recopiés à la main.
const NAMES: [&str; 15] = [
    "boing",
    "boom",
    "click",
    "ding",
    "downlifter",
    "glitch",
    "impact",
    "pop",
    "riser",
    "rumble",
    "scratch",
    "sizzle",
    "swoosh",
    "thud",
    "whoosh",
];

fn scratch(label: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-sfx-{label}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// LE CRITÈRE : un dossier vide reçoit les quinze noms, chacun dans son
/// dossier et en plusieurs variantes, sans que le dépôt porte un seul son.
#[test]
fn a_fresh_folder_gets_every_name_with_several_variants() -> TestResult {
    let dir = scratch("fresh")?;
    fill(&dir)?;
    let sounds = catalog(&dir)?;
    let folders = NAMES.iter().all(|name| dir.join(name).is_dir());
    fs::remove_dir_all(&dir)?;
    let names: Vec<&str> = sounds.iter().map(|sound| sound.name.as_str()).collect();
    assert_eq!(names, NAMES);
    assert!(folders, "un dossier par nom");
    assert!(
        sounds.iter().all(|sound| sound.variants.len() >= 3),
        "{sounds:?}"
    );
    Ok(())
}

/// Deux générations, dans deux dossiers, rendent les mêmes octets.
#[test]
fn two_generations_write_the_same_bytes() -> TestResult {
    let (first, second) = (scratch("det-a")?, scratch("det-b")?);
    fill(&first)?;
    fill(&second)?;
    let mut differing = Vec::new();
    for sound in catalog(&first)? {
        for path in &sound.variants {
            let twin = second
                .join(&sound.name)
                .join(path.file_name().ok_or("sans nom")?);
            if fs::read(path)? != fs::read(&twin)? {
                differing.push(twin);
            }
        }
    }
    fs::remove_dir_all(&first)?;
    fs::remove_dir_all(&second)?;
    assert!(differing.is_empty(), "{differing:?}");
    Ok(())
}

/// La mutation qu'il tue : des variantes semées pareil, quatre fichiers
/// du même son.
#[test]
fn the_variants_of_a_name_differ() {
    for name in NAMES {
        let variants: Vec<Option<Vec<u8>>> = (1..=4).map(|rank| generated(name, rank)).collect();
        for (index, variant) in variants.iter().enumerate() {
            assert!(variant.is_some(), "{name} {index}");
            assert!(
                !variants[..index].contains(variant),
                "{name} : {index} répète"
            );
        }
    }
}

/// Un son déposé dans le dossier d'un nom en devient la dernière
/// variante, sans décaler les générées ; un dossier neuf est un nom neuf ;
/// un fichier caché ou qui n'est pas du son est tu.
#[test]
fn a_dropped_file_adds_a_variant_after_the_generated_ones() -> TestResult {
    let dir = scratch("depose")?;
    fill(&dir)?;
    fs::write(dir.join("whoosh").join("air.wav"), b"")?;
    fs::write(dir.join("whoosh").join(".brouillon.wav"), b"")?;
    fs::write(dir.join("whoosh").join("notes.txt"), b"")?;
    fs::create_dir_all(dir.join("claquement"))?;
    fs::write(dir.join("claquement").join("porte.flac"), b"")?;
    fs::write(dir.join("cloche-2.mp3"), b"")?;
    let sounds = catalog(&dir)?;
    fs::remove_dir_all(&dir)?;
    let files = |name: &str| -> Vec<String> {
        sounds
            .iter()
            .find(|sound| sound.name == name)
            .map(|sound| {
                let names = sound.variants.iter().filter_map(|path| path.file_name());
                names
                    .map(|file| file.to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    let whoosh = [
        "whoosh-1.wav",
        "whoosh-2.wav",
        "whoosh-3.wav",
        "whoosh-4.wav",
        "air.wav",
    ];
    assert_eq!(files("whoosh"), whoosh);
    assert_eq!(files("claquement"), ["porte.flac"]);
    assert_eq!(files("cloche"), ["cloche-2.mp3"]);
    Ok(())
}

/// Un fichier retouché n'est pas écrasé, et une variante retirée ne
/// revient pas tant que les recettes sont les mêmes.
#[test]
fn filling_again_overwrites_nothing_and_restores_nothing() -> TestResult {
    let dir = scratch("refait")?;
    fill(&dir)?;
    let edited = dir.join("pop").join("pop-1.wav");
    fs::write(&edited, b"retouche")?;
    fs::remove_file(dir.join("pop").join("pop-2.wav"))?;
    fill(&dir)?;
    let kept = fs::read(&edited)?;
    let restored = dir.join("pop").join("pop-2.wav").exists();
    fs::remove_dir_all(&dir)?;
    assert_eq!(kept, b"retouche");
    assert!(!restored, "la variante retirée est revenue");
    Ok(())
}

#[test]
fn a_missing_folder_lists_nothing() -> TestResult {
    assert!(catalog(std::path::Path::new("/nonexistent/Bruitages"))?.is_empty());
    Ok(())
}
