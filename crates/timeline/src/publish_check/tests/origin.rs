//! Le filigrane et la déclaration IA, jugés sur les médias du montage.

use super::super::*;
use super::{TestResult, advice, at, brief, lay, timeline};

#[test]
fn a_media_named_after_another_platform_may_carry_its_watermark() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = timeline.fresh()?;
    let clip = lay(&mut timeline, video, media, (10, 30))?;
    let sources = [Source {
        media,
        name: "snaptik_1234.mp4".to_owned(),
        synthesized: false,
        mark: None,
        print: None,
    }];
    let reels = Brief {
        sources: &sources,
        ..brief(Network::Reels)
    };
    let tip = advice(&timeline, &reels, Topic::Watermark)?;
    assert_eq!(
        (tip.verdict, tip.at, tip.clips),
        (Verdict::Review, at(10)?, vec![clip])
    );
    let tiktok = Brief {
        network: Network::TikTok,
        ..reels
    };
    assert_eq!(
        advice(&timeline, &tiktok, Topic::Watermark)?.verdict,
        Verdict::Good
    );
    Ok(())
}

#[test]
fn a_synthesized_voice_in_the_montage_asks_for_the_ai_label() -> TestResult {
    let mut timeline = timeline()?;
    let voice = timeline.add_track(TrackKind::Audio, "Voix")?;
    let media = timeline.fresh()?;
    let clip = lay(&mut timeline, voice, media, (4, 30))?;
    let sources = [Source {
        media,
        name: "phrase.wav".to_owned(),
        synthesized: true,
        mark: None,
        print: None,
    }];
    let given = Brief {
        sources: &sources,
        ..brief(Network::TikTok)
    };
    let tip = advice(&timeline, &given, Topic::AiLabel)?;
    assert_eq!((tip.verdict, tip.clips), (Verdict::Review, vec![clip]));
    assert_eq!(
        advice(&timeline, &brief(Network::TikTok), Topic::AiLabel)?.verdict,
        Verdict::Good
    );
    Ok(())
}

/// Un clip d'une piste marquée synthétique demande la déclaration IA,
/// sans qu'aucun média ne le soit (SV-474).
#[test]
fn a_clip_on_a_synthetic_track_asks_for_the_ai_label() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "Rendu 3D")?;
    let media = timeline.fresh()?;
    let clip = lay(&mut timeline, video, media, (0, 30))?;
    let tip = advice(&timeline, &brief(Network::TikTok), Topic::AiLabel)?;
    assert_eq!(tip.verdict, Verdict::Good);
    timeline.track_mut(video).ok_or("piste")?.synthetic = true;
    let tip = advice(&timeline, &brief(Network::TikTok), Topic::AiLabel)?;
    assert_eq!((tip.verdict, tip.clips), (Verdict::Review, vec![clip]));
    Ok(())
}

/// Un média dont les métadonnées trahissent `TikTok` : le conseil le dit
/// pour Reels, pas pour `TikTok`, et cite la trace lue.
#[test]
fn a_media_whose_metadata_names_another_platform_may_carry_its_watermark() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = timeline.fresh()?;
    let clip = lay(&mut timeline, video, media, (0, 30))?;
    let sources = [Source {
        media,
        name: "plan.mp4".to_owned(),
        synthesized: false,
        mark: Some(Mark {
            network: Some(Network::TikTok),
            trace: "le commentaire de TikTok".to_owned(),
        }),
        print: None,
    }];
    let reels = Brief {
        sources: &sources,
        ..brief(Network::Reels)
    };
    let tip = advice(&timeline, &reels, Topic::Watermark)?;
    assert_eq!((tip.verdict, tip.clips), (Verdict::Review, vec![clip]));
    assert!(
        tip.note.contains("le commentaire de TikTok"),
        "{}",
        tip.note
    );
    let tiktok = Brief {
        network: Network::TikTok,
        ..reels
    };
    assert_eq!(
        advice(&timeline, &tiktok, Topic::Watermark)?.verdict,
        Verdict::Good
    );
    Ok(())
}

/// La trace d'un outil qui n'est aucun réseau visé (`CapCut`) compte
/// pour chacun.
#[test]
fn a_trace_of_no_aimed_network_counts_for_every_network() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = timeline.fresh()?;
    lay(&mut timeline, video, media, (0, 30))?;
    let sources = [Source {
        media,
        name: "plan.mp4".to_owned(),
        synthesized: false,
        mark: Some(Mark {
            network: None,
            trace: "le nom CapCut".to_owned(),
        }),
        print: None,
    }];
    for network in Network::ALL {
        let given = Brief {
            sources: &sources,
            ..brief(network)
        };
        let tip = advice(&timeline, &given, Topic::Watermark)?;
        assert_eq!(tip.verdict, Verdict::Review, "{network:?}");
    }
    Ok(())
}

/// Un média marqué mais absent du montage ne compte pas.
#[test]
fn a_marked_media_out_of_the_montage_is_not_a_watermark() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let shown = timeline.fresh()?;
    lay(&mut timeline, video, shown, (0, 30))?;
    let sources = [Source {
        media: timeline.fresh()?,
        name: "rush.mp4".to_owned(),
        synthesized: false,
        mark: Some(Mark {
            network: None,
            trace: "le nom CapCut".to_owned(),
        }),
        print: None,
    }];
    let given = Brief {
        sources: &sources,
        ..brief(Network::TikTok)
    };
    assert_eq!(
        advice(&timeline, &given, Topic::Watermark)?.verdict,
        Verdict::Good
    );
    Ok(())
}
