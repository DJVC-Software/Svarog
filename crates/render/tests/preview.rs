//! Le critère de SV-082 sur un vrai ffmpeg : **la trame à l'instant `t`
//! est celle que le rendu entier produit**, octet pour octet, et pas une
//! autre.
//!
//! **Ce que les sources portent.** Chaque trame `N` d'un média est un
//! aplat de luminance `40 + N`, écrit sans perte : deux trames voisines
//! de la source se distinguent au pixel, et une trame prise un cran à
//! côté se voit sans seuil à croire. Les sources ont la **résolution de
//! la timeline** : ce que ces épreuves séparent est le **calage**, et le
//! cadrage a le sien (`preview/divergence.rs`).
//!
//! **Deux géométries, et il en faut deux.** `one_clip` — un clip posé à
//! zéro, lisant sa source depuis zéro — sépare le **calage** : c'est
//! elle qui fait tomber la fenêtre d'une seule trame. Mais son début de
//! source est sur la grille de **toute** source, si bien que
//! `compile/capture.rs` n'y bouge jamais rien : elle ne dit donc rien de
//! l'**ancrage**. `cut_and_gap` — deux clips, un trou, coupes à 0,96 s
//! et 2,04 s, hors de la grille des quatre sources — le dit, lui. Mesuré
//! sur ffmpeg 9.0.1, tampons RGBA comparés octet pour octet :
//!
//! | fenêtre compilée              | `one_clip`         | `cut_and_gap`, 6 × 4 |
//! |-------------------------------|--------------------|----------------------|
//! | `[t, t + 1/R)`                | **18/30** à 30 i/s | —                    |
//! | `[début du segment, t + 1/R)` | 24/24              | **20/24**            |
//! | `[début, **fin** du segment)` | 24/24              | **24/24**            |
//!
//! La première ligne vient de la mesure sur trente instants de la
//! première livraison ; `a_one_frame_window_renders_another_frame` en
//! rejoue deux points à chaque exécution. Les deux autres sont sur les
//! six instants que ces deux critères comparent, aux quatre cadences.
//!
//! **L'étalonnage est ici, et sans lui le critère peut être vert pour la
//! mauvaise raison** : `a_one_frame_window_renders_another_frame` rend la
//! **fenêtre dégénérée** par le même `compile()` et assied qu'elle
//! **diffère** du rendu entier là où la table l'annonce, et qu'elle
//! **concorde** à la première trame. Le motif est celui de
//! `the_frame_hashes_see_a_single_frame_of_drift` dans `tests/window.rs`.
//! `separated` en est le pendant à chaque cadence : si deux des trames
//! comparées cessaient de se distinguer, la comparaison au rendu entier
//! deviendrait trivialement vraie, et personne ne le saurait.
//!
//! **Aucune assertion sur une durée**, ni de conteneur ni de flux : une
//! trame unique n'est pas une durée, et SV-283 a mesuré qu'un conteneur
//! ment sur une image trop courte. Ce qui se juge est le **compte
//! d'octets** et les **pixels**.
//!
//! Le reste des critères est à côté : l'écart du chemin rapide écarté
//! (`preview/divergence.rs`), le calque texte (`preview/text.rs`), le
//! refus nommé d'un fondu (`preview/refusals.rs`) et la latence
//! consignée (`preview/latency.rs`).
//!
//! **Cette cible s'appelle `preview` et non `frame`** : `tests/frames.rs`
//! existe déjà à côté, sur un sujet voisin — le **compte** de trames
//! d'une durée (SV-266, SV-283) —, et deux binaires de test qu'une seule
//! lettre sépare se confondent à la relecture. Le nom retenu est celui
//! du port éprouvé, [`FramePreview`](svarog_render::FramePreview).

// Un rendu non joué se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::num::NonZeroU32;

use svarog_render::FrameScale;
use svarog_timeline::{FrameRate, TimeRange, Timecode};

mod common;
// Les fichiers sont dans `preview/`, où `cargo test` ne cherche aucune
// cible : un `mod text;` nu en ferait un binaire de test de plus.
#[path = "preview/camera.rs"]
mod camera;
#[path = "preview/captions.rs"]
mod captions;
#[path = "preview/chain_cost.rs"]
mod chain_cost;
#[path = "preview/divergence.rs"]
mod divergence;
#[path = "preview/fades.rs"]
mod fades;
#[path = "preview/lab.rs"]
mod lab;
#[path = "preview/latency.rs"]
mod latency;
#[path = "preview/motion.rs"]
mod motion;
#[path = "preview/proxy.rs"]
mod proxy;
#[path = "preview/refusals.rs"]
mod refusals;
#[path = "preview/stack.rs"]
mod stack;
#[path = "preview/text.rs"]
mod text;
#[path = "preview/text_fade.rs"]
mod text_fade;

use lab::{
    ACROSS, Lab, RESOLUTION, SEPARATING, StdError, TestResult, at, cut_and_gap, imported, one_clip,
    rendered, request,
};

/// LE CRITÈRE : la trame rendue à `t` est celle que le rendu entier
/// produit, octet pour octet, sur les quatre cadences de source.
///
/// Mutation qui le fait tomber : ancrer la fenêtre sur `t` au lieu du
/// début du segment (`compile/single.rs`) — 12 désaccords sur 30 à 30 et
/// à 30000/1001 i/s, 7 sur 30 à 12 i/s. `a_one_frame_window_renders_another_frame`
/// la joue sans toucher au code.
#[test]
fn the_frame_at_t_is_the_frame_the_whole_render_produces() -> TestResult {
    let Some(lab) = Lab::open("trame")? else {
        return Ok(());
    };
    for rate in ["25", "30", "30000/1001", "12"] {
        let (index, media) = imported(&lab.binaries, &lab.dir, rate, RESOLUTION)?;
        let timeline = one_clip(&index, media, RESOLUTION)?;
        let whole = rendered(&lab, &lab::graph(&timeline, &index, None)?, "whole")?;
        let mut taken = Vec::new();
        for k in SEPARATING {
            let frame = lab.frame(request((&timeline, &index), at(k)?, FrameScale::Full))?;
            let expected = whole.get(usize::try_from(k)?).ok_or("trame absente")?;
            assert_eq!(
                (frame.width, frame.height, frame.data.len()),
                (RESOLUTION.0, RESOLUTION.1, expected.len()),
                "{rate} i/s, trame {k} : la disposition"
            );
            assert!(
                frame.data.as_ref() == expected.as_slice(),
                "{rate} i/s, trame {k} : une autre trame que celle du rendu entier"
            );
            assert_eq!(frame.pts, at(k)?, "{rate} i/s : l'instant calé revient");
            taken.push(frame);
        }
        separated(&taken, rate)?;
    }
    Ok(())
}

/// LE CRITÈRE SUR UN MONTAGE : la trame d'un segment qui ne commence pas
/// à zéro est, elle aussi, celle du rendu entier.
///
/// Le montage de `lab::cut_and_gap` a deux coupes hors de la grille de
/// toutes ces sources, et c'est ce qui le distingue de `one_clip` : le
/// début de lecture d'une branche y dépend de la **fin** de la pièce
/// (`compile/capture.rs`), donc de la fenêtre. Deux mutations tombent
/// ici et nulle part ailleurs : tronquer la fenêtre d'aperçu à
/// `at + 1/R`, et rendre `opening()` constant à zéro
/// (`compile/single.rs`).
#[test]
fn a_frame_of_a_later_segment_is_the_frame_the_whole_render_produces() -> TestResult {
    let Some(lab) = Lab::open("trame-montage")? else {
        return Ok(());
    };
    for rate in ["25", "30", "30000/1001", "12"] {
        let (index, media) = imported(&lab.binaries, &lab.dir, rate, RESOLUTION)?;
        let timeline = cut_and_gap(&index, media, RESOLUTION)?;
        let whole = rendered(&lab, &lab::graph(&timeline, &index, None)?, "montage")?;
        let mut taken = Vec::new();
        for k in ACROSS {
            let frame = lab.frame(request((&timeline, &index), at(k)?, FrameScale::Full))?;
            let expected = whole.get(usize::try_from(k)?).ok_or("trame absente")?;
            assert!(
                frame.data.as_ref() == expected.as_slice(),
                "{rate} i/s, trame {k} : une autre trame que celle du rendu entier"
            );
            taken.push(frame);
        }
        separated(&taken, rate)?;
    }
    Ok(())
}

/// Le garde contre la vacuité : deux des trames comparées **diffèrent**.
///
/// Sans lui, une comparaison au rendu entier serait trivialement vraie
/// le jour où les trames cesseraient de se distinguer — un préréglage
/// d'encodage perdu dans `lab::graded`, par exemple —, et le critère
/// serait vert sans rien mesurer. Les rangs 0 et 2 sont à trois trames
/// de timeline l'un de l'autre : assez pour que la source la plus lente
/// du lot, 12 i/s, ait changé de trame.
fn separated(taken: &[std::sync::Arc<svarog_media::Frame>], rate: &str) -> TestResult {
    let [first, _, third, ..] = taken else {
        return Err("trois trames attendues au moins".into());
    };
    assert!(
        first.data != third.data,
        "{rate} i/s : les trames comparées sont toutes identiques, le critère ne sépare rien"
    );
    Ok(())
}

/// UN INSTANT HORS GRILLE est **calé**, et le calage n'est pas un
/// silence : la trame rendue est celle qui contient l'instant, et
/// `Frame::pts` porte l'instant calé.
///
/// C'est la seule épreuve d'intégration qui demande un instant hors
/// grille ; partout ailleurs `at(k)` tombe déjà sur la grille, et
/// `request.at == wanted.single.at`. Deux assertions, et il en faut
/// deux : sans la seconde, poser l'instant **demandé** dans la trame
/// passerait ; sans la première, caler l'index sans caler l'instant
/// passerait.
#[test]
fn an_instant_off_the_grid_renders_the_frame_holding_it_and_says_so() -> TestResult {
    let Some(lab) = Lab::open("trame-calage")? else {
        return Ok(());
    };
    // Source à 30 i/s : deux trames voisines de la timeline y diffèrent.
    let (index, media) = imported(&lab.binaries, &lab.dir, "30", RESOLUTION)?;
    let timeline = one_clip(&index, media, RESOLUTION)?;
    let whole = rendered(&lab, &lab::graph(&timeline, &index, None)?, "whole")?;
    // 1,02 s est entre la trame 25, à 1 s, et la 26, à 1,04 s.
    let frame = lab.frame(request(
        (&timeline, &index),
        Timecode::new(51, 50)?,
        FrameScale::Full,
    ))?;
    assert_eq!(frame.pts, at(25)?, "l'instant calé, non l'instant demandé");
    let held = whole.get(25).ok_or("trame absente")?;
    let next = whole.get(26).ok_or("trame absente")?;
    assert!(frame.data.as_ref() == held.as_slice(), "la trame 25");
    assert!(held != next, "les trames 25 et 26 ne se distinguent pas");
    Ok(())
}

/// L'ÉTALONNAGE : la fenêtre d'une **seule** trame rend une autre trame,
/// et c'est ce qui donne son sens au critère d'en face.
///
/// Sans lui, le critère pourrait être vert parce que les deux lectures
/// coïncident, et personne ne saurait que l'instrument ne sépare rien.
#[test]
fn a_one_frame_window_renders_another_frame() -> TestResult {
    let Some(lab) = Lab::open("trame-etalon")? else {
        return Ok(());
    };
    let (index, media) = imported(&lab.binaries, &lab.dir, "30", RESOLUTION)?;
    let timeline = one_clip(&index, media, RESOLUTION)?;
    let whole = rendered(&lab, &lab::graph(&timeline, &index, None)?, "whole")?;
    let frame = Timecode::from_frames(1, FrameRate::FPS_25)?;
    for (k, same) in [(0, true), (11, false)] {
        let window = TimeRange::new(at(k)?, frame)?;
        let degenerate = rendered(&lab, &lab::graph(&timeline, &index, Some(window))?, "one")?;
        let taken = degenerate.first().ok_or("fenêtre sans trame")?;
        let expected = whole.get(usize::try_from(k)?).ok_or("trame absente")?;
        assert_eq!(
            taken == expected,
            same,
            "source à 30 i/s, trame {k} : la fenêtre dégénérée"
        );
    }
    Ok(())
}

/// Une largeur moindre rend **exactement** la disposition demandée, et
/// c'est le montage qu'elle réduit : la hauteur suit le cadre du projet,
/// jamais le format d'une source.
///
/// Mutation : numéroter les étiquettes du `select` et du `scale` avec un
/// générateur neuf au lieu de celui du graphe fait écrire deux fois la
/// même. Elle ne fait pas tomber **ce** test — mesuré, ffmpeg lie le
/// graphe sans broncher —, mais les trois épreuves unitaires de
/// `ffmpeg/frame/graph.rs`, qui sont donc la seule chose qui tienne cette
/// discipline.
#[test]
fn a_narrowed_preview_carries_exactly_its_layout() -> TestResult {
    let Some(lab) = Lab::open("trame-largeur")? else {
        return Ok(());
    };
    let (index, media) = imported(&lab.binaries, &lab.dir, "25", RESOLUTION)?;
    let timeline = one_clip(&index, media, RESOLUTION)?;
    let asked = FrameScale::Width(NonZeroU32::new(480).ok_or("largeur nulle")?);
    let narrowed = lab.frame(request((&timeline, &index), at(11)?, asked))?;
    assert_eq!((narrowed.width, narrowed.height), (480, 270));
    assert_eq!(narrowed.data.len(), 480 * 270 * 4);
    let full = lab.frame(request((&timeline, &index), at(11)?, FrameScale::Full))?;
    assert_eq!((full.width, full.height), RESOLUTION);
    assert_eq!(full.data.len(), 921_600);
    Ok(())
}
