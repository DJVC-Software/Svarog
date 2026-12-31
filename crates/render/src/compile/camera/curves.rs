//! Les courbes d'un mouvement de caméra, en expressions ffmpeg de
//! l'instant de la piste `C` (SV-431).
//!
//! Les constantes sont celles des épisodes : un punch retombe en
//! `exp(-Δ/0,13)` sur 0,6 s, une pulsation en `exp(-Δ/0,1)` sur 0,4 s, un
//! tremblement s'éteint en ligne droite. Chaque événement ne compte que
//! dans sa fenêtre (`between`) : hors d'elle, `exp` d'un écart négatif
//! grandirait sans fin.
//!
//! **Le hasard du tremblement tient à la trame.** `random()` d'ffmpeg a un
//! état par filtre, qui avance à chaque appel : la rotation et le décalage,
//! écrits dans deux filtres, ne tireraient pas le même nombre. Le tirage
//! est donc un hachage du numéro de trame de la piste, `fract(sin(N·a+b)
//! ·43758,5453)`, le même dans chaque filtre et à chaque rendu.

use svarog_timeline::{Motion, TimeRange, Timecode};

/// Un coup de zoom qui retombe : sa durée en fraction de seconde, et sa
/// constante de temps.
struct Shape {
    span: (i64, u32),
    decay: &'static str,
}

/// Celle d'un punch.
const PUNCH: Shape = Shape {
    span: (3, 5),
    decay: "13/100",
};
/// Celle d'une pulsation.
const PULSE: Shape = Shape {
    span: (2, 5),
    decay: "1/10",
};

/// Un axe que le tremblement agite.
#[derive(Clone, Copy)]
pub(super) enum Axis {
    /// Le décalage vers la droite.
    X,
    /// Le décalage vers le bas.
    Y,
    /// La rotation.
    Turn,
}

/// Ce que les courbes lisent du cadre.
pub(super) struct Frame<'a> {
    /// L'instant de la piste, en expression du temps du filtre.
    pub(super) clock: &'a str,
    /// La cadence de la timeline, en `num/den`.
    pub(super) rate: &'a str,
    /// Le petit côté du cadre, en pixels.
    pub(super) short: u32,
}

/// Le zoom voulu, `1` plus chaque punch et chaque pulsation en cours ;
/// `None` sans aucun qui tombe sur `span`.
pub(super) fn zoom(motion: &Motion, span: TimeRange, clock: &str) -> Option<String> {
    let punches = motion
        .punch
        .iter()
        .map(|punch| (punch.at, punch.strength.value(), &PUNCH));
    let beats = motion.pulse.iter().flat_map(|pulse| {
        let strength = pulse.strength.value();
        pulse.at.iter().map(move |at| (*at, strength, &PULSE))
    });
    let terms: Vec<String> = punches
        .chain(beats)
        .filter_map(|bumped| bump(bumped, span, clock))
        .collect();
    (!terms.is_empty()).then(|| format!("1+{}", terms.join("+")))
}

/// Le tremblement sur `axis` — en pixels pour un décalage, en degrés pour
/// la rotation —, somme de ceux qui tombent sur `span` ; `None` sans
/// aucun.
pub(super) fn shake(
    motion: &Motion,
    span: TimeRange,
    frame: &Frame<'_>,
    axis: Axis,
) -> Option<String> {
    let clock = frame.clock;
    let terms: Vec<String> = motion
        .shake
        .iter()
        .enumerate()
        .filter(|(_, shake)| shake.duration.num() > 0)
        .filter_map(|(rank, shake)| {
            let end = shake.at.checked_add(shake.duration).ok()?;
            meets(shake.at, end, span).then_some(())?;
            let reach = match axis {
                Axis::X | Axis::Y => format!("{}*{}/1800", shake.strength.value(), frame.short),
                Axis::Turn => format!("{}*3/100", shake.strength.value()),
            };
            let (at, end, length) = (fraction(shake.at), fraction(end), fraction(shake.duration));
            let fall = format!("if(between({clock},{at},{end}),({end}-{clock})/({length}),0)");
            Some(format!("{reach}*{fall}*{}", draw(frame, axis, rank)))
        })
        .collect();
    (!terms.is_empty()).then(|| terms.join("+"))
}

/// Un nombre de `[-1, 1]` tiré pour la trame en cours, l'axe `axis` et le
/// tremblement de rang `rank`.
fn draw(frame: &Frame<'_>, axis: Axis, rank: usize) -> String {
    let seed = match axis {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Turn => 2,
    } + 3 * rank;
    let number = format!("floor({}*{}+1/2)", frame.clock, frame.rate);
    format!("(2*mod(abs(sin({number}*12.9898+{seed}*78.233))*43758.5453,1)-1)")
}

/// Le coup de zoom de force `strength` à `at`, de la forme `shape` ;
/// `None` s'il ne tombe pas sur `span`.
fn bump(
    (at, strength, shape): (Timecode, i32, &Shape),
    span: TimeRange,
    clock: &str,
) -> Option<String> {
    let (num, den) = shape.span;
    let decay = shape.decay;
    let end = at.checked_add(Timecode::new(num, den).ok()?).ok()?;
    meets(at, end, span).then_some(())?;
    let (start, end) = (fraction(at), fraction(end));
    Some(format!(
        "if(between({clock},{start},{end}),{strength}/100*exp(({start}-{clock})/({decay})),0)"
    ))
}

/// Vrai si `[start, end)` rencontre `span`.
fn meets(start: Timecode, end: Timecode, span: TimeRange) -> bool {
    start < span.end() && span.start() < end
}

/// Un instant en fraction exacte, entre parenthèses s'il est négatif.
pub(super) fn fraction(at: Timecode) -> String {
    if at.num() < 0 {
        format!("({}/{})", at.num(), at.den())
    } else {
        format!("{}/{}", at.num(), at.den())
    }
}
