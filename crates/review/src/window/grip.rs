//! La main sur la vue : ce que la souris et le clavier y prennent, et
//! l'opération qui en sort (SV-242).
//!
//! **Le geste se tient ici, il se juge ailleurs.** L'appui dit ce qu'il
//! prend ([`Hold`]) ; le geste pur ([`Grip`]) en tient l'aperçu et rend,
//! au relâchement, l'opération et sa garde ; la fenêtre la propose au
//! modèle, et le serveur juge. Rien ici ne lit une règle du domaine : un
//! verrou, une collision ou un fondu trop long se lisent dans la scène ou
//! dans la réponse.
//!
//! **Un appui ne prend qu'une fois egui décidé.** Un clip, ou un calque
//! (SV-351), sent le clic et le glissé : egui ne tient l'appui pour un
//! glissé qu'au-delà de six pixels (`max_click_dist`), ou tenu longtemps ;
//! en deçà, c'est un clic, qui le choisit : le clip que COMMAND+B coupe à
//! la tête de lecture (`keyed.rs`), le calque que l'inspecteur montre.
//! L'appui se lit alors à son origine : un bord, ou le corps. Puis le
//! geste suit le pointeur lui-même et non le nœud du clip : l'aperçu
//! déplace ce nœud, sur une autre piste parfois, où il change
//! d'identifiant. egui décide le glissé en dessinant le clip, une fois la
//! bande montrée : l'aperçu paraît à l'image suivante, que la décision
//! demande, pour qu'il paraisse même si le pointeur ne bouge plus.
//!
//! **L'écart se compte en pixels entiers**, de l'origine de l'appui à la
//! position du pointeur, celle du relâchement à la fin : ni la somme des
//! pas d'une image à l'autre, ni un flottant rendu en temps.
//!
//! **Ce qu'un appui prend se lit dans `hold.rs`** : un bord libre se
//! rogne, le bord commun de deux clips roule leur coupe, Alt et Alt+Maj
//! sur le corps glissent son contenu ou le font coulisser (SV-482). Le
//! curseur dit le geste au survol et pendant le glissé, la bulle son
//! écart en images (`timeline/bubble.rs`).
//!
//! **Échap abandonne**, sans appel : le relâchement qui suit ne rend rien.
//!
//! **Une écriture en vol gèle la main.** Aucun appui ne prend, aucune coupe
//! ne part, et l'aperçu relâché reste montré jusqu'à la réponse ; la scène
//! du serveur le remplace alors en entier, et rien n'en reste. Une
//! relecture en vol la gèle aussi : le modèle n'accepte aucun geste avant
//! sa réponse, et un geste relâché pendant ce temps retomberait sans rien
//! écrire.
//!
//! **Le corps d'un clip choisi avec d'autres déplace toute la sélection**
//! (SV-404) : l'aperçu les montre tous, et le relâchement rend un seul lot.
//!
//! **Suppr retire le clip choisi** (SV-364, `scrap.rs`). Les autres
//! touches qui écrivent, la coupe, le marqueur, annuler et rétablir, sont
//! dans `keyed.rs` (SV-398).
//!
//! **Un média porté de la liste est un geste de la main** (SV-350,
//! `carry.rs`) : il se tient comme un glissé, et rien d'autre ne commence
//! tant qu'il dure.

mod carry;

mod action;
mod chosen;
mod hold;
mod joint;
mod keyed;
mod menu;
mod pick;
mod scrap;
mod touch;

use egui::{Key, Pos2, Ui};

use super::lanes;
use super::timeline::{Canvas, offset};
use crate::domain::{
    Carry, Copied, Edit, Grip, Hold, ItemId, Looks, Preview, Readout, Scene, Stage,
};
pub(super) use action::Action;
use chosen::Chosen;
pub(super) use hold::hint;
use hold::{icon, press};
pub(super) use pick::Swept;
pub(super) use touch::{Cutting, Touch};

/// La main : le geste en cours, le clip choisi, et l'aperçu qui attend la
/// réponse de son écriture.
#[derive(Debug, Default)]
pub(super) struct Hand {
    grip: Grip,
    /// Où l'appui a pris ; `None` sans geste en cours.
    origin: Option<Pos2>,
    /// Le média porté de la liste ; `None` hors d'un port.
    carry: Option<Carry>,
    /// Le clip, le calque ou la réplique du dernier clic.
    selected: Option<Chosen>,
    /// Les autres clips choisis avec lui, par Maj+clic, Ctrl+clic ou le
    /// rectangle (SV-399, `pick.rs`).
    also: Vec<ItemId>,
    /// Le clip que Ctrl+C a copié (SV-399).
    copied: Option<Copied>,
    /// Les réglages de l'image du clip du dernier clic, que Ctrl+C a
    /// copiés avec lui (SV-466).
    looks: Option<Looks>,
    /// L'aperçu relâché, montré tant que son écriture est en vol.
    pending: Option<Preview>,
    /// Vrai tant qu'un appel est en vol, écriture ou relecture.
    busy: bool,
}

/// Un appui que egui vient de décider glissé : ce qu'il prend, lu à son
/// origine.
#[derive(Debug)]
struct Press {
    hold: Hold,
    origin: Pos2,
}

impl Hand {
    /// Dit à la main si un appel est en vol ; l'aperçu relâché tombe dès
    /// qu'aucun ne l'est plus, la scène du serveur l'ayant remplacé.
    pub(super) fn settle(&mut self, busy: bool) {
        self.busy = busy;
        if !busy {
            self.pending = None;
        }
    }

    /// Vrai tant qu'un geste est tenu, de l'appui au relâchement, ou qu'un
    /// média est porté, de la liste au dépôt.
    pub(super) const fn holding(&self) -> bool {
        self.origin.is_some() || self.carry.is_some()
    }

    /// L'aperçu à montrer : celui du geste en cours ou du média porté,
    /// sinon celui qui attend sa réponse.
    pub(super) fn shown(&self) -> Option<&Preview> {
        let carried = self.carry.as_ref().and_then(Carry::preview);
        self.grip.preview().or(carried).or(self.pending.as_ref())
    }

    /// Ce que la bulle dit du roll, du slip ou du slide tenu (SV-482).
    pub(super) fn readout(&self) -> Option<Readout> {
        self.grip.readout()
    }

    /// Le clip ou le calque choisi.
    pub(super) fn selected(&self) -> Option<&ItemId> {
        match &self.selected {
            Some(Chosen::Item(id)) => Some(id),
            Some(Chosen::Cue { .. } | Chosen::Transition(..)) | None => None,
        }
    }

    /// Le geste en cours suit le pointeur ; au relâchement, l'opération
    /// qu'il propose, et son aperçu reste en attente de la réponse.
    pub(super) fn follow(&mut self, ui: &Ui, scene: &Scene, canvas: &Canvas) -> Option<Edit> {
        let origin = self.origin?;
        let (escape, at, down) = ui.input(|input| {
            let pointer = &input.pointer;
            let escape = input.key_pressed(Key::Escape);
            (escape, pointer.interact_pos(), pointer.primary_down())
        });
        if escape {
            self.grip.cancel();
            self.origin = None;
            return None;
        }
        if let Some(at) = at {
            let over = lanes::under(canvas, scene, at.y);
            self.grip.drag(scene, offset(at.x - origin.x), over);
        }
        if let Some(readout) = self.grip.readout() {
            ui.ctx().set_cursor_icon(icon(readout.gesture, true));
        }
        if down {
            return None;
        }
        self.origin = None;
        let shown = self.grip.preview().cloned();
        let edit = self.grip.release()?;
        self.pending = shown;
        Some(edit)
    }

    /// Ce que le pointeur a fait aux clips : un clic choisit, Maj ou Ctrl
    /// tenu ajoute ou retire de la sélection, un clic droit choisit le clip
    /// s'il ne l'est pas, un glissé décidé commence un geste, la vue
    /// montrant `stage`, sauf pendant un geste ou un appel en vol ; et
    /// l'écriture que demande le menu du clic droit.
    pub(super) fn touched(&mut self, scene: &Scene, stage: &Stage, touch: Touch) -> Option<Edit> {
        if let Some((clip, adding)) = touch.click {
            self.pick(clip, adding);
        }
        if let Some(clip) = touch.pointed
            && !self.chosen().contains(&clip)
        {
            self.pick(clip, false);
        }
        if let Some(press) = touch.press
            && !self.busy
            && !self.holding()
        {
            let hold = self.flock(press.hold);
            self.grip.press(scene, stage.clone(), hold);
            self.origin = Some(press.origin);
        }
        if let Some(cut) = touch.cut {
            return self.cut(scene, cut);
        }
        self.act(scene, stage, touch.menu?)
    }

    /// Ce qu'une coupe a reçu : sa transition choisie, ou l'écriture de son
    /// menu, sauf pendant un geste ou un appel en vol (SV-444).
    fn cut(&mut self, scene: &Scene, cut: Cutting) -> Option<Edit> {
        match cut {
            Cutting::Chosen(track, at) => {
                self.choose_transition(track, at);
                None
            }
            _ if self.busy || self.holding() => None,
            Cutting::Shaped(track, at, Some(kind)) => Edit::shape(scene, &track, at, kind),
            Cutting::Shaped(track, at, None) => Edit::unshape(scene, &track, at),
        }
    }
}

impl Hand {
    /// Le corps d'un clip choisi avec d'autres emporte la sélection entière
    /// (SV-404) ; tout autre appui reste tel quel.
    fn flock(&self, hold: Hold) -> Hold {
        let chosen = self.chosen();
        match hold {
            Hold::Body(clip) if chosen.len() > 1 && chosen.contains(&clip) => {
                let others = chosen.into_iter().filter(|other| *other != clip).collect();
                Hold::Flock(clip, others)
            }
            hold => hold,
        }
    }
}
