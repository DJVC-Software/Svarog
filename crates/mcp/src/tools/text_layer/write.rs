//! Les trois écritures sur l'éditeur : poser, changer, retirer.
//!
//! Chacune appelle la méthode de l'éditeur qui la porte à l'historique ;
//! ce sont ses règles qui décident, jamais les nôtres. Ce qui peut refuser
//! se juge **avant** l'appel qui écrit : le texte et la position se posent
//! sur un calque encore hors de la timeline — neuf pour `create`, copie de
//! celui en place pour `update` —, et l'éditeur ne reçoit qu'un calque que
//! le domaine a déjà accepté. Un refus laisse donc les pistes et
//! l'historique tels qu'ils étaient — le générateur d'identifiants à part,
//! pour un seul cas.
//!
//! **Un `create` que la timeline refuse consomme un identifiant**, comme un
//! `insert` de `timeline_edit` (`timeline/edit/place.rs`). Piste inconnue,
//! borne hors trame, piste d'une autre nature, chevauchement : la commande
//! seule les juge, sur un calque qui porte déjà l'identifiant tiré, et le
//! générateur ne se défait pas. Ce générateur est un champ de la timeline,
//! que la sauvegarde suivante écrit ; le calque suivant prend l'identifiant
//! d'après, et `layer_overlap` nomme en `b` l'identifiant tiré, qu'aucun
//! calque ne porte. Le texte et la position, eux, se jugent avant le
//! tirage : leur refus ne consomme rien.

use svarog_timeline::{Editor, Error, FrameRate, IdGen, LayerError, LayerId, TextLayer};

use crate::tools::tracks::TrackRef;

use super::params::{Changes, Draft, animation};

/// Pose le calque de `draft` sur `track` et rend son identifiant.
///
/// # Errors
///
/// Ce que le domaine refuse du nom de la piste ; [`Error::Text`] et
/// [`Error::PositionOutOfImage`] du calque, [`Error::Text`] aussi sur la
/// durée d'un geste ; [`Error::IdsExhausted`] si
/// le générateur est épuisé ; puis ce que
/// [`Editor::add_layer`] refuse : piste inconnue, borne hors trame, piste
/// d'une autre nature, chevauchement.
pub(super) fn create(
    editor: &mut Editor,
    track: &TrackRef,
    draft: Draft,
) -> Result<LayerId, Error> {
    let track = track.resolve(editor.timeline())?;
    // Un identifiant d'essai, d'un générateur à part : le calque se juge
    // sans rien tirer de celui de la timeline. L'essai ne va jamais plus
    // loin que cette fonction, remplacé avant que l'éditeur ne voie le
    // calque.
    let trial: LayerId = IdGen::new().fresh()?;
    let mut layer = TextLayer::new(trial, draft.range, draft.content, draft.style)?;
    if let Some(anchor) = draft.anchor {
        layer.anchor = anchor;
    }
    if let Some((x, y)) = draft.position {
        layer.set_position(x, y)?;
    }
    let rate = editor.timeline().settings().frame_rate();
    layer.motion.entrance = animation(draft.entrance, rate)?;
    layer.motion.exit = animation(draft.exit, rate)?;
    let id: LayerId = editor.fresh()?;
    layer.id = id;
    editor.add_layer(track, layer)?;
    Ok(id)
}

/// Change les champs de `changes` sur le calque `id`.
///
/// Un changement qui rend le calque à l'identique n'écrit rien et ne se
/// garde pas : l'éditeur compare avant d'écrire.
///
/// # Errors
///
/// [`LayerError::UnknownLayer`] si aucun calque ne porte `id` ;
/// [`Error::Text`] et [`Error::PositionOutOfImage`] du calque changé ;
/// puis ce que [`Editor::update_layer`] refuse : plage déplacée hors
/// trame, chevauchement.
pub(super) fn update(editor: &mut Editor, id: LayerId, changes: Changes) -> Result<(), Error> {
    let mut layer = editor
        .timeline()
        .layer(id)
        .map(|(_, layer)| layer.clone())
        .ok_or(LayerError::UnknownLayer { layer: id })?;
    let rate = editor.timeline().settings().frame_rate();
    changes.apply(&mut layer, rate)?;
    editor.update_layer(layer)
}

/// Retire le calque `id`.
///
/// # Errors
///
/// [`LayerError::UnknownLayer`] si aucun calque ne le porte. Le domaine,
/// lui, ne refuse rien : il rend `None` et ne garde rien à défaire. C'est
/// la frontière qui en fait un refus, comme `remove_track` de
/// `timeline_edit` : l'agent qui nomme un calque absent a un modèle faux
/// de l'état, et une réponse de succès le lui cacherait.
pub(super) fn delete(editor: &mut Editor, id: LayerId) -> Result<(), Error> {
    editor
        .remove_layer(id)
        .map(|_| ())
        .ok_or_else(|| LayerError::UnknownLayer { layer: id }.into())
}

impl Changes {
    /// Pose les changements sur `layer` ; sur refus, `layer` est une copie
    /// que personne ne relit.
    fn apply(self, layer: &mut TextLayer, rate: FrameRate) -> Result<(), Error> {
        if let Some(range) = self.range {
            layer.range = range;
        }
        if let Some(content) = self.content {
            layer.set_content(content)?;
        }
        if let Some(anchor) = self.anchor {
            layer.anchor = anchor;
        }
        if let Some((x, y)) = self.position {
            layer.set_position(x, y)?;
        }
        if let Some(preset) = self.preset {
            layer.style = preset.apply(&layer.style);
        }
        self.style.apply(&mut layer.style);
        if let Some(entrance) = self.entrance {
            layer.motion.entrance = animation(entrance, rate)?;
        }
        if let Some(exit) = self.exit {
            layer.motion.exit = animation(exit, rate)?;
        }
        Ok(())
    }
}
