//! Les choix d'une liste de l'inspecteur (SV-550, SV-553) : chacun abrégé
//! s'il ne tient pas, lu entier au survol ; celui que le clavier prend,
//! amené dans la vue ; et les flèches menées dans l'ordre de la liste.
//!
//! **Les flèches suivent la liste, pas la géométrie.** egui donne le
//! focus d'une flèche au widget le plus proche dans sa direction, qu'il
//! soit dans la liste ou derrière elle : depuis le bouton, il prenait le
//! choix le plus proche, ou un widget de l'inspecteur sous le bouton
//! quand la liste s'ouvre au-dessus ; d'un choix à l'autre, l'en-tête
//! d'une carte que la liste couvre. La première flèche depuis le bouton
//! mène donc au choix en cours, ou au premier ; les suivantes, au choix
//! d'après ou d'avant, et s'arrêtent aux bouts de la liste.

use egui::{
    Button, FocusDirection, Id, Key, Response, TextStyle, TextWrapMode, Ui, WidgetInfo, WidgetText,
    WidgetType,
};

/// Les choix d'une liste, au fil de leur pose.
pub(in crate::window::inspector) struct Choices {
    /// Où la liste retient le dernier choix amené dans la vue.
    follow: Id,
    /// La flèche de cette image : vers le bas, vers le haut, ou aucune.
    arrow: Option<FocusDirection>,
    /// Vrai si la flèche part du bouton de la liste.
    jump: bool,
    /// Le premier choix posé, et le choix en cours s'il y en a un.
    first: Option<Id>,
    current: Option<Id>,
    /// Le choix posé juste avant, et s'il tenait le focus.
    previous: Option<(Id, bool)>,
    /// Vrai si un choix tient le focus.
    held: bool,
    /// Le choix où la flèche mène.
    target: Option<Id>,
}

impl Choices {
    /// Les choix de la liste `id` ; `jump` si une flèche vient de partir
    /// de son bouton.
    pub(super) fn new(ui: &Ui, id: Id, jump: bool) -> Self {
        let arrow = ui.input(|input| {
            let plain = input.modifiers.is_none();
            if plain && input.key_pressed(Key::ArrowDown) {
                Some(FocusDirection::Down)
            } else if plain && input.key_pressed(Key::ArrowUp) {
                Some(FocusDirection::Up)
            } else {
                None
            }
        });
        Self {
            follow: id.with("suivi"),
            arrow,
            jump: jump && arrow.is_some(),
            first: None,
            current: None,
            previous: None,
            held: false,
            target: None,
        }
    }

    /// Le choix `title`, allumé s'il est `on`, le choix en cours.
    pub(in crate::window::inspector) fn add(
        &mut self,
        ui: &mut Ui,
        on: bool,
        title: &str,
    ) -> Response {
        let response = ui.add(Button::selectable(on, title));
        if on {
            self.current = Some(response.id);
        }
        self.posed(ui, response, title)
    }

    /// Le choix `title`, allumé s'il est `on`, qui se dit `named` à un
    /// lecteur d'écran : le nom entier d'un effet ou d'une transition
    /// rangé sous l'intertitre de son paquet (SV-550, SV-552).
    pub(in crate::window::inspector) fn add_named(
        &mut self,
        ui: &mut Ui,
        on: bool,
        (title, named): (&str, &str),
    ) -> Response {
        let response = ui.add(Button::selectable(on, title));
        if on {
            self.current = Some(response.id);
        }
        response.widget_info(|| WidgetInfo::labeled(WidgetType::SelectableLabel, true, named));
        self.posed(ui, response, title)
    }

    /// Le focus de la flèche de cette image donné au choix où elle mène,
    /// à la place de celui qu'egui chercherait.
    pub(super) fn settle(&self, ui: &Ui) {
        let target = if self.jump {
            self.current.or(self.first)
        } else {
            self.target
        };
        if self.jump || (self.held && self.arrow.is_some()) {
            ui.memory_mut(|memory| {
                memory.move_focus(FocusDirection::None);
                if let Some(target) = target {
                    memory.request_focus(target);
                }
            });
        }
    }

    /// `response`, le choix `title` posé : retenu pour les flèches, amené
    /// dans la vue s'il vient de prendre le focus, entier au survol s'il
    /// est abrégé.
    fn posed(&mut self, ui: &Ui, response: Response, title: &str) -> Response {
        self.first.get_or_insert(response.id);
        self.aimed(response.id, response.has_focus());
        self.follow(ui, &response);
        let text = response.rect.width() - 2.0 * ui.spacing().button_padding.x;
        let galley = WidgetText::from(title).into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            TextStyle::Button,
        );
        if galley.size().x > text {
            return response.on_hover_text(title);
        }
        response
    }

    /// Le choix `id`, qui tient le focus si `focused`, vu des flèches :
    /// il est la cible d'une flèche vers le bas partie du choix d'avant,
    /// et celui d'avant, la cible d'une flèche vers le haut partie de lui.
    fn aimed(&mut self, id: Id, focused: bool) {
        match (self.arrow, self.previous) {
            (Some(FocusDirection::Down), Some((_, true))) => self.target = Some(id),
            (Some(FocusDirection::Up), Some((before, _))) if focused => {
                self.target = Some(before);
            }
            _ => {}
        }
        self.held |= focused;
        self.previous = Some((id, focused));
    }

    /// Le choix `response` amené dans la vue s'il vient de prendre le
    /// focus.
    ///
    /// `gained_focus` ne suffit pas : egui donne le focus des flèches à la
    /// fin d'une image, et l'image suivante le croit déjà tenu. La liste
    /// retient donc le dernier choix amené, et ne ramène rien tant qu'il
    /// garde le focus : la molette reste libre de s'en éloigner.
    fn follow(&self, ui: &Ui, response: &Response) {
        if !response.has_focus() {
            return;
        }
        let seen: Option<Id> = ui.data(|data| data.get_temp(self.follow));
        if seen != Some(response.id) {
            response.scroll_to_me(None);
            ui.data_mut(|data| data.insert_temp(self.follow, response.id));
        }
    }
}
