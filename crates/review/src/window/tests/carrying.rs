//! Le port d'un média de la liste sur une piste, sur la fenêtre attachée
//! au bouchon (SV-350) : l'aperçu pendant le glissé, une seule insertion
//! au dépôt, rien hors des pistes ni après Échap, et sur le serveur
//! partagé, aucune relecture de suivi sous le port.
//!
//! L'écran est large, la liste des médias à gauche et la timeline en bas.
//! Le projet et ses abscisses sont décrits dans `mouse.rs` ; plan2, le
//! média 1, dure 4 s au catalogue, 160 pixels à 40 pixels par seconde. Le
//! moniteur y demande l'image de la tête de lecture dès l'attache, que le
//! bouchon refuse : chaque épreuve attend cette réponse avant le geste,
//! qu'elle ne réveille pas la fenêtre pendant lui.

use egui::{Key, Pos2, pos2};
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::following::{PROJECT, SECOND, frame_after, idle_for, sent, sent_since};
use super::mouse::{accepts, asked, edits, on, origin, quiet};
use super::rereading::busy;
use super::{Shown, TestResult, WIDE};
use crate::client::tests::bench::Bench;
use crate::client::tests::stub::Answers;
use crate::domain::Phase;

/// La fenêtre sur l'écran large, ses médias montrés et la première image
/// du moniteur répondue.
fn opened() -> Result<Shown, Box<dyn std::error::Error>> {
    settled(Shown::wide(accepts)?)
}

/// `shown`, ses médias montrés et la première image du moniteur répondue.
fn settled(mut shown: Shown) -> Result<Shown, Box<dyn std::error::Error>> {
    shown.until_shown("Médias")?;
    shown.until(|shown| {
        let window = shown.harness.state().as_ref();
        let phase = window.map(|window| window.review.phase());
        let Some(Phase::Attached(desk)) = phase else {
            return false;
        };
        desk.monitor().said().is_some() || desk.monitor().shot().is_some()
    })?;
    Ok(shown)
}

/// La ligne de `label` dans la liste des médias : le plus à gauche des
/// nœuds qui le portent, un média se nommant comme ses clips.
fn row(shown: &Shown, label: &str) -> Result<Pos2, String> {
    let nodes = shown.harness.query_all_by_label(label);
    let left = nodes.min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    Ok(left
        .ok_or_else(|| format!("« {label} » absent"))?
        .rect()
        .center())
}

/// Un appui sur la ligne de `label`, puis le pointeur mené à chacun des
/// points de `path`, une image chacun, sans relâcher ; puis une image de
/// plus, où se dessine l'aperçu de la dernière position.
fn carry(shown: &mut Shown, label: &str, path: &[Pos2]) -> TestResult {
    let from = row(shown, label)?;
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    for at in path {
        shown.harness.hover_at(*at);
    }
    shown.harness.step();
    shown.harness.step();
    Ok(())
}

/// Les images que le moniteur a demandées au bouchon.
fn previews(shown: &Shown) -> usize {
    sent(shown).iter().filter(|name| *name == "preview").count()
}

/// L'étendue horizontale de chaque nœud `label` depuis le bord gauche du
/// temps, en pixels arrondis.
fn spans(shown: &Shown, label: &str) -> Result<Vec<(f32, f32)>, String> {
    let origin = origin(shown)?;
    let nodes = shown.harness.query_all_by_label(label);
    let span = |node: egui_kittest::Node<'_>| {
        let rect = node.rect();
        (
            (rect.left() - origin).round(),
            (rect.right() - origin).round(),
        )
    };
    Ok(nodes.map(span).collect())
}

/// Plan2 porté de la liste au-dessus de V1, à 160 pixels : l'aperçu le
/// dessine là où le dépôt le poserait, de 160 à 320 pixels, sous son nom,
/// et rien ne part pendant le glissé.
///
/// La mutation qu'elle tue, dans `window/preview.rs` : le clip d'un dépôt
/// jamais dessiné, et le port sans rien à voir.
#[test]
fn a_medium_carried_over_v1_is_drawn_where_its_drop_would_lay_it() -> TestResult {
    let mut shown = opened()?;
    let before = asked(&shown);
    let v1 = on(&shown, "V1", 160.0)?;
    carry(&mut shown, "plan2.mp4", &[v1])?;
    let laid = spans(&shown, "plan2.mp4")?;
    assert!(laid.contains(&(160.0, 320.0)), "{laid:?}");
    assert!(quiet(&shown), "un appel pendant le glissé");
    assert_eq!(asked(&shown), before);
    Ok(())
}

/// LE CRITÈRE, contre le bouchon : plan2 déposé sur V1 à 160 pixels envoie
/// une seule insertion, en 4 s, lu de zéro sur ses 4 s ; la scène relue
/// après elle, le moniteur redemande son image, une seule fois.
///
/// Les mutations qu'elle tue : dans `window/library.rs`, la ligne glissée
/// qui ne donne jamais son média à la main, et rien ne part ; dans
/// `domain/desk.rs`, la scène écrite qui n'avance pas la génération, et le
/// moniteur garde l'image d'avant le dépôt.
#[test]
fn a_medium_dropped_on_v1_sends_one_insert_at_the_frame_under_the_pointer() -> TestResult {
    let mut shown = opened()?;
    let before = previews(&shown);
    let v1 = on(&shown, "V1", 160.0)?;
    carry(&mut shown, "plan2.mp4", &[v1])?;
    shown.harness.drop_at(v1);
    shown.harness.step();
    shown.until_answered()?;
    let source = json!({ "media_id": "1", "start": "0/1", "duration": "4/1" });
    let insert = json!({ "op": "insert", "track_id": "4", "at": "4/1", "source": source });
    assert_eq!(edits(&shown), [insert]);
    shown.until(|shown| previews(shown) > before)?;
    assert_eq!(previews(&shown), before + 1);
    Ok(())
}

/// Plan2 porté au-dessus de V1, puis relâché sur le moniteur : rien ne
/// part.
///
/// La mutation qu'elle tue, dans `window/grip/carry.rs` : le pointeur
/// parti des pistes qui garde la dernière insertion proposée, que le
/// relâchement envoie.
#[test]
fn a_medium_released_off_the_lanes_sends_nothing() -> TestResult {
    let mut shown = opened()?;
    let before = asked(&shown);
    let v1 = on(&shown, "V1", 160.0)?;
    let monitor = pos2(800.0, 300.0);
    carry(&mut shown, "plan2.mp4", &[v1, monitor])?;
    shown.harness.drop_at(monitor);
    shown.harness.step();
    assert!(quiet(&shown), "un appel après le relâchement");
    assert_eq!(asked(&shown), before);
    Ok(())
}

/// Plan2 porté au-dessus de V1, puis Échap : son aperçu tombe, et le
/// relâchement sur V1 n'envoie rien.
///
/// La mutation qu'elle tue, dans `window/grip/carry.rs` : Échap jamais lu,
/// et le relâchement envoie l'insertion.
#[test]
fn escape_drops_the_carried_medium_and_its_release_sends_nothing() -> TestResult {
    let mut shown = opened()?;
    let before = asked(&shown);
    let v1 = on(&shown, "V1", 160.0)?;
    carry(&mut shown, "plan2.mp4", &[v1])?;
    shown.harness.key_press(Key::Escape);
    shown.harness.step();
    let laid = spans(&shown, "plan2.mp4")?;
    assert!(!laid.contains(&(160.0, 320.0)), "{laid:?}");
    shown.harness.drop_at(v1);
    shown.harness.step();
    assert!(quiet(&shown), "un appel après le relâchement");
    assert_eq!(asked(&shown), before);
    Ok(())
}

/// Sur le serveur partagé, plan2 porté au-dessus de V1 : la notification
/// de ce que l'agent écrit ne relit rien tant qu'il l'est. Le dépôt écrit,
/// et la relecture de l'écriture lit ce que la notification annonçait :
/// rien d'autre ne part ensuite, hors des images du moniteur.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : le port qui ne tient
/// pas la main ; la relecture part sous lui, et le dépôt, que le modèle
/// refuse tant qu'elle est en vol, se perd sans un mot.
#[test]
fn a_carried_medium_puts_off_the_reread_until_its_drop() -> TestResult {
    let mut shown = settled(Shown::framed(Bench::sharing(Answers::Each(accepts))?, WIDE))?;
    let v1 = on(&shown, "V1", 160.0)?;
    carry(&mut shown, "plan2.mp4", &[v1])?;
    while shown.rings.try_recv().is_ok() {}
    let before = sent(&shown).len();
    shown.stub.notify(PROJECT);
    frame_after(&mut shown, 1)?;
    idle_for(&mut shown, SECOND)?;
    shown.harness.drop_at(v1);
    shown.harness.step();
    assert!(busy(&shown), "le dépôt n'a rien écrit");
    while busy(&shown) {
        frame_after(&mut shown, 1)?;
    }
    idle_for(&mut shown, SECOND)?;
    let mut desk = sent_since(&shown, before);
    desk.retain(|sent| sent != "preview");
    assert_eq!(desk, ["timeline_edit", "resources/read"]);
    Ok(())
}
