//! Les transitions du paquet Transitions+ (SV-552) rendues pour de vrai,
//! depuis le manifeste que le dépôt livre : la forme se lit sur l'image,
//! à la coupe, milieu du mélange, entre l'aplat rouge sortant et l'aplat
//! vert entrant.
//!
//! **Chaque épreuve prend deux pixels que la forme sépare** : un côté
//! déjà passé à l'entrant, un côté encore au sortant. Une forme mal
//! traduite (une diagonale partie du mauvais coin, des tranches du
//! mauvais bord) inverse les deux ; un nom d'`xfade` ignoré rendrait le
//! fondu, la moyenne des deux partout.
//!
//! Sans son paquet, la même transition se rend en fondu enchaîné : au
//! centre, la moyenne du rouge et du vert.

use serde::Deserialize;
use svarog_render::{Assets, EffectBook, FontIndex, TransitionDef, compile};
use svarog_timeline::{EffectToken, ExtensionTransition, FrameRate, Transition, TransitionKind};

use super::common;
use super::common::faded::{COLOURS, media, timeline};
use super::{BLEND, CENTRE, GREEN, RED, TOLERANCE, TestResult, at, close};

/// La trame de la coupe de 2 s à 25 i/s, milieu du mélange.
const CUT: usize = 50;

/// L'écart admis sur chaque canal pour dire qu'un pixel est passé, ou
/// pas encore : les diagonales et le vent ont une frontière fondue, et
/// mesuré, le coin haut-gauche d'une diagonale vaut `[30, 221, 0]` à la
/// coupe. Le fondu, lui, est à plus de cent-vingt niveaux des deux aplats
/// (`BLEND`) : une forme ignorée ne passe pas.
const SHAPED: i16 = 64;

/// Le manifeste du paquet, tel que le dépôt le livre.
const MANIFEST: &str =
    include_str!("../../../../examples/extensions/transitions-plus/extension.toml");

/// Ce que l'épreuve lit du manifeste : ses transitions, jugées comme le
/// serveur les juge.
#[derive(Deserialize)]
struct Written {
    name: String,
    transitions: Vec<TransitionDef>,
}

/// Une forme à éprouver : son identifiant au paquet, un pixel qui doit
/// être à l'entrant et un qui doit être au sortant. L'image 4:3 occupe
/// `[80, 560)` de la sortie 16:9.
struct Case {
    id: &'static str,
    incoming: (u32, u32),
    outgoing: (u32, u32),
}

/// Les formes éprouvées, chacune par deux pixels que sa forme sépare.
const CASES: [Case; 4] = [
    // Une diagonale depuis le haut-gauche : ce coin est passé, le
    // bas-droit pas encore.
    Case {
        id: "diagonale-haut-gauche",
        incoming: (110, 20),
        outgoing: (530, 340),
    },
    // Le vent depuis la droite : le quart droit passé, le gauche non.
    Case {
        id: "vent-droite",
        incoming: (440, 180),
        outgoing: (200, 180),
    },
    // Des tranches depuis le bas : le bas passé, le haut non.
    Case {
        id: "tranches-bas",
        incoming: (320, 330),
        outgoing: (320, 30),
    },
    // Le rideau horizontal qui se ferme : le haut passé, la bande du
    // milieu encore au sortant.
    Case {
        id: "rideau-horizontal-fermant",
        incoming: (320, 20),
        outgoing: (320, 180),
    },
];

/// Le livre du paquet, et le nom de son extension.
fn book() -> Result<(EffectBook, EffectToken), Box<dyn std::error::Error>> {
    let written: Written = toml::from_str(MANIFEST)?;
    let extension = EffectToken::new(&written.name)?;
    let mut book = EffectBook::new();
    book.add_transitions(&extension, written.transitions);
    Ok((book, extension))
}

/// La transition `id` du paquet, d'un cinquième de seconde de chaque côté.
fn placed(extension: &EffectToken, id: &str) -> Result<Transition, Box<dyn std::error::Error>> {
    Ok(Transition {
        kind: TransitionKind::Extension(ExtensionTransition {
            extension: extension.clone(),
            transition: EffectToken::new(id)?,
        }),
        duration: at(2, 5)?,
    })
}

#[test]
fn the_package_transitions_render_their_shape_halfway_through() -> TestResult {
    let Some(binaries) = common::ffmpeg("transitions du paquet")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-package")?;
    let (index, first, second) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    let (book, extension) = book()?;
    let fonts = FontIndex::default();
    let assets = Assets {
        media: &index,
        fonts: &fonts,
        effects: &book,
    };
    for case in CASES {
        let timeline = timeline(&index, (first, second), placed(&extension, case.id)?)?;
        let graph = compile(&timeline, assets, None, None)?;
        graph.validate()?;
        let file = common::render_lossless(&binaries, &graph, &dir, case.id)?;
        let incoming = common::probe::pixel(&binaries, &file, CUT, case.incoming)?;
        let outgoing = common::probe::pixel(&binaries, &file, CUT, case.outgoing)?;
        eprintln!(
            "{}, trame {CUT} : entrant {incoming:?}, sortant {outgoing:?}",
            case.id
        );
        assert!(
            close(incoming, GREEN, SHAPED),
            "{} entrant : {incoming:?}",
            case.id
        );
        assert!(
            close(outgoing, RED, SHAPED),
            "{} sortant : {outgoing:?}",
            case.id
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn without_its_package_a_transition_renders_a_cross_fade() -> TestResult {
    let Some(binaries) = common::ffmpeg("transition sans son paquet")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-package-gone")?;
    let (index, first, second) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    let (_, extension) = book()?;
    let fonts = FontIndex::default();
    let assets = Assets {
        media: &index,
        fonts: &fonts,
        effects: EffectBook::none(),
    };
    let fade = placed(&extension, "diagonale-haut-gauche")?;
    let timeline = timeline(&index, (first, second), fade)?;
    let graph = compile(&timeline, assets, None, None)?;
    let file = common::render_lossless(&binaries, &graph, &dir, "absent")?;
    // Le fondu : la moyenne au centre, et au coin que la diagonale aurait
    // déjà passé.
    for spot in [CENTRE, (110, 20)] {
        let pixel = common::probe::pixel(&binaries, &file, CUT, spot)?;
        eprintln!("paquet absent, trame {CUT}, {spot:?} : {pixel:?}");
        assert!(close(pixel, BLEND, TOLERANCE), "{spot:?} : {pixel:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
