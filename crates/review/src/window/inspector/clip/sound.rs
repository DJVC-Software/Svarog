//! Le volume, le panoramique et les fondus d'un clip (SV-391, SV-413), une
//! ligne chacun. Le volume se glisse en pour cent et se tape en décibels ;
//! chaque fondu est un curseur à l'image près, de zéro à la durée du clip,
//! dont le champ se tape en secondes exactes (SV-482, `gauge.rs`).

use egui::{RichText, Sense, Ui, vec2};
use svarog_timeline::{ClipSound, Edge, Pan, Timecode, Volume};

use super::super::super::rack::{
    Grip, PAN, PAN_WIDTH, VOLUME_WIDTH, pan_knob, read_decibels, volume_knob,
};
use super::super::super::style::MUTED;
use super::super::column;
use super::super::gauge::{self, Gauge, Gauged};
use super::{Clip, ClipSheet, DECIBELS, FADE_IN, FADE_OUT, VOLUME, field_id};
use crate::domain::Edit;

/// Le volume et les fondus du clip ; l'écriture du premier qui en demande
/// une.
pub(super) fn rows(ui: &mut Ui, clip: &Clip<'_>, sheet: &mut ClipSheet) -> Option<Edit> {
    let (id, open) = (&clip.block.id, clip.free && !clip.lane.locked);
    let (volume, typed) = volume(ui, clip, &mut sheet.volume, open);
    let panned = pan(ui, clip, open);
    let held = clip.block.sound.unwrap_or_default();
    let fade_in = fade(ui, clip, (Edge::In, held.fade_in), &mut sheet.fade_in);
    let fade_out = fade(ui, clip, (Edge::Out, held.fade_out), &mut sheet.fade_out);
    if let Some(edit) = fade_in.or(fade_out) {
        return Some(edit);
    }
    let scene = clip.scene;
    if let Some(pan) = panned.and_then(|pan| Pan::new(pan).ok()) {
        return Edit::sound(scene, id, ClipSound::Pan(pan));
    }
    let volume = if typed {
        read_decibels(&sheet.volume)
    } else {
        volume
    };
    let volume = Volume::new(volume?).ok()?;
    Edit::sound(scene, id, ClipSound::Volume(volume))
}

/// La ligne du fondu du côté `edge`, de durée `held` ; l'écriture que son
/// curseur lâché ou son champ validé demande.
fn fade(
    ui: &mut Ui,
    clip: &Clip<'_>,
    (edge, held): (Edge, Timecode),
    typed: &mut String,
) -> Option<Edit> {
    let (scene, id) = (clip.scene, &clip.block.id);
    let rate = scene.frame_rate();
    let label = match edge {
        Edge::In => FADE_IN,
        Edge::Out => FADE_OUT,
    };
    let gauge = Gauge {
        label,
        id: field_id(id, label),
        unit: "s",
        range: (0, gauge::reach(clip.block.span.duration(), rate)),
        neutral: 0,
        steps: (0.5, 1.0),
        open: clip.free && !clip.lane.locked,
    };
    let face = |frames: i32| gauge::seconds(frames, rate);
    let duration = match gauge.row(ui, (gauge::frames(held, rate), &face), typed)? {
        Gauged::Entered => return Edit::fade(scene, id, edge, typed),
        Gauged::Dragged(frames) => gauge::span(frames, rate)?,
    };
    let sound = match edge {
        Edge::In => ClipSound::FadeIn(duration),
        Edge::Out => ClipSound::FadeOut(duration),
    };
    Edit::sound(scene, id, sound)
}

/// La ligne du panoramique du clip (SV-413) ; celui que le geste fini
/// demande.
fn pan(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<i32> {
    column::label(ui, PAN);
    let (place, _) = ui.allocate_exact_size(vec2(PAN_WIDTH, 20.0), Sense::hover());
    let id = field_id(&clip.block.id, PAN);
    let value = clip.block.sound.unwrap_or_default().pan;
    let asked = pan_knob(ui, (place, id), value, Grip::held(open));
    ui.end_row();
    asked
}

/// La ligne du volume du clip, son champ en décibels `typed` à côté ; le
/// volume que le glissé fini demande, et vrai si le champ vient d'être
/// validé.
fn volume(ui: &mut Ui, clip: &Clip<'_>, typed: &mut String, open: bool) -> (Option<u16>, bool) {
    column::label(ui, VOLUME);
    let id = &clip.block.id;
    let asked = ui.horizontal(|ui| {
        let (place, _) = ui.allocate_exact_size(vec2(VOLUME_WIDTH, 20.0), Sense::hover());
        let value = clip.block.sound.unwrap_or_default().volume;
        let dragged = volume_knob(
            ui,
            (place, field_id(id, VOLUME), VOLUME),
            value,
            Grip::held(open),
        );
        let entered = gauge::entry(ui, (field_id(id, DECIBELS), DECIBELS), typed, open);
        ui.label(RichText::new("dB").color(MUTED));
        (dragged, entered)
    });
    ui.end_row();
    asked.inner
}
