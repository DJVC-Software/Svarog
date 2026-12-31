//! La ligne de commande d'un processus telle que le journal l'écrit :
//! programme puis arguments, à coller telle quelle dans un terminal.
//!
//! Le quoting est celui de sh, à l'apostrophe : un mot fait de lettres, de
//! chiffres et de `_ - . / : , = + @ %` passe nu, tout autre mot — un
//! blanc, une apostrophe, `?` (`0:a:0?` serait un motif de fichiers), des
//! parenthèses, une barre oblique inverse — est mis entre apostrophes, et
//! une apostrophe dedans devient `'\''`. C'est la seule règle où sh
//! n'interprète plus rien. Un chemin Windows (`C:\Users\…`) est donc
//! cité pour sa barre oblique inverse : il se lit tel quel, et se rejoue
//! dans Git Bash. Un `OsStr` qui n'est pas de l'UTF-8 valide est rendu avec
//! le caractère de remplacement : la ligne se lit, elle ne se rejoue pas à
//! l'octet près ; les chemins que le moteur reçoit arrivent par JSON, ce
//! cas ne s'y rencontre pas.
//!
//! [`Command`] a son propre `Display`, entre guillemets doubles sur les
//! seuls blancs : c'est celui de ses erreurs. La ligne d'ici est celle du
//! critère de SV-065, rejouable sans retouche.

use std::ffi::OsStr;

use svarog_platform::process::Command;

/// `programme arg1 arg2 …`, chaque mot cité s'il le faut.
pub(super) fn render(command: &Command) -> String {
    let mut line = quote(command.program.as_os_str());
    for arg in &command.args {
        line.push(' ');
        line.push_str(&quote(arg));
    }
    line
}

fn quote(word: &OsStr) -> String {
    let text = word.to_string_lossy();
    if !text.is_empty() && text.chars().all(is_bare) {
        return text.into_owned();
    }
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn is_bare(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_-./:,=+@%".contains(c)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn line(args: &[&str]) -> String {
        render(&Command::new(
            "ffmpeg",
            args.iter().copied(),
            Duration::from_secs(1),
        ))
    }

    #[test]
    fn bare_words_are_written_as_they_are() {
        assert_eq!(
            line(&[
                "-v",
                "error",
                "-ss",
                "4.000000",
                "-i",
                "clip.mp4",
                "-vf",
                "scale=-2:540"
            ]),
            "ffmpeg -v error -ss 4.000000 -i clip.mp4 -vf scale=-2:540"
        );
        assert_eq!(
            line(&[
                "-movflags",
                "+faststart",
                "pipe:1",
                "-c:a",
                "aac",
                "-b:a",
                "128k"
            ]),
            "ffmpeg -movflags +faststart pipe:1 -c:a aac -b:a 128k"
        );
    }

    #[test]
    fn a_blank_a_glob_or_a_parenthesis_puts_the_word_between_apostrophes() {
        assert_eq!(line(&["-i", "my clip.mp4"]), "ffmpeg -i 'my clip.mp4'");
        assert_eq!(line(&["-map", "0:a:0?"]), "ffmpeg -map '0:a:0?'");
        assert_eq!(
            line(&["-vf", "select=gte(t\\,1.5),tile=3x1"]),
            "ffmpeg -vf 'select=gte(t\\,1.5),tile=3x1'"
        );
        assert_eq!(line(&[""]), "ffmpeg ''");
    }

    #[test]
    fn an_apostrophe_inside_a_word_is_closed_escaped_and_reopened() {
        assert_eq!(line(&["l'été.mp4"]), "ffmpeg 'l'\\''été.mp4'");
    }

    #[test]
    fn a_windows_path_is_quoted_for_its_backslashes_and_stays_readable() {
        assert_eq!(
            line(&["-i", "C:\\Users\\moi\\clip.mp4"]),
            "ffmpeg -i 'C:\\Users\\moi\\clip.mp4'"
        );
    }

    #[test]
    fn the_program_is_quoted_by_the_same_rule() {
        let command = Command::new(
            "C:\\Program Files\\ffmpeg\\ffprobe.exe",
            ["-v"],
            Duration::ZERO,
        );
        assert_eq!(
            render(&command),
            "'C:\\Program Files\\ffmpeg\\ffprobe.exe' -v"
        );
    }
}
