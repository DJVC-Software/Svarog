//! Le critère mesuré de SV-451 : sur une voix synthétisée au texte connu
//! (`voice.rs`), l'écart médian entre le début que Svarog rend et le vrai
//! début de chaque mot est d'au plus 60 ms, et la durée de l'analyse
//! d'une minute de voix est écrite.
//!
//! Par le vrai binaire, comme un agent l'appellerait : un projet, une
//! piste « Voix », la voix posée dessus, puis `media_analyze { op:
//! "words" }` sur la piste, avec le texte puis sans. Il faut whisper.cpp
//! (feature `whisper`) et le modèle `base`, que le magasin télécharge une
//! fois sous le dossier de données que ce test donne au serveur :
//!
//! ```text
//! SVAROG_WORDS_DATA=<dossier de données, models/ggml-base.bin dedans ou à télécharger> \
//! cargo test -p svarog-mcp-server --features whisper --test words -- --ignored --nocapture
//! ```
//!
//! Ignoré par défaut : un modèle de 142 Mo et une minute de calcul n'ont
//! pas leur place dans chaque passe de la CI.

#![cfg(feature = "whisper")]
// La mesure est ce que le test rend : elle s'écrit sur stderr, que
// `--nocapture` montre.
#![allow(clippy::print_stderr)]

mod voice;

use std::error::Error as StdError;
use std::fs;
use std::io::{BufRead, BufReader, Lines, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::Instant;

use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn StdError>>;

/// L'écart médian que le ticket admet, en millisecondes.
const MEDIAN_MS: f64 = 60.0;

/// Le binaire, et ses réponses ligne à ligne.
struct Server {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    next: u64,
}

impl Server {
    fn spawn(dir: &Path, data: &Path) -> Result<Self, Box<dyn StdError>> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"))
            .args(["--root", &dir.to_string_lossy()])
            .env("SVAROG_CACHE_DIR", dir.join("cache"))
            .env("SVAROG_DATA_DIR", data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take().ok_or("stdout du serveur absent")?;
        let mut server = Self {
            child,
            lines: BufReader::new(stdout).lines(),
            next: 1,
        };
        server.request(
            "initialize",
            &json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "svarog-words", "version": "0" },
            }),
        )?;
        server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(server)
    }

    fn send(&mut self, message: &Value) -> TestResult {
        let stdin = self.child.stdin.as_mut().ok_or("stdin du serveur absent")?;
        writeln!(stdin, "{message}")?;
        Ok(stdin.flush()?)
    }

    /// La réponse à `method`, les notifications sautées.
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, Box<dyn StdError>> {
        let id = self.next;
        self.next += 1;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        loop {
            let line = self.lines.next().ok_or("le serveur s'est tu")??;
            let reply: Value = serde_json::from_str(&line)?;
            if reply["id"] == json!(id) {
                return Ok(reply["result"].clone());
            }
        }
    }

    /// Le contenu structuré de l'outil `name`, refus compris.
    fn call(&mut self, name: &str, arguments: &Value) -> Result<Value, Box<dyn StdError>> {
        let result = self.request(
            "tools/call",
            &json!({ "name": name, "arguments": arguments }),
        )?;
        if result["isError"] == json!(true) {
            return Err(format!("{name} refusé : {result}").into());
        }
        Ok(result["structuredContent"].clone())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        // Le serveur sort quand stdin se ferme ; s'il traîne, il est tué.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Le dossier de données du serveur : `SVAROG_WORDS_DATA`.
fn data_dir() -> Result<PathBuf, Box<dyn StdError>> {
    std::env::var_os("SVAROG_WORDS_DATA")
        .map(PathBuf::from)
        .ok_or_else(|| "SVAROG_WORDS_DATA manque : le dossier de données du modèle".into())
}

/// Un projet avec une piste « Voix » qui porte toute la voix à 0.
fn voiced(server: &mut Server, dir: &Path, voice: &Path) -> TestResult {
    server.call(
        "project_new",
        &json!({
            "path": dir.join("mots.svarog").to_string_lossy(),
            "name": "Mots",
            "frame_rate": "25/1",
            "resolution": { "width": 1280, "height": 720 },
            "tracks": [{ "kind": "audio", "name": "Voix" }],
        }),
    )?;
    server.call(
        "timeline_edit",
        &json!({
            "op": "overwrite", "track": "Voix", "at": "0",
            "source": { "path": voice.to_string_lossy() },
        }),
    )?;
    Ok(())
}

/// Les débuts rendus, en secondes.
fn starts(found: &Value) -> Result<Vec<f64>, Box<dyn StdError>> {
    found["starts"]
        .as_array()
        .ok_or("starts absent")?
        .iter()
        .map(|start| {
            let text = start.as_str().ok_or("début hors chaîne")?;
            let (num, den) = text.split_once('/').ok_or("début hors num/den")?;
            Ok(num.parse::<f64>()? / den.parse::<f64>()?)
        })
        .collect()
}

/// L'écart médian, le 90ᵉ centile et le plus grand, en millisecondes.
fn spread(found: &[f64], truth: &[f64]) -> (f64, f64, f64) {
    let mut gaps: Vec<f64> = found
        .iter()
        .zip(truth)
        .map(|(found, truth)| (found - truth).abs() * 1000.0)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let at = |share: usize| gaps[(gaps.len() * share / 100).min(gaps.len() - 1)];
    (at(50), at(90), at(100))
}

#[test]
#[ignore = "whisper.cpp, le modèle base et une minute de calcul"]
fn a_known_voice_gets_its_word_starts_within_sixty_milliseconds() -> TestResult {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sv451-mots");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    let (truth, seconds) = voice::write(&dir.join("voix.wav"))?;
    let mut server = Server::spawn(&dir, &data_dir()?)?;
    voiced(&mut server, &dir, &dir.join("voix.wav"))?;
    for text in [Some(voice::TEXT), None] {
        let mut params = json!({ "op": "words", "track": "Voix" });
        if let Some(text) = text {
            params["text"] = json!(text);
        }
        let begun = Instant::now();
        let found = server.call("media_analyze", &params)?;
        let elapsed = begun.elapsed();
        let found = starts(&found)?;
        assert_eq!(found.len(), truth.len(), "un début par mot attendu");
        let (median, p90, most) = spread(&found, &truth);
        let mode = if text.is_some() {
            "alignement"
        } else {
            "transcription"
        };
        eprintln!(
            "{mode} : {seconds:.1} s de voix en {:.1} s ; écart médian {median:.0} ms, \
             90 % sous {p90:.0} ms, au plus {most:.0} ms",
            elapsed.as_secs_f64()
        );
        assert!(median <= MEDIAN_MS, "{mode} : écart médian {median:.0} ms");
    }
    Ok(())
}
