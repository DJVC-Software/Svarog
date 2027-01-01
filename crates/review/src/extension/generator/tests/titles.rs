//! Le paquet `titres` du dépôt (SV-535) : ses quatre titres se chargent et
//! rendent pour de vrai sur un fond transparent, et un poste sans pycairo
//! reçoit la phrase qui dit comment l'installer.

use std::error::Error as StdError;
use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use super::example::{Example, cairo};
use super::{TestResult, scratch};

/// Les alphas d'un PNG RVBA, un par pixel.
fn alphas(path: &Path) -> Result<Vec<u8>, Box<dyn StdError>> {
    let decoder = png::Decoder::new(BufReader::new(File::open(path)?));
    let mut reader = decoder.read_info()?;
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("PNG trop grand")?];
    let info = reader.next_frame(&mut buffer)?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!("{} n'est pas en RVBA 8 bits", path.display()).into());
    }
    buffer.truncate(info.buffer_size());
    let (pixels, _) = buffer.as_chunks::<4>();
    Ok(pixels.iter().map(|pixel| pixel[3]).collect())
}

/// Combien de pixels ont l'alpha `value`.
fn counted(alphas: &[u8], value: u8) -> usize {
    alphas
        .iter()
        .map(|&alpha| usize::from(alpha == value))
        .sum()
}

/// LE CRITÈRE : les quatre titres du paquet rendent chacun une seconde ;
/// la première image est vide et transparente, celle du milieu montre le
/// titre sans peindre le fond.
#[tokio::test]
async fn the_four_titles_render_over_a_transparent_background() -> TestResult {
    let example = Example::load("titres")?;
    assert_eq!(
        example.ids(),
        ["bandeau", "ouverture", "compteur", "abonne"]
    );
    if !cairo() {
        return Ok(());
    }
    let root = scratch("titres")?;
    for spec in &example.manifest.generators {
        let output = example.rendered(spec, "1", &root).await?;
        assert_eq!(
            fs::read_dir(&output)?.count(),
            30,
            "{} : 1 s à 30 i/s",
            spec.id
        );
        let first = alphas(&output.join("00001.png"))?;
        assert!(
            first.iter().all(|&alpha| alpha == 0),
            "{} : l'entrée part de rien",
            spec.id
        );
        let middle = alphas(&output.join("00015.png"))?;
        let opaque = counted(&middle, u8::MAX);
        let clear = counted(&middle, 0);
        assert!(
            opaque > 50,
            "{} : le titre se voit ({opaque} pixels)",
            spec.id
        );
        assert!(
            clear > middle.len() / 2,
            "{} : le fond reste transparent",
            spec.id
        );
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

/// Vrai si `python3` se lance sur ce poste.
fn python() -> bool {
    Command::new("python3")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// La sortie de `main.py` lancé sur une demande du bandeau vers
/// `output`, avec `shadow` devant les modules du système.
fn launched(dir: &Path, shadow: &Path, output: &Path) -> Result<Output, Box<dyn StdError>> {
    let asked = serde_json::json!({
        "svarog_generator": 1, "generator": "bandeau", "values": {},
        "output_dir": output, "output": "video_alpha", "duration": "1/1",
        "frame_rate": "30/1", "frames": 30, "width": 320, "height": 180,
    });
    let mut child = Command::new("python3")
        .arg("main.py")
        .current_dir(dir)
        .env("PYTHONPATH", shadow)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("entrée absente")?;
    writeln!(input, "{asked}")?;
    drop(input);
    Ok(child.wait_with_output()?)
}

/// Un poste sans pycairo, simulé par un module `cairo` qui refuse de
/// s'importer, placé devant celui du système par `PYTHONPATH`.
#[test]
fn without_pycairo_the_failure_says_how_to_install_it() -> TestResult {
    if !python() {
        return Ok(());
    }
    let example = Example::load("titres")?;
    let root = scratch("titres-sans-cairo")?;
    let fake = root.join("sans").join("cairo");
    fs::create_dir_all(&fake)?;
    fs::write(fake.join("__init__.py"), "raise ImportError('absent')\n")?;
    let output = root.join("sortie");
    fs::create_dir_all(&output)?;
    let done = launched(&example.dir, &root.join("sans"), &output)?;
    assert!(!done.status.success(), "la génération échoue");
    let said: serde_json::Value = serde_json::from_slice(&done.stdout)?;
    let reason = said["error"].as_str().unwrap_or_default();
    assert!(reason.starts_with("pycairo manque"), "{reason}");
    assert!(reason.contains("pip install --user pycairo"), "{reason}");
    assert_eq!(fs::read_dir(&output)?.count(), 0, "rien d'écrit");
    fs::remove_dir_all(root)?;
    Ok(())
}
