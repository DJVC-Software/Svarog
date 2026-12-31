//! Ce que l'accueil écrit d'un projet (SV-415) : le nom proposé d'un projet
//! neuf, un dossier abrégé, la date d'une ouverture. Des fonctions pures,
//! hors le regard sur le disque que le nom proposé demande.

use std::path::Path;

/// Le nom proposé d'un projet neuf, numéroté.
const UNTITLED: &str = "Sans titre";

/// Les mois, abrégés comme un calendrier français les écrit.
const MONTHS: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];

/// « Sans titre N », le premier dont le fichier n'est pas déjà dans
/// `folder` selon `taken`.
pub(super) fn untitled(folder: &Path, taken: impl Fn(&Path) -> bool) -> String {
    (1..1000)
        .map(|rank| format!("{UNTITLED} {rank}"))
        .find(|name| !taken(&folder.join(format!("{name}.svarog"))))
        .unwrap_or_else(|| UNTITLED.to_owned())
}

/// `folder`, `home` abrégé en `~` s'il le commence.
pub(super) fn abbreviated(folder: &Path, home: Option<&Path>) -> String {
    let rest = home.and_then(|home| folder.strip_prefix(home).ok());
    match rest {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => folder.display().to_string(),
    }
}

/// Quand `opened` a eu lieu, vu de `now`, deux instants en secondes depuis
/// l'époque Unix : relatif la première semaine, une date ensuite.
pub(super) fn when(opened: u64, now: u64) -> String {
    let ago = now.saturating_sub(opened);
    match ago {
        0..60 => "à l'instant".to_owned(),
        60..3_600 => format!("il y a {} min", ago / 60),
        3_600..86_400 => format!("il y a {} h", ago / 3_600),
        86_400..172_800 => "hier".to_owned(),
        172_800..604_800 => format!("il y a {} jours", ago / 86_400),
        _ => date(opened),
    }
}

/// Le jour de `instant`, en temps universel : « 12 déc. 2026 ».
fn date(instant: u64) -> String {
    // L'algorithme des jours civils de Howard Hinnant, sur des jours comptés
    // depuis le 1er mars de l'an 0, pour que février tombe en fin d'année.
    let days = instant / 86_400 + 719_468;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    let name = usize::try_from(month - 1)
        .ok()
        .and_then(|index| MONTHS.get(index))
        .unwrap_or(&"");
    format!("{day} {name} {year}")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{abbreviated, untitled, when};

    #[test]
    fn the_first_free_untitled_name_is_proposed() {
        let folder = Path::new("/vidéos");
        let taken = |file: &Path| {
            file == Path::new("/vidéos/Sans titre 1.svarog")
                || file == Path::new("/vidéos/Sans titre 2.svarog")
        };
        assert_eq!(untitled(folder, taken), "Sans titre 3");
        assert_eq!(untitled(folder, |_| false), "Sans titre 1");
    }

    #[test]
    fn a_folder_under_home_is_abbreviated_with_a_tilde() {
        let home = Some(Path::new("/home/ana"));
        let under = Path::new("/home/ana/Vidéos/Essais");
        let tilde = format!("~{}Vidéos/Essais", std::path::MAIN_SEPARATOR);
        assert_eq!(abbreviated(under, home), tilde);
        assert_eq!(abbreviated(Path::new("/home/ana"), home), "~");
        assert_eq!(abbreviated(Path::new("/srv/x"), home), "/srv/x");
        assert_eq!(abbreviated(under, None), "/home/ana/Vidéos/Essais");
    }

    #[test]
    fn an_opening_reads_relative_the_first_week() {
        let now = 1_800_000_000;
        assert_eq!(when(now - 5, now), "à l'instant");
        assert_eq!(when(now - 600, now), "il y a 10 min");
        assert_eq!(when(now - 3 * 3_600, now), "il y a 3 h");
        assert_eq!(when(now - 30 * 3_600, now), "hier");
        assert_eq!(when(now - 3 * 86_400, now), "il y a 3 jours");
    }

    /// Le 23 décembre 2026 à midi, en temps universel, puis un 29 février
    /// et un 1er janvier : les bords de l'algorithme.
    #[test]
    fn an_older_opening_reads_as_its_date() {
        let later = 1_900_000_000;
        assert_eq!(when(1_798_027_200, later), "23 déc. 2026");
        assert_eq!(when(1_709_208_000, later), "29 févr. 2024");
        assert_eq!(when(1_704_067_200, later), "1 janv. 2024");
    }
}
