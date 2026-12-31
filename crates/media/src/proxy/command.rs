//! Ce qui se décide sans processus : la hauteur du proxy et la ligne de
//! commande de ffmpeg. Du code pur, fixé par des tests à la lettre près —
//! un argument qui bouge change ce que ffmpeg produit. Le nom du fichier
//! est celui du cache (`cache/key.rs`).

use std::ffi::OsString;
use std::path::Path;

use crate::domain::ImageSequence;
use crate::input;

use super::ProxyPolicy;

/// Lignes du proxy d'une source de `source_height` lignes sous une
/// politique de `max_height` : celles de la politique, ou celles de la
/// source si elle en a moins — un proxy ne s'agrandit pas —, ramenées à
/// l'entier pair inférieur, ce que `yuv420p` exige. Calculé ici, sur la
/// sonde, plutôt que par une expression de `scale` : la ligne de commande
/// reste lisible et rejouable telle quelle.
///
/// `pub(crate)` et non `pub(super)` depuis SV-287 : `index/proxy_view.rs`
/// redérive la hauteur d'un proxy déjà écrit pour dire à un lecteur ce
/// qu'il y verra. La règle reste ici, et ne sort pas du crate — qui lit
/// une image reçoit une réponse, jamais la règle. La politique se passe
/// par sa hauteur et non entière : c'est le seul champ qui décide.
pub(crate) fn proxy_height(max_height: u32, source_height: u32) -> u32 {
    source_height.min(max_height) & !1
}

/// Un proxy à encoder : la source, la politique, la hauteur retenue et le
/// fichier de sortie.
pub(super) struct Encode<'a> {
    pub input: &'a Path,
    /// La suite d'images que la source est (SV-433), ouverte à sa cadence.
    pub sequence: Option<ImageSequence>,
    pub policy: &'a ProxyPolicy,
    pub height: u32,
    pub output: &'a Path,
}

impl Encode<'_> {
    /// `-v error -y -i <input> -map 0:v:0 -map 0:a:0? -vf scale=-2:<H>
    /// -c:v libx264 -preset <preset> -crf <crf> -pix_fmt yuv420p <audio>
    /// -movflags +faststart <output>`.
    ///
    /// Le premier flux vidéo et, s'il existe, le premier flux audio : ceux
    /// que la timeline lit (`index/reference.rs`). Sans `-map`, ffmpeg
    /// prendrait la piste audio la plus riche, et tenterait d'écrire les
    /// sous-titres dans le MP4 — un sous-titre image le fait échouer.
    /// `scale=-2:<H>` garde le rapport et une largeur paire, ce que
    /// `yuv420p` exige. `+faststart` met l'index en tête du fichier : un
    /// aperçu commence à lire avant d'avoir tout reçu.
    pub(super) fn arguments(&self) -> Vec<OsString> {
        let scale = format!("scale=-2:{}", self.height);
        let crf = self.policy.crf.to_string();
        let mut args: Vec<OsString> = Vec::with_capacity(26);
        args.extend(["-v", "error", "-y"].map(OsString::from));
        args.extend(
            self.sequence
                .map(input::sequence_options)
                .into_iter()
                .flatten(),
        );
        args.push("-i".into());
        args.push(self.input.into());
        args.extend(["-map", "0:v:0", "-map", "0:a:0?", "-vf", &scale].map(OsString::from));
        args.extend(["-c:v", "libx264", "-preset", &self.policy.preset].map(OsString::from));
        args.extend(["-crf", &crf, "-pix_fmt", "yuv420p"].map(OsString::from));
        args.extend(self.policy.audio.arguments().iter().map(OsString::from));
        args.extend(["-movflags", "+faststart"].map(OsString::from));
        args.push(self.output.into());
        args
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use svarog_platform::process::Command;

    use crate::proxy::ProxyAudio;

    use super::*;

    /// La ligne rejouable, telle que le journal l'écrit, pour une source
    /// qui a plus de lignes que la politique.
    fn command_line(policy: &ProxyPolicy) -> String {
        let encode = Encode {
            input: Path::new("in.mp4"),
            sequence: None,
            policy,
            height: proxy_height(policy.max_height, 2160),
            output: Path::new("out.mp4"),
        };
        Command::new("ffmpeg", encode.arguments(), Duration::from_secs(1)).to_string()
    }

    #[test]
    fn the_default_command_line_scales_to_540_lines_encodes_h264_and_copies_the_audio() {
        assert_eq!(
            command_line(&ProxyPolicy::default()),
            "ffmpeg -v error -y -i in.mp4 -map 0:v:0 -map 0:a:0? -vf scale=-2:540 \
             -c:v libx264 -preset veryfast -crf 28 -pix_fmt yuv420p -c:a copy \
             -movflags +faststart out.mp4"
        );
    }

    #[test]
    fn the_command_line_follows_the_policy_and_names_the_aac_bit_rate() {
        let policy = ProxyPolicy {
            max_height: 720,
            crf: 23,
            preset: "medium".to_owned(),
            audio: ProxyAudio::Aac128,
        };
        assert_eq!(
            command_line(&policy),
            "ffmpeg -v error -y -i in.mp4 -map 0:v:0 -map 0:a:0? -vf scale=-2:720 \
             -c:v libx264 -preset medium -crf 23 -pix_fmt yuv420p -c:a aac -b:a 128k \
             -movflags +faststart out.mp4"
        );
    }

    #[test]
    fn the_proxy_keeps_the_policy_height_or_the_source_height_when_smaller_made_even() {
        assert_eq!(proxy_height(540, 2160), 540, "réduite");
        assert_eq!(proxy_height(540, 540), 540, "égale : telle quelle");
        assert_eq!(proxy_height(540, 240), 240, "plus petite : jamais agrandie");
        assert_eq!(
            proxy_height(540, 239),
            238,
            "impaire : l'entier pair inférieur"
        );
    }

    /// La ligne du proxy **ne fixe ni la cadence ni le nombre de canaux**,
    /// et elle prend le premier flux de chaque sorte.
    ///
    /// Ce n'est pas une redite de la ligne fixée plus haut : c'est ce qui
    /// tient l'identité de trame de l'aperçu depuis SV-287. Le compilateur
    /// rééchantillonne à la cadence de la timeline (`fps`) et épingle un
    /// compte sur une durée (`compile/pin.rs`), en comptant les trames de
    /// la **source** ; substituer un proxy d'une autre cadence rendrait
    /// une autre trame, silencieusement. Mutation : ajouter `-r 25` ou
    /// `-ac 2` à la ligne. Aujourd'hui elle passerait toutes les autres
    /// épreuves du dépôt — celles qui fixent la ligne à la lettre
    /// bougeraient avec elle, personne ne verrait ce qu'elle casse.
    #[test]
    fn the_proxy_command_line_pins_neither_the_frame_rate_nor_the_channel_count() {
        let line = command_line(&ProxyPolicy::default());
        for pinned in [" -r ", " -ac ", " -vsync ", " -fps_mode ", " -ar "] {
            assert!(
                !line.contains(pinned),
                "`{}` fixerait ce que la timeline lit de la source : {line}",
                pinned.trim()
            );
        }
        assert!(
            line.contains("-map 0:v:0 -map 0:a:0?"),
            "les flux que la timeline lit, et eux seuls : {line}"
        );
    }
}
