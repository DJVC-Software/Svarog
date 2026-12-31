//! Les catalogues `ffmpeg -filters` et `ffmpeg -encoders`, lus une fois.
//!
//! Les deux listes ont la même forme : une légende, un trait, puis une
//! ligne par entrée — des drapeaux (`TS`, `..C`, `V....D`), le nom, le
//! reste. On ne dépend ni du trait ni de la largeur des drapeaux, qui ont
//! changé entre versions : une entrée est une ligne dont le premier jeton
//! n'est fait que de points et de majuscules et dont le second n'est pas le
//! `=` de la légende.

use std::collections::BTreeSet;

use super::FfmpegBinaries;

impl FfmpegBinaries {
    /// Le filtre `name` figure-t-il dans `ffmpeg -filters` ?
    #[must_use]
    pub fn has_filter(&self, name: &str) -> bool {
        self.filters.contains(name)
    }

    /// L'encodeur `name` figure-t-il dans `ffmpeg -encoders` ?
    #[must_use]
    pub fn has_encoder(&self, name: &str) -> bool {
        self.encoders.contains(name)
    }
}

/// Noms des entrées d'un catalogue, sans la légende.
pub(super) fn parse_catalog(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|line| {
            let mut tokens = line.split_whitespace();
            let flags = tokens.next()?;
            let name = tokens.next()?;
            let is_entry = flags.chars().all(|c| c == '.' || c.is_ascii_uppercase());
            (is_entry && name != "=").then(|| name.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILTERS: &str = "Filters:\n  T.. = Timeline support\n  .S. = Slice threading\n  \
                           A = Audio input/output\n  | = Source or sink filter\n  ------\n \
                           TS aap               AA->A      Apply Affine Projection algorithm.\n \
                           .. acrossfade        N->A       Cross fade two input audio streams.\n \
                           .S xfade             VV->V      Cross fade one video with another.\n \
                           .. anullsrc          |->A       Null audio source\n";

    const ENCODERS: &str = "Encoders:\n V..... = Video\n A..... = Audio\n ...X.. = Codec is \
                            experimental\n ------\n V....D libx264              libx264 H.264 \
                            (codec h264)\n A....D aac                  AAC (Advanced Audio \
                            Coding)\n";

    #[test]
    fn filter_names_are_read_and_the_legend_is_not() {
        let names = parse_catalog(FILTERS);
        let expected: BTreeSet<String> = ["aap", "acrossfade", "xfade", "anullsrc"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert_eq!(names, expected);
    }

    #[test]
    fn encoder_names_are_read_with_six_column_flags() {
        let names = parse_catalog(ENCODERS);
        let expected: BTreeSet<String> =
            ["libx264", "aac"].into_iter().map(str::to_owned).collect();
        assert_eq!(names, expected);
    }

    #[test]
    fn an_empty_output_is_an_empty_catalog() {
        assert!(parse_catalog("").is_empty());
        assert!(parse_catalog("ffmpeg: command not found\n").is_empty());
    }
}
