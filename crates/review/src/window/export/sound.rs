//! La carte Son du panneau d'export (SV-484) : « Sans musique », qui tait
//! la musique de ce seul fichier — le son tendance se pose ensuite dans
//! `TikTok` —, et « Pistes séparées », un WAV par piste à côté du fichier.
//!
//! **La musique se reconnaît comme au contrôle du mix**
//! (`svarog_timeline::Role`) : une piste audio qui baisse sous une autre,
//! ou dont le nom commence par « musique » ou « music ». C'est ce qui est
//! coché d'office ; « Choisis les pistes » ouvre la liste des pistes de
//! son, à cocher une à une.
//!
//! **Le projet n'est pas touché** : ce qui est coché ici part dans
//! `render_start` (`mute`), et le muet de chaque piste, sur la timeline,
//! reste le sien.

use egui::{Checkbox, CollapsingHeader, RichText, Ui};
use svarog_timeline::TrackKind;

use super::super::style::{MUTED, TOLD};
use crate::domain::{Lane, Sound, TrackId};

/// Le titre de la carte.
const TITLE: &str = "Son";
/// La case qui tait la musique.
const WITHOUT_MUSIC: &str = "Sans musique";
/// Ce qu'elle dit au survol.
const WITHOUT_MUSIC_HINT: &str = "Exporte sans la musique : tu ajoutes le son tendance dans \
    TikTok. Ton projet et le muet de tes pistes ne changent pas.";
/// Ce qui ouvre la liste des pistes.
const CHOOSE: &str = "Choisis les pistes à couper";
/// Ce que la carte dit quand aucune piste n'est une musique.
const NO_MUSIC: &str = "Aucune piste de musique reconnue : choisis les pistes à couper.";
/// La case des pistes séparées.
const STEMS: &str = "Pistes séparées";
/// Ce qu'elle dit au survol.
const STEMS_HINT: &str = "Écris aussi un WAV par piste, à côté du fichier : gains, fondus et \
    ducking compris, sans master.";
/// Les débuts de nom d'une musique, ceux du contrôle du mix.
const MUSIC: [&str; 2] = ["musique", "music"];

/// Une piste de son, telle que la carte la propose.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Track {
    id: TrackId,
    name: String,
    music: bool,
}

/// La carte : les pistes de son du projet, celles à couper, et les deux
/// cases.
#[derive(Debug, Default)]
pub(in crate::window) struct Sounding {
    tracks: Vec<Track>,
    without_music: bool,
    cut: Vec<TrackId>,
    stems: bool,
}

impl Sounding {
    /// Les pistes de son relues de `lanes` ; une piste coupée qui n'y est
    /// plus quitte la liste.
    pub(in crate::window) fn read(&mut self, lanes: &[Lane]) {
        self.tracks = lanes
            .iter()
            .filter(|lane| matches!(lane.kind, TrackKind::Video | TrackKind::Audio))
            .map(|lane| Track {
                id: lane.track_id.clone(),
                name: lane.name.clone(),
                music: is_music(lane),
            })
            .collect();
        let tracks = &self.tracks;
        self.cut
            .retain(|id| tracks.iter().any(|track| track.id == *id));
    }

    /// Ce que l'export demande du son.
    pub(super) fn sound(&self) -> Sound {
        Sound {
            mute: if self.without_music {
                self.cut.clone()
            } else {
                Vec::new()
            },
            stems: self.stems,
        }
    }

    /// La carte, ses cases fermées pendant un rendu.
    pub(super) fn show(&mut self, ui: &mut Ui, free: bool) {
        ui.separator();
        ui.label(RichText::new(TITLE).strong());
        let was = self.without_music;
        let boxed = Checkbox::new(&mut self.without_music, WITHOUT_MUSIC);
        ui.add_enabled(free, boxed)
            .on_hover_text(WITHOUT_MUSIC_HINT);
        if self.without_music && !was && self.cut.is_empty() {
            self.cut = self
                .tracks
                .iter()
                .filter(|track| track.music)
                .map(|track| track.id.clone())
                .collect();
        }
        if self.without_music {
            self.choices(ui, free);
        }
        let boxed = Checkbox::new(&mut self.stems, STEMS);
        ui.add_enabled(free, boxed).on_hover_text(STEMS_HINT);
    }

    /// Ce qui sera coupé, et la liste des pistes à cocher.
    fn choices(&mut self, ui: &mut Ui, free: bool) {
        if self.cut.is_empty() {
            ui.label(RichText::new(NO_MUSIC).color(TOLD));
        } else {
            let names: Vec<&str> = self
                .tracks
                .iter()
                .filter(|track| self.cut.contains(&track.id))
                .map(|track| track.name.as_str())
                .collect();
            ui.label(RichText::new(format!("Coupées : {}", names.join(", "))).color(MUTED));
        }
        CollapsingHeader::new(CHOOSE)
            .id_salt("pistes-coupees")
            .show(ui, |ui| {
                for track in &self.tracks {
                    let mut cut = self.cut.contains(&track.id);
                    let toggled = ui
                        .add_enabled(free, Checkbox::new(&mut cut, track.name.as_str()))
                        .changed();
                    if toggled && cut {
                        self.cut.push(track.id.clone());
                    } else if toggled {
                        self.cut.retain(|id| *id != track.id);
                    }
                }
            });
    }
}

/// Vrai si `lane` porte une musique : une piste audio qui baisse sous une
/// autre, ou nommée comme une musique.
fn is_music(lane: &Lane) -> bool {
    let name = lane.name.trim().to_lowercase();
    lane.kind == TrackKind::Audio
        && (lane.duck.is_some() || MUSIC.iter().any(|prefix| name.starts_with(prefix)))
}
