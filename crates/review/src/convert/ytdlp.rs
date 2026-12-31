//! Ce que yt-dlp reçoit et ce qu'il écrit : les choix de format du site
//! (H.264 en MP4, ou MP3), une ligne d'avancement par étape, et le chemin
//! du fichier rendu, seul sur sa ligne.

use std::path::Path;

use super::link::{Link, Network};

/// Le préfixe des lignes d'avancement, que rien d'autre n'écrit.
const MARK: &str = "svarog";

/// Les arguments de yt-dlp pour `link`, rendu dans `folder` ; le son seul
/// en MP3 si `audio`.
pub(super) fn arguments(link: &Link, folder: &Path, audio: bool) -> Vec<String> {
    let name = if link.network == Network::YouTube {
        "%(title).60s_%(id)s"
    } else {
        "%(uploader).40s_%(id)s"
    };
    let mut args: Vec<String> = [
        "--ignore-config",
        "--no-warnings",
        "--restrict-filenames",
        "--no-mtime",
        "--no-playlist",
        "--newline",
        "--progress",
        "--progress-template",
        "download:svarog %(progress._percent_str)s",
        "--print",
        "after_move:filepath",
    ]
    .map(str::to_owned)
    .into();
    args.extend(["-P".to_owned(), folder.to_string_lossy().into_owned()]);
    args.extend([
        "-o".to_owned(),
        format!("{}_{name}.%(ext)s", link.network.slug()),
    ]);
    args.extend(
        format(link.network, audio)
            .iter()
            .map(|arg| (*arg).to_owned()),
    );
    // `--` : un lien ne peut pas se faire passer pour une option.
    args.extend(["--".to_owned(), link.url.clone()]);
    args
}

fn format(network: Network, audio: bool) -> &'static [&'static str] {
    match (network, audio) {
        (_, true) => &["-x", "--audio-format", "mp3", "--audio-quality", "0"],
        (Network::TikTok, false) => &["-f", "b[vcodec^=h264]/b"],
        (Network::Instagram, false) => &[],
        (Network::X | Network::YouTube, false) => &[
            "-S",
            "vcodec:h264,res:1080,ext:mp4:m4a",
            "--merge-output-format",
            "mp4",
        ],
    }
}

/// La part faite, entre 0 et 1, d'une ligne `svarog  42.5%`.
pub(super) fn progress(line: &str) -> Option<f32> {
    let percent = line.trim().strip_prefix(MARK)?.trim().strip_suffix('%')?;
    let value: f32 = percent.trim().parse().ok()?;
    Some((value / 100.0).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{arguments, progress};
    use crate::convert::link::Link;

    #[test]
    fn a_tiktok_video_is_asked_in_h264_after_a_double_dash()
    -> Result<(), Box<dyn std::error::Error>> {
        let link = Link::parse("https://www.tiktok.com/@a/video/1")?;
        let args = arguments(&link, Path::new("/v"), false).join(" ");
        assert!(
            args.contains("-P /v -o tiktok_%(uploader).40s_%(id)s.%(ext)s"),
            "{args}"
        );
        assert!(
            args.ends_with("-f b[vcodec^=h264]/b -- https://www.tiktok.com/@a/video/1"),
            "{args}"
        );
        Ok(())
    }

    #[test]
    fn the_sound_alone_is_asked_in_mp3() -> Result<(), Box<dyn std::error::Error>> {
        let link = Link::parse("https://youtu.be/x")?;
        let args = arguments(&link, Path::new("/v"), true).join(" ");
        assert!(args.contains("youtube_%(title).60s_%(id)s"), "{args}");
        assert!(
            args.ends_with("-x --audio-format mp3 --audio-quality 0 -- https://youtu.be/x"),
            "{args}"
        );
        Ok(())
    }

    #[test]
    fn only_marked_percent_lines_are_progress() {
        assert_eq!(progress("svarog  42.0%"), Some(0.42));
        assert_eq!(progress("svarog 100.0%"), Some(1.0));
        assert_eq!(progress("svarog    N/A"), None);
        assert_eq!(progress("/home/a/b.mp4"), None);
    }
}
