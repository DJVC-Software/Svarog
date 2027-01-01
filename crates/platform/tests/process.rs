//! Lancement de vrais processus : délai, capture, programme absent.

use std::error::Error as StdError;
use std::time::{Duration, Instant};

use svarog_platform::process::{Command, Error, Tree};

type TestResult = Result<(), Box<dyn StdError>>;

fn sleeper(seconds: u32, timeout: Duration) -> Command {
    // `ping` existe sur Windows sans shell ; `sleep` sur les Unix de la CI.
    if cfg!(windows) {
        Command::new(
            "ping",
            ["-n", &(seconds + 1).to_string(), "127.0.0.1"],
            timeout,
        )
    } else {
        Command::new("sleep", [seconds.to_string()], timeout)
    }
}

// `tasklist` sort toujours à zéro et ne cite le pid que s'il tourne ;
// `ps -p` sort en erreur dès que le pid n'existe plus.
async fn is_running(pid: u32) -> Result<bool, Error> {
    let pid = pid.to_string();
    let probe = if cfg!(windows) {
        Command::new(
            "tasklist",
            ["/FI", &format!("PID eq {pid}")],
            Duration::from_secs(30),
        )
    } else {
        Command::new("ps", ["-p", &pid], Duration::from_secs(30))
    };
    let listing = probe.run().await?;
    if cfg!(windows) {
        Ok(String::from_utf8_lossy(&listing.stdout).contains(&pid))
    } else {
        Ok(listing.status.success())
    }
}

#[tokio::test]
async fn a_process_past_its_deadline_is_killed_and_the_error_names_the_command() -> TestResult {
    let command = sleeper(10, Duration::from_millis(200));
    let started = Instant::now();
    let result = command.run().await;
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "le délai n'a pas été appliqué"
    );
    let pid = match &result {
        Err(Error::Timeout { pid, .. }) => *pid,
        other => return Err(format!("attendu Timeout, obtenu {other:?}").into()),
    };
    assert!(!is_running(pid).await?, "le processus {pid} tourne encore");
    let message = result
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    let expected = if cfg!(windows) {
        "ping -n 11 127.0.0.1"
    } else {
        "sleep 10"
    };
    assert!(message.contains(expected), "{message}");
    assert!(message.contains("200ms"), "{message}");
    Ok(())
}

#[tokio::test]
async fn a_started_process_keeps_its_streams_and_stops_when_the_caller_kills_it() -> TestResult {
    // Délai d'une milliseconde : `start` ne l'applique pas, c'est l'appelant
    // qui décide quand le processus s'arrête.
    let mut child = sleeper(10, Duration::from_millis(1)).start()?;
    let pid = child.id().ok_or("enfant sans identifiant")?;
    // Gardés : un flux lâché fermerait le tuyau sous l'enfant.
    let stdout = child.take_stdout();
    let stderr = child.take_stderr();
    assert!(stdout.is_some(), "stdout n'est pas ouvert");
    assert!(stderr.is_some(), "stderr n'est pas ouvert");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(is_running(pid).await?, "le processus {pid} ne tourne plus");
    child.kill().await?;
    assert!(!is_running(pid).await?, "le processus {pid} tourne encore");
    Ok(())
}

/// Un lanceur qui démarre `sleep` (ou `ping`) et l'attend, comme le
/// `ffmpeg.exe` de Chocolatey démarre le vrai ffmpeg. Un shell, en test
/// seulement : c'est le lanceur le plus simple qui existe sur chaque
/// système de la CI, et `; :` l'empêche de céder sa place à `sleep`.
fn launcher() -> Command {
    let timeout = Duration::from_millis(1);
    if cfg!(windows) {
        Command::new("cmd", ["/C", "ping", "-n", "31", "127.0.0.1"], timeout)
    } else {
        Command::new("sh", ["-c", "sleep 30; :"], timeout)
    }
}

/// Arrêter un processus suivi arrête aussi ce qu'il a lancé (SV-517).
///
/// L'oracle se passe des identifiants des descendants : le petit-enfant
/// hérite de la sortie standard, et elle n'atteint sa fin que lorsque plus
/// personne ne la tient ouverte. Tuer le lanceur seul la laisse ouverte
/// trente secondes.
#[tokio::test]
async fn killing_a_started_process_stops_what_it_launched() -> TestResult {
    use tokio::io::AsyncReadExt;
    let mut child = launcher().start()?;
    let mut stdout = child.take_stdout().ok_or("stdout n'est pas ouvert")?;
    // Le temps que le lanceur ait démarré son enfant.
    tokio::time::sleep(Duration::from_millis(500)).await;
    child.kill().await?;
    let mut rest = Vec::new();
    let ended = tokio::time::timeout(Duration::from_secs(10), stdout.read_to_end(&mut rest)).await;
    assert!(
        ended.is_ok(),
        "un descendant tient encore la sortie ouverte"
    );
    Ok(())
}

/// Le même arrêt pour un arbre lancé hors de tokio (SV-524), celui du
/// décodeur et du haut-parleur de la lecture : le lanceur et ce qu'il a
/// lancé tombent ensemble, et l'arrêt ne rend la main qu'une fois la
/// sortie qu'ils partageaient finie, soit bien avant les trente secondes
/// du petit-enfant.
#[test]
fn killing_a_tree_stops_what_it_launched() -> TestResult {
    let (program, args) = if cfg!(windows) {
        ("cmd", vec!["/C", "ping", "-n", "31", "127.0.0.1"])
    } else {
        ("sh", vec!["-c", "sleep 30; :"])
    };
    let mut command = std::process::Command::new(program);
    command.args(args).stdout(std::process::Stdio::piped());
    let mut tree = Tree::spawn(command)?;
    assert!(tree.stdout().is_some(), "stdout n'est pas ouvert");
    // Le temps que le lanceur ait démarré son enfant.
    std::thread::sleep(Duration::from_millis(500));
    let (ended, stopped) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Le canal fermé, l'épreuve a déjà conclu : rien à dire de plus.
        let _ = ended.send(tree.kill().is_ok());
    });
    assert_eq!(
        stopped.recv_timeout(Duration::from_secs(10)),
        Ok(true),
        "un descendant tient encore la sortie ouverte"
    );
    Ok(())
}

#[tokio::test]
async fn stdout_and_status_are_captured() -> Result<(), Error> {
    let output = Command::new(env!("CARGO"), ["--version"], Duration::from_secs(30))
        .run()
        .await?;
    assert!(output.status.success(), "{}", output.status);
    assert!(
        output.stdout.starts_with(b"cargo "),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    Ok(())
}

/// `sort` ne trie qu'une fois son entrée finie, et il porte ce nom sous
/// Windows comme sous les Unix de la CI : une entrée qui n'arrive pas ne
/// lui laisse rien à trier, une entrée jamais fermée le fait attendre
/// jusqu'au délai.
#[tokio::test]
async fn the_input_reaches_the_child_whole_and_its_end_closes_the_stream() -> TestResult {
    // 120 000 octets : plus qu'un tuyau n'en tient, si bien que l'écriture
    // n'aboutit que si l'enfant lit pendant qu'on lui écrit.
    let lines: Vec<String> = (0..20_000).rev().map(|n| format!("{n:05}")).collect();
    let input = lines.join("\n") + "\n";
    let command = Command::new("sort", [] as [&str; 0], Duration::from_secs(30));
    let output = command.run_with_input(input.as_bytes()).await?;
    assert!(output.status.success(), "{}", output.status);
    let sorted: Vec<&str> = std::str::from_utf8(&output.stdout)?.lines().collect();
    let mut expected: Vec<&str> = lines.iter().map(String::as_str).collect();
    expected.sort_unstable();
    assert_eq!(sorted.len(), expected.len(), "lignes rendues");
    assert!(sorted == expected, "l'entrée triée n'est pas celle écrite");
    Ok(())
}

#[tokio::test]
async fn an_unknown_program_fails_at_spawn_with_the_command() {
    let command = Command::new(
        "svarog-no-such-program-4f2c",
        ["--x"],
        Duration::from_secs(1),
    );
    let result = command.run().await;
    assert!(matches!(result, Err(Error::Spawn { .. })));
    let message = result
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        message.contains("svarog-no-such-program-4f2c --x"),
        "{message}"
    );
}
