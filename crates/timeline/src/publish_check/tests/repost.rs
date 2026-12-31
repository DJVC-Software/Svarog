//! L'originalité, jugée sur les posts que Diffusion dit publiés.

use super::super::*;
use super::{TestResult, advice, at, brief, lay, timeline};

/// Un post publié depuis Svarog, venu ou non du projet ouvert.
fn post(same_project: bool, print: Option<&str>) -> Published {
    Published {
        network: "TikTok".to_owned(),
        day: "12/12/2026".to_owned(),
        same_project,
        print: print.map(str::to_owned),
    }
}

/// Un média `name` dont le contenu a l'identité `print`.
fn source(media: MediaId, name: &str, print: &str) -> Source {
    Source {
        media,
        name: name.to_owned(),
        synthesized: false,
        mark: None,
        print: Some(print.to_owned()),
    }
}

#[test]
fn without_word_from_diffusion_originality_is_not_checked() -> TestResult {
    let tip = advice(&timeline()?, &brief(Network::TikTok), Topic::Originality)?;
    assert_eq!(tip.verdict, Verdict::Unknown);
    Ok(())
}

#[test]
fn without_any_published_post_originality_is_not_checked() -> TestResult {
    let given = Brief {
        published: Some(&[]),
        ..brief(Network::TikTok)
    };
    let tip = advice(&timeline()?, &given, Topic::Originality)?;
    assert_eq!(tip.verdict, Verdict::Unknown);
    Ok(())
}

#[test]
fn a_media_that_is_a_published_file_is_a_repost() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = timeline.fresh()?;
    let clip = lay(&mut timeline, video, media, (4, 40))?;
    let sources = [source(media, "final.mp4", "7:aa:bb")];
    let published = [post(false, Some("7:aa:bb"))];
    let given = Brief {
        sources: &sources,
        published: Some(&published),
        ..brief(Network::Reels)
    };
    let tip = advice(&timeline, &given, Topic::Originality)?;
    assert_eq!(
        (tip.verdict, tip.at, tip.clips),
        (Verdict::Review, at(4)?, vec![clip])
    );
    assert!(tip.note.contains("TikTok du 12/12/2026"), "{}", tip.note);
    Ok(())
}

#[test]
fn a_project_already_published_asks_to_change_before_reposting() -> TestResult {
    let published = [post(true, None)];
    let given = Brief {
        published: Some(&published),
        ..brief(Network::Reels)
    };
    let tip = advice(&timeline()?, &given, Topic::Originality)?;
    assert_eq!(tip.verdict, Verdict::Review);
    Ok(())
}

#[test]
fn a_montage_unlike_every_published_post_is_original() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = timeline.fresh()?;
    lay(&mut timeline, video, media, (0, 40))?;
    let sources = [source(media, "rush.mp4", "9:cc:dd")];
    let published = [post(false, Some("7:aa:bb")), post(false, None)];
    let given = Brief {
        sources: &sources,
        published: Some(&published),
        ..brief(Network::TikTok)
    };
    let tip = advice(&timeline, &given, Topic::Originality)?;
    assert_eq!(tip.verdict, Verdict::Good);
    assert!(tip.note.contains("2 posts"), "{}", tip.note);
    Ok(())
}
