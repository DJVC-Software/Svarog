//! Les lignes `Dialogue:` d'un instant du plan (SV-479) : ce que libass lit
//! de ce que la fenêtre dessine.
//!
//! **Une ombre douce double chaque ligne** (`look.rs`) : la même, au style
//! `Shade`, décalée, floutée et sans couleur d'accent, sous le texte.
//!
//! **libass ne replie jamais une ligne du karaoké** (`\q2`) : la coupure
//! est celle du plan, et la marge des côtés du style — la marge du bas,
//! qui peut valoir le tiers de l'image — la replierait mot par mot.
//!
//! **La réserve se referme par `\r`**, qui rend le style de la ligne —
//! l'opacité comprise — sans qu'il faille la redire ; le saut d'entrée se
//! répète alors après lui.

use std::fmt::Write as _;

use svarog_timeline::{Entrance, Rgba};

use super::look::Shade;
use super::plan::{Beat, BeatLine, ENTRANCE_MS, POP_FROM, Spot};
use super::{clock, dialogue_text};

/// Une couche de lignes : le texte, ou son ombre douce, et ses couches
/// libass, celle des lignes puis celle du mot seul.
#[derive(Clone, Copy)]
struct Coat<'a> {
    shade: Option<&'a Shade>,
    layers: (u8, u8),
}

/// Les lignes `Dialogue:` de l'instant `beat` du karaoké, l'ombre douce
/// `shade` dessous s'il y en a une.
pub(super) fn lines(beat: &Beat, shade: Option<&Shade>) -> String {
    let times = (clock::clock(beat.start), clock::clock(beat.end));
    let mut coats = Vec::new();
    if let Some(shade) = shade {
        coats.push(Coat {
            shade: Some(shade),
            layers: (0, 0),
        });
    }
    let face = u8::from(shade.is_some());
    coats.push(Coat {
        shade: None,
        layers: (face, face + 1),
    });
    let mut script = String::new();
    for coat in coats {
        for line in &beat.lines {
            let text = placed(line, beat.entrance, coat);
            script.push_str(&dialogue((coat, coat.layers.0), &times, &text));
        }
        if let Some(spot) = &beat.spot {
            let word = spotlight(spot, beat.entrance, coat);
            script.push_str(&dialogue((coat, coat.layers.1), &times, &word));
        }
    }
    script
}

/// Les lignes `Dialogue:` d'une réplique hors karaoké, posée par les marges
/// du style, de `margin` pixels, dans une image haute de `height` ; son
/// ombre douce `shade` d'abord.
///
/// L'ombre se décale par les marges de sa ligne : le texte est centré
/// entre ses marges de côté et posé sur celle du bas, et `0` y dirait « la
/// marge du style ». Une réplique levée (SV-486) écrit la sienne, que le
/// plan tient dans la place de sa dernière ligne.
pub(super) fn plain(beat: &Beat, shade: Option<&Shade>, (margin, height): (u32, u32)) -> String {
    let bottom = beat
        .lines
        .last()
        .map_or(margin, |line| height.saturating_sub(line.at.1));
    let (start, end) = (clock::clock(beat.start), clock::clock(beat.end));
    let joined: Vec<String> = beat
        .lines
        .iter()
        .map(|line| dialogue_text(&line.text))
        .collect();
    let unwrapped = if beat.broken { "{\\q2}" } else { "" };
    let text = format!("{unwrapped}{}", joined.join("\\N"));
    let mut lines = String::new();
    if let Some(shade) = shade {
        let shifted = |by: i16| margin.saturating_add_signed(i32::from(by));
        let (dx, dy) = shade.offset;
        let lowered = bottom.saturating_add_signed(i32::from(-dy));
        let (left, right) = (shifted(dx), shifted(-dx));
        let blur = shade.blur;
        let _ = writeln!(
            lines,
            "Dialogue: 0,{start},{end},Shade,,{left},{right},{lowered},,{{\\blur{blur}}}{text}"
        );
    }
    // Le texte est le dernier champ : les virgules qu'il porte lui
    // restent, libass ne coupe plus après le neuvième séparateur.
    let layer = u8::from(shade.is_some());
    let raised = if bottom == margin { 0 } else { bottom };
    let _ = writeln!(
        lines,
        "Dialogue: {layer},{start},{end},Default,,0,0,{raised},,{text}"
    );
    lines
}

/// La ligne `line` à sa place, son mot dit en réserve.
fn placed(line: &BeatLine, entering: Option<Entrance>, coat: Coat<'_>) -> String {
    let offset = coat.shade.map_or((0, 0), |shade| shade.offset);
    let at = shifted(line.at, offset);
    let mut text = format!(
        "{{\\an2\\pos({},{})\\q2{}{}}}",
        at.0,
        at.1,
        blur(coat),
        opening(entering)
    );
    let Some(hidden) = line.hidden.clone() else {
        text.push_str(&dialogue_text(&line.text));
        return text;
    };
    let pop = (entering == Some(Entrance::Pop)).then_some((POP_FROM, ENTRANCE_MS));
    let reopened = format!("{}{}", blur(coat), scale_tags(100, pop));
    let (before, word, after) = (
        &line.text[..hidden.start],
        &line.text[hidden.clone()],
        &line.text[hidden.end..],
    );
    let _ = write!(
        text,
        "{}{{\\alpha&HFF&}}{}{{\\r{reopened}}}{}",
        dialogue_text(before),
        dialogue_text(word),
        dialogue_text(after)
    );
    text
}

/// Le mot dit seul, centré sur sa réserve, à son échelle ; à la couleur
/// d'accent sauf dans l'ombre.
fn spotlight(spot: &Spot, entering: Option<Entrance>, coat: Coat<'_>) -> String {
    let offset = coat.shade.map_or((0, 0), |shade| shade.offset);
    let at = shifted(spot.at, offset);
    let fade = match entering {
        Some(Entrance::Fade) => format!("\\fad({ENTRANCE_MS},0)"),
        _ => String::new(),
    };
    let colour = coat
        .shade
        .map_or_else(|| accent(spot.accent), |_| String::new());
    format!(
        "{{\\an5\\pos({},{}){}{fade}{colour}{}}}{}",
        at.0,
        at.1,
        blur(coat),
        grown(spot),
        dialogue_text(&spot.text)
    )
}

/// `at` décalé de `by` pixels.
fn shifted(at: (u32, u32), by: (i16, i16)) -> (u32, u32) {
    (
        at.0.saturating_add_signed(i32::from(by.0)),
        at.1.saturating_add_signed(i32::from(by.1)),
    )
}

/// Une ligne `Dialogue:` de la couche libass `layer`, au style de `coat`,
/// aux instants `times`.
fn dialogue((coat, layer): (Coat<'_>, u8), (start, end): &(String, String), text: &str) -> String {
    let style = if coat.shade.is_some() {
        "Shade"
    } else {
        "Default"
    };
    format!("Dialogue: {layer},{start},{end},{style},,0,0,0,,{text}\n")
}

/// Le flou de la couche, sans accolades : celui de l'ombre, aucun pour le
/// texte.
fn blur(coat: Coat<'_>) -> String {
    coat.shade
        .map_or_else(String::new, |shade| format!("\\blur{}", shade.blur))
}

/// Ce qui ouvre la ligne d'un groupe qui entre par `entering`.
fn opening(entering: Option<Entrance>) -> String {
    match entering {
        Some(Entrance::Fade) => format!("\\fad({ENTRANCE_MS},0)"),
        Some(Entrance::Pop) => scale_tags(100, Some((POP_FROM, ENTRANCE_MS))),
        Some(Entrance::Cut) | None => String::new(),
    }
}

/// L'échelle du mot dit, atteinte depuis son départ s'il en a un ; rien à
/// 100 % sans changement.
fn grown(spot: &Spot) -> String {
    let (wide, tall) = spot.scale;
    if let Some(((wide_from, tall_from), ms)) = spot.swing {
        return format!("\\fscx{wide_from}\\fscy{tall_from}\\t(0,{ms},\\fscx{wide}\\fscy{tall})");
    }
    if spot.scale == (100, 100) {
        return String::new();
    }
    format!("\\fscx{wide}\\fscy{tall}")
}

/// L'échelle `percent`, atteinte depuis `swing` s'il y en a un ; rien à
/// 100 % sans changement.
fn scale_tags(percent: i32, swing: Option<(i32, u32)>) -> String {
    if let Some((from, ms)) = swing {
        let from = percent * from / 100;
        return format!("\\fscx{from}\\fscy{from}\\t(0,{ms},\\fscx{percent}\\fscy{percent})");
    }
    if percent == 100 {
        return String::new();
    }
    format!("\\fscx{percent}\\fscy{percent}")
}

/// La couleur et l'opacité de `color` en balises de libass : `&HBBGGRR&`,
/// l'opacité à part et inversée.
fn accent(color: Rgba) -> String {
    format!(
        "\\1c&H{:02X}{:02X}{:02X}&\\1a&H{:02X}&",
        color.b,
        color.g,
        color.r,
        255 - color.a
    )
}
