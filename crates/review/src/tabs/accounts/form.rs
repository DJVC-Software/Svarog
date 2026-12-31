//! La publication en train d'être saisie (SV-372) : les comptes cochés,
//! les fichiers, le genre, la légende, l'heure. L'heure se saisit à Paris,
//! comme sur le site, en `JJ/MM/AAAA` et `HH:MM`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use egui::Ui;

use crate::buffer::paris::{Civil, from_paris, to_paris};
use crate::picker::{Pick, Picker};
use crate::publish::{Kind, Request, Sent};

/// La saisie.
#[derive(Debug, Default)]
pub(super) struct Form {
    /// Les identifiants Buffer des comptes cochés.
    pub chosen: BTreeSet<String>,
    pub files: Vec<PathBuf>,
    /// Le chemin d'un fichier en train d'être écrit.
    pub path: String,
    pub kind: Kind,
    pub caption: String,
    /// Vrai pour publier à l'heure dite plutôt que tout de suite.
    pub later: bool,
    pub date: String,
    pub time: String,
    pub ai: bool,
    /// Le sélecteur de fichiers du bureau (SV-376).
    pub picker: Picker<Pick>,
}

impl Form {
    /// La saisie en publication, à l'instant `now`, ou ce qui la refuse.
    pub(super) fn request(&self, now: i64) -> Result<Request, String> {
        let request = Request {
            channels: self.chosen.iter().cloned().collect(),
            files: self.files.clone(),
            kind: self.kind,
            caption: self.caption.clone(),
            when: if self.later { Some(self.when()?) } else { None },
            ai: self.ai,
        };
        request
            .validate(now)
            .map_err(|refusal| refusal.to_string())?;
        Ok(request)
    }

    /// L'instant que la date et l'heure de Paris disent.
    fn when(&self) -> Result<i64, String> {
        let wrong = || {
            format!(
                "heure illisible : « {} {} » (JJ/MM/AAAA HH:MM)",
                self.date.trim(),
                self.time.trim()
            )
        };
        let numbers = |text: &str, separator: char| -> Option<Vec<i64>> {
            text.trim()
                .split(separator)
                .map(|part| part.trim().parse().ok())
                .collect()
        };
        let date = numbers(&self.date, '/').ok_or_else(wrong)?;
        let time = numbers(&self.time, ':').ok_or_else(wrong)?;
        let ([day, month, year], [hour, minute]) = (date.as_slice(), time.as_slice()) else {
            return Err(wrong());
        };
        let civil = Civil {
            year: *year,
            month: *month,
            day: *day,
            hour: *hour,
            minute: *minute,
        };
        let at = from_paris(civil);
        // Un 31 février, ou l'heure que le passage à l'été saute, ne
        // reviennent pas tels quels.
        if to_paris(at) != civil {
            return Err(wrong());
        }
        Ok(at)
    }

    /// Ajoute le chemin écrit, guillemets d'un copier-coller retirés.
    pub(super) fn add_path(&mut self) {
        let path = self.path.trim().trim_matches(['"', '\'']);
        if !path.is_empty() {
            self.files.push(PathBuf::from(path));
            self.path.clear();
        }
    }

    /// Prend les fichiers déposés sur la fenêtre, et celui que le
    /// sélecteur vient de rendre.
    pub(super) fn drop_files(&mut self, ui: &Ui) {
        if let Some((_, chosen)) = self.picker.take() {
            self.files.push(chosen);
        }
        let dropped: Vec<PathBuf> = ui.input(|input| {
            let paths = input.raw.dropped_files.iter().map(|file| file.path());
            // Un dépôt sans chemin (glissé d'une page web) n'est pas un
            // fichier à publier.
            paths
                .filter(|path| !path.as_os_str().is_empty())
                .map(Path::to_path_buf)
                .collect()
        });
        self.files.extend(dropped);
    }

    /// Ce qu'un envoi a donné ; la saisie se vide s'il est parti partout,
    /// pour qu'un second clic ne publie pas deux fois.
    pub(super) fn sent(&mut self, sent: &Sent) -> (bool, String) {
        let plural = if sent.created > 1 { "s" } else { "" };
        let created = format!("{} post{plural} créé{plural}", sent.created);
        if sent.refusals.is_empty() {
            self.files.clear();
            self.caption.clear();
            return (true, format!("{created}."));
        }
        (false, format!("{created} ; {}", sent.refusals.join(" ; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::Form;
    use crate::buffer::rfc3339;

    fn later(date: &str, time: &str) -> Form {
        Form {
            later: true,
            date: date.into(),
            time: time.into(),
            ..Form::default()
        }
    }

    #[test]
    fn the_hour_is_read_at_paris_and_an_impossible_one_is_refused() {
        let at = later("14/07/2026", "21:30").when().map(rfc3339);
        assert_eq!(at, Ok("2026-07-14T19:30:00Z".to_owned()));
        assert!(later("31/02/2026", "10:00").when().is_err());
        assert!(
            later("29/03/2026", "02:30").when().is_err(),
            "sautée à l'été"
        );
        assert!(later("demain", "10h").when().is_err());
    }
}
