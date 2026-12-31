//! Glossaire du projet : les termes que la traduction ne touche pas et que
//! la synthèse prononce juste.
//!
//! Noms propres, marques, termes techniques : chaque [`GlossaryEntry`]
//! porte le terme tel qu'il apparaît dans la source, sa forme dans la
//! langue cible quand elle en change, et la graphie qui le fait prononcer
//! comme il faut. Le glossaire se désérialise par sa liste `entries` ; le
//! fichier qui le porte — celui du projet (SV-110) — et son format sont à
//! l'appelant, qui ouvre et analyse : le domaine ne connaît ni l'un ni
//! l'autre (docs/INGENIERIE.md § 2.2). Un fichier sans `entries` est un
//! glossaire sans terme.
//!
//! Trois règles, tenues par [`Glossary::new`] que la désérialisation
//! emprunte : chaque texte d'une entrée dit quelque chose
//! ([`Error::BlankGlossaryField`]) et n'est pas bordé de blancs
//! ([`Error::PaddedGlossaryField`], `entry.rs`), et un terme n'a qu'une
//! entrée, la casse ne comptant pas ([`Error::DuplicateGlossaryEntry`]). Un terme se
//! reconnaît dans un texte entre frontières de mots et sans égard à la
//! casse (`scan.rs`) : « Svarog » est lu dans « SVAROG, » et pas dans
//! « Svarogov ». Avant la traduction, [`Glossary::apply_to_transcript`]
//! dit où chaque terme est dit (`transcript.rs`) ; avant la synthèse,
//! [`Glossary::apply_to_synth`] rend la requête avec chaque terme écrit
//! comme il se prononce (`synth.rs`).

use serde::{Deserialize, Serialize};

use crate::error::Error;

mod entry;
mod scan;
mod synth;
mod transcript;

pub use self::entry::GlossaryEntry;
pub use self::transcript::Occurrence;

/// Les termes du projet, dans l'ordre du fichier.
///
/// Sérialisé par sa liste d'entrées sous le nom `entries`, relu par
/// [`Glossary::new`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Fields", into = "Fields")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Glossary {
    entries: Vec<GlossaryEntry>,
}

impl Glossary {
    /// Construit le glossaire ; `entries` peut être vide.
    ///
    /// # Errors
    ///
    /// [`Error::BlankGlossaryField`] pour le premier champ vide ou fait de
    /// blancs, [`Error::PaddedGlossaryField`] pour le premier bordé de
    /// blancs ; [`Error::DuplicateGlossaryEntry`] pour la première `source`
    /// déjà portée, sans égard à la casse, par une entrée qui la précède.
    pub fn new(entries: Vec<GlossaryEntry>) -> Result<Self, Error> {
        let mut seen: Vec<String> = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            entry.check(index + 1)?;
            let folded = entry.source.to_lowercase();
            if seen.contains(&folded) {
                return Err(Error::DuplicateGlossaryEntry {
                    term: entry.source.clone(),
                });
            }
            seen.push(folded);
        }
        Ok(Self { entries })
    }

    /// Les entrées, dans l'ordre du fichier ; c'est leur rang que
    /// [`Occurrence::entry`] désigne.
    #[must_use]
    pub fn entries(&self) -> &[GlossaryEntry] {
        &self.entries
    }
}

/// Ce qui s'écrit d'un [`Glossary`] : ses entrées, sous le nom du type.
///
/// `entries` a une valeur par défaut : un fichier vide est un glossaire
/// sans terme, pas une faute.
#[derive(Serialize, Deserialize)]
#[serde(rename = "Glossary", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
struct Fields {
    #[serde(default)]
    entries: Vec<GlossaryEntry>,
}

impl From<Glossary> for Fields {
    fn from(glossary: Glossary) -> Self {
        Self {
            entries: glossary.entries,
        }
    }
}

impl TryFrom<Fields> for Glossary {
    type Error = Error;

    fn try_from(fields: Fields) -> Result<Self, Error> {
        Self::new(fields.entries)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::{NonZeroU8, NonZeroU32};

    use svarog_timeline::{Ratio, TimeRange, Timecode};

    use crate::confidence::Confidence;
    use crate::language::LanguageTag;
    use crate::segment::Segment;
    use crate::synth_request::{AudioFormat, AudioSpec, SynthRequest};
    use crate::transcript::Transcript;
    use crate::voice::VoiceId;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    pub(super) fn entry(source: &str, pronunciation: Option<&str>) -> GlossaryEntry {
        GlossaryEntry {
            source: source.to_owned(),
            target: None,
            pronunciation: pronunciation.map(str::to_owned),
        }
    }

    /// Une requête dont seul le texte compte ici.
    pub(super) fn request(text: &str) -> Result<SynthRequest, Error> {
        let spec = AudioSpec {
            sample_rate: NonZeroU32::MIN,
            channels: NonZeroU8::MIN,
            format: AudioFormat::Wav,
        };
        SynthRequest::new(text, VoiceId::new("v"), Ratio::default(), spec)
    }

    #[test]
    fn new_keeps_the_entries_in_their_order() -> TestResult {
        let entries = vec![entry("Svarog", Some("Svarogue")), entry("ffmpeg", None)];
        let glossary = Glossary::new(entries.clone())?;
        assert_eq!(glossary.entries(), entries);
        assert!(Glossary::new(vec![])?.entries().is_empty());
        Ok(())
    }

    #[test]
    fn new_refuses_a_second_entry_for_the_same_term_regardless_of_case() {
        let pairs = [
            ("Svarog", "Svarog"),
            ("Svarog", "SVAROG"),
            ("Његош", "ЊЕГОШ"),
        ];
        for (first, second) in pairs {
            let refused = Glossary::new(vec![entry(first, None), entry(second, Some("x"))]);
            let expected = Error::DuplicateGlossaryEntry {
                term: second.to_owned(),
            };
            assert_eq!(refused, Err(expected), "{first} / {second}");
        }
        let refused = Glossary::new(vec![entry("svarog", None), entry("Svarog", None)]);
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("terme « Svarog » en double dans le glossaire".to_owned())
        );
    }

    #[test]
    fn json_names_every_field_and_round_trips() -> TestResult {
        let glossary = Glossary::new(vec![GlossaryEntry {
            source: "Svarog".to_owned(),
            target: Some("Сварог".to_owned()),
            pronunciation: Some("Svarogue".to_owned()),
        }])?;
        let json = serde_json::to_string(&glossary)?;
        assert_eq!(
            json,
            concat!(
                r#"{"entries":[{"source":"Svarog","target":"Сварог","#,
                r#""pronunciation":"Svarogue"}]}"#
            )
        );
        assert_eq!(serde_json::from_str::<Glossary>(&json)?, glossary);
        assert_eq!(
            serde_json::from_str::<Glossary>("{}")?,
            Glossary::new(vec![])?
        );
        Ok(())
    }

    #[test]
    fn json_refuses_a_duplicate_and_an_unknown_field() {
        let refused =
            |json: &str| serde_json::from_str::<Glossary>(json).map_err(|error| error.to_string());
        assert!(
            refused(concat!(
                r#"{"entries":[{"source":"Svarog","target":null,"pronunciation":null},"#,
                r#"{"source":"svarog","target":null,"pronunciation":null}]}"#
            ))
            .is_err_and(|message| message.starts_with("terme « svarog » en double")),
            "un fichier n'échappe pas à la règle"
        );
        assert!(
            refused(r#"{"entries":[{"source":"Svarog","ipa":"svarok"}]}"#)
                .is_err_and(|message| message.starts_with("unknown field `ipa`")),
            "un champ inconnu n'est pas ignoré en silence"
        );
    }

    /// Le critère d'acceptation du ticket : « Svarog » n'est pas altéré par
    /// la traduction — l'occurrence le désigne et son entrée n'a pas de
    /// forme cible — et reçoit sa prononciation en synthèse. Le glossaire
    /// est relu depuis un fichier, comme le projet le portera.
    #[test]
    fn svarog_is_protected_in_the_transcript_and_pronounced_in_synthesis() -> TestResult {
        let glossary: Glossary = serde_json::from_str(concat!(
            r#"{"entries":[{"source":"Svarog","pronunciation":"Svarogue"},"#,
            r#"{"source":"ffmpeg"}]}"#
        ))?;
        let said = "Svarog appelle ffmpeg.";
        let range = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?;
        let transcript = Transcript {
            language: LanguageTag::parse("fr")?,
            segments: vec![Segment::new(
                range,
                said,
                vec![],
                Confidence::new(Ratio::new(1, 1)?)?,
            )?],
        };
        let occurrences = glossary.apply_to_transcript(&transcript);
        let protected: Vec<(&str, Option<&str>)> = occurrences
            .iter()
            .map(|occurrence| {
                let entry = &glossary.entries()[occurrence.entry];
                (&said[occurrence.range.clone()], entry.target.as_deref())
            })
            .collect();
        assert_eq!(protected, [("Svarog", None), ("ffmpeg", None)]);
        let pronounced = glossary.apply_to_synth(&request("Svarog poziva ffmpeg.")?)?;
        assert_eq!(pronounced.text(), "Svarogue poziva ffmpeg.");
        Ok(())
    }
}
