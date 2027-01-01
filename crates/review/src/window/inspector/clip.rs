//! L'inspecteur d'un clip choisi d'un clic sur la timeline (SV-349) : son
//! média, sa piste, sa place, sa source, son groupe de liens, sa vitesse
//! (SV-364), son volume, son panoramique (SV-413) et ses fondus (SV-391),
//! et pour un clip vidéo la transformation et la couleur de son image
//! (SV-396, SV-397, `transform.rs`, `color.rs`), ses effets (SV-446,
//! `picture.rs`) et ses mouvements de caméra (SV-431, `motion.rs`), chacun
//! changé par un seul `timeline_edit { op: "set_clip" }`.
//!
//! **La vitesse et les fondus se tiennent comme les champs d'un calque**
//! (`sheet.rs`) : d'une image à l'autre tant que le clip est montré, relus
//! de la scène tant qu'aucun n'a le clavier et que rien n'est en vol,
//! gardés tels qu'envoyés jusqu'à la réponse, et envoyés à Entrée. Une
//! valeur que le domaine ne lit pas, ou celle que le clip a, ne part pas :
//! le champ reprend ce que la scène porte. Les fondus se tapent en
//! secondes, dans les formes d'une vitesse : `0,5`, `2`, `1/3`.
//!
//! **Le volume se glisse comme celui d'une piste** (`rack/volume.rs`) : rien
//! ne part pendant le glissé, un seul `set_clip` au relâchement, et le
//! double-clic le rend à 100 % ; il se tape aussi en décibels à côté.
//!
//! **La vitesse et les fondus sont des curseurs avec unité** (SV-482,
//! `gauge.rs`) : la vitesse se glisse en pour cent, les fondus à l'image
//! près, et leurs champs gardent la saisie exacte (`clip/speed.rs`,
//! `clip/sound.rs`).
//!
//! **L'inspecteur se lit en cartes repliables** (SV-410, `fold.rs`) : en
//! tête le nom du clip, sa piste et sa durée ; puis Clip, Audio — avec
//! « Normaliser » et « Baisser sous » (SV-414, `leveling.rs`) —, pour un
//! « Généré par … » pour un média généré (SV-513, `made.rs`), pour un
//! clip vidéo Transformation, Couleur, Effets, Incrustation, Masque
//! (SV-447), Mouvement et Stabilisation (SV-522, `steady.rs`), puis Effets
//! audio (`effects.rs`), Effets d'extension (SV-510, `added.rs`), et Temps
//! en dernier (SV-428, `timing.rs`).
//!
//! **Un clip guide dit son passage** (SV-485) : la ligne « `TikTok` » de la
//! carte Clip, « dès 0:12.4 », l'instant de son son à choisir dans
//! l'application pour que ses temps tombent où le montage les a calés.
//!
//! **Sur une piste verrouillée, tout se montre sans se changer** : le
//! serveur le refuserait (`track_locked`).

mod sound;
mod speed;

use egui::{Id, ScrollArea, Ui};
use svarog_timeline::{Passage, TimeRange, Timecode, TrackKind};

use super::super::Ask;
use super::super::rack::typed_decibels;
use super::column::{self, field};
use super::dial::Held;
use super::fold::fold;
use super::motion::{self, Moving};
use super::subject::Tracker;
use super::transform::{self, Keyed};
use super::{Sheets, added, color, effects, hush, leveling, made, steady, timing};
use super::{keyer, picture, veil};
use super::{range, track};
use crate::domain::{
    Block, Edit, Followed, Hushed, ItemId, Lane, Said, Scene, Subtitles, shown_seconds, shown_speed,
};
use crate::extension::Offers;

/// Le libellé du champ de la vitesse.
const SPEED: &str = "Vitesse";
/// Le libellé du réglage du volume du clip.
const VOLUME: &str = "Volume du clip";
/// Le libellé du champ du volume, en décibels (SV-482).
const DECIBELS: &str = "Volume (dB)";
/// Le libellé du champ du fondu d'entrée.
const FADE_IN: &str = "Fondu d'entrée (s)";
/// Le libellé du champ du fondu de sortie.
const FADE_OUT: &str = "Fondu de sortie (s)";
/// Le libellé du passage à choisir dans l'application, sur un clip guide.
const TIKTOK: &str = "TikTok";

/// Les champs tapés d'un clip, gardés d'une image à l'autre.
#[derive(Debug, Default)]
pub(super) struct ClipSheet {
    /// Le clip dont les champs sont tenus.
    clip: Option<ItemId>,
    /// Ce que montre la vitesse.
    speed: String,
    /// Ce que montre le fondu d'entrée.
    fade_in: String,
    /// Ce que montre le fondu de sortie.
    fade_out: String,
    /// Ce que montre le volume, en décibels.
    volume: String,
}

/// Le clip que l'inspecteur montre.
pub(super) struct Clip<'a> {
    pub(super) scene: &'a Scene,
    pub(super) lane: &'a Lane,
    pub(super) block: &'a Block,
    /// Vrai si une écriture peut partir : aucun appel en vol, aucun geste
    /// tenu.
    pub(super) free: bool,
    /// La tête de lecture, où la carte Transformation se lit (SV-422).
    pub(super) playhead: Timecode,
    /// Les derniers sous-titres lus, leurs mots parasites (SV-429).
    pub(super) subtitles: Option<&'a Subtitles>,
    /// Les silences du dernier clip demandé (SV-429).
    pub(super) hushed: Option<&'a Hushed>,
    /// Ce que le dernier suivi a posé (SV-502).
    pub(super) followed: Option<&'a Followed>,
    /// Ce que le dernier appel laisse à dire, un refus du suivi compris.
    pub(super) said: Option<&'a Said>,
    /// Les effets que les extensions actives offrent (SV-510).
    pub(super) offers: &'a Offers,
}

/// L'inspecteur du clip `clip`, ses champs tenus par `sheets` ; et
/// l'écriture qu'un champ validé ou un volume relâché demande.
pub(super) fn show(ui: &mut Ui, clip: &Clip<'_>, sheets: &mut Sheets) -> Option<Ask> {
    // Quatorze réglages de plus pour un clip vidéo : l'inspecteur défile
    // plutôt que de pousser ses dernières lignes hors du panneau.
    ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let edit = fields(ui, clip, &mut sheets.clip).map(Ask::Write);
            let made = made::card(ui, clip, &mut sheets.made).map(Ask::Write);
            let hushed = hush::card(ui, clip);
            let framed = framed(ui, clip, &mut sheets.tracker);
            let steadied = steady::card(ui, clip).map(Ask::Write);
            let effected = effected(ui, clip).map(Ask::Write);
            let added = added::card(ui, clip).map(Ask::Write);
            let timed = timing::show(ui, clip).map(Ask::Write);
            edit.or(made)
                .or(hushed)
                .or(framed)
                .or(steadied)
                .or(effected)
                .or(added)
                .or(timed)
        })
        .inner
}

/// L'en-tête du clip, puis ses cartes Clip et Audio ; l'écriture qu'un
/// réglage demande.
fn fields(ui: &mut Ui, clip: &Clip<'_>, sheet: &mut ClipSheet) -> Option<Edit> {
    let block = clip.block;
    sheet.sync(ui, block, clip.free);
    head(ui, clip);
    let open = clip.free && !clip.lane.locked;
    let speed = fold(ui, "Clip", |ui| {
        column::grid(ui, "inspecteur", 2, |ui| {
            field(ui, "Piste", &track(clip.lane));
            field(ui, "Début", &block.span.start().to_string());
            field(ui, "Durée", &block.span.duration().to_string());
            field(ui, "Fin", &block.span.end().to_string());
            if let Some(source) = block.source {
                field(ui, "Source", &range(source));
            }
            if clip.lane.guide {
                field(ui, TIKTOK, &passage(block));
            }
            let speed = speed::row(ui, clip, &mut sheet.speed, open);
            let link = block.link.as_ref().map_or("aucun", |link| link.0.as_str());
            field(ui, "Lien", link);
            speed
        })
    });
    if speed.is_some() {
        return speed;
    }
    fold(ui, "Audio", |ui| {
        column::grid(ui, "inspecteur-son", 2, |ui| {
            let sounded = sound::rows(ui, clip, sheet);
            let leveled = leveling::rows(ui, clip, open);
            sounded.or(leveled)
        })
    })
}

/// La carte « Effets audio », sous celles de l'image : les effets d'un
/// clip se règlent après son volume, comme dans Premiere.
fn effected(ui: &mut Ui, clip: &Clip<'_>) -> Option<Edit> {
    let (clip_id, open) = (&clip.block.id, clip.free && !clip.lane.locked);
    let value = clip.block.sound.unwrap_or_default().effects;
    let held = Held {
        clip: clip_id,
        value,
        open,
        marks: &[],
    };
    effects::show(ui, clip.scene, &held)
}

/// Le passage à choisir dans l'application pour un clip guide (SV-485) :
/// « dès 0:12.4 », ou ce qui l'empêche. Court, l'inspecteur est étroit.
fn passage(block: &Block) -> String {
    let speed = block.speed.unwrap_or_default();
    let found = block
        .source
        .and_then(|source| Passage::of(source.start(), block.span.start(), speed).ok());
    match found {
        Some(Some(passage)) => format!("dès {passage}"),
        Some(None) => "posé trop tard".to_owned(),
        None => "inconnu".to_owned(),
    }
}

/// En tête de l'inspecteur : le nom du clip, puis sa piste et sa durée.
fn head(ui: &mut Ui, clip: &Clip<'_>) {
    let under = format!("{} · {}", track(clip.lane), clip.block.span.duration());
    super::head::show(ui, &clip.block.label, &under);
}

/// Les sections « Transformation » et « Couleur » d'un clip de piste
/// vidéo (SV-396, SV-397) ; l'écriture ou le déplacement que l'une
/// demande.
fn framed(ui: &mut Ui, clip: &Clip<'_>, tracker: &mut Tracker) -> Option<Ask> {
    if clip.lane.kind != TrackKind::Video {
        return None;
    }
    let (block, open) = (clip.block, clip.free && !clip.lane.locked);
    let id = &block.id;
    let keyed = Keyed {
        clip: id,
        transform: block.transform.as_ref()?,
        offset: inside(clip.playhead, block.span),
        start: block.span.start(),
        open,
    };
    let moved = transform::show(ui, clip, &keyed, tracker);
    let value = block.color?;
    let graded = color::show(
        ui,
        clip.scene,
        &Held {
            clip: id,
            value,
            open,
            marks: &[],
        },
    );
    let effected = picture::card(ui, clip, open)
        .or(keyer::card(ui, clip, open))
        .or(veil::card(ui, clip, open));
    let moving = Moving {
        clip: id,
        motion: block.motion.as_ref()?,
        playhead: clip.playhead,
        open,
    };
    let filmed = motion::show(ui, clip.scene, &moving);
    moved.or(effected).or(graded.or(filmed).map(Ask::Write))
}

/// `playhead` depuis le début de `span`, ramené dans sa durée.
pub(super) fn inside(playhead: Timecode, span: TimeRange) -> Timecode {
    let offset = playhead.checked_sub(span.start()).unwrap_or(Timecode::ZERO);
    offset.clamp(Timecode::ZERO, span.duration())
}

impl ClipSheet {
    /// Les champs du clip `block` : remis à ce que la scène porte s'ils
    /// tenaient un autre clip, ou si aucun n'a le clavier et que `free`
    /// dit que rien n'est en vol.
    fn sync(&mut self, ui: &Ui, block: &Block, free: bool) {
        let other = self.clip.as_ref() != Some(&block.id);
        let typing = [SPEED, FADE_IN, FADE_OUT, DECIBELS]
            .into_iter()
            .any(|label| ui.memory(|memory| memory.has_focus(field_id(&block.id, label))));
        if other || (free && !typing) {
            let sound = block.sound.unwrap_or_default();
            self.clip = Some(block.id.clone());
            self.speed = block.speed.map(shown_speed).unwrap_or_default();
            self.fade_in = shown_seconds(sound.fade_in);
            self.fade_out = shown_seconds(sound.fade_out);
            self.volume = typed_decibels(sound.volume);
        }
    }
}

/// L'identifiant du champ `label` du clip `clip`, le même d'une image à
/// l'autre.
fn field_id(clip: &ItemId, label: &str) -> Id {
    Id::new(("clip", clip, label))
}
