//! Ce que l'aperçu lu du proxy vaut **en pixels** (SV-287) : l'écart
//! avec la trame de la source est nommé, borné et mesuré, jamais
//! prétendu nul.
//!
//! Le proxy n'est pas un septième fichier de `scripts/fixtures.sh` : il
//! est construit à la volée par [`FfmpegProxyMaker`], le générateur du
//! moteur, dans le dossier du labo. Il est alors ce que le moteur
//! produit **par définition**, plutôt qu'un fichier à tenir en phase
//! dans deux scripts ; et son nom est celui du cache, que
//! `media/src/index/proxy_view.rs` exige.
//!
//! **Trois mesures, et la première n'est pas décorative.** Un seuil de
//! ressemblance seul ne sépare pas l'aperçu correct d'un aperçu décalé
//! d'une trame : mesuré sur cette fixture, la trame voisine de la source
//! est **plus proche** au maximum de canal (15 contre 43) et à peine plus
//! loin en moyenne. Ce qui sépare est l'erreur quadratique : celle du
//! proxy est plus petite que celle de la trame voisine, et ce plancher
//! est mesuré **dans la même exécution** — aucun vérificateur ne partage
//! la constante que le code produit.
//!
//! Les seuils sont des littéraux de ce fichier, jamais relus d'une
//! constante du code sous test ; la hauteur `540` non plus. Et ils ne
//! sont pas une promesse sur toute rushe : `testsrc` a des arêtes dures,
//! adverses au rééchantillonnage, et ce qui est gardé ici est une
//! régression sur **cette** fixture.

use std::fs;
use std::num::NonZeroU32;

use std::time::Duration;

use svarog_media::{
    CacheCategory, CacheKey, FfmpegProxyMaker, Frame, MediaIndex, ProxyMaker, ProxyPolicy,
};
use svarog_render::Read;
use svarog_timeline::{MediaId, Timecode};

use super::latency::{FIXTURE, clip_of, fixture};
use super::{FrameScale, Lab, StdError, TestResult, request};

/// La hauteur du proxy du dépôt, écrite ici et non relue de
/// `ProxyPolicy::default()`.
const POLICY: u32 = 540;

/// L'instant mesuré : celui du critère d'acceptation, et le plus cher —
/// 225 trames à décoder depuis l'unique image clé.
const AT: (i64, u32) = (9, 1);

/// Écrit le proxy de `media` dans le dossier du labo, sous le nom du
/// cache, et rend l'index qui l'y désigne.
///
/// La politique par défaut du dépôt n'en demanderait pas pour cette
/// source — `ProxyRule::WhenLargerThan { height: 1080 }` teste
/// `height > limit`, et une 1080p n'est pas au-dessus de 1080. C'est un
/// écart du ticket, écrit dans le journal des tickets ; ici le proxy
/// est demandé explicitement, comme `ProxyRule::Always` le ferait.
pub(crate) fn with_proxy(
    lab: &Lab,
    index: &MediaIndex,
    media: MediaId,
) -> Result<MediaIndex, Box<dyn StdError>> {
    let entry = index.entry(media).ok_or("média absent de l'index")?;
    let key = CacheKey {
        fingerprint: entry.fingerprint,
        category: CacheCategory::Proxy { max_height: POLICY },
    };
    let output = lab.dir.join(key.to_string());
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    if !output.is_file() {
        let maker = FfmpegProxyMaker::new(
            lab.binaries.ffmpeg().to_path_buf(),
            ProxyPolicy::default(),
            Duration::from_secs(120),
        );
        maker.write_proxy(entry, &output)?;
    }
    let mut with = index.clone();
    with.set_proxy(media, output)?;
    Ok(with)
}

/// Une largeur d'aperçu.
fn width(pixels: u32) -> Result<FrameScale, Box<dyn StdError>> {
    Ok(FrameScale::Width(
        NonZeroU32::new(pixels).ok_or("largeur nulle")?,
    ))
}

/// La fixture 1080p du dépôt, son identifiant, et les dix secondes
/// montées dans un cadre 1080p : le montage de toutes les épreuves d'ici.
fn mounted(
    lab: &Lab,
) -> Result<(MediaIndex, MediaId, svarog_timeline::Timeline), Box<dyn StdError>> {
    let (index, media) = fixture(lab, FIXTURE)?;
    let timeline = clip_of((&index, media), (1_920, 1_080), 10)?;
    Ok((index, media, timeline))
}

/// Somme des carrés des écarts entre deux trames de même longueur, et
/// l'écart de canal le plus grand.
///
/// En entiers : la conversion en décibels est un **affichage**, et elle
/// n'arrive que dans le message d'un échec.
fn deviation(left: &Frame, right: &Frame) -> Result<(u64, u8), Box<dyn StdError>> {
    if left.data.len() != right.data.len() {
        return Err("deux trames de longueurs différentes".into());
    }
    let mut squares = 0_u64;
    let mut worst = 0_u8;
    for (a, b) in left.data.iter().zip(right.data.iter()) {
        let gap = a.abs_diff(*b);
        worst = worst.max(gap);
        squares += u64::from(gap) * u64::from(gap);
    }
    Ok((squares, worst))
}

/// `10 log₁₀(255² N / Σ)`, pour le message d'un échec seulement.
#[expect(
    clippy::cast_precision_loss,
    reason = "affichage d'un message d'échec, jamais une décision"
)]
fn decibels(squares: u64, samples: u64) -> f64 {
    let ratio = (255.0_f64 * 255.0 * samples as f64) / squares.max(1) as f64;
    10.0 * ratio.log10()
}

/// L'ÉCART EST BORNÉ, ET PLUS PETIT QUE CELUI D'UNE TRAME VOISINE.
///
/// Quatre clauses, et il en faut quatre. (1) l'erreur quadratique du
/// proxy est plus petite que celle de la trame **voisine** de la source :
/// c'est la seule qui tombe si l'aperçu dérivait d'une trame, et son
/// plancher est mesuré ici même. (2) aucun canal ne s'écarte de plus de
/// 128 sur 255. (3) au moins 40 dB de rapport signal/bruit. (4) les deux
/// tampons **diffèrent** : l'écart n'est pas nul, et le prétendre serait
/// le mensonge que le ticket refuse.
///
/// Le pire canal est un seul échantillon sur un demi-million. Il vaut 43
/// sur un Ryzen 5600H, avec ffmpeg 9.0.3 comme avec le 8.0.1 d'Ubuntu
/// 26.04, et 68 sur le runner Ubuntu de GitHub, au même ffmpeg : ce qui
/// change est le poste, sans doute le chemin SIMD de swscale et x264. Le
/// proxy agrandi à 1920 de large, lui, donne 213 et 31,8 dB. La borne de 128 sépare encore les deux cas ;
/// celle de 64 tombait sur le runner sans que rien ne soit faux (SV-509).
///
/// Mutations qui les font tomber : présenter la source au lieu du proxy
/// (les tampons deviennent identiques, la clause 4 tombe) ; laisser
/// passer `Full` (le proxy est agrandi, les clauses 2 et 3 tombent) ;
/// dériver d'une trame (la clause 1 seule tombe).
#[test]
fn the_gap_with_the_source_is_bounded_and_smaller_than_a_neighbouring_frame() -> TestResult {
    let Some(lab) = Lab::open("trame-proxy-ecart")? else {
        return Ok(());
    };
    let (index, media, timeline) = mounted(&lab)?;
    let proxied = with_proxy(&lab, &index, media)?;
    let at = Timecode::new(AT.0, AT.1)?;
    let small = width(480)?;
    let previewed = lab.previewed(request((&timeline, &proxied), at, small))?;
    let from_source = lab.frame(request((&timeline, &index), at, small))?;
    assert_eq!(previewed.read, Read::Proxy, "le proxy n'a pas été lu");
    // La trame suivante, lue de la source : le plancher de la clause 1,
    // mesuré dans cette exécution-ci.
    let next = Timecode::new(AT.0 * 25 + 1, 25)?;
    let neighbour = lab.frame(request((&timeline, &index), next, small))?;
    let (squares, worst) = deviation(&previewed.frame, &from_source)?;
    let (drifted, _) = deviation(&from_source, &neighbour)?;
    let samples = u64::try_from(from_source.data.len())?;
    assert!(
        squares < drifted,
        "l'écart au proxy ({squares}) n'est pas plus petit que celui d'une trame \
         voisine ({drifted}) : l'aperçu pourrait rendre une autre trame"
    );
    assert!(
        worst <= 128,
        "un canal s'écarte de {worst} sur 255 : le proxy a été agrandi"
    );
    // 40 dB ⟺ Σ × 10 000 ≤ 65 025 × N, sans flottant dans la décision.
    assert!(
        squares.saturating_mul(10_000) <= 65_025_u64.saturating_mul(samples),
        "{:.3} dB, moins que les 40 attendus",
        decibels(squares, samples)
    );
    assert!(
        previewed.frame.data != from_source.data,
        "les deux trames sont identiques : l'écart n'est pas mesuré, il est nié"
    );
    Ok(())
}

/// NE PAS GRANDIR EN SILENCE : en pleine résolution, le proxy 540p est
/// écarté et la trame est **octet pour octet** celle de la source.
///
/// C'est la forme la plus forte de la règle : non seulement l'origine
/// annoncée est la source, mais les pixels le prouvent. Mutation qui la
/// fait tomber : retirer `covers` de `frame/proxies.rs` — le proxy serait
/// étiré de 960 × 540 à 1920 × 1080 et aucun octet ne concorderait.
#[test]
fn a_full_frame_never_enlarges_the_proxy() -> TestResult {
    let Some(lab) = Lab::open("trame-proxy-plein")? else {
        return Ok(());
    };
    let (index, media, timeline) = mounted(&lab)?;
    let proxied = with_proxy(&lab, &index, media)?;
    let at = Timecode::new(AT.0, AT.1)?;
    let previewed = lab.previewed(request((&timeline, &proxied), at, FrameScale::Full))?;
    let from_source = lab.frame(request((&timeline, &index), at, FrameScale::Full))?;
    assert_eq!(previewed.read, Read::Source, "le proxy aurait été agrandi");
    assert!(
        previewed.frame.data == from_source.data,
        "la trame diffère de celle de la source, donc le proxy a été lu"
    );
    Ok(())
}

/// UN PROXY ÉVINCÉ RETOMBE SUR LA SOURCE, sans refus et sans réencodage.
///
/// L'entrée porte le chemin d'un proxy que le cache a effacé : l'appel
/// rend `Ok`, la trame est celle de la source, et l'origine le dit.
/// Mutation : retirer le `Path::is_file()` de `proxy_view`. Mesurée : le
/// graphe ouvre alors un fichier absent, ffmpeg sort en erreur — statut
/// `0xFFFFFFFE` sur ce poste — et l'appelant reçoit `Error::Ffmpeg`, qui
/// ne nomme aucun fichier. Un aperçu perdu là où la source répondait.
#[test]
fn an_evicted_proxy_falls_back_to_the_source() -> TestResult {
    let Some(lab) = Lab::open("trame-proxy-evince")? else {
        return Ok(());
    };
    let (index, media, timeline) = mounted(&lab)?;
    let proxied = with_proxy(&lab, &index, media)?;
    let gone = proxied
        .entry(media)
        .and_then(|entry| entry.proxy.clone())
        .ok_or("proxy absent de l'entrée")?;
    fs::remove_file(&gone)?;
    let at = Timecode::new(AT.0, AT.1)?;
    let small = width(480)?;
    let previewed = lab.previewed(request((&timeline, &proxied), at, small))?;
    let from_source = lab.frame(request((&timeline, &index), at, small))?;
    assert_eq!(
        previewed.read,
        Read::Source,
        "un proxy effacé a été annoncé comme lu"
    );
    // Les tampons, non `assert_eq!` : une inégalité imprimerait les
    // 518 400 octets des deux trames sans rien apprendre.
    assert!(
        previewed.frame.data == from_source.data,
        "la trame n'est pas celle de la source : le repli n'a pas eu lieu"
    );
    // Rien n'a été réencodé à la place : `render` ne produit pas de proxy.
    assert_eq!(fs::exists(&gone).ok(), Some(false), "{}", gone.display());
    Ok(())
}

/// UN PROXY QUI NE RÉPOND PAS RETOMBE SUR LA SOURCE, LUI AUSSI.
///
/// **C'est la course que le `Path::is_file()` ne couvre pas.** Le cache
/// évince sous son plafond pendant qu'on rend, et le test du fichier est
/// lu **avant** `compile()` : entre les deux, le proxy peut disparaître.
/// Le graphe ouvre alors un chemin qui ne répond plus, et sans repli
/// l'appelant reçoit `Error::Ffmpeg`, qui ne nomme aucun fichier — un
/// aperçu perdu là où la source répondait. Le repli rend l'origine
/// vraie au lieu de probable.
///
/// La course ne se provoque pas ; son **observable**, si : un fichier
/// présent que ffmpeg ne sait pas ouvrir est exactement ce que le graphe
/// rencontre. Il l'est même un cran plus fort — un proxy tronqué par une
/// éviction en cours d'écriture donne la même chose.
///
/// Mutation qui la fait tomber : retirer le bras de repli de
/// `ffmpeg/frame.rs::answered` — l'appel rend alors `Error::Ffmpeg`.
#[test]
fn a_proxy_that_does_not_answer_falls_back_to_the_source() -> TestResult {
    let Some(lab) = Lab::open("trame-proxy-muet")? else {
        return Ok(());
    };
    let (index, media, timeline) = mounted(&lab)?;
    let proxied = with_proxy(&lab, &index, media)?;
    let file = proxied
        .entry(media)
        .and_then(|entry| entry.proxy.clone())
        .ok_or("proxy absent de l'entrée")?;
    fs::write(&file, b"ceci n'est pas un flux")?;
    let at = Timecode::new(AT.0, AT.1)?;
    let small = width(480)?;
    let previewed = lab.previewed(request((&timeline, &proxied), at, small))?;
    let from_source = lab.frame(request((&timeline, &index), at, small))?;
    assert_eq!(
        previewed.read,
        Read::Source,
        "un proxy illisible a été annoncé comme lu"
    );
    assert!(
        previewed.frame.data == from_source.data,
        "la trame n'est pas celle de la source : le repli n'a pas eu lieu"
    );
    Ok(())
}

/// L'APPELANT APPREND CE QUI A ÉTÉ LU, par le retour **et** au journal.
///
/// Les deux, et il en faut deux : un outil MCP ne lit pas le journal du
/// moteur, et un journal muet sur l'origine rendrait une mesure de
/// latence illisible. Mutation : journaliser une constante, ou ne mettre
/// l'origine qu'au journal.
#[test]
fn the_caller_learns_which_file_answered() -> TestResult {
    let Some(lab) = Lab::open("trame-proxy-origine")? else {
        return Ok(());
    };
    let (index, media, timeline) = mounted(&lab)?;
    let proxied = with_proxy(&lab, &index, media)?;
    let journal = super::common::journal::Journal::global("svarog_render=info")?;
    let at = Timecode::new(AT.0, AT.1)?;
    let small = width(480)?;
    let mut origins = Vec::new();
    for media_index in [&proxied, &index] {
        origins.push(
            lab.previewed(request((&timeline, media_index), at, small))?
                .read,
        );
    }
    assert_eq!(origins, vec![Read::Proxy, Read::Source]);
    let lines = journal.lines();
    let logged = super::common::journal::Journal::lines_with(&lines, "INFO", "trame d'aperçu");
    let origins: Vec<bool> = logged
        .iter()
        .map(|line| line.contains("read=proxy"))
        .collect();
    assert_eq!(
        origins,
        vec![true, false],
        "le journal ne distingue pas les deux origines : {lines:#?}"
    );
    Ok(())
}
