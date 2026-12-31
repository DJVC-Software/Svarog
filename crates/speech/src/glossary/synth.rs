//! La prononciation des termes, substituée dans le texte avant la synthèse.
//!
//! Le texte à dire est la traduction : un terme y apparaît sous sa forme
//! cible quand l'entrée en a une, sous sa forme source sinon — et sous la
//! source aussi quand le traducteur l'a gardée. Les deux formes sont donc
//! cherchées, entre les mêmes frontières et avec la même indifférence à
//! la casse que dans la transcription (`scan.rs`), mais seulement pour les
//! entrées qui ont une prononciation : une entrée qui n'en a pas ne cache
//! pas un terme plus court qu'elle contient. Le terme est réécrit dans la
//! casse du texte — tout en capitales ou tout en minuscules si le texte
//! l'est, sinon la première lettre prend celle du texte et le reste
//! s'écrit comme dans le glossaire — parce qu'un moteur lit une capitale
//! initiale comme un nom et une suite de capitales comme un sigle, et que
//! la prononciation doit se lire comme le terme.
//!
//! La requête ne change pas de forme, comme pour la translittération
//! (`serbian/synth_request.rs`) : la voix, la vitesse et le format
//! restent, seul le texte est réécrit — et repasse par
//! [`SynthRequest::new`], parce qu'une prononciation plus longue que son
//! terme peut porter le texte au-delà de la borne.
//!
//! C'est la substitution textuelle du ticket ; le balisage SSML
//! `<phoneme>` est l'affaire d'un adaptateur qui le lit, et aucun n'est
//! encore là.

use crate::error::Error;
use crate::synth_request::SynthRequest;

use super::Glossary;
use super::scan::{Term, scan};

impl Glossary {
    /// La même requête, son texte où chaque terme qui a une prononciation
    /// est écrit avec elle, dans la casse où le texte l'écrit ; le reste du
    /// texte, la voix, la vitesse et le format sont rendus tels quels.
    ///
    /// # Errors
    ///
    /// [`Error::TextTooLong`] quand les prononciations, plus longues que
    /// leurs termes, portent le texte au-delà de la borne de
    /// [`SynthRequest::new`].
    pub fn apply_to_synth(&self, request: &SynthRequest) -> Result<SynthRequest, Error> {
        SynthRequest::new(
            self.pronounced(request.text()),
            request.voice().clone(),
            request.speed(),
            request.output_spec(),
        )
    }

    /// `text` où chaque terme qui a une prononciation est écrit avec elle,
    /// dans la casse où le texte l'écrit ; le reste est rendu tel quel.
    fn pronounced(&self, text: &str) -> String {
        let terms = self.pronounced_terms();
        let mut out = String::with_capacity(text.len());
        let mut done = 0;
        for hit in scan(text, &terms) {
            out.push_str(&text[done..hit.range.start]);
            out.push_str(&with_case_of(&text[hit.range.clone()], hit.tag));
            done = hit.range.end;
        }
        out.push_str(&text[done..]);
        out
    }

    /// La forme source et, s'il y en a une, la forme cible de chaque entrée
    /// qui a une prononciation, étiquetées par elle.
    fn pronounced_terms(&self) -> Vec<Term<'_, &str>> {
        self.entries
            .iter()
            .filter_map(|entry| Some((entry, entry.pronunciation.as_deref()?)))
            .flat_map(|(entry, tag)| {
                [Some(entry.source.as_str()), entry.target.as_deref()]
                    .into_iter()
                    .flatten()
                    .map(move |text| Term { text, tag })
            })
            .collect()
    }
}

/// `replacement` dans la casse de `sample`, d'après ses lettres qui en ont
/// une : tout en capitales si elles le sont toutes, tout en minuscules de
/// même ; sinon la première lettre de `replacement` prend la casse de la
/// première de `sample` et le reste s'écrit tel quel. Sans lettre casée —
/// chiffres, idéogrammes — `replacement` est rendu tel quel.
fn with_case_of(sample: &str, replacement: &str) -> String {
    let cased: Vec<char> = sample
        .chars()
        .filter(|letter| letter.is_uppercase() || letter.is_lowercase())
        .collect();
    let Some(&first) = cased.first() else {
        return replacement.to_owned();
    };
    if cased.iter().all(|letter| letter.is_uppercase()) {
        return replacement.to_uppercase();
    }
    if cased.iter().all(|letter| letter.is_lowercase()) {
        return replacement.to_lowercase();
    }
    let mut chars = replacement.chars();
    let mut out = String::with_capacity(replacement.len());
    if let Some(head) = chars.next() {
        if first.is_uppercase() {
            out.extend(head.to_uppercase());
        } else {
            out.extend(head.to_lowercase());
        }
    }
    out.push_str(chars.as_str());
    out
}

#[cfg(test)]
mod tests {
    use crate::glossary::GlossaryEntry;
    use crate::glossary::tests::{entry, request};

    use super::*;

    fn svarog() -> Result<Glossary, Error> {
        Glossary::new(vec![entry("Svarog", Some("Svarogue"))])
    }

    #[test]
    fn apply_to_synth_keeps_everything_but_the_text() -> Result<(), Error> {
        let said = request("Svarog poziva ffmpeg.")?;
        let pronounced = svarog()?.apply_to_synth(&said)?;
        assert_eq!(pronounced.text(), "Svarogue poziva ffmpeg.");
        assert_eq!(pronounced.voice(), said.voice());
        assert_eq!(pronounced.speed(), said.speed());
        assert_eq!(pronounced.output_spec(), said.output_spec());
        Ok(())
    }

    #[test]
    fn apply_to_synth_refuses_a_text_the_pronunciations_push_beyond_the_limit() -> Result<(), Error>
    {
        // 2 500 « x » tiennent dans la requête ; dits « ix », 7 500 caractères.
        let glossary = Glossary::new(vec![entry("x", Some("ix"))])?;
        let refused = glossary.apply_to_synth(&request(&"x ".repeat(2_500))?);
        assert_eq!(
            refused,
            Err(Error::TextTooLong {
                len: 7_500,
                max: 5_000
            })
        );
        Ok(())
    }

    #[test]
    fn pronounced_writes_the_pronunciation_between_word_boundaries_only() -> Result<(), Error> {
        assert_eq!(
            svarog()?.pronounced("Svarog, Svarogov et (svarog)."),
            "Svarogue, Svarogov et (svarogue)."
        );
        Ok(())
    }

    #[test]
    fn pronounced_keeps_the_case_of_the_text() -> Result<(), Error> {
        let glossary = Glossary::new(vec![entry("svarog", Some("svarogue"))])?;
        for (text, said) in [
            ("Svarog", "Svarogue"),
            ("svarog", "svarogue"),
            ("SVAROG", "SVAROGUE"),
            ("sVAROG", "svarogue"),
        ] {
            assert_eq!(glossary.pronounced(text), said, "{text}");
        }
        Ok(())
    }

    #[test]
    fn pronounced_reads_the_target_form_as_well_as_the_source() -> Result<(), Error> {
        let glossary = Glossary::new(vec![GlossaryEntry {
            source: "Svarog".to_owned(),
            target: Some("Сварог".to_owned()),
            pronunciation: Some("Сварогу".to_owned()),
        }])?;
        assert_eq!(
            glossary.pronounced("Сварог, svarog и СВАРОГ"),
            "Сварогу, сварогу и СВАРОГУ"
        );
        Ok(())
    }

    #[test]
    fn pronounced_leaves_a_term_without_pronunciation_and_the_rest_as_is() -> Result<(), Error> {
        let glossary = Glossary::new(vec![
            entry("Svarog Engine", None),
            entry("Svarog", Some("Svarogue")),
        ])?;
        assert_eq!(
            glossary.pronounced("Svarog Engine monte."),
            "Svarogue Engine monte.",
            "une entrée sans prononciation ne cache pas « Svarog »"
        );
        assert_eq!(svarog()?.pronounced("Rien ici."), "Rien ici.");
        assert_eq!(Glossary::new(vec![])?.pronounced("Svarog"), "Svarog");
        Ok(())
    }

    #[test]
    fn pronounced_takes_the_longest_pronounced_term() -> Result<(), Error> {
        let glossary = Glossary::new(vec![
            entry("Svarog", Some("Svarogue")),
            entry("Svarog Engine", Some("Svarogue Endjine")),
        ])?;
        assert_eq!(
            glossary.pronounced("Svarog Engine, Svarog."),
            "Svarogue Endjine, Svarogue."
        );
        Ok(())
    }

    #[test]
    fn with_case_of_follows_the_cased_letters_of_the_sample_only() {
        assert_eq!(with_case_of("SS", "xY"), "XY");
        assert_eq!(with_case_of("ss", "Xy"), "xy");
        assert_eq!(with_case_of("Ss", "xY"), "XY", "le reste tel quel");
        assert_eq!(with_case_of("sS", "Xy"), "xy", "le reste tel quel");
        assert_eq!(
            with_case_of("(S)", "xy"),
            "XY",
            "la ponctuation ne compte pas"
        );
        assert_eq!(
            with_case_of("42", "Xy"),
            "Xy",
            "sans lettre casée, tel quel"
        );
        assert_eq!(
            with_case_of("日本", "Xy"),
            "Xy",
            "sans lettre casée, tel quel"
        );
        assert_eq!(
            with_case_of("Ss", "ßx"),
            "SSx",
            "une capitale peut faire deux lettres"
        );
    }
}
