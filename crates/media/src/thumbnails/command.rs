//! Ce qui se décide sans processus : les lignes de commande de ffmpeg. Du
//! code pur, fixé par des tests à la lettre près — un argument qui bouge
//! change ce que ffmpeg produit. Les noms des fichiers sont ceux du cache
//! (`cache/key.rs`).

use std::ffi::OsString;
use std::path::Path;

use svarog_timeline::Timecode;

use crate::ffmpeg_frames::seek::{self, Seek};

use crate::domain::{ImageSequence, ThumbnailFormat};
use crate::input;

/// Une image à encoder : la source, les dimensions d'une vignette, le
/// format et le fichier de sortie.
pub(super) struct Picture<'a> {
    pub input: &'a Path,
    /// Une image fixe, lue en boucle pendant une seconde
    /// (`domain/still.rs`) : ses instants sont pris dans cette seconde.
    pub still: bool,
    /// La suite d'images que la source est (SV-433), ouverte à sa cadence.
    pub sequence: Option<ImageSequence>,
    pub width: u32,
    pub height: u32,
    pub format: ThumbnailFormat,
    pub output: &'a Path,
}

impl Picture<'_> {
    /// `-v error -y -ss <index> -i <input> -ss <décodage> -map 0:v:0
    /// -frames:v 1 -vf scale=<W>:<H> <sortie>` : l'image à `t`, cherchée en
    /// deux temps comme une trame, réduite, encodée.
    pub(super) fn thumbnail_arguments(&self, t: Timecode) -> Vec<OsString> {
        let jump = Seek::split(t);
        let scale = self.scale();
        let mut args: Vec<OsString> = Vec::with_capacity(22);
        args.extend(["-v", "error", "-y", "-ss", &jump.coarse].map(OsString::from));
        self.push_input(&mut args);
        args.extend(["-ss", &jump.fine, "-map", "0:v:0", "-frames:v", "1"].map(OsString::from));
        args.extend(["-vf", &scale].map(OsString::from));
        self.push_output(&mut args);
        args
    }

    /// `-v error -y -i <input> -map 0:v:0 -vf select=…,scale=<W>:<H>,tile=<n>x1
    /// -frames:v 1 <sortie>` : une image par instant, réduites, côte à
    /// côte dans l'ordre. Sans `-ss` : `select` lit tout le fichier.
    pub(super) fn strip_arguments(&self, instants: &[Timecode]) -> Vec<OsString> {
        let graph = format!(
            "{},{},tile={}x1",
            select(instants),
            self.scale(),
            instants.len()
        );
        let mut args: Vec<OsString> = Vec::with_capacity(18);
        args.extend(["-v", "error", "-y"].map(OsString::from));
        self.push_input(&mut args);
        args.extend(["-map", "0:v:0", "-vf", &graph, "-frames:v", "1"].map(OsString::from));
        self.push_output(&mut args);
        args
    }

    /// `-i <input>`, précédé de `-loop 1 -t 1` pour une image fixe.
    fn push_input(&self, args: &mut Vec<OsString>) {
        if self.still {
            args.extend(["-loop", "1", "-t", "1"].map(OsString::from));
        }
        args.extend(
            self.sequence
                .map(input::sequence_options)
                .into_iter()
                .flatten(),
        );
        args.push("-i".into());
        args.push(self.input.into());
    }

    fn scale(&self) -> String {
        format!("scale={}:{}", self.width, self.height)
    }

    /// L'encodeur, puis le muxeur `image2` avec `-update 1` : un seul
    /// fichier, sous son nom et non un motif, et rien d'écrit quand aucune
    /// image ne passe — là où le muxeur `webp` laisse un fichier vide.
    fn push_output(&self, args: &mut Vec<OsString>) {
        let codec = [
            "-c:v",
            self.format.encoder(),
            "-f",
            "image2",
            "-update",
            "1",
        ];
        args.extend(codec.map(OsString::from));
        args.push(self.output.into());
    }
}

/// `select=` qui laisse passer, pour chaque seuil `T`, la première image
/// dont l'instant l'atteint : `gte(t\,T)*(isnan(prev_t)+lt(prev_t\,T))`,
/// sommés. `isnan(prev_t)` couvre la première image, sans précédente ;
/// une image qui franchit deux seuils à la fois ne passe qu'une fois. La
/// virgule, séparateur de filtres dans un graphe, est échappée.
fn select(instants: &[Timecode]) -> String {
    let terms: Vec<String> = instants
        .iter()
        .map(|t| {
            let at = seek::seconds(*t);
            format!("gte(t\\,{at})*(isnan(prev_t)+lt(prev_t\\,{at}))")
        })
        .collect();
    format!("select={}", terms.join("+"))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::time::Duration;

    use svarog_platform::process::Command;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn seconds(num: i64, den: u32) -> Result<Timecode, svarog_timeline::Error> {
        Timecode::new(num, den)
    }

    /// Une vignette 320 × 180 de `in.mp4` vers `out.webp`.
    fn picture<'a>() -> Picture<'a> {
        Picture {
            input: Path::new("in.mp4"),
            still: false,
            sequence: None,
            width: 320,
            height: 180,
            format: ThumbnailFormat::WebP,
            output: Path::new("out.webp"),
        }
    }

    /// La ligne rejouable, telle que le journal l'écrit.
    fn command_line(args: Vec<OsString>) -> String {
        Command::new("ffmpeg", args, Duration::from_secs(1)).to_string()
    }

    #[test]
    fn the_thumbnail_command_line_seeks_in_two_steps_scales_and_encodes_one_image() -> TestResult {
        let line = command_line(picture().thumbnail_arguments(seconds(1, 1)?));
        assert_eq!(
            line,
            "ffmpeg -v error -y -ss 0.000000 -i in.mp4 -ss 1.000000 -map 0:v:0 -frames:v 1 \
             -vf scale=320:180 -c:v libwebp -f image2 -update 1 out.webp"
        );
        Ok(())
    }

    #[test]
    fn the_strip_command_line_selects_each_instant_once_and_tiles_them_in_a_row() -> TestResult {
        let instants = [seconds(5, 4)?, seconds(15, 4)?];
        let line = command_line(picture().strip_arguments(&instants));
        assert_eq!(
            line,
            "ffmpeg -v error -y -i in.mp4 -map 0:v:0 -vf \
             select=gte(t\\,1.250000)*(isnan(prev_t)+lt(prev_t\\,1.250000))\
             +gte(t\\,3.750000)*(isnan(prev_t)+lt(prev_t\\,3.750000)),\
             scale=320:180,tile=2x1 -frames:v 1 -c:v libwebp -f image2 -update 1 out.webp"
        );
        Ok(())
    }

    /// Tue : une image fixe lue sans boucle, dont la bande n'aurait
    /// qu'une image à donner.
    #[test]
    fn a_still_image_is_read_in_a_loop_for_one_second() -> TestResult {
        let still = Picture {
            still: true,
            ..picture()
        };
        let line = command_line(still.strip_arguments(&[seconds(1, 2)?]));
        assert!(
            line.starts_with("ffmpeg -v error -y -loop 1 -t 1 -i in.mp4 -map 0:v:0"),
            "{line}"
        );
        Ok(())
    }

    #[test]
    fn the_png_format_names_its_encoder() -> TestResult {
        let png = Picture {
            format: ThumbnailFormat::Png,
            output: Path::new("out.png"),
            ..picture()
        };
        let line = command_line(png.thumbnail_arguments(seconds(1, 1)?));
        assert!(
            line.ends_with("-c:v png -f image2 -update 1 out.png"),
            "{line}"
        );
        Ok(())
    }
}
