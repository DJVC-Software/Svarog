//! Ce que `presented()` change, et ce qu'il ne change pas : les fichiers
//! que le graphe d'aperçu ouvre, et le texte du graphe, qui ne bouge
//! d'aucune lettre.
//!
//! Le fichier voisin tient la règle et sa démonstration ; ces épreuves-ci
//! la mesurent sur un vrai graphe compilé. Le proxy y est un fichier vide
//! au nom du cache : ce qui se juge est **quel fichier** le graphe
//! ouvre, pas ce qu'il contient — les pixels sont l'affaire de
//! `render/tests/preview/proxy.rs`, qui a besoin de ffmpeg.
//!
//! **Ce que l'appelant en apprend est à côté** (`tests/origin.rs`) :
//! quel fichier s'ouvre et ce qu'on en dit sont deux responsabilités,
//! et la seconde a ses propres mutations. Le montage de test est ici,
//! partagé par les deux.

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use svarog_media::{CacheCategory, CacheKey};
use svarog_timeline::{MediaId, Timecode, Timeline, fixtures};

use crate::compile::tests::media::index_sized;
use crate::compile::{Assets, compile, single};
use crate::fonts::FontIndex;
use crate::graph::Input;
use crate::preview::FrameScale;

use super::*;

mod origin;

type TestResult = Result<(), Box<dyn StdError>>;

/// La hauteur de la politique du dépôt ; écrite ici, jamais relue de
/// `ProxyPolicy::default()` — un test qui lit la constante que le code
/// lit ne garde rien.
const POLICY: u32 = 540;

/// Les médias des clips de `timeline`, dans l'ordre des segments.
fn medias_of(timeline: &Timeline) -> Result<Vec<MediaId>, Box<dyn StdError>> {
    let mut medias = Vec::new();
    for segment in timeline.segments()? {
        medias.extend(
            timeline
                .clips_at(segment.range.start())
                .map(|(_, clip)| clip.media),
        );
    }
    Ok(medias)
}

/// Le chemin qu'aurait, sous `dir`, le proxy de `max_height` du média
/// `id` ; écrit sur le disque si `present`.
fn proxy_of(
    media: &MediaIndex,
    id: MediaId,
    dir: &Path,
    (max_height, present): (u32, bool),
) -> Result<PathBuf, Box<dyn StdError>> {
    let entry = media.entry(id).ok_or("entrée absente")?;
    let key = CacheKey {
        fingerprint: entry.fingerprint,
        category: CacheCategory::Proxy { max_height },
    };
    let file = dir.join(key.to_string());
    if present {
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&file, b"x")?;
    }
    Ok(file)
}

/// Un répertoire à ce test, vide.
fn temp_dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-proxies-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// `simple_cut` — cadre 1920 × 1080 — et son index, ses deux médias
/// sondés en `source` : ce sont les lignes de la **source** dont un proxy
/// de 540 lignes se tire, et une entrée de 240 lignes n'en donnerait
/// jamais un qui couvre ce cadre.
fn simple_cut(source: (u32, u32)) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let timeline = fixtures::simple_cut()?;
    let medias = medias_of(&timeline)?;
    let named: Vec<(MediaId, &str, u8)> = medias
        .iter()
        .zip(["a.mp4", "b.mp4"])
        .map(|(id, name)| (*id, name, 0))
        .collect();
    Ok((timeline, index_sized(&named, source)?))
}

/// Les deux segments de `simple_cut`, en secondes : 1 s ne joue que le
/// **premier** média, 3 s que le **second**.
const FIRST: i64 = 1;
const SECOND: i64 = 3;

/// Ce qu'on veut de la trame à `seconds`, à l'échelle `size`.
fn wanted(
    timeline: &Timeline,
    seconds: i64,
    size: FrameScale,
) -> Result<Wanted, Box<dyn StdError>> {
    let resolution = timeline.settings().resolution();
    Ok(Wanted {
        single: single::at(timeline, Timecode::new(seconds, 1)?)?,
        layout: size.layout(resolution)?,
        resolution,
        burn_in: None,
    })
}

fn width(pixels: u32) -> Result<FrameScale, Box<dyn StdError>> {
    Ok(FrameScale::Width(
        NonZeroU32::new(pixels).ok_or("largeur nulle")?,
    ))
}

/// Les fichiers que le graphe d'aperçu ouvre à `seconds`, et d'où il a
/// lu — l'origine prise **sur le graphe**, comme l'adaptateur la prend.
fn opened(
    on: (&Timeline, &MediaIndex),
    at: (i64, FrameScale),
) -> Result<(Vec<Input>, Read), Box<dyn StdError>> {
    let (timeline, media) = on;
    let (seconds, size) = at;
    let wanted = wanted(timeline, seconds, size)?;
    let presented = presented((timeline, media), &wanted, POLICY);
    let fonts = FontIndex::default();
    let assets = Assets {
        media: presented.index(),
        fonts: &fonts,
        effects: crate::EffectBook::none(),
    };
    let graph = compile(timeline, assets, Some(wanted.single.window), None)?;
    let read = presented.read_by(&graph);
    Ok((graph.inputs, read))
}

/// Un aperçu réduit ouvre le proxy quand il y en a un.
///
/// Mutation qui la fait tomber : rendre l'index inchangé — c'est-à-dire
/// le code d'avant SV-287.
#[test]
fn a_preview_opens_the_proxy_when_there_is_one() -> TestResult {
    let dir = temp_dir("ouvre")?;
    let (timeline, mut media) = simple_cut((1_920, 1_080))?;
    let second = *medias_of(&timeline)?.get(1).ok_or("second média")?;
    let proxy = proxy_of(&media, second, &dir, (POLICY, true))?;
    media.set_proxy(second, proxy.clone())?;
    // Le second segment, à 3 s, ne joue que le second média.
    let (inputs, read) = opened((&timeline, &media), (SECOND, width(480)?))?;
    assert_eq!(inputs, vec![Input::File(proxy)]);
    assert_eq!(read, Read::Proxy);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Un proxy trop petit pour la disposition laisse la source, et
/// `Full` n'est jamais couvert par un proxy plus court que le cadre.
///
/// `Width(1280)` — le `large` que SV-149 publie — ne l'est pas non plus :
/// 720 lignes pour 540. La borne est à `960 × 540`, l'égalité admise, et
/// un pixel de plus la franchit.
///
/// Mutations qui la font tomber : retirer `covers` (`Full` ouvrirait le
/// proxy), ou écrire `>` à la place de `>=` (960 cesserait de passer).
#[test]
fn a_proxy_too_short_for_the_layout_leaves_the_source() -> TestResult {
    let dir = temp_dir("trop-petit")?;
    let (timeline, mut media) = simple_cut((1_920, 1_080))?;
    let second = *medias_of(&timeline)?.get(1).ok_or("second média")?;
    media.set_proxy(second, proxy_of(&media, second, &dir, (POLICY, true))?)?;
    let source = vec![Input::File(PathBuf::from("b.mp4"))];
    for refused in [FrameScale::Full, width(1_280)?, width(962)?] {
        let (inputs, read) = opened((&timeline, &media), (SECOND, refused))?;
        assert_eq!(inputs, source, "{refused:?} agrandirait le proxy");
        assert_eq!(read, Read::Source, "{refused:?}");
    }
    // 960 de large fait 540 de haut : la hauteur du proxy, pile.
    let (inputs, read) = opened((&timeline, &media), (SECOND, width(960)?))?;
    assert_ne!(inputs, source, "l'égalité n'agrandit rien");
    assert_eq!(read, Read::Proxy);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// LA HAUTEUR JUGÉE EST CELLE DU FICHIER, jamais celle de la politique.
///
/// `proxy/command.rs` n'agrandit pas : une source de 480 lignes sous une
/// politique de 540 donne un proxy de **480** lignes. Une trame de
/// 960 × 540 n'est donc pas couverte, une de 853 × 480 l'est, et c'est
/// la même entrée, le même fichier, la même politique qui séparent les
/// deux.
///
/// Mutation qui la fait tomber : rendre `max_height` dans
/// [`ProxyView::height`](svarog_media::ProxyView) au lieu de
/// `proxy_height(max_height, hauteur_de_la_source)`
/// (`media/src/index/proxy_view.rs`) — 540 couvrirait alors 540, et
/// l'aperçu agrandirait un proxy de 480 lignes en silence, le défaut
/// même que ce ticket interdit.
///
/// Le test qui occupait cette place, `the_height_bounds_and_never_the_width`,
/// est retiré : il annonçait la mutation « comparer les largeurs nues »,
/// que `covers` ne peut pas exprimer — `ProxyView` ne porte aucune
/// largeur —, et sa seule différence avec son voisin était la résolution
/// des flux **source**, que `covers` ne lit pas davantage. Il exécutait
/// donc la branche déjà assertée à `width(960)` ci-dessus, à la lettre.
#[test]
fn a_proxy_shorter_than_the_policy_is_judged_on_its_own_lines() -> TestResult {
    let dir = temp_dir("source-courte")?;
    // Sources de 480 lignes, cadre de projet 1920 × 1080.
    let (timeline, mut media) = simple_cut((640, 480))?;
    let second = *medias_of(&timeline)?.get(1).ok_or("second média")?;
    let proxy = proxy_of(&media, second, &dir, (POLICY, true))?;
    media.set_proxy(second, proxy.clone())?;
    // 960 de large fait 540 de haut : au-dessus des 480 lignes du proxy.
    let (inputs, read) = opened((&timeline, &media), (SECOND, width(960)?))?;
    assert_eq!(inputs, vec![Input::File(PathBuf::from("b.mp4"))]);
    assert_eq!(read, Read::Source, "un proxy de 480 lignes a été agrandi");
    // 853 de large fait 480 de haut : la hauteur du proxy, pile.
    let (inputs, read) = opened((&timeline, &media), (SECOND, width(853)?))?;
    assert_eq!(inputs, vec![Input::File(proxy)]);
    assert_eq!(read, Read::Proxy);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Un proxy que le cache a évincé retombe sur la source, sans refus.
///
/// Mutation : retirer le `Path::is_file()` de `proxy_view` — le graphe
/// ouvrirait un fichier absent, et l'appel rendrait `Error::Ffmpeg`, qui
/// ne nomme aucun fichier — mesuré par `preview/proxy.rs`.
#[test]
fn a_proxy_the_cache_has_evicted_falls_back_to_the_source() -> TestResult {
    let dir = temp_dir("evince")?;
    let (timeline, mut media) = simple_cut((1_920, 1_080))?;
    let second = *medias_of(&timeline)?.get(1).ok_or("second média")?;
    media.set_proxy(second, proxy_of(&media, second, &dir, (POLICY, false))?)?;
    let (inputs, read) = opened((&timeline, &media), (SECOND, width(480)?))?;
    assert_eq!(inputs, vec![Input::File(PathBuf::from("b.mp4"))]);
    assert_eq!(read, Read::Source);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// LE GRAPHE EST LE MÊME MOT POUR MOT : seules les entrées changent.
///
/// C'est ce qui tient vraie la promesse « les instantanés du
/// compilateur ne bougent pas ». Aujourd'hui elle l'est parce que
/// `MediaRef` ne porte aucune dimension — durée, `has_video`, canaux,
/// cadence, et rien d'autre —, et les deux `compile()` sont
/// indépendants : le jour où le compilateur lirait une dimension de
/// l'index, ce test tomberait au lieu de l'instantané.
#[test]
fn the_graph_is_the_same_word_for_word_only_its_inputs_move() -> TestResult {
    let dir = temp_dir("mot-pour-mot")?;
    let (timeline, mut media) = simple_cut((1_920, 1_080))?;
    let second = *medias_of(&timeline)?.get(1).ok_or("second média")?;
    media.set_proxy(second, proxy_of(&media, second, &dir, (POLICY, true))?)?;
    let wanted = wanted(&timeline, SECOND, width(480)?)?;
    let fonts = FontIndex::default();
    let window = Some(wanted.single.window);
    let naked = compile(
        &timeline,
        Assets {
            media: &media,
            fonts: &fonts,
            effects: crate::EffectBook::none(),
        },
        window,
        None,
    )?;
    let projected = presented((&timeline, &media), &wanted, POLICY);
    let over_proxy = compile(
        &timeline,
        Assets {
            media: projected.index(),
            fonts: &fonts,
            effects: crate::EffectBook::none(),
        },
        window,
        None,
    )?;
    assert_eq!(
        over_proxy.to_string(),
        naked.to_string(),
        "le compilateur a lu autre chose qu'un chemin dans l'index"
    );
    assert_ne!(
        over_proxy.inputs, naked.inputs,
        "et pourtant il ouvre un autre fichier"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}
