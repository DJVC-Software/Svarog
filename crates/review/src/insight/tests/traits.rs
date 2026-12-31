//! Un post gardé réduit à ses facteurs : l'instant, le texte, la vidéo
//! venue de Svarog et les étiquettes, la main passant devant les indices.

use crate::buffer::tests::{account, post, survey};
use crate::insight::catalog::Catalog;
use crate::insight::engine::{Factor, Sample};
use crate::insight::labels::{Axis, Tags};
use crate::insight::project::Video;
use crate::insight::traits::samples;
use crate::insight::{Archive, Link};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Vendredi 15 janvier 2027, 9 h à Paris.
const AT: i64 = 1_800_000_000;

/// L'archive d'un seul post, `p-1`, de texte `text`.
fn archive(text: &str) -> Archive {
    let mut one = post("tt", AT, 100.0, 1.0);
    one.sheet.id = "p-1".into();
    one.sheet.text = text.into();
    let mut archive = Archive::default();
    archive.record(&survey(AT + 3_600, Vec::new(), vec![one]));
    archive
}

fn reduced(archive: &Archive) -> Result<Sample, Box<dyn std::error::Error>> {
    let catalog = Catalog::shipped()?;
    let found = samples(archive, &[account("tt", "tiktok")], &catalog);
    Ok(found.into_iter().next().ok_or("aucun post")?)
}

fn levels(sample: &Sample, factor: Factor) -> Vec<&str> {
    sample
        .traits
        .iter()
        .filter(|found| found.factor == factor)
        .map(|found| found.level.as_str())
        .collect()
}

#[test]
fn a_post_carries_its_network_and_its_paris_slot() -> TestResult {
    let sample = reduced(&archive("Bonjour"))?;
    assert_eq!(sample.network, "tiktok");
    assert_eq!(sample.level(Factor::Weekday), Some("vendredi"));
    assert_eq!(sample.level(Factor::Hour), Some("9–12 h"));
    assert_eq!(sample.level(Factor::Slot), Some("vendredi 9–12 h"));
    Ok(())
}

#[test]
fn the_text_gives_its_length_hashtags_and_telling_words() -> TestResult {
    let sample = reduced(&archive(
        "Alors la recette secrète des crêpes #cuisine #Crepes",
    ))?;
    assert_eq!(
        levels(&sample, Factor::Length),
        ["court (moins de 80 caractères)"]
    );
    assert_eq!(levels(&sample, Factor::HashtagCount), ["1 à 3"]);
    assert_eq!(
        levels(&sample, Factor::Hashtag),
        ["#cuisine", "#crepes"],
        "dans leur ordre, en minuscules"
    );
    assert_eq!(
        levels(&sample, Factor::Word),
        ["crêpes", "recette", "secrète"]
    );
    Ok(())
}

#[test]
fn a_post_published_from_svarog_brings_what_its_video_holds() -> TestResult {
    let mut archive = archive("Bonjour");
    let video = Video {
        series: "Negronis".into(),
        seconds: 21.0,
        cuts_per_minute: 25.0,
        subtitles: true,
        ..Video::default()
    };
    archive.link(vec![Link {
        post: "p-1".into(),
        file: "final.mp4".into(),
        video: Some(video),
        print: None,
    }]);
    let sample = reduced(&archive)?;
    assert_eq!(levels(&sample, Factor::Duration), ["15 à 30 s"]);
    assert_eq!(levels(&sample, Factor::Cuts), ["20 à 40 coupes/min"]);
    assert_eq!(levels(&sample, Factor::Subtitles), ["avec"]);
    assert_eq!(levels(&sample, Factor::Music), ["sans"]);
    assert_eq!(levels(&sample, Factor::Series), ["Negronis"]);
    Ok(())
}

#[test]
fn a_hand_label_replaces_the_guessed_one() -> TestResult {
    let mut archive = archive("Pourquoi tes pâtes collent toujours ?");
    assert_eq!(levels(&reduced(&archive)?, Factor::Hook), ["question"]);
    let mut tags = Tags::default();
    tags.set(Axis::Hook, Some("pov".into()));
    archive.relabel(|labels| {
        labels.hand.insert("p-1".into(), tags);
    });
    assert_eq!(levels(&reduced(&archive)?, Factor::Hook), ["pov"]);
    Ok(())
}
