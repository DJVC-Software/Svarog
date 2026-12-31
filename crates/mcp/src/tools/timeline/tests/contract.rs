//! Ce que le contrat publié promet là où le code seul ne le garde pas : le
//! nom de chaque variante d'énumération, les bornes que le schéma annonce,
//! et l'idempotence d'une lecture (ADR 0007).
//!
//! Les `match` sans joker d'`items` gardent l'ajout d'une variante, pas
//! l'orthographe de son nom : `DipToWhite => "dip_to_black"` compile. Les
//! noms sont donc écrits ici, un par variante, et relus sur la réponse —
//! c'est la chaîne que l'agent reçoit, non la fonction qui l'écrit.

use rmcp::handler::server::tool::schema_for_input;
use svarog_timeline::{TrackKind, Transition, TransitionKind};

use super::*;

/// Le schéma que `tools/list` publie du paramètre `limit`.
fn published_limit() -> Result<Value, Box<dyn StdError>> {
    let schema = schema_for_input::<InspectParams>()?;
    schema
        .get("properties")
        .map(|properties| properties["limit"].clone())
        .ok_or_else(|| format!("schéma sans propriétés : {schema:?}").into())
}

/// La valeur du champ `field` de chaque élément de la liste `list` d'une
/// page.
fn each(page: &Value, list: &str, field: &str) -> Vec<Value> {
    page[list]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| item[field].clone())
        .collect()
}

/// Les nombres écrits dans `text`, dans l'ordre où ils s'y lisent.
fn numbers(text: &str) -> Vec<u64> {
    text.split(|letter: char| !letter.is_ascii_digit())
        .filter_map(|word| word.parse().ok())
        .collect()
}

/// Le schéma est un contrat : l'agent y lit les bornes de `limit` et la
/// page par défaut avant d'appeler, sans aucun moyen de vérifier que
/// l'outil les applique. Les trois nombres sont donc relus du schéma
/// publié, puis éprouvés sur l'outil — jamais comparés à la constante que
/// l'outil lit, qui partagerait la faute.
#[test]
fn the_bounds_and_the_default_page_the_schema_publishes_are_those_the_tool_applies() -> TestResult {
    let limit = published_limit()?;
    let least = limit["minimum"]
        .as_u64()
        .ok_or_else(|| format!("borne minimale absente : {limit}"))?;
    let most = limit["maximum"]
        .as_u64()
        .ok_or_else(|| format!("borne maximale absente : {limit}"))?;
    let described = limit["description"]
        .as_str()
        .ok_or_else(|| format!("description absente : {limit}"))?;
    // Un clip de plus qu'une page pleine : la page par défaut se mesure
    // alors, quelle que soit la valeur qu'elle prenne.
    let timeline = fixtures::large(usize::try_from(most)? + 1)?;
    let page_of = |asked| -> Result<usize, Box<dyn StdError>> {
        Ok(clip_ids(&page(&timeline, json!({ "limit": asked }))?).len())
    };
    assert_eq!(page_of(least)?, usize::try_from(least)?);
    assert_eq!(page_of(most)?, usize::try_from(most)?);
    for refused in [least - 1, most + 1] {
        let refusal = refusal(&timeline, json!({ "limit": refused }))?;
        assert_eq!(refusal.code, "invalid_limit", "limit {refused}");
    }
    let default = clip_ids(&page(&timeline, json!({}))?).len();
    assert_eq!(
        numbers(described),
        [least, most, u64::try_from(default)?],
        "la description annonce d'autres nombres que ceux que l'outil applique : « {described} »"
    );
    Ok(())
}

/// L'ADR 0007 : « un outil de lecture n'a pas d'effet, et rend la même
/// réponse pour le même état ». L'ordre de la suite vient des cartes
/// ordonnées du domaine ; un parcours qui ne le serait pas rendrait deux
/// réponses différentes du même état, et le curseur de la première
/// désignerait un autre élément dans la seconde.
#[test]
fn two_calls_on_the_same_state_render_the_same_response() -> TestResult {
    let timeline = annotated()?;
    let first = page(&timeline, json!({ "limit": 3 }))?;
    assert_eq!(page(&timeline, json!({ "limit": 3 }))?, first);
    let cursor = first["next_cursor"].as_str().ok_or("curseur attendu")?;
    let next = json!({ "limit": 3, "cursor": cursor });
    let second = page(&timeline, next.clone())?;
    assert_eq!(page(&timeline, next)?, second);
    assert_ne!(second, first, "deux pages d'une même suite");
    // Les fixtures sont déterministes : reconstruite, la timeline porte les
    // mêmes identifiants, et l'outil en rend la même réponse.
    assert_eq!(page(&annotated()?, json!({ "limit": 3 }))?, first);
    Ok(())
}

/// Les quatre natures de piste, dans l'ordre d'empilement ; `large(0)`
/// apporte la piste `Video`.
#[test]
fn every_track_kind_reads_in_snake_case() -> TestResult {
    let mut timeline = fixtures::large(0)?;
    for (kind, name) in [
        (TrackKind::Audio, "A1"),
        (TrackKind::Subtitle, "S1"),
        (TrackKind::Text, "T1"),
    ] {
        timeline.add_track(kind, name)?;
    }
    let page = page(&timeline, json!({}))?;
    assert_eq!(
        each(&page, "tracks", "kind"),
        [
            json!("video"),
            json!("audio"),
            json!("subtitle"),
            json!("text")
        ],
        "{page}"
    );
    Ok(())
}

/// Les trois formes de fondu, chacune sur une coupe à elle.
#[test]
fn every_transition_kind_reads_in_snake_case() -> TestResult {
    let mut timeline = fixtures::large(6)?;
    let video = timeline.tracks().first().ok_or("piste attendue")?.id();
    let half = Timecode::new(1, 2)?;
    let track = timeline
        .track_mut(video)
        .ok_or(Error::UnknownTrack { track: video })?;
    for (at, kind) in [
        (1, TransitionKind::CrossFade),
        (3, TransitionKind::DipToBlack),
        (5, TransitionKind::DipToWhite),
    ] {
        track.set_transition(
            Timecode::new(at, 1)?,
            Transition {
                kind,
                duration: half,
            },
        )?;
    }
    let page = page(&timeline, json!({}))?;
    assert_eq!(
        each(&page, "transitions", "kind"),
        [
            json!("cross_fade"),
            json!("dip_to_black"),
            json!("dip_to_white")
        ],
        "{page}"
    );
    Ok(())
}

/// Les huit couleurs de marqueur, une par instant.
#[test]
fn every_marker_colour_reads_in_snake_case() -> TestResult {
    let mut timeline = fixtures::large(0)?;
    let colours = [
        MarkerColor::Red,
        MarkerColor::Orange,
        MarkerColor::Yellow,
        MarkerColor::Green,
        MarkerColor::Cyan,
        MarkerColor::Blue,
        MarkerColor::Purple,
        MarkerColor::White,
    ];
    for (at, color) in (0i64..).zip(colours) {
        let marker = Marker {
            id: timeline.fresh()?,
            at: Timecode::new(at, 1)?,
            label: "Repère".to_owned(),
            color,
            note: None,
        };
        timeline.markers_mut().insert(marker)?;
    }
    let page = page(&timeline, json!({}))?;
    assert_eq!(
        each(&page, "markers", "color"),
        [
            json!("red"),
            json!("orange"),
            json!("yellow"),
            json!("green"),
            json!("cyan"),
            json!("blue"),
            json!("purple"),
            json!("white")
        ],
        "{page}"
    );
    Ok(())
}
