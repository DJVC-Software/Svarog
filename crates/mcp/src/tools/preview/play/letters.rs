//! Les titres que la fenêtre dessine elle-même (SV-470), et ceux qui restent
//! dans l'image rendue ici.
//!
//! **La fenêtre pose les calques texte** par-dessus les morceaux, à chaque
//! image, depuis la scène qu'elle tient (`review/src/overlay.rs`). Ils sont
//! donc ôtés de la timeline dont l'image se rend et se nomme : taper,
//! déplacer, ajouter ou retirer un titre ne change plus l'empreinte d'aucun
//! morceau, et rien ne se rend.
//!
//! **La machine à écrire reste ici** : elle découpe le texte en étapes
//! (`render/compile/text/typed.rs`), que la fenêtre ne rejoue pas. Ces
//! calques restent dans l'image, et la réponse les nomme avec leur raison,
//! comme la tige nomme les clips qu'elle porte. La règle est la même des
//! deux côtés (`review/src/overlay/frame.rs`).
//!
//! **La durée du montage ne bouge pas** : un titre qui finit après le
//! dernier clip prolonge l'image de noir. Ôté, il raccourcirait la
//! timeline de l'image ; un calque transparent prend alors sa place sur la
//! fin qu'il tenait, le même tant que cette fin ne change pas.

use serde_json::Value;
use svarog_timeline::{
    AnimationKind, Finish, LayerId, Rgba, TextLayer, TextStyle, TimeRange, Timeline, TrackKind,
};

/// La timeline de l'image sans les titres que la fenêtre dessine.
pub(super) struct Letters {
    /// Sa forme écrite, que les empreintes des morceaux lisent.
    pub(super) written: Value,
    /// Elle-même, que les morceaux rendent.
    pub(super) timeline: Timeline,
    /// Les calques qui restent dans l'image, à la machine à écrire.
    pub(super) kept: Vec<LayerId>,
}

/// La timeline de l'image de `timeline`, écrite en `written`, sans les
/// titres que la fenêtre dessine si elle les dessine (`live`) ; `None`
/// sinon, l'image les rendant tous.
///
/// # Errors
///
/// La timeline écrite sans eux ne se relit pas.
pub(super) fn picture(
    timeline: &Timeline,
    written: &Value,
    live: bool,
) -> Result<Option<Letters>, serde_json::Error> {
    live.then(|| lettered(timeline, written)).transpose()
}

/// `timeline`, écrite en `written`, sans les titres que la fenêtre dessine.
///
/// # Errors
///
/// La timeline écrite sans eux ne se relit pas.
fn lettered(timeline: &Timeline, written: &Value) -> Result<Letters, serde_json::Error> {
    let texts = timeline
        .tracks()
        .iter()
        .enumerate()
        .filter(|(_, track)| track.kind() == TrackKind::Text);
    let (mut drawn, mut kept, mut last) = (Vec::new(), Vec::new(), None::<(usize, &TextLayer)>);
    for (rank, track) in texts {
        for layer in track.layers() {
            if typed(layer) {
                kept.push(layer.id);
                continue;
            }
            drawn.push(serde_json::to_value(layer.id)?);
            if last.is_none_or(|(_, latest)| latest.range.end() < layer.range.end()) {
                last = Some((rank, layer));
            }
        }
    }
    let mut written = written.clone();
    strip(&mut written, &drawn);
    let mut stripped: Timeline = serde_json::from_value(written.clone())?;
    if let Some((rank, layer)) = last
        && let Some(ghost) = ghost(layer, stripped.duration(), timeline.duration())
    {
        if let Some(layers) = written["tracks"][rank]["layers"].as_array_mut() {
            layers.push(serde_json::to_value(ghost)?);
        }
        stripped = serde_json::from_value(written.clone())?;
    }
    Ok(Letters {
        written,
        timeline: stripped,
        kept,
    })
}

/// Vrai si `layer` entre ou sort à la machine à écrire.
fn typed(layer: &TextLayer) -> bool {
    [layer.motion.entrance, layer.motion.exit]
        .into_iter()
        .flatten()
        .any(|animation| animation.kind == AnimationKind::Typewriter)
}

/// Les calques nommés dans `drawn` ôtés des pistes de `written`.
fn strip(written: &mut Value, drawn: &[Value]) {
    let Some(tracks) = written["tracks"].as_array_mut() else {
        return;
    };
    for track in tracks {
        if let Some(layers) = track["layers"].as_array_mut() {
            layers.retain(|layer| !drawn.contains(&layer["id"]));
        }
    }
}

/// Le calque transparent qui tient la fin de `layer` de `from` à `to`, si
/// la timeline sans lui finit plus tôt.
fn ghost(
    layer: &TextLayer,
    from: svarog_timeline::Timecode,
    to: svarog_timeline::Timecode,
) -> Option<TextLayer> {
    let span = to.checked_sub(from).ok().filter(|span| span.num() > 0)?;
    let range = TimeRange::new(from, span).ok()?;
    let style = TextStyle {
        color: Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        },
        outline: None,
        background: None,
        finish: Finish::default(),
        ..layer.style.clone()
    };
    TextLayer::new(layer.id, range, ".", style).ok()
}

#[cfg(test)]
mod tests;
