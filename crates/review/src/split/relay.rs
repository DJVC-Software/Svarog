//! Le relais du clavier entre les fenêtres du montage. Le système ne donne
//! une touche qu'à la fenêtre qui a le focus, et egui ne la lit que dans
//! l'image de cette fenêtre ; or chaque raccourci du montage se lit à un
//! seul endroit : Espace et les flèches dans la fenêtre de montage
//! (`window/keys.rs`), S, Suppr ou Ctrl+C dans la timeline
//! (`grip/keyed.rs`). Tapée dans le moniteur détaché, S ne couperait rien.
//!
//! **Ce qu'une fenêtre ne prend pas passe aux autres**, à l'image
//! suivante : à son arrivée, une fenêtre du montage note les touches que
//! le système lui a données, puis reçoit celles que les autres n'ont pas
//! prises ; à son départ, celles des siennes qui restent sont relayées.
//! Une touche relayée ne l'est pas une seconde fois : seules les touches
//! notées à l'arrivée repartent. Rien sous un champ ou un bouton qui tient
//! le clavier, ni Échap ni Entrée, que les widgets lisent sans les
//! prendre.
//!
//! **Seulement entre fenêtres natives** : dessinées dans la principale
//! (les épreuves), toutes lisent déjà le même clavier.

use egui::{Context, Event, Id, Key, ViewportId};

/// Les touches en route d'une fenêtre à l'autre.
#[derive(Clone, Debug, Default)]
struct Relay {
    /// Celles de l'image d'avant, à remettre.
    pending: Vec<(ViewportId, Event)>,
    /// Celles de l'image en cours, qui partiront à la suivante.
    fresh: Vec<(ViewportId, Event)>,
    /// L'heure d'egui où `pending` a été posé : une image du montage qui
    /// ne vient que bien plus tard, l'onglet repris, ne les remet pas.
    since: f64,
}

/// Le temps, en secondes, au-delà duquel une touche relayée est périmée.
const STALE: f64 = 0.5;

/// Les touches qu'une fenêtre a reçues du système à son arrivée.
#[derive(Debug, Default)]
pub(crate) struct Arrival {
    native: Vec<Event>,
}

fn key() -> Id {
    Id::new("svarog-relais-clavier")
}

/// Vrai si `event` est un raccourci qui se relaie.
fn relayed(event: &Event) -> bool {
    match event {
        Event::Key {
            key, pressed: true, ..
        } => !matches!(key, Key::Escape | Key::Enter),
        Event::Copy | Event::Cut | Event::Paste(_) => true,
        _ => false,
    }
}

/// À l'arrivée dans une fenêtre du montage : ses touches notées, et celles
/// que les autres fenêtres n'ont pas prises, remises.
pub(crate) fn arrive(ctx: &Context) -> Arrival {
    if ctx.embed_viewports() {
        return Arrival::default();
    }
    let here = ctx.viewport_id();
    let native = ctx.input(|input| {
        input
            .events
            .iter()
            .filter(|e| relayed(e))
            .cloned()
            .collect()
    });
    let relay = ctx.data(|data| data.get_temp::<Relay>(key()).unwrap_or_default());
    let now = ctx.input(|input| input.time);
    let fresh = now - relay.since < STALE;
    let elsewhere: Vec<Event> = relay
        .pending
        .into_iter()
        .filter(|_| fresh)
        .filter(|(from, _)| *from != here)
        .map(|(_, event)| event)
        .collect();
    if !elsewhere.is_empty() && !ctx.egui_wants_keyboard_input() {
        ctx.input_mut(|input| input.events.extend(elsewhere));
    }
    Arrival { native }
}

/// Au départ d'une fenêtre du montage : celles de ses touches notées à
/// l'arrivée que rien n'a prises, à relayer.
pub(crate) fn leave(ctx: &Context, arrival: Arrival) {
    if arrival.native.is_empty() || ctx.egui_wants_keyboard_input() {
        return;
    }
    let here = ctx.viewport_id();
    let left: Vec<(ViewportId, Event)> = ctx.input(|input| {
        arrival
            .native
            .into_iter()
            .filter(|event| input.events.contains(event))
            .map(|event| (here, event))
            .collect()
    });
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Relay>(key())
            .fresh
            .extend(left);
    });
}

/// À la fin de l'image : ce qui a été relayé part à la suivante, qu'on
/// demande aussitôt.
pub(crate) fn turn(ctx: &Context) {
    let now = ctx.input(|input| input.time);
    let waiting = ctx.data_mut(|data| {
        let relay = data.get_temp_mut_or_default::<Relay>(key());
        relay.pending = std::mem::take(&mut relay.fresh);
        relay.since = now;
        !relay.pending.is_empty()
    });
    if waiting {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Key, Modifiers};

    use super::relayed;

    fn pressed(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn a_pressed_shortcut_is_relayed() {
        assert!(relayed(&pressed(Key::S)));
        assert!(relayed(&pressed(Key::Space)));
        assert!(relayed(&Event::Copy));
    }

    #[test]
    fn escape_enter_releases_and_typing_stay_in_their_window() {
        assert!(!relayed(&pressed(Key::Escape)));
        assert!(!relayed(&pressed(Key::Enter)));
        let released = Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        assert!(!relayed(&released));
        assert!(!relayed(&Event::Text("s".into())));
    }
}
