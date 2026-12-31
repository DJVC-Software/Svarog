//! L'écoute d'un son de la bibliothèque avant de le poser.
//!
//! **ffplay, sans fenêtre, lancé par un tableau d'arguments**, comme le
//! haut-parleur de la lecture (`player.rs`) : il lit le fichier lui-même,
//! et se ferme à sa fin. Un second clic sur le même son l'arrête ; un clic
//! sur un autre arrête le premier avant de lancer le second, et l'écoute
//! meurt avec la fenêtre.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Le lecteur d'écoute, et le son qu'il joue.
#[derive(Debug)]
pub(super) struct Listener {
    program: PathBuf,
    playing: Option<(PathBuf, Child)>,
}

impl Listener {
    /// L'écoute par `program`, un ffplay.
    pub(super) const fn new(program: PathBuf) -> Self {
        Self {
            program,
            playing: None,
        }
    }

    /// Le son qui joue encore ; un ffplay arrivé au bout est oublié.
    pub(super) fn playing(&mut self) -> Option<&Path> {
        let done = match &mut self.playing {
            Some((_, child)) => !matches!(child.try_wait(), Ok(None)),
            None => false,
        };
        if done {
            self.stop();
        }
        self.playing.as_ref().map(|(path, _)| path.as_path())
    }

    /// `path` lancé, ou arrêté s'il jouait déjà.
    pub(super) fn toggle(&mut self, path: &Path) {
        let again = self.playing().is_some_and(|playing| playing == path);
        self.stop();
        if again {
            return;
        }
        let child = Command::new(&self.program)
            .args(["-nodisp", "-autoexit", "-nostats", "-loglevel", "error"])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        // Sans ffplay, le bouton ne fait rien : la fenêtre n'a pas de
        // journal où le dire, et la pose reste possible sans écoute.
        if let Ok(child) = child {
            self.playing = Some((path.to_path_buf(), child));
        }
    }

    fn stop(&mut self) {
        if let Some((_, mut child)) = self.playing.take() {
            // Déjà sorti, il n'y a rien à tuer ; l'attente le ramasse.
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::Listener;

    /// Un faux ffplay qui joue « 30 secondes » quoi qu'on lui passe.
    /// `sleep` ne convient pas : il refuse les options de ffplay et sort
    /// aussitôt, et l'épreuve lisait alors l'écoute finie ou non selon la
    /// vitesse de la machine (SV-420). Lancé sans argument, il sort tout de
    /// suite : c'est ainsi qu'on attend qu'il ne soit plus « Text file
    /// busy », un processus voisin ayant pu hériter, entre fork et exec, du
    /// descripteur qui l'écrivait (SV-385).
    #[cfg(unix)]
    fn fake_ffplay(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        use std::os::unix::fs::PermissionsExt;
        let script =
            std::env::temp_dir().join(format!("svarog-ffplay-{name}-{}", std::process::id()));
        std::fs::write(
            &script,
            "#!/bin/sh\n[ \"$#\" -eq 0 ] && exit 0\nexec sleep 30\n",
        )?;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))?;
        for _ in 0..200 {
            match std::process::Command::new(&script).status() {
                Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                other => return other.map(|_| script.clone()).map_err(Into::into),
            }
        }
        Err("faux ffplay toujours occupé".into())
    }

    /// La mutation qu'elle tue : le second clic qui relance au lieu
    /// d'arrêter.
    #[cfg(unix)]
    #[test]
    fn a_second_click_on_the_same_sound_stops_it() -> Result<(), Box<dyn std::error::Error>> {
        let mut listener = Listener::new(fake_ffplay("second")?);
        let sound = Path::new("/b/Musique/basse.wav");
        listener.toggle(sound);
        assert_eq!(listener.playing(), Some(sound));
        listener.toggle(sound);
        assert_eq!(listener.playing(), None);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_click_on_another_sound_plays_it_instead() -> Result<(), Box<dyn std::error::Error>> {
        let mut listener = Listener::new(fake_ffplay("other")?);
        listener.toggle(Path::new("/b/Musique/basse.wav"));
        listener.toggle(Path::new("/b/Musique/haute.wav"));
        assert_eq!(listener.playing(), Some(Path::new("/b/Musique/haute.wav")));
        Ok(())
    }

    #[test]
    fn a_missing_player_plays_nothing() {
        let mut listener = Listener::new(PathBuf::from("/nonexistent/ffplay"));
        listener.toggle(Path::new("/b/Musique/basse.wav"));
        assert_eq!(listener.playing(), None);
    }
}
