//! Ce que l'écran demande, rendu en appel du modèle : un geste ou un
//! bouton à écrire, une relecture, les sous-titres d'une langue à lire,
//! un média à décrire, un titre à poser, le panneau d'export à ouvrir ou
//! à refermer, un export à lancer ou à arrêter. Hors de `window.rs`, que
//! ces demandes feraient passer 300 lignes.

use egui::Context;
use svarog_timeline::Timecode;

use super::Window;
use super::grip::Swept;
use super::keys::Drive;
use super::screen::Ask;
use crate::domain::{Call, Edit, ItemId, Phase};
use crate::look;
use crate::picker::Pick;

impl Window {
    /// L'appel que `asked` fait partir, s'il en part un ; un titre dans la
    /// police que `ctx` dessine.
    pub(super) fn ask(&mut self, asked: Ask, ctx: &Context) -> Option<Call> {
        match asked {
            Ask::Write(edit) => self.review.propose(edit),
            Ask::Reread => self.review.reread(),
            Ask::Caption(language) => self.review.caption(&language),
            Ask::Hush(hush) => self.review.hush(hush),
            Ask::Describe(media) => self.describe(media),
            Ask::Title => self.title(ctx),
            Ask::Exporter => {
                self.exporter.toggle();
                None
            }
            Ask::Launch(order) => self.review.launch(order),
            Ask::Halt => self.review.halt(),
            Ask::Play => self.drive(Drive::Toggle),
            Ask::Loop => self.drive(Drive::Loop),
            Ask::Seek(at) => self.seek(at),
            Ask::Import => {
                self.importer.ask((), Pick::Rush, ctx);
                None
            }
            Ask::Shelve(file, category, place) => {
                self.shelve_file(&file, category, place);
                None
            }
            Ask::Letter(preset, at) => {
                self.letter(preset, at);
                None
            }
            Ask::Reveal(folder) => {
                self.reveal_shelf(&folder);
                None
            }
            Ask::SaveStill => self.pick_still(ctx),
            Ask::CopyChapters => self.copy_chapters(ctx),
            Ask::Check(thresholds, aim) => self.review.check(thresholds, aim),
            Ask::Spot(at, clips) => self.spot(at, clips),
            Ask::Words(_) | Ask::Restyle(_) => self.written(asked),
        }
    }

    /// Ce que demande un résultat du fil Générer (SV-473) : un texte posé
    /// en titre, qui attend sa piste, ou un style posé sur les titres
    /// choisis.
    fn written(&mut self, asked: Ask) -> Option<Call> {
        match asked {
            Ask::Words(words) => {
                self.letter_words(words);
                None
            }
            Ask::Restyle(styling) => self.restyle(&styling),
            _ => None,
        }
    }

    /// `Titre` : un calque à la tête de lecture, à la police de la
    /// fenêtre.
    fn title(&mut self, ctx: &Context) -> Option<Call> {
        let Phase::Attached(desk) = self.review.phase() else {
            return None;
        };
        let family = look::family(ctx)?;
        let edit = Edit::title(desk.scene(), self.sight.playhead, family)?;
        self.review.propose(edit)
    }

    /// La tête de lecture posée en `at` ; aucun appel : le moniteur en
    /// demandera l'image comme après une touche.
    /// Le clic d'une alerte du contrôle (SV-450) : `clips` choisis à la
    /// place de la sélection, rien s'il n'en nomme aucun, et la tête de
    /// lecture à `at`.
    fn spot(&mut self, at: Timecode, clips: Vec<ItemId>) -> Option<Call> {
        let swept = if clips.is_empty() {
            Swept::Cleared
        } else {
            Swept::Picked {
                clips,
                adding: false,
            }
        };
        self.hand.swept(swept);
        self.seek(at)
    }

    /// La description de `media`, qui n'est choisi que si elle part :
    /// voir `library.rs`.
    fn describe(&mut self, media: String) -> Option<Call> {
        let call = self.review.describe(&media);
        if call.is_some() {
            self.chosen = Some(media);
        }
        call
    }

    fn seek(&mut self, at: Timecode) -> Option<Call> {
        self.sight.playhead = at;
        None
    }
}
