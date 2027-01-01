//! Le bac à sable de Chromium (SV-524) : gardé sauf demande écrite, et
//! refusé en clair quand le système ne le laisse pas démarrer.
//!
//! L'Ubuntu de la CI publique restreint les espaces de noms d'utilisateurs
//! par `AppArmor` : le Chromium du runner y meurt au démarrage (« No usable
//! sandbox »), et le lanceur disait seulement « le navigateur s'est fermé
//! pendant Target.getTargets ». Le lanceur ne coupe jamais ce bac à sable
//! de lui-même : il le dit, avec ses deux recours.
//!
//! Sous Linux, la dernière épreuve refait ce système : un espace
//! d'utilisateurs où `user.max_user_namespaces` vaut 0, si bien que ni le
//! lanceur ni Chromium ne s'en donnent un. C'est aussi le repli sans
//! espace de noms réseau, que rien n'éprouvait.

use std::error::Error as StdError;
use std::fs;
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::json;

use super::super::blender::{error_of, python_path, said};
use super::super::running::python;
use super::super::{TestResult, scratch};
use super::faked::fake;
use super::{SANDBOX_REFUSED, launched, launcher, ran, request};

/// LE CRITÈRE : le navigateur part avec son bac à sable, et sans lui
/// seulement quand `SVAROG_CHROMIUM_NO_SANDBOX` vaut 1.
#[test]
fn the_sandbox_is_kept_unless_asked_off_in_writing() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-chromium-bac")?;
    let browser = fake(&dir, "function", &[])?;
    let mut lines = Vec::new();
    for asked in [None, Some("0"), Some("1")] {
        let mut command = launcher(Some(&browser), &dir)?;
        if let Some(asked) = asked {
            command.env("SVAROG_CHROMIUM_NO_SANDBOX", asked);
        }
        let output = ran(command, &request(&json!({}), &dir, 1, "30/1")?)?;
        assert!(output.status.success(), "{:?}", said(&output));
        let args: Vec<String> = serde_json::from_str(&fs::read_to_string(dir.join("argv.json"))?)?;
        lines.push(args.iter().any(|arg| arg == "--no-sandbox"));
    }
    assert_eq!(lines, [false, false, true]);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Un Chromium qui ne monte pas son bac à sable écrit cette ligne, puis
/// s'arrête ; c'est celle de la CI publique, à l'horodatage près.
const UNSANDBOXED: &str = r#"
import sys
sys.stderr.write("[0101/011726.093:FATAL:zygote_host_impl_linux.cc(128)] No usable sandbox!\n")
sys.exit(1)
"#;

/// LE CRITÈRE : un bac à sable qui ne démarre pas se dit, avec la
/// variable qui permet de s'en passer.
#[test]
fn a_sandbox_that_cannot_start_is_said_with_its_recourse() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-chromium-sans-bac")?;
    let browser = dir.join("chromium");
    fs::write(
        &browser,
        format!("#!{}\n{UNSANDBOXED}", python_path()?.display()),
    )?;
    fs::set_permissions(&browser, fs::Permissions::from_mode(0o755))?;
    let output = launched(&request(&json!({}), &dir, 1, "30/1")?, Some(&browser), &dir)?;
    assert!(!output.status.success());
    let reason = error_of(&output).ok_or("aucune ligne error")?;
    assert!(reason.starts_with(SANDBOX_REFUSED), "{reason}");
    assert!(
        reason.contains("SVAROG_CHROMIUM_NO_SANDBOX=1"),
        "le recours est nommé : {reason}"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le lanceur dans un espace d'utilisateurs qui n'en permet plus aucun
/// autre, le vrai Chromium du poste cherché comme d'habitude ; `None` si
/// ce système ne se refait pas ici (`unshare` absent, ou refusé comme
/// sous `AppArmor`).
#[cfg(target_os = "linux")]
fn without_namespaces(line: &str, no_sandbox: bool) -> Result<Option<Output>, Box<dyn StdError>> {
    const REFUSE: &str = "import os, sys\n\
        try:\n    open('/proc/sys/user/max_user_namespaces', 'w').write('0')\n\
        except OSError:\n    sys.exit(86)\n\
        os.execv(sys.executable, [sys.executable, '-B', 'main.py'])";
    let (dir, _) = super::example()?;
    let mut command = Command::new("unshare");
    command
        .args(["--user", "--map-current-user", "--keep-caps"])
        .arg(python_path()?)
        .args(["-B", "-c", REFUSE])
        .current_dir(dir);
    if no_sandbox {
        command.env("SVAROG_CHROMIUM_NO_SANDBOX", "1");
    } else {
        command.env_remove("SVAROG_CHROMIUM_NO_SANDBOX");
    }
    let Ok(output) = ran(command, line) else {
        return Ok(None);
    };
    Ok((!said(&output).is_empty()).then_some(output))
}

/// LE CRITÈRE, sur un vrai Chromium : sans espaces de noms, le bac à
/// sable refusé se dit ; coupé à la demande, la page se rend, et le
/// réseau reste coupé par les seules options du navigateur.
#[cfg(target_os = "linux")]
#[test]
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
fn without_namespaces_the_sandbox_is_refused_and_the_network_still_cut() -> TestResult {
    let test = "without_namespaces_the_sandbox_is_refused_and_the_network_still_cut";
    if !super::rendering::chromium(test)? {
        return Ok(());
    }
    let root = scratch("three-sans-espaces")?;
    let Some(refused) = without_namespaces(&request(&json!({}), &root, 1, "30/1")?, false)? else {
        eprintln!("{test} : sautée, le système ne se refait pas ici (unshare)");
        return Ok(());
    };
    let reason = error_of(&refused).ok_or("aucune ligne error")?;
    assert!(reason.starts_with(SANDBOX_REFUSED), "{reason}");
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let page = reaching(&root, listener.local_addr()?.port())?;
    let images = root.join("images");
    fs::create_dir_all(&images)?;
    let values = json!({"page": page, "transparent": false});
    let asked = request(&values, &images, 1, "30/1")?;
    let ran = without_namespaces(&asked, true)?.ok_or("le système ne se refait plus")?;
    assert!(ran.status.success(), "{:?}", said(&ran));
    assert!(
        listener.accept().is_err(),
        "aucune connexion n'est arrivée au poste"
    );
    let painted = super::rendering::pixel(&images.join("00001.png"), 10, 10)?;
    assert_eq!(painted, [0, 128, 0, 255], "la page s'est peinte en vert");
    fs::remove_dir_all(root)?;
    Ok(())
}

/// La page de `rendering.rs` qui essaie de joindre `port`, et le fichier
/// de son dossier qu'elle lit ; son chemin.
#[cfg(target_os = "linux")]
fn reaching(root: &Path, port: u16) -> Result<std::path::PathBuf, Box<dyn StdError>> {
    let site = root.join("site");
    fs::create_dir_all(&site)?;
    fs::write(site.join("data.json"), r#"{"ok": true}"#)?;
    let page = site.join("page.html");
    fs::write(&page, super::rendering::reaching_page(port))?;
    Ok(page)
}
