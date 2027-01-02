//! Ce que les menus demandent à la fenêtre d'un projet (SV-418), mené par
//! la logique du bouton ou de la touche qui fait la même chose : Exporter
//! et Importer comme leurs boutons, l'édition comme ses touches
//! (`grip/action.rs`), le zoom comme + et - (`input.rs`), les raccourcis
//! comme F1 (`help.rs`).
//!
//! **Quitter le projet passe par le studio** : fermer le projet, en ouvrir
//! un autre ou en créer un neuf rendent l'accueil, que seul le studio
//! montre (`studio.rs`). La fenêtre garde la demande jusqu'à ce qu'aucune
//! écriture ne soit en vol, puis la rend ([`Window::take_leaving`]).
//!
//! **Fermer pendant une écriture se confirme** : Ctrl+W et Ctrl+Q disent
//! qu'une écriture est en cours, et la fermeture n'a lieu qu'à sa réponse,
//! comme la case de fermeture (`closing.rs`).

use egui::{Context, Modal, RichText, Ui, ViewportCommand, ViewportId};

use super::Window;
use super::grip::{Action, Swept};
use super::input::{self, Framing};
use super::menus::{self, Able, Command, Offer};
use super::points::{self, Mark};
use super::screen::Ask;
use super::{help, style};
use crate::domain::{Gap, Glide, Phase, ProjectPath, Toward, ZoomStep};
use crate::split::board::{self, Ask as Request};

impl Window {
    /// Ouvre la fenêtre au retour à l'accueil : Fermer le projet, Nouveau
    /// projet, Ouvrir et `recents` s'y offrent.
    pub(crate) fn welcome_back(&mut self, recents: Vec<ProjectPath>) {
        self.menus.leave = Some(Leave {
            recents,
            asked: None,
        });
    }

    /// La demande de retour à l'accueil, une fois aucune écriture en vol ;
    /// l'affiche du projet est gardée avant.
    pub(crate) fn take_leaving(&mut self) -> Option<Command> {
        if self.writing() {
            return None;
        }
        let asked = self.menus.leave.as_mut()?.asked.take()?;
        self.leave_poster();
        Some(asked)
    }

    /// La barre des menus et leurs touches, la confirmation d'une
    /// fermeture, « À propos » ; ce qu'une commande demande à l'écran.
    pub(super) fn menu_bar(&mut self, ui: &mut Ui) -> Option<Ask> {
        let offer = self.offer(ui.ctx());
        let chosen = menus::bar(ui, &offer).or_else(|| menus::keys(ui.ctx()));
        menus::about(ui.ctx());
        if let Some(confirmed) = self.confirm(ui.ctx()) {
            self.go(confirmed, ui.ctx());
            return None;
        }
        self.command(chosen?, ui.ctx())
    }

    /// Ce qui est possible à l'instant.
    fn offer(&self, ctx: &Context) -> Offer {
        let leave = self.menus.leave.as_ref();
        let recents = leave.map(|leave| leave.recents.clone()).unwrap_or_default();
        let mut able = Vec::new();
        if leave.is_some() {
            able.push(Able::Close);
        }
        if let Phase::Attached(desk) = self.review.phase() {
            let history = &desk.scene().facts().history;
            let possible = [
                (Able::Montage, true),
                (Able::Free, !desk.busy() && !self.hand.holding()),
                (Able::Undo, history.undo.is_some()),
                (Able::Redo, history.redo.is_some()),
                (Able::Chosen, !self.hand.chosen().is_empty()),
                (Able::Copied, self.hand.has_copy()),
                (Able::Looks, self.hand.has_looks()),
                (Able::Points, self.sight.points.span().is_some()),
            ];
            let kept = possible.into_iter().filter(|(_, possible)| *possible);
            able.extend(kept.map(|(able, _)| able));
        }
        Offer {
            able,
            recents,
            windows: menus::arrangement(ctx),
            makers: self.offers.makers().to_vec(),
        }
    }

    /// Ce que `command` demande à l'écran ; rien pour ce que la fenêtre
    /// mène elle-même.
    fn command(&mut self, command: Command, ctx: &Context) -> Option<Ask> {
        match command {
            Command::Import => Some(Ask::Import),
            Command::NewGenerated(posed) => Some(Ask::Write(*posed)),
            Command::Export => Some(Ask::Exporter),
            Command::SaveStill => Some(Ask::SaveStill),
            Command::CopyChapters => Some(Ask::CopyChapters),
            Command::Cut => {
                // Comme Copier puis Supprimer : la copie ne part pas au
                // serveur, la suppression est la seule écriture.
                let _ = self.edit(Action::Copy);
                self.edit(Action::Delete(Gap::Close))
            }
            Command::SelectAll => {
                self.select_all();
                None
            }
            Command::ZoomIn => frame(ctx, Framing::Zoom(ZoomStep::In)),
            Command::ZoomOut => frame(ctx, Framing::Zoom(ZoomStep::Out)),
            Command::Fit => frame(ctx, Framing::Fit),
            Command::Shortcuts => {
                help::toggle(ctx);
                None
            }
            Command::Window(pane) => split(ctx, Request::Toggle(pane)),
            Command::AttachAll => split(ctx, Request::AttachAll),
            Command::Mask(pane) => split(ctx, Request::Mask(pane)),
            Command::About => {
                menus::toggle_about(ctx);
                None
            }
            leaving @ (Command::NewProject
            | Command::OpenProject
            | Command::Recent(_)
            | Command::CloseProject
            | Command::Quit) => {
                self.leave_with(leaving, ctx);
                None
            }
            montage => self.montage(&montage),
        }
    }

    /// Ce qu'une entrée d'Édition ou de Montage demande (SV-466) :
    /// l'action de sa touche, ou ce que sa touche fait des points.
    fn montage(&mut self, command: &Command) -> Option<Ask> {
        let action = match command {
            Command::Undo => Action::Undo,
            Command::Redo => Action::Redo,
            Command::Copy => Action::Copy,
            Command::Paste => Action::Paste,
            Command::Duplicate => Action::Duplicate,
            Command::PasteLooks => Action::PasteLooks,
            Command::Delete => Action::Delete(Gap::Close),
            Command::Split => Action::Split,
            Command::SplitAll => Action::SplitAll,
            Command::Marker => Action::Marker,
            Command::Fade => Action::Fade(None),
            Command::Link => Action::Link,
            Command::Unlink => Action::Unlink,
            Command::Nest => Action::Nest,
            Command::Unnest => Action::Unnest,
            Command::Freeze => Action::Freeze,
            Command::NudgeLeft => Action::Nudge(-1),
            Command::NudgeRight => Action::Nudge(1),
            Command::Slip(frames) => Action::Glide(Glide::Slip, *frames),
            Command::Slide(frames) => Action::Glide(Glide::Slide, *frames),
            Command::Roll => Action::Roll,
            Command::Under => Action::Under,
            _ => return self.mark(command),
        };
        self.edit(action)
    }

    /// Ce qu'une entrée des points demande, comme sa touche (`points.rs`).
    fn mark(&mut self, command: &Command) -> Option<Ask> {
        let mark = match command {
            Command::SetIn => Mark::SetStart,
            Command::SetOut => Mark::SetEnd,
            Command::ClearPoints => Mark::Clear,
            Command::Extract => Mark::Extract,
            Command::TrimPrevious => Mark::Trim(Toward::Previous),
            Command::TrimNext => Mark::Trim(Toward::Next),
            Command::Loop => return Some(Ask::Loop),
            _ => return None,
        };
        let Phase::Attached(desk) = self.review.phase() else {
            return None;
        };
        let free = !desk.busy() && !self.hand.holding();
        let scene = self.inside.scene().unwrap_or(desk.scene());
        let edit = points::act(scene, &mut self.sight, mark, free);
        self.inside.tagged(edit).map(Ask::Write)
    }

    /// L'écriture que la touche de `action` demanderait, sur la scène que
    /// la timeline montre : bloc ouvert, elle écrit son contenu (SV-551).
    fn edit(&mut self, action: Action) -> Option<Ask> {
        let Phase::Attached(desk) = self.review.phase() else {
            return None;
        };
        let edit = self.hand.act(
            self.inside.scene().unwrap_or(desk.scene()),
            &self.sight.stage(&std::sync::Arc::default()),
            action,
        );
        self.inside.tagged(edit).map(Ask::Write)
    }

    /// Tous les clips de la scène choisis, comme un rectangle qui les
    /// couvrirait tous.
    fn select_all(&mut self) {
        let Phase::Attached(desk) = self.review.phase() else {
            return;
        };
        let lanes = self.inside.scene().unwrap_or(desk.scene()).lanes();
        let items = lanes.iter().flat_map(|lane| lane.clips.items());
        let clips = items.map(|block| block.id.clone()).collect();
        self.hand.swept(Swept::Picked {
            clips,
            adding: false,
        });
    }

    /// Quitter, ou revenir à l'accueil ; à confirmer pendant une écriture.
    fn leave_with(&mut self, command: Command, ctx: &Context) {
        let closing = matches!(command, Command::Quit | Command::CloseProject);
        if closing && self.writing() {
            self.menus.confirming = Some(command);
        } else {
            self.go(command, ctx);
        }
    }

    /// Quitte, ou demande le retour à l'accueil, que le studio prendra une
    /// fois l'écriture en vol aboutie.
    fn go(&mut self, command: Command, ctx: &Context) {
        if command == Command::Quit {
            // La principale, même depuis la fenêtre de Montage détachée.
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
        } else if let Some(leave) = &mut self.menus.leave {
            leave.asked = Some(command);
        }
    }

    /// La fenêtre qui confirme une fermeture pendant une écriture ; la
    /// commande confirmée.
    fn confirm(&mut self, ctx: &Context) -> Option<Command> {
        let asked = self.menus.confirming.clone()?;
        let mut answer = None;
        Modal::new("confirmer la fermeture".into()).show(ctx, |ui| {
            ui.label(RichText::new("Une écriture est en cours").strong());
            ui.label("Le projet se fermera quand elle aura abouti.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(style::primary("Fermer après l'écriture")).clicked() {
                    answer = Some(true);
                }
                if ui.button("Ne pas fermer").clicked() {
                    answer = Some(false);
                }
            });
        });
        let answered = answer?;
        self.menus.confirming = None;
        answered.then_some(asked)
    }

    /// Vrai pendant une écriture.
    fn writing(&self) -> bool {
        matches!(self.review.phase(), Phase::Attached(desk) if desk.writing())
    }
}

/// Ce qu'une entrée des fenêtres demande à la disposition, que les
/// onglets appliquent ; rien à l'écran.
fn split(ctx: &Context, request: Request) -> Option<Ask> {
    board::ask(ctx, request);
    None
}

/// Le cadrage que la timeline appliquera à sa prochaine image, où elle
/// connaît sa largeur ; rien à écrire.
fn frame(ctx: &Context, framing: Framing) -> Option<Ask> {
    input::frame(ctx, framing);
    None
}

/// Ce que les menus de la fenêtre retiennent d'une image à l'autre.
#[derive(Debug, Default)]
pub(super) struct Menus {
    /// Le retour à l'accueil, si un studio l'offre.
    leave: Option<Leave>,
    /// La fermeture demandée pendant une écriture, qui attend d'être
    /// confirmée.
    confirming: Option<Command>,
}

/// Le retour à l'accueil qu'un studio offre : les récents à rouvrir, et la
/// commande qui le demande.
#[derive(Debug, Default)]
struct Leave {
    recents: Vec<ProjectPath>,
    asked: Option<Command>,
}
