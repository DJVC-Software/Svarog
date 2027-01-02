//! Les projets que le dépôt sait écrire, écrits par son vrai écrivain.
//!
//! Douze fichiers, tous produits par [`Project::to_json`] — jamais posés à la
//! main. Les timelines viennent de `svarog_timeline::fixtures` ; `project`
//! n'en a pas, ses propres fixtures ne montent qu'un exemplaire de chaque
//! `Error`. Le garni (`rich`) est le seul dont les annotations sont posées en
//! texte, parce que le générateur d'identifiants de la timeline est privé et
//! qu'`Editor` ne le prête pas ; il repasse néanmoins par
//! [`Project::from_json`], qui rejoue les invariants, avant d'être réécrit —
//! rien n'entre dans le corpus sans juge.
//!
//! `reference` est la fixture du dépôt, `tests/fixtures/v3.svarog`, relue et
//! réécrite : si elle ne revient pas à l'octet, le corpus ne décrit pas ce
//! dépôt, et l'épreuve le dit avant de juger quoi que ce soit.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_project::{Project, ProjectMeta, ProjectSettings};
use svarog_speech::{Glossary, GlossaryEntry, LanguageTag};
use svarog_timeline::{Timeline, fixtures};

type R<T> = Result<T, Box<dyn StdError>>;

/// La fixture de référence du dépôt, telle qu'elle est commitée.
pub const REFERENCE: &str = include_str!("../fixtures/v3.svarog");

/// Dates fixes : un corpus ne doit pas changer d'un jour à l'autre.
fn meta(name: &str) -> ProjectMeta {
    ProjectMeta {
        name: name.to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    }
}

/// Projet nu : la timeline, aucun média, aucun glossaire, réglages par défaut.
fn bare(name: &str, timeline: Timeline) -> R<String> {
    Ok(Project::new(meta(name), timeline).to_json()?)
}

/// Glossaire vide et réglages nuls : les deux formes que `Option` et
/// `#[serde(default)]` laissent écrire, que le schéma ne doit pas exiger.
fn minimal() -> R<String> {
    let mut project = Project::new(meta("Minimal"), fixtures::large(0)?);
    project.glossary = Some(Glossary::new(Vec::new())?);
    project.settings = ProjectSettings {
        source_language: None,
        target_language: None,
    };
    Ok(project.to_json()?)
}

/// Un glossaire garni et les deux langues.
fn glossed() -> R<String> {
    let mut project = Project::new(meta("Glossé"), fixtures::simple_cut()?);
    project.glossary = Some(Glossary::new(vec![GlossaryEntry {
        source: "Svarog".to_owned(),
        target: Some("Сварог".to_owned()),
        pronunciation: Some("Svarogue".to_owned()),
    }])?);
    project.settings = ProjectSettings {
        source_language: Some(LanguageTag::parse("fr")?),
        target_language: Some(LanguageTag::parse("sr-Latn")?),
    };
    Ok(project.to_json()?)
}

/// Un média avec proxy, les trois variantes de `Stream`, `ColorInfo` complet.
fn probed_video() -> Value {
    json!({
        "path": "media/plan.mp4",
        "fingerprint": {
            "size": 3_000_000u64,
            "head": "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
            "tail": "2f1dd1e1e6f6b4b6b08b6b4a2f33d5e71a1a0b6c4d4e5f60718293a4b5c6d7e8",
            "duration": "90/1"
        },
        "info": {
            "container": "mov,mp4",
            "duration": "90/1",
            "streams": [
                {"Video": {"codec": "hevc", "width": 3840, "height": 2160,
                           "frame_rate": "24000/1001", "pixel_format": "yuv420p10le",
                           "color": {"primaries": "bt2020", "transfer": "smpte2084",
                                     "matrix": "bt2020nc", "range": "Limited"}}},
                {"Audio": {"codec": "aac", "sample_rate": 48000, "channels": 2,
                           "layout": "stereo", "language": "fra"}},
                {"Subtitle": {"codec": "subrip", "language": "fra"}}
            ]
        },
        "proxy": "cache/0aad/proxy-540.mp4",
        "imported_at": 1_700_000_050u64
    })
}

/// Un média sans proxy, un seul flux, couleur et disposition absentes : les
/// `None` que le premier ne montre pas.
fn probed_audio() -> Value {
    json!({
        "path": "media/voix.wav",
        "fingerprint": {
            "size": 960_044u64,
            "head": "0000000000000000000000000000000000000000000000000000000000000000",
            "tail": "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
            "duration": "240000/48000"
        },
        "info": {
            "container": "wav",
            "duration": "240000/48000",
            "streams": [
                {"Audio": {"codec": "pcm_s16le", "sample_rate": 48000, "channels": 1,
                           "layout": null, "language": null}}
            ]
        },
        "proxy": null,
        "imported_at": 1_700_000_060u64
    })
}

/// Une suite d'images importée comme une vidéo (SV-433) : la seule
/// entrée qui porte `sequence`.
fn probed_frames() -> Value {
    json!({
        "path": "frames/%05d.png",
        "fingerprint": {
            "size": 4_800_000u64,
            "head": "1111111111111111111111111111111111111111111111111111111111111111",
            "tail": "2222222222222222222222222222222222222222222222222222222222222222",
            "duration": "2/1"
        },
        "info": {
            "container": "image2",
            "duration": "2/1",
            "streams": [
                {"Video": {"codec": "png", "width": 1080, "height": 1920,
                           "frame_rate": "24/1", "pixel_format": "rgb24", "color": null}}
            ],
            "sequence": {"first": 1, "frames": 48, "rate": "24/1"}
        },
        "proxy": "cache/1b2c/proxy-540.mp4",
        "imported_at": 1_700_000_070u64
    })
}

/// L'index des médias du projet garni.
///
/// C'est le seul projet qui l'atteint : les timelines de référence désignent
/// des médias que rien n'indexe.
fn media_index() -> Value {
    json!({"entries": {"2": probed_video(), "7": probed_audio(), "8": probed_frames()}})
}

/// Un projet d'un bloc imbriqué (SV-525) : le seul qui atteint `Nested`
/// et `Nest`. À part du garni, dont les textes mutés visent la première
/// piste écrite — celle du contenu du bloc, qui passe avant la timeline.
fn nesting() -> R<String> {
    let mut project = serde_json::to_value(Project::new(meta("Bloc"), fixtures::simple_cut()?))?;
    project["media"] = json!({"entries": {"2": probed_video()}, "nested": {"9": nested()}});
    Ok(Project::from_json(&project.to_string())?.to_json()?)
}

/// Un bloc imbriqué (SV-525) pas encore rendu : deux secondes du plan,
/// sur une piste vidéo qui garde l'identifiant de sa piste d'origine.
fn nested() -> Value {
    let clip = json!({"enabled": true, "id": 30, "media": 2, "position": "0/1",
                      "source": {"duration": "2/1", "start": "0/1"}, "speed": "1/1"});
    let track = json!({"id": 0, "kind": "Video", "layers": [], "locked": false,
                       "muted": false, "name": "V1", "transitions": {}, "clips": [clip]});
    json!({"name": "Bloc 1", "nest": {"tracks": [track]}, "frame_rate": "25/1",
           "served": null})
}

/// Un membre de chaque jeu de bornes, l'échelle animée (SV-422), et un
/// mode de fusion (SV-521).
fn keyed_transform() -> Value {
    json!({"x": -40, "opacity": 60, "rotation": 5, "scale": {"keys": [
        {"at": "0/1", "value": 50, "ease": "ease"}, {"at": "1/2", "value": 100}
    ]}, "blend": "screen"})
}

/// Marqueurs, régions et un groupe de liens sur `multitrack`.
///
/// Le générateur monte à 40, au-dessus du dernier identifiant posé : un
/// identifiant au-delà du générateur est une violation nommée, et le corpus
/// ne doit porter que des projets que le lecteur accepte. Les deux membres du
/// lien sont sur deux pistes différentes — clip 1 sur « V1 », clip 6 sur
/// « A1 » —, ce que `link` exige.
fn annotated_timeline() -> R<Value> {
    let mut timeline = serde_json::to_value(&fixtures::multitrack()?)?;
    let fields = timeline.as_object_mut().ok_or("timeline non objet")?;
    fields.insert("ids".to_owned(), json!({"next": 40}));
    let tracks = fields.get_mut("tracks").and_then(Value::as_array_mut);
    mixed(tracks.ok_or("timeline sans pistes")?)?;
    fields.insert(
        "markers".to_owned(),
        json!([
            {"id": 20, "at": "0/1", "label": "Début", "color": "White", "note": null},
            {"id": 21, "at": "96000/48000", "label": "Coupe", "color": "Green",
             "note": "Voix validée"}
        ]),
    );
    fields.insert(
        "regions".to_owned(),
        json!([
            {"id": 22, "range": {"start": "0/1", "duration": "2/1"},
             "label": "Chapitre 1", "kind": "Chapter"}
        ]),
    );
    fields.insert("links".to_owned(), json!([{"id": 23, "members": [1, 6]}]));
    let master = json!({"lufs_tenths": -140, "true_peak_tenths": -10});
    fields.insert("master".to_owned(), master);
    Ok(timeline)
}

/// Le son et l'image réglés sur la première piste de `tracks` et son
/// premier clip : chaque champ que le fichier n'écrit qu'hors du neutre.
fn mixed(tracks: &mut [Value]) -> R<()> {
    let under = tracks
        .get(1)
        .map(|track| track["id"].clone())
        .ok_or("une seule piste")?;
    let first = tracks.first_mut().and_then(Value::as_object_mut);
    let first = first.ok_or("timeline sans piste")?;
    first.insert("volume".to_owned(), json!(35));
    first.insert("solo".to_owned(), json!(true));
    first.insert("pan".to_owned(), json!(-25));
    first.insert("duck".to_owned(), json!({"under": under, "depth": 9}));
    let clip = first
        .get_mut("clips")
        .and_then(|clips| clips.as_array_mut()?.first_mut()?.as_object_mut())
        .ok_or("piste sans clip")?;
    clip.insert("volume".to_owned(), json!(50));
    clip.insert("fade_in".to_owned(), json!("1/4"));
    clip.insert("fade_out".to_owned(), json!("1/4"));
    clip.insert("pan".to_owned(), json!(60));
    let effects = json!({"low": 6, "compress": 40, "clear_voice": true});
    clip.insert("effects".to_owned(), effects);
    clip.insert("transform".to_owned(), keyed_transform());
    let color = json!({"gamma": 120, "temperature": 5000});
    clip.insert("color".to_owned(), color);
    clip.insert("motion".to_owned(), moving());
    let looked = json!({
        "blur": {"keys": [{"at": "0/1", "value": 0}, {"at": "1/1", "value": 40}]},
        "grain": 20,
        "lut": {"path": "/looks/chaud.cube", "strength": 60},
        "key": {"color": "#00ff00", "tolerance": 40, "softness": 10, "spill": 60},
        "mask": {"shape": "ellipse", "x": {"keys": [{"at": "0/1", "value": 30},
            {"at": "1/1", "value": 70}]}, "width": 40, "feather": 20, "invert": true}
    });
    clip.insert("video_effects".to_owned(), looked);
    clip.insert("extension_effects".to_owned(), extended());
    // Une stabilisation (SV-522), chaque membre nommé.
    let steady = json!({"enabled": true, "shakiness": 7, "smoothing": 20,
                        "edges": "keep", "zoom": false});
    clip.insert("stabilization".to_owned(), steady);
    Ok(())
}

/// Des mouvements de caméra (SV-431) : un punch, une secousse, un pouls.
fn moving() -> Value {
    json!({
        "punch": [{"at": "1/2", "strength": 14}],
        "shake": [{"at": "1/1", "duration": "1/2", "strength": 40}],
        "pulse": {"strength": 4, "at": ["0/1", "2/1"]}
    })
}

/// Deux effets d'extension (SV-510), chaque nature de valeur portée :
/// un entier, un booléen, une couleur, un choix ; le second éteint.
fn extended() -> Value {
    json!([
        {"extension": "retro", "effect": "grain",
         "values": {"amount": 40, "texture": "heavy"}},
        {"extension": "retro", "effect": "veil", "enabled": false,
         "values": {"tint": "#704214", "inverse": true}}
    ])
}

/// Le projet garni : tout ce que le fichier peut porter, en un seul fichier.
fn rich() -> R<String> {
    let glossary = json!({"entries": [
        {"source": "Svarog", "target": "Сварог", "pronunciation": "Svarogue"},
        {"source": "codec", "target": null, "pronunciation": null},
        {"source": "H.264", "target": "Х.264", "pronunciation": null}
    ]});
    let text = serde_json::to_string(&json!({
        "schema_version": 1,
        "metadata": {"name": "Garni", "created_at": 1_700_000_000u64,
                     "modified_at": 1_700_000_100u64, "app_version": "0.0.0"},
        "timeline": annotated_timeline()?,
        "media": media_index(),
        "glossary": glossary,
        "settings": {"source_language": "fr", "target_language": "sr-Latn"},
    }))?;
    // Le lecteur du dépôt, puis son écrivain : rien d'écrit à la main ne sort.
    Ok(Project::from_json(&text)?.to_json()?)
}

/// Un titre habillé et des sous-titres incrustés sous un modèle (SV-423),
/// mot à mot (SV-424), le titre animé (SV-427) : le seul projet qui
/// atteint `Finish`, `Shadow`, `TextPreset`, `Karaoke`, `Entrance`,
/// `TextMotion`, `Animation` et `AnimationKind`.
fn styled() -> R<String> {
    let mut timeline = serde_json::to_value(&fixtures::with_text_layers()?)?;
    let style = timeline
        .pointer_mut("/tracks/1/layers/0/style")
        .and_then(Value::as_object_mut)
        .ok_or("aucun calque à habiller")?;
    style.insert(
        "finish".to_owned(),
        json!({"bold": true, "line_spacing_px": 6, "box_padding_px": 12,
               "box_radius_px": 28, "box_outline": {"color": "#000000ff", "width_px": 7},
               "shadow": {"color": "#000000cc", "offset_x_px": 4, "offset_y_px": 4}}),
    );
    let layer = timeline
        .pointer_mut("/tracks/1/layers/0")
        .and_then(Value::as_object_mut)
        .ok_or("aucun calque à animer")?;
    layer.insert(
        "motion".to_owned(),
        json!({"entrance": {"kind": "pop", "duration": "3/25"},
               "exit": {"kind": "slide_up", "duration": "1/2"}}),
    );
    let text = serde_json::to_string(&json!({
        "schema_version": 3,
        "metadata": {"name": "Habillé", "created_at": 1_700_000_000u64,
                     "modified_at": 1_700_000_000u64, "app_version": "0.0.0"},
        "timeline": timeline,
        "media": {"entries": {}},
        "glossary": null,
        "settings": {"source_language": null, "target_language": null},
        "subtitles": {"fr": {"mode": {"BurnIn": {"style": {
            "font": "DejaVu Sans", "size": 48, "margin": 40, "preset": "Tiktok",
            "karaoke": {"words_per_group": 3, "accent": "#ffd400ff",
                "scale_percent": 115, "entrance": "Pop"},
            "positions": [{"from": "1/1", "to": "3/1", "y": 45}]}}}}},
    }))?;
    Ok(Project::from_json(&text)?.to_json()?)
}

/// Le fondu de [`fixtures::with_transition`] devenu une transition
/// d'extension (SV-552) : le seul projet qui atteint
/// `ExtensionTransition`.
fn passage() -> R<String> {
    let mut timeline = serde_json::to_value(&fixtures::with_transition()?)?;
    let fades = timeline
        .pointer_mut("/tracks/0/transitions")
        .and_then(Value::as_object_mut)
        .ok_or("aucune transition à changer")?;
    for fade in fades.values_mut() {
        fade["kind"] = json!({"extension": "transitions-plus", "transition": "vent-droite"});
    }
    bare("Transition d'extension", serde_json::from_value(timeline)?)
}

/// Les treize fichiers, chacun sous son nom.
///
/// # Errors
///
/// Remonte le refus d'une fixture de timeline, d'un glossaire, ou de la
/// relecture du projet garni.
pub fn files() -> R<Vec<(&'static str, String)>> {
    Ok(vec![
        ("simple_cut", bare("Coupe", fixtures::simple_cut()?)?),
        (
            "with_transition",
            bare("Fondu", fixtures::with_transition()?)?,
        ),
        (
            "with_text_layers",
            bare("Calques", fixtures::with_text_layers()?)?,
        ),
        ("multitrack", bare("Multipiste", fixtures::multitrack()?)?),
        ("large3", bare("Large 3", fixtures::large(3)?)?),
        ("large0", bare("Large 0", fixtures::large(0)?)?),
        ("minimal", minimal()?),
        ("glossed", glossed()?),
        ("rich", rich()?),
        ("styled", styled()?),
        ("nesting", nesting()?),
        ("reference", Project::from_json(REFERENCE)?.to_json()?),
        ("passage", passage()?),
    ])
}
