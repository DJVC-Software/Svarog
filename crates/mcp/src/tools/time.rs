//! La grammaire du temps à la frontière des outils (ADR 0007) : deux
//! écritures admises en entrée, deux champs en sortie.
//!
//! En entrée, un instant ou une durée est une chaîne, `"num/den"` — ce que
//! le domaine sérialise, relu par ses propres règles —, `"HH:MM:SS.mmm"`
//! — la forme de `Display`, lue comme le rationnel exact `millièmes/1000`,
//! sans flottant — ou des secondes décimales (`"1.48"`, `"12"`), lues
//! comme le rationnel exact `chiffres/10^n` (ADR 0020). Toute autre
//! écriture est refusée par `invalid_time` : un compteur de trames
//! (`"00:00:02:12"`), un exposant, un point sans chiffre d'un côté. Le
//! schéma ne sait pas dire cette forme ; il déclare `string` et l'outil
//! juge.
//!
//! En sortie, un champ de temps `x` s'écrit deux fois : `x` en `"num/den"`,
//! que l'agent recopie dans un paramètre sans conversion, et `x_display` en
//! `HH:MM:SS.mmm`, qu'il lit pour raisonner. Un intervalle porte les trois
//! — `start`, `duration` et `end`, calculé — chacun deux fois.
//!
//! **Une forme compacte, une seule fois** ([`compact`]) : là où chaque
//! octet compte — les alertes du contrôle du mix (SV-450) —, un temps
//! s'écrit une fois, en secondes décimales quand elles sont exactes
//! (`"2.12"`), en `"num/den"` sinon. Les deux formes se relisent en
//! entrée, à l'identique.

use std::time::Duration;

use serde_json::{Map, Value, json};
use svarog_timeline::{TimeRange, Timecode};

use crate::error::adapter::INVALID_TIME;
use crate::error::{ToolError, tool_error};

/// Millièmes d'une seconde : la base dans laquelle `HH:MM:SS.mmm` se lit,
/// exactement, sans flottant.
const THOUSAND: u32 = 1_000;

/// L'instant ou la durée qu'écrit `text`, dans l'une des deux formes de
/// l'ADR 0007 ou en secondes décimales (ADR 0020).
///
/// # Errors
///
/// `invalid_time` si `text` n'est ni `"num/den"`, ni `"HH:MM:SS.mmm"`, ni
/// des secondes décimales, avec le nom du paramètre fautif en détails.
pub(crate) fn read(text: &str, parameter: &'static str) -> Result<Timecode, ToolError> {
    let refused = || {
        tool_error(
            INVALID_TIME,
            format!(
                "temps « {text} » : ni « num/den », ni « HH:MM:SS.mmm », ni des secondes « 1.48 »"
            ),
        )
        .with_details(json!({ "parameter": parameter }))
    };
    // Les trois grammaires ne se recouvrent pas : seule l'horloge porte des
    // deux-points, seul le rationnel une barre oblique. Un compteur de
    // trames (`00:00:02:12`) tombe donc du côté de l'horloge, qui le
    // refuse, et non d'un autre, qui dirait la mauvaise chose.
    if text.contains(':') {
        return from_clock(text)
            .and_then(|thousandths| Timecode::new(thousandths, THOUSAND).ok())
            .ok_or_else(refused);
    }
    if text.contains('/') {
        return serde_json::from_value(Value::String(text.to_owned())).map_err(|_| refused());
    }
    from_seconds(text).ok_or_else(refused)
}

/// Des secondes décimales signées (ADR 0020), lues par le domaine sans
/// flottant ; `None` hors de la forme `-?chiffres(.chiffres)?`.
fn from_seconds(text: &str) -> Option<Timecode> {
    let (negative, unsigned) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    // Le domaine lit aussi `".5"` et `"10."`, que ffmpeg imprime ; à la
    // frontière, un point a des chiffres des deux côtés, comme l'écrit
    // l'ADR 0020.
    let (whole, decimals) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    if whole.is_empty() || decimals.is_empty() {
        return None;
    }
    let time = Timecode::from_decimal(unsigned).ok()?;
    if negative {
        Timecode::ZERO.checked_sub(time).ok()
    } else {
        Some(time)
    }
}

/// Les deux écritures d'un temps, ajoutées à `fields` sous `name` et
/// `name_display`.
pub(crate) fn write(fields: &mut Map<String, Value>, name: &str, time: Timecode) {
    fields.insert(name.to_owned(), rational(time));
    fields.insert(format!("{name}_display"), json!(time.to_string()));
}

/// `time` en secondes décimales exactes, `"2.12"`, ou en `"num/den"` si
/// aucune écriture décimale finie ne lui est égale.
pub(crate) fn compact(time: Timecode) -> Value {
    let (num, den) = (i128::from(time.num()), i128::from(time.den().get()));
    let mut scale = 1_i128;
    let mut places = 0_usize;
    while (num * scale) % den != 0 && places < 9 {
        scale *= 10;
        places += 1;
    }
    if (num * scale) % den != 0 {
        return rational(time);
    }
    let scaled = num * scale / den;
    let sign = if scaled < 0 { "-" } else { "" };
    let (whole, fraction) = (scaled.abs() / scale, scaled.abs() % scale);
    if places == 0 {
        return json!(format!("{sign}{whole}"));
    }
    let fraction = format!("{fraction:0places$}");
    json!(format!("{sign}{whole}.{}", fraction.trim_end_matches('0')))
}

/// Les deux écritures d'une durée mesurée sur l'horloge du poste, ajoutées
/// à `fields` sous `name` et `name_display`.
///
/// Un [`Duration`] n'est ni un `Timecode` ni un `Ratio`, et l'ADR 0007
/// § Temps n'a longtemps eu aucune forme pour lui. Il en a une depuis
/// SV-152, et c'est celle des autres temps : des millièmes de seconde,
/// dans la même paire de champs. Aucune troisième grammaire.
pub(crate) fn write_elapsed(fields: &mut Map<String, Value>, name: &str, elapsed: Duration) {
    // Saturer plutôt que refuser : `as_millis` rend un `u128`, et une
    // durée au-delà de `i64::MAX` millièmes n'est pas un rendu.
    let millis = i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX);
    // `THOUSAND` n'est pas nul : le refus est hors d'atteinte. S'il
    // arrivait, `null` dirait ce qu'une durée absente dit, comme
    // `rational` le fait déjà.
    if let Ok(time) = Timecode::new(millis, THOUSAND) {
        write(fields, name, time);
    } else {
        fields.insert(name.to_owned(), Value::Null);
        fields.insert(format!("{name}_display"), Value::Null);
    }
}

/// Un intervalle rendu : `start`, `duration` et `end`, chacun deux fois.
///
/// `end` est calculé et n'est jamais accepté en entrée, pas plus qu'un
/// `_display` : l'agent recopie `start` et `duration` dans un paramètre.
pub(crate) fn interval(range: TimeRange) -> Value {
    let mut fields = Map::new();
    write(&mut fields, "start", range.start());
    write(&mut fields, "duration", range.duration());
    write(&mut fields, "end", range.end());
    Value::Object(fields)
}

/// `"num/den"` tel que le domaine l'écrit, par sa propre sérialisation :
/// une seconde grammaire ici finirait par diverger de la sienne.
fn rational(time: Timecode) -> Value {
    // Écrire un `Timecode` n'échoue pas ; si cela arrivait, `null` dirait à
    // l'agent ce qu'un temps absent lui dit.
    serde_json::to_value(time).unwrap_or(Value::Null)
}

/// Les millièmes de seconde qu'écrit `HH:MM:SS.mmm`, signe compris, ou
/// `None` si `text` n'est pas de cette forme.
fn from_clock(text: &str) -> Option<i64> {
    let (sign, unsigned) = text.strip_prefix('-').map_or((1, text), |rest| (-1, rest));
    let (hour, rest) = unsigned.split_once(':')?;
    let (minute, rest) = rest.split_once(':')?;
    let (second, thousandth) = rest.split_once('.')?;
    // Soixante minutes ou soixante secondes seraient une seconde écriture
    // du même instant ; `Display` n'en produit aucune.
    let total = hours(hour)?
        .checked_mul(3_600_000)?
        .checked_add(padded(minute, 2, 59)? * 60_000)?
        .checked_add(padded(second, 2, 59)? * 1_000)?
        .checked_add(padded(thousandth, 3, 999)?)?;
    Some(sign * total)
}

/// Les heures : deux chiffres au moins, et autant que l'instant en demande.
fn hours(text: &str) -> Option<i64> {
    (text.len() >= 2).then(|| digits(text)).flatten()
}

/// Un groupe de largeur exacte `width`, borné par `most`.
fn padded(text: &str, width: usize, most: i64) -> Option<i64> {
    (text.len() == width)
        .then(|| digits(text))
        .flatten()
        .filter(|&value| value <= most)
}

/// Un entier en chiffres ASCII seulement : `str::parse` admettrait un signe
/// et des espaces, que la grammaire ne porte que devant les heures.
fn digits(text: &str) -> Option<i64> {
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests;
