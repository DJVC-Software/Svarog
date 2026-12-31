//! Les instants de Buffer et l'heure de Paris (SV-370), sans bibliothèque
//! de dates : les dates que Buffer écrit en RFC 3339, lues en secondes
//! depuis l'époque Unix, et l'heure dite comme le site la dit, à Paris.
//!
//! **Paris plutôt que le fuseau du poste** : le site découpe ses jours et
//! programme ses posts à l'heure de Paris, et l'onglet doit dire la même
//! heure que lui. La règle est celle de l'Union européenne depuis 1996 :
//! UTC+1, et UTC+2 du dernier dimanche de mars au dernier dimanche
//! d'octobre, à 1 h UTC. Une règle fixe tient en vingt lignes, là où un
//! fuseau quelconque demanderait la base des fuseaux et une dépendance.

/// Une journée, en secondes.
const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;

/// Une date et une heure du calendrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Civil {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
}

/// L'instant que `text` écrit en RFC 3339, s'il en écrit un :
/// `2026-03-19T10:00:00Z`, `2026-03-19T11:00:00.123+01:00`.
pub(crate) fn parse(text: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let separators = [(4, b'-'), (7, b'-'), (13, b':'), (16, b':')];
    let bytes = text.as_bytes();
    if !separators
        .iter()
        .all(|(at, byte)| bytes.get(*at) == Some(byte))
    {
        return None;
    }
    let civil = Civil {
        year: number(0..4)?,
        month: number(5..7)?,
        day: number(8..10)?,
        hour: number(11..13)?,
        minute: number(14..16)?,
    };
    let second = number(17..19)?;
    let zone = text
        .get(19..)?
        .trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone {
        "Z" | "z" => 0,
        _ => {
            let sign = match zone.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let hours = zone.get(1..3)?.parse::<i64>().ok()?;
            let minutes = zone.get(4..6)?.parse::<i64>().ok()?;
            sign * (hours * HOUR + minutes * 60)
        }
    };
    Some(seconds_of(civil) + second - offset)
}

/// L'heure des chiffres relevés à `at` : « le 22/12 à 14:32 », à Paris.
pub(crate) fn stamp(at: i64) -> String {
    let civil = to_paris(at);
    format!(
        "le {:02}/{:02} à {:02}:{:02}",
        civil.day, civil.month, civil.hour, civil.minute
    )
}

/// L'heure de Paris à l'instant `at`.
pub(crate) fn to_paris(at: i64) -> Civil {
    civil_of(at + offset(at))
}

/// L'instant que `civil`, heure de Paris, désigne. Une heure que le
/// passage à l'heure d'été saute, ou que celui d'hiver double, se lit à
/// l'heure d'hiver.
pub(crate) fn from_paris(civil: Civil) -> i64 {
    let local = seconds_of(civil);
    local - offset(local - HOUR)
}

/// L'avance de Paris sur UTC à l'instant `at`, en secondes.
fn offset(at: i64) -> i64 {
    let year = civil_of(at).year;
    let start = last_sunday(year, 3) * DAY + HOUR;
    let end = last_sunday(year, 10) * DAY + HOUR;
    if (start..end).contains(&at) {
        2 * HOUR
    } else {
        HOUR
    }
}

/// Le jour, depuis l'époque, du dernier dimanche du mois `month`, qui en
/// a 31 (mars et octobre).
fn last_sunday(year: i64, month: i64) -> i64 {
    let last = days_from_civil(year, month, 31);
    // Le 1er janvier 1970 était un jeudi : le jour 0 est à quatre jours
    // de son dimanche.
    last - (last + 4).rem_euclid(7)
}

/// Les secondes depuis l'époque de `civil`, lu en UTC.
fn seconds_of(civil: Civil) -> i64 {
    days_from_civil(civil.year, civil.month, civil.day) * DAY
        + civil.hour * HOUR
        + civil.minute * 60
}

/// La date et l'heure, en UTC, de l'instant `at`.
fn civil_of(at: i64) -> Civil {
    let (year, month, day) = civil_from_days(at.div_euclid(DAY));
    let seconds = at.rem_euclid(DAY);
    Civil {
        year,
        month,
        day,
        hour: seconds / HOUR,
        minute: seconds % HOUR / 60,
    }
}

/// Le jour, depuis l'époque, d'une date du calendrier grégorien : la
/// méthode de Howard Hinnant, par ères de 400 ans.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// La date du calendrier grégorien du jour `days` depuis l'époque.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// L'instant `at` en RFC 3339, en UTC : la forme que Buffer lit et écrit.
pub(crate) fn rfc3339(at: i64) -> String {
    let civil = civil_of(at);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        civil.year,
        civil.month,
        civil.day,
        civil.hour,
        civil.minute,
        at.rem_euclid(60)
    )
}

#[cfg(test)]
mod tests {
    use super::{Civil, from_paris, parse, rfc3339, stamp, to_paris};

    /// 2026-03-19T10:00:00Z, calculé à part.
    const MARCH_19: i64 = 1_773_914_400;

    #[test]
    fn rfc3339_dates_are_read_with_their_offset_and_fraction() {
        assert_eq!(parse("2026-03-19T10:00:00Z"), Some(MARCH_19));
        assert_eq!(parse("2026-03-19T11:00:00.250+01:00"), Some(MARCH_19));
        assert_eq!(parse("2026-03-19T05:30:00-04:30"), Some(MARCH_19));
        assert_eq!(parse("19/03/2026"), None);
        assert_eq!(parse("2026-03-19T10:00:00"), None);
    }

    #[test]
    fn what_is_written_reads_back() {
        assert_eq!(rfc3339(MARCH_19), "2026-03-19T10:00:00Z");
        assert_eq!(parse(&rfc3339(MARCH_19 + 59)), Some(MARCH_19 + 59));
    }

    #[test]
    fn an_hour_of_paris_gives_back_its_instant() {
        let civil = Civil {
            year: 2026,
            month: 7,
            day: 14,
            hour: 21,
            minute: 30,
        };
        let at = from_paris(civil);
        assert_eq!(rfc3339(at), "2026-07-14T19:30:00Z");
        assert_eq!(to_paris(at), civil);
    }

    #[test]
    fn paris_is_one_hour_ahead_in_winter_and_two_in_summer() {
        assert_eq!(stamp(MARCH_19), "le 19/03 à 11:00");
        // Le 29 mars 2026 est le dernier dimanche de mars : à 1 h UTC,
        // Paris passe de 2 h à 3 h.
        let switch = parse("2026-03-29T01:00:00Z").unwrap_or_default();
        assert_eq!(stamp(switch - 1), "le 29/03 à 01:59");
        assert_eq!(stamp(switch), "le 29/03 à 03:00");
        let autumn = parse("2026-10-25T01:00:00Z").unwrap_or_default();
        assert_eq!(stamp(autumn - 60), "le 25/10 à 02:59");
        assert_eq!(stamp(autumn), "le 25/10 à 02:00");
    }
}
