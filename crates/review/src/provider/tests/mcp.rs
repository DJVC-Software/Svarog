//! Un serveur MCP quelconque, fournisseur : le bouchon du client au bout
//! d'un tube, lancé par le même `Start` que les extensions.

use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine as _;
use serde_json::{Value, json};
use tokio::io::{DuplexStream, ReadHalf, WriteHalf};
use tokio::runtime::Handle;

use super::{TestResult, runtime};
use crate::client::tests::stub::{self, Answers, Mode, Reply, Stub};
use crate::extension::{Pipe, Start};
use crate::provider::error::ProviderError;
use crate::provider::kind::{Capability, SoundAsk, TextAsk};
use crate::provider::mcp::{McpServer, Piped};
use crate::provider::port::Provider;

/// Un lancement : un tube neuf, servi par un bouchon neuf qui répond par
/// `script`.
#[derive(Clone)]
struct Memory {
    runtime: Handle,
    script: stub::Script,
    stubs: Arc<Mutex<Vec<Stub>>>,
}

impl Start for Memory {
    type Read = ReadHalf<DuplexStream>;
    type Write = WriteHalf<DuplexStream>;

    fn start(&mut self) -> std::io::Result<Pipe<Self::Read, Self::Write>> {
        let (near, far) = tokio::io::duplex(1 << 20);
        let stub = stub::serve(&self.runtime, far, Mode::Serve, Answers::Each(self.script));
        self.stubs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(stub);
        let (read, write) = tokio::io::split(near);
        Ok(Pipe {
            read,
            write,
            keep: Box::new(()),
        })
    }
}

impl Memory {
    /// Les requêtes du lancement `index`, méthode et paramètres.
    fn asked(&self, index: usize) -> Vec<(String, Value)> {
        let stubs = self.stubs.lock().unwrap_or_else(PoisonError::into_inner);
        stubs
            .get(index)
            .map(|stub| stub.record().requests.clone())
            .unwrap_or_default()
    }
}

/// Trois outils : une musique, un marqueur sans sortie générée, une
/// légende ; un appel rend un son en base64.
fn tools(method: &str, _params: &Value) -> Reply {
    match method {
        "tools/list" => Reply::Result(json!({ "tools": [
            { "name": "compose_music", "description": "Compose a music track",
              "inputSchema": { "type": "object", "properties": {
                  "prompt": { "type": "string" }, "duration_seconds": { "type": "number" } } } },
            { "name": "poser_marqueur", "description": "Pose un marqueur à la tête de lecture",
              "inputSchema": { "type": "object" } },
            { "name": "write_caption", "title": "Légende", "description": "Write a caption",
              "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } } } },
        ] })),
        "tools/call" => {
            let data = base64::engine::general_purpose::STANDARD.encode(b"RIFF-son");
            Reply::Result(json!({ "content": [
                { "type": "text", "text": "voilà" },
                { "type": "audio", "data": data, "mimeType": "audio/wav" },
            ] }))
        }
        _ => Reply::Error,
    }
}

fn server(runtime: &tokio::runtime::Runtime) -> (McpServer, Memory) {
    let memory = Memory {
        runtime: runtime.handle().clone(),
        script: tools,
        stubs: Arc::default(),
    };
    (McpServer::with(Box::new(Piped(memory.clone()))), memory)
}

/// LE CRITÈRE : Svarog lit les outils et retient ceux qui rendent du
/// texte, du son ou une image.
#[test]
fn a_try_keeps_only_the_tools_that_render_text_sound_or_an_image() -> TestResult {
    let runtime = runtime()?;
    let (server, _memory) = server(&runtime);
    let probe = runtime.block_on(server.probe())?;
    let kept: Vec<(&str, Capability)> = probe
        .tools
        .iter()
        .map(|tool| (tool.name.as_str(), tool.capability))
        .collect();
    assert_eq!(
        kept,
        [
            ("compose_music", Capability::Music),
            ("write_caption", Capability::Text)
        ]
    );
    assert_eq!(probe.said, "3 outils, dont 2 retenus");
    Ok(())
}

#[test]
fn a_sound_is_asked_of_the_kept_tool_and_its_audio_block_decoded() -> TestResult {
    let runtime = runtime()?;
    let (server, memory) = server(&runtime);
    let ask = SoundAsk {
        kind: Capability::Music,
        prompt: "lo-fi qui monte".into(),
        voice: None,
        millis: Some(30_000),
        reference: None,
    };
    let media = runtime.block_on(server.sound(&ask))?;
    assert_eq!(
        (media.bytes.as_slice(), media.mime.as_str()),
        (&b"RIFF-son"[..], "audio/wav")
    );
    let asked = memory.asked(0);
    let (_, call) = asked
        .iter()
        .find(|(method, _)| method == "tools/call")
        .ok_or("aucun appel")?;
    assert_eq!(call["name"], "compose_music");
    assert_eq!(call["arguments"]["prompt"], "lo-fi qui monte");
    assert_eq!(call["arguments"]["duration_seconds"], 30.0);
    Ok(())
}

#[test]
fn a_text_goes_in_the_field_the_schema_names() -> TestResult {
    let runtime = runtime()?;
    let (server, memory) = server(&runtime);
    let ask = TextAsk {
        prompt: "une légende".into(),
        ..TextAsk::default()
    };
    let text = runtime.block_on(server.text(&ask))?;
    assert_eq!(text, "voilà");
    let asked = memory.asked(0);
    let call = asked
        .iter()
        .find(|(method, _)| method == "tools/call")
        .ok_or("aucun appel")?;
    assert_eq!(call.1["name"], "write_caption");
    assert_eq!(call.1["arguments"]["text"], "une légende");
    Ok(())
}

#[test]
fn a_kind_no_tool_renders_is_refused_without_calling() -> TestResult {
    let runtime = runtime()?;
    let (server, memory) = server(&runtime);
    let ask = crate::provider::kind::ImageAsk {
        prompt: "une vignette".into(),
    };
    let said = runtime.block_on(server.image(&ask));
    assert!(
        matches!(said, Err(ProviderError::Incomplete(_))),
        "{said:?}"
    );
    assert!(
        memory
            .asked(0)
            .iter()
            .all(|(method, _)| method != "tools/call")
    );
    Ok(())
}

/// Un outil de bruitage qui prend un exemple par son chemin.
fn sampled(method: &str, params: &Value) -> Reply {
    match method {
        "tools/list" => Reply::Result(json!({ "tools": [
            { "name": "sound_effect", "description": "Generate a sound effect",
              "inputSchema": { "type": "object", "properties": {
                  "prompt": { "type": "string" }, "reference_audio": { "type": "string" } } } },
        ] })),
        _ => tools(method, params),
    }
}

fn sound_with(kind: Capability) -> SoundAsk {
    SoundAsk {
        kind,
        prompt: "comme celui-ci".into(),
        voice: None,
        millis: None,
        reference: Some("/bibliotheque/Bruitages/boom/boom-1.wav".into()),
    }
}

/// LE CRITÈRE (SV-472) : un exemple qu'aucun champ de l'outil ne prend
/// n'est pas perdu en silence ; rien n'est appelé.
#[test]
fn an_example_the_tool_cannot_take_is_refused_before_the_call() -> TestResult {
    let runtime = runtime()?;
    let (server, memory) = server(&runtime);
    let made = runtime.block_on(server.sound(&sound_with(Capability::Music)));
    assert_eq!(made, Err(ProviderError::NoExample));
    let called = memory
        .asked(0)
        .iter()
        .any(|(method, _)| method == "tools/call");
    assert!(!called, "appel parti sans son exemple");
    Ok(())
}

#[test]
fn an_example_goes_to_the_tool_by_its_path() -> TestResult {
    let runtime = runtime()?;
    let memory = Memory {
        runtime: runtime.handle().clone(),
        script: sampled,
        stubs: Arc::default(),
    };
    let server = McpServer::with(Box::new(Piped(memory.clone())));
    runtime.block_on(server.sound(&sound_with(Capability::Effect)))?;
    let asked = memory.asked(0);
    let (_, call) = asked
        .iter()
        .find(|(method, _)| method == "tools/call")
        .ok_or("aucun appel")?;
    assert_eq!(
        call["arguments"]["reference_audio"],
        "/bibliotheque/Bruitages/boom/boom-1.wav"
    );
    Ok(())
}
