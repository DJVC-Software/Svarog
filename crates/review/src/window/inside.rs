//! Un bloc imbriqué ouvert dans la timeline (SV-526) : un double-clic sur
//! son pavé l'ouvre, le fil d'Ariane (« Projet › Bloc 1 ») dit où l'on est
//! et ramène au projet.
//!
//! **La timeline montre le contenu du bloc, et ses gestes l'écrivent.**
//! La scène du bloc est tirée de celle du projet (`Scene::inside`), sans
//! rien redemander, et refaite à chaque relecture qui change le
//! catalogue. Chaque écriture que la vue de la timeline rend part dans le
//! bloc (`Op::Inside`) : un pas de l'historique commun, qu'Annuler défait
//! comme un autre. Imbriquer et désimbriquer ne se jouent pas dans un
//! bloc ouvert, et n'y partent pas.
//!
//! **La demande passe par la mémoire d'egui**, comme le tableau des
//! fenêtres (`split/board.rs`) : le pavé et le fil d'Ariane sont dessinés
//! loin de la fenêtre, qui la lit à l'image suivante.
//!
//! Un bloc qui n'en est plus un, ou dont la lecture n'a pas rendu le
//! contenu, se referme : la timeline revient au projet.

use egui::{Context, Id, Ui};

use crate::domain::{Edit, Facts, Op, Phase, Scene};

/// Ce qu'un double-clic ou le fil d'Ariane demande pendant une image.
#[derive(Clone, Debug)]
enum Asked {
    /// Ouvrir le bloc de ce média.
    Open(String),
    /// Revenir au projet.
    Close,
}

fn key() -> Id {
    Id::new("svarog-bloc-ouvert")
}

/// Demande d'ouvrir le bloc dont `media` est le média.
pub(super) fn open(ctx: &Context, media: &str) {
    let asked = Asked::Open(media.to_owned());
    ctx.data_mut(|data| data.insert_temp(key(), asked));
}

/// Le bloc ouvert dans la timeline, s'il y en a un.
#[derive(Debug, Default)]
pub(super) struct Inside {
    opened: Option<Opened>,
}

/// Un bloc ouvert, et la scène de son contenu.
#[derive(Debug)]
struct Opened {
    media: String,
    name: String,
    /// Ce que le projet portait quand la scène a été tirée : une relecture
    /// qui le change la fait tirer de nouveau.
    facts: Facts,
    scene: Scene,
}

impl Inside {
    /// La demande de l'image d'avant prise, et la scène du bloc suivie
    /// sur le projet que `phase` montre.
    pub(super) fn follow(&mut self, ctx: &Context, phase: &Phase) {
        let asked = ctx.data_mut(|data| {
            let asked = data.get_temp::<Asked>(key());
            data.remove::<Asked>(key());
            asked
        });
        let Phase::Attached(desk) = phase else {
            self.opened = None;
            return;
        };
        let media = match asked {
            Some(Asked::Open(media)) => Some(media),
            Some(Asked::Close) => None,
            None => self.opened.as_ref().map(|opened| opened.media.clone()),
        };
        let kept = self.opened.take();
        self.opened = media.and_then(|media| reopened(kept, desk.scene(), media));
    }

    /// La scène du bloc ouvert ; `None` dans le projet.
    pub(super) fn scene(&self) -> Option<&Scene> {
        self.opened.as_ref().map(|opened| &opened.scene)
    }

    /// L'écriture `edit` de la vue de la timeline, s'il y en a une, portée
    /// au bloc ouvert ;
    /// telle quelle dans le projet. `None` pour imbriquer ou désimbriquer
    /// dans un bloc ouvert, que le serveur ne joue pas dans un lot.
    pub(super) fn tagged(&self, edit: Option<Edit>) -> Option<Edit> {
        let (Some(opened), Some(edit)) = (&self.opened, &edit) else {
            return edit;
        };
        if matches!(edit.op, Op::Nest(_) | Op::Unnest(_)) {
            return None;
        }
        // La garde relirait une piste du projet : dans le bloc, c'est le
        // serveur qui compare ce que la scène a lu (`seen`).
        Some(Edit {
            op: Op::Inside(opened.media.clone(), Box::new(edit.op.clone())),
            guard: Vec::new(),
        })
    }

    /// Le fil d'Ariane au-dessus des pistes, dans un bloc ouvert :
    /// « Projet » ramène au projet.
    pub(super) fn crumbs(&self, ui: &mut Ui) {
        let Some(opened) = &self.opened else {
            return;
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let back = ui
                .button("Projet")
                .on_hover_text("Revenir à la timeline du projet");
            if back.clicked() {
                ui.ctx()
                    .data_mut(|data| data.insert_temp(key(), Asked::Close));
            }
            ui.label("›");
            ui.strong(&opened.name);
        });
    }
}

/// `kept` s'il montre encore `media` sur le projet tel qu'il est ; sinon
/// la scène de `media` tirée de `project`, s'il est un bloc dont le
/// contenu a été lu.
fn reopened(kept: Option<Opened>, project: &Scene, media: String) -> Option<Opened> {
    let same = |opened: &Opened| opened.media == media && opened.facts == *project.facts();
    if let Some(opened) = kept.filter(same) {
        return Some(opened);
    }
    let scene = project.inside(&media)?;
    let medium = project
        .facts()
        .media
        .iter()
        .find(|medium| medium.id == media);
    let name = medium.and_then(|medium| medium.name.clone());
    Some(Opened {
        name: name.unwrap_or_else(|| media.clone()),
        media,
        facts: project.facts().clone(),
        scene,
    })
}
