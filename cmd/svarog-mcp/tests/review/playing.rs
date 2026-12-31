//! La lecture du montage dans la fenêtre (SV-366), sur le vrai serveur et
//! le vrai lecteur : Espace fait rendre le projet de test par le
//! `svarog-mcp` de la fenêtre, puis ffmpeg en décode les images, qui se
//! suivent à l'écran, et le son, que le haut-parleur de l'épreuve écrit
//! (`shown.rs`). Une seconde lecture, le montage inchangé, ne rend rien.

use std::fs;
use std::time::Duration;

use egui::{Key, vec2};
use egui_kittest::Harness;
use svarog_review::{Phase, Reading};
use svarog_timeline::Timecode;

use super::shown::Shown;
use super::{Bounded, Site, TestResult, montage};

/// Ce qu'un rendu du projet de test attend au plus.
const RENDERING: Duration = Duration::from_secs(180);

/// L'image que la lecture montre : son instant et son rang.
fn still(shown: &Shown) -> Option<(Timecode, u64)> {
    let window = shown.harness.state().as_ref()?;
    window.playing().map(|(shot, rank)| (shot.at, rank))
}

/// Où en est la lecture.
fn reading(shown: &Shown) -> Option<Reading> {
    let window = shown.harness.state().as_ref()?;
    Some(window.review().playback().reading().clone())
}

/// La scène lue, puis Espace pressé : des images jusqu'à la première de la
/// lecture.
fn played(shown: &mut Shown) -> TestResult {
    shown.until(|shown| {
        let window = shown.harness.state().as_ref();
        window.is_some_and(|window| matches!(window.review().phase(), Phase::Attached(_)))
    })?;
    shown.harness.key_press(Key::Space);
    shown.until_within(RENDERING, |shown| still(shown).is_some())
}

/// LE CRITÈRE : Espace lit le montage depuis la tête de lecture, image et
/// son. Les images montrées se suivent, de plus en plus tard dans le
/// montage, et leur rang croît ; le haut-parleur a reçu du son qui n'est
/// pas du silence ; Espace arrête la lecture. Relancée, le montage
/// inchangé, elle part sans que le serveur rende quoi que ce soit : le
/// journal de la fenêtre ne compte que les huit rendus de la première
/// lecture — les sept morceaux de l'image (SV-449 : onze secondes, des
/// bornes calées sur les coupes et jamais dans les deux fondus) et le
/// son (SV-412), que la fenêtre lit sans assemblage (SV-454).
///
/// Les mutations qu'elle tue : la tête de lecture jamais avancée
/// (`window/deck.rs`) ; le son jamais branché sur le haut-parleur
/// (`player.rs`) ; l'empreinte tirée d'autre chose que le montage
/// (`crates/mcp/src/tools/preview/play/take.rs`).
#[test]
fn space_plays_the_montage_with_successive_images_and_sound() -> TestResult {
    let site = Site::new("lecture")?;
    if !montage::write(&site, "space_plays_the_montage")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let builder = Harness::builder().with_size(vec2(1_600.0, 900.0));
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    played(&mut shown)?;
    let (first_at, first_rank) = still(&shown).ok_or("aucune image")?;
    shown.until(|shown| still(shown).is_some_and(|(_, rank)| rank >= first_rank + 10))?;
    let (later_at, _) = still(&shown).ok_or("aucune image")?;
    assert!(later_at > first_at, "{later_at} après {first_at}");
    assert!(shown.shows("lecture"));
    // Le son ne part qu'avec la première image (SV-454), et l'épreuve
    // avance ses images plus vite que l'horloge : il lui faut le temps
    // d'arriver au haut-parleur.
    let arrived = |shown: &Shown| fs::metadata(&shown.heard).is_ok_and(|file| file.len() > 48_000);
    shown.until(arrived)?;
    shown.harness.key_press(Key::Space);
    shown.harness.step();
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    let heard = fs::read(&shown.heard)?;
    assert!(heard.iter().any(|byte| *byte != 0), "un son tout silence");
    played(&mut shown)?;
    let launched = || -> usize {
        let journal = fs::read_to_string(site.dir.join(Shown::JOURNAL)).unwrap_or_default();
        journal.matches("rendu lancé").count()
    };
    // La lecture part au premier morceau prêt : les derniers se rendent
    // peut-être encore.
    shown.until_within(RENDERING, |_| launched() >= 8)?;
    assert_eq!(launched(), 8);
    Ok(())
}
