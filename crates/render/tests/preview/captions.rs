//! LE CRITÈRE DE SV-455 : la trame d'aperçu porte les sous-titres
//! incrustés **au pixel près** comme le rendu entier, karaoké compris ;
//! hors réplique, et en mode livré à côté, elle n'en porte rien.
//!
//! **Le rendu entier est celui de l'export** : le script ASS tiré du
//! `.srt` par [`srt_to_ass_measured`], incrusté par `compile()` sans fenêtre —
//! ce que `ffmpeg/prepare.rs` fait d'une demande de rendu —, et ses
//! trames lues en RGBA brut, sans encodeur entre le graphe et
//! l'assertion, comme les autres épreuves du dossier.
//!
//! **Le karaoké est animé, et c'est voulu** : entrée en fondu et saut du
//! mot dit (SV-424) rendent le dessin fonction de l'horodatage de la
//! trame à la milliseconde. Une trame d'aperçu à l'horodatage de sa
//! fenêtre, et non de la timeline, y montrerait une autre réplique, ou la
//! bonne à un autre point de son fondu.
//!
//! **Le montage est `cut_and_gap`** : ses répliques tombent dans les
//! deuxième et quatrième segments, qui commencent à 0,96 s et 2,04 s.
//! Une trame d'aperçu s'y rend sur une fenêtre ancrée au début du
//! segment (`compile/single.rs`), et c'est ce décalage que
//! `compile/subtitles.rs` (`rebased`) rattrape. Mutation qui fait tomber
//! le critère : retirer le décalage — à la trame 26, la fenêtre lit
//! 0,08 s, avant toute réplique.
//!
//! Sans `Liberation Sans` au poste, le test le dit sur stderr et rend
//! `Ok(())` — une erreur sous `SVAROG_REQUIRE_FFMPEG`.

use std::fs;
use std::num::NonZeroU32;
use std::path::Path;

use svarog_media::{Frame, MediaIndex};
use svarog_render::{AssStyle, FontIndex, SubtitleMode, Subtitles, compile, srt_to_ass_measured};
use svarog_timeline::{Entrance, GroupSize, Karaoke, Rgba, Timeline, WordScale};

use super::common;
use super::{
    FrameScale, Lab, RESOLUTION, StdError, TestResult, at, cut_and_gap, imported, rendered, request,
};

/// Trois mots sur le deuxième segment, deux sur le quatrième.
const SRT: &str = "1\n00:00:01,000 --> 00:00:01,400\nAAA\n\n\
                   2\n00:00:01,400 --> 00:00:01,800\nBBB\n\n\
                   3\n00:00:01,800 --> 00:00:01,900\nCCC\n\n\
                   4\n00:00:02,100 --> 00:00:02,300\nDDD\n\n\
                   5\n00:00:02,300 --> 00:00:02,500\nEEE\n";

/// Les trames où une réplique est à l'image : le premier groupe dans son
/// fondu d'entrée, puis son premier mot dit, puis le second ; le second
/// groupe dans son fondu, puis son dernier mot.
const SPOKEN: [i64; 6] = [26, 28, 31, 37, 55, 60];

/// Les trames où aucune réplique n'est à l'image : avant la première, et
/// après la dernière une fois passé le tiers de seconde où le dernier mot
/// d'un groupe s'attarde (`domain/ass/karaoke.rs`), soit 2,85 s.
const SILENT: [i64; 3] = [10, 20, 73];

/// La police des épreuves de sous-titres du dépôt, si le poste l'a.
fn font(test: &str) -> Result<Option<FontIndex>, Box<dyn StdError>> {
    let fonts = FontIndex::detect();
    if fonts.resolve("Liberation Sans").is_some() {
        return Ok(Some(fonts));
    }
    if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err("police Liberation Sans absente".into());
    }
    #[allow(clippy::print_stderr)]
    {
        eprintln!("{test} : police Liberation Sans absente, non joué");
    }
    Ok(None)
}

/// Deux mots par groupe, l'accent rouge, le mot dit grossi d'un saut et
/// le groupe entré en fondu : tout ce qui dépend de l'instant.
fn style() -> Result<AssStyle, Box<dyn StdError>> {
    Ok(AssStyle {
        positions: Vec::new(),
        font: "Liberation Sans".to_owned(),
        size: NonZeroU32::new(48).ok_or("taille nulle")?,
        margin: 20,
        preset: None,
        karaoke: Some(Karaoke {
            words_per_group: GroupSize::new(2)?,
            accent: Rgba {
                r: 255,
                g: 0,
                b: 0,
                a: 255,
            },
            scale_percent: WordScale::new(130)?,
            entrance: Entrance::Fade,
            uppercase: false,
            word_pop: true,
            max_width_percent: None,
        }),
    })
}

/// Les trames du rendu entier de `timeline`, le script `ass` incrusté
/// comme l'export l'incruste.
fn exported(
    lab: &Lab,
    (timeline, index): (&Timeline, &MediaIndex),
    fonts: &FontIndex,
    ass: &Path,
) -> Result<Vec<Vec<u8>>, Box<dyn StdError>> {
    let graph = compile(timeline, common::assets(index, fonts), None, Some(ass))?;
    graph.validate()?;
    rendered(lab, &graph, "exported")
}

/// La trame `k` d'aperçu, au cadre du projet, avec `subtitles`.
fn seen(
    lab: &Lab,
    on: (&Timeline, &MediaIndex),
    k: i64,
    subtitles: Option<&Subtitles>,
) -> Result<std::sync::Arc<Frame>, Box<dyn StdError>> {
    let asked = svarog_render::FrameRequest {
        subtitles,
        ..request(on, at(k)?, FrameScale::Full)
    };
    Ok(lab.frame(asked)?)
}

#[test]
fn a_frame_with_burnt_in_subtitles_is_the_exported_frame_pixel_for_pixel() -> TestResult {
    let test = "a_frame_with_burnt_in_subtitles_is_the_exported_frame_pixel_for_pixel";
    let (Some(lab), Some(fonts)) = (Lab::open("sous-titres")?, font(test)?) else {
        return Ok(());
    };
    let (index, media) = imported(&lab.binaries, &lab.dir, "25", RESOLUTION)?;
    let timeline = cut_and_gap(&index, media, RESOLUTION)?;
    let on = (&timeline, &index);
    let source = lab.dir.join("fr.srt");
    fs::write(&source, SRT)?;
    let ass = lab.dir.join("fr.ass");
    // Le script de l'export, la police mesurée comme `ffmpeg/subtitles.rs`
    // la mesure : capitales comprises.
    let glyphs = format!("{SRT}{}", SRT.to_uppercase());
    let face = fonts
        .metrics("Liberation Sans", &glyphs)
        .ok_or("police illisible")?;
    fs::write(
        &ass,
        srt_to_ass_measured(SRT, &style()?, RESOLUTION, &face)?,
    )?;
    // Et ses polices posées à côté de lui, comme l'export les pose
    // (SV-520) : sans elles, libass dessine l'export de référence dans la
    // police de repli du système (Arial sous Windows), et l'aperçu, qui
    // les pose, dans Liberation Sans (SV-524).
    fonts.stage(&style()?.font, &ass)?;
    let whole = exported(&lab, on, &fonts, &ass)?;
    let burnt = Subtitles {
        source,
        mode: SubtitleMode::BurnIn { style: style()? },
    };
    for k in SPOKEN {
        let frame = seen(&lab, on, k, Some(&burnt))?;
        let expected = whole.get(usize::try_from(k)?).ok_or("trame absente")?;
        assert!(
            frame.data.as_ref() == expected.as_slice(),
            "trame {k} : une autre image que celle de l'export"
        );
        // L'étalonnage : sans lui, une réplique absente des deux côtés
        // rendrait la concordance triviale.
        let plain = seen(&lab, on, k, None)?;
        assert!(
            plain.data != frame.data,
            "trame {k} : aucune réplique dessinée"
        );
    }
    Ok(())
}

#[test]
fn outside_a_cue_and_in_sidecar_mode_the_frame_does_not_change() -> TestResult {
    let test = "outside_a_cue_and_in_sidecar_mode_the_frame_does_not_change";
    let (Some(lab), Some(_fonts)) = (Lab::open("hors-réplique")?, font(test)?) else {
        return Ok(());
    };
    let (index, media) = imported(&lab.binaries, &lab.dir, "25", RESOLUTION)?;
    let timeline = cut_and_gap(&index, media, RESOLUTION)?;
    let on = (&timeline, &index);
    let source = lab.dir.join("fr.srt");
    fs::write(&source, SRT)?;
    let burnt = Subtitles {
        source: source.clone(),
        mode: SubtitleMode::BurnIn { style: style()? },
    };
    let delivered = Subtitles {
        source,
        mode: SubtitleMode::Sidecar,
    };
    for k in SILENT {
        let plain = seen(&lab, on, k, None)?;
        let frame = seen(&lab, on, k, Some(&burnt))?;
        assert!(
            plain.data == frame.data,
            "trame {k}, hors réplique : l'image a changé"
        );
    }
    let k = SPOKEN[2];
    let plain = seen(&lab, on, k, None)?;
    let frame = seen(&lab, on, k, Some(&delivered))?;
    assert!(
        plain.data == frame.data,
        "trame {k}, livrés à côté : l'image porte quelque chose"
    );
    Ok(())
}
