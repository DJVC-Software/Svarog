//! Les chapitres `YouTube` d'une timeline (SV-448) : une ligne
//! `MM:SS Titre` par marqueur nommé, à coller dans la description d'une
//! vidéo.
//!
//! **Les règles sont celles de `YouTube`**, qui n'affiche les chapitres
//! que si la liste commence à `00:00`, en compte au moins trois, et que
//! chacun dure au moins dix secondes. La première est tenue ici : sans
//! marqueur à l'instant zéro, la liste s'ouvre sur `00:00 Introduction`,
//! puisque le début de la vidéo est un chapitre de fait. Les deux autres
//! dépendent du montage, et se disent en avertissements : la liste est
//! rendue quand même, l'auteur juge.
//!
//! **Un instant s'écrit à la seconde, tronqué** : `YouTube` ne lit pas les
//! fractions. Au-delà d'une heure de timeline, `HH:MM:SS`.

use std::fmt;

use crate::Timecode;

/// Le titre du chapitre que la liste ajoute quand aucun marqueur n'est à
/// l'instant zéro.
const OPENING: &str = "Introduction";

/// Ce qu'un chapitre doit durer au moins, en secondes.
const SHORTEST: i64 = 10;

/// Combien de chapitres `YouTube` demande au moins.
const FEWEST: usize = 3;

/// Une heure, en secondes : au-delà, les instants s'écrivent avec l'heure.
const HOUR: i64 = 3_600;

/// Un chapitre : son instant, à la seconde, et son titre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    /// L'instant du marqueur, en secondes entières depuis le début.
    pub second: i64,
    /// Le titre du marqueur.
    pub title: String,
}

/// Ce que `YouTube` refuserait de la liste, sans qu'elle soit refusée ici.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChapterWarning {
    /// Moins de trois chapitres.
    TooFew {
        /// Combien la liste en porte.
        count: usize,
    },
    /// Un chapitre de moins de dix secondes.
    TooShort {
        /// Son titre.
        title: String,
        /// Sa durée, en secondes entières.
        seconds: i64,
    },
}

// Le message en clair, le même dans la fenêtre et dans la réponse de
// `timeline_inspect`.
impl fmt::Display for ChapterWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFew { count } => {
                write!(
                    f,
                    "{count} chapitres : YouTube en demande au moins {FEWEST}"
                )
            }
            Self::TooShort { title, seconds } => write!(
                f,
                "« {title} » dure {seconds} s : YouTube demande au moins {SHORTEST} s"
            ),
        }
    }
}

/// La liste des chapitres, et ce qui empêcherait `YouTube` de l'afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapters {
    /// Les chapitres, dans l'ordre du temps, le premier à zéro.
    pub chapters: Vec<Chapter>,
    /// Les avertissements, dans l'ordre des chapitres.
    pub warnings: Vec<ChapterWarning>,
    /// Les lignes `MM:SS Titre`, séparées par un saut de ligne.
    pub text: String,
}

/// Les chapitres de `marks` — chaque marqueur par son instant et son
/// titre — sur une timeline de `duration`. Un titre vide ou blanc n'est
/// pas un chapitre.
#[must_use]
pub fn youtube_chapters<'a>(
    marks: impl IntoIterator<Item = (Timecode, &'a str)>,
    duration: Timecode,
) -> Chapters {
    let mut chapters: Vec<Chapter> = marks
        .into_iter()
        .filter(|(_, title)| !title.trim().is_empty())
        .map(|(at, title)| Chapter {
            second: seconds(at),
            title: title.trim().to_owned(),
        })
        .collect();
    chapters.sort_by_key(|chapter| chapter.second);
    if chapters.first().is_none_or(|first| first.second > 0) {
        let opening = Chapter {
            second: 0,
            title: OPENING.to_owned(),
        };
        chapters.insert(0, opening);
    }
    let end = seconds(duration);
    let text = lines(&chapters, end >= HOUR);
    let warnings = warnings(&chapters, end);
    Chapters {
        chapters,
        warnings,
        text,
    }
}

/// Les secondes entières de `at`, tronquées vers zéro.
fn seconds(at: Timecode) -> i64 {
    at.num() / i64::from(at.den().get())
}

/// Une ligne par chapitre, l'heure écrite si `hours`.
fn lines(chapters: &[Chapter], hours: bool) -> String {
    let written: Vec<String> = chapters
        .iter()
        .map(|chapter| format!("{} {}", clock(chapter.second, hours), chapter.title))
        .collect();
    written.join("\n")
}

/// `MM:SS`, ou `HH:MM:SS` si `hours`.
fn clock(second: i64, hours: bool) -> String {
    let (h, m, s) = (second / HOUR, second / 60 % 60, second % 60);
    if hours {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{:02}:{s:02}", second / 60)
    }
}

/// Trop peu de chapitres, puis chaque chapitre trop court, le dernier
/// jusqu'à `end`.
fn warnings(chapters: &[Chapter], end: i64) -> Vec<ChapterWarning> {
    let mut found = Vec::new();
    if chapters.len() < FEWEST {
        found.push(ChapterWarning::TooFew {
            count: chapters.len(),
        });
    }
    let ends = chapters.iter().skip(1).map(|next| next.second).chain([end]);
    for (chapter, until) in chapters.iter().zip(ends) {
        let seconds = until - chapter.second;
        if seconds < SHORTEST {
            found.push(ChapterWarning::TooShort {
                title: chapter.title.clone(),
                seconds,
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    fn at(seconds: i64) -> Result<Timecode, Error> {
        Timecode::new(seconds, 1)
    }

    #[test]
    fn named_markers_become_lines_from_zero_in_time_order() -> Result<(), Error> {
        let marks = [
            (at(95)?, "Le duel"),
            (at(0)?, "Ouverture"),
            (at(30)?, "Le marché"),
        ];
        let chapters = youtube_chapters(marks, at(200)?);
        assert_eq!(
            chapters.text,
            "00:00 Ouverture\n00:30 Le marché\n01:35 Le duel"
        );
        assert_eq!(chapters.warnings, []);
        Ok(())
    }

    #[test]
    fn without_a_marker_at_zero_the_list_opens_on_an_introduction() -> Result<(), Error> {
        let marks = [(at(20)?, "A"), (at(40)?, "B"), (at(60)?, "C")];
        let chapters = youtube_chapters(marks, at(90)?);
        assert_eq!(
            chapters.text,
            "00:00 Introduction\n00:20 A\n00:40 B\n01:00 C"
        );
        Ok(())
    }

    #[test]
    fn a_fraction_of_a_second_is_dropped_and_an_hour_long_timeline_writes_hours()
    -> Result<(), Error> {
        let marks = [
            (at(0)?, "A"),
            (Timecode::new(1_999, 2)?, "B"),
            (at(3_725)?, "C"),
        ];
        let chapters = youtube_chapters(marks, at(4_000)?);
        assert_eq!(chapters.text, "00:00:00 A\n00:16:39 B\n01:02:05 C");
        Ok(())
    }

    #[test]
    fn an_unnamed_marker_is_not_a_chapter() -> Result<(), Error> {
        let marks = [
            (at(0)?, "A"),
            (at(20)?, "  "),
            (at(40)?, ""),
            (at(60)?, "B"),
        ];
        let chapters = youtube_chapters(marks, at(90)?);
        assert_eq!(chapters.text, "00:00 A\n01:00 B");
        Ok(())
    }

    #[test]
    fn fewer_than_three_chapters_warn_with_their_count() -> Result<(), Error> {
        let chapters = youtube_chapters([(at(0)?, "A"), (at(30)?, "B")], at(60)?);
        assert_eq!(chapters.warnings, [ChapterWarning::TooFew { count: 2 }]);
        Ok(())
    }

    #[test]
    fn a_chapter_under_ten_seconds_warns_the_last_one_measured_to_the_end() -> Result<(), Error> {
        let marks = [
            (at(0)?, "A"),
            (at(30)?, "B"),
            (at(39)?, "C"),
            (at(55)?, "D"),
        ];
        let chapters = youtube_chapters(marks, at(60)?);
        let short = |title: &str, seconds| ChapterWarning::TooShort {
            title: title.to_owned(),
            seconds,
        };
        assert_eq!(chapters.warnings, [short("B", 9), short("D", 5)]);
        Ok(())
    }

    #[test]
    fn a_warning_says_the_rule_in_plain_words() {
        let short = ChapterWarning::TooShort {
            title: "B".to_owned(),
            seconds: 9,
        };
        assert_eq!(
            short.to_string(),
            "« B » dure 9 s : YouTube demande au moins 10 s"
        );
        let few = ChapterWarning::TooFew { count: 2 };
        assert_eq!(
            few.to_string(),
            "2 chapitres : YouTube en demande au moins 3"
        );
    }

    #[test]
    fn ten_seconds_exactly_is_long_enough() -> Result<(), Error> {
        let marks = [(at(0)?, "A"), (at(10)?, "B"), (at(20)?, "C")];
        assert_eq!(youtube_chapters(marks, at(30)?).warnings, []);
        Ok(())
    }
}
