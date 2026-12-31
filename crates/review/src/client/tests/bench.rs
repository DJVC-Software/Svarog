//! Le client attaché au bouchon, mené comme la fenêtre le mènera : d'un
//! fil synchrone qui dépose ses appels et relit ses réponses quand on le
//! réveille.
//!
//! Les réponses de [`like_main`] reprennent ce que `svarog-mcp` rend sur
//! `main` : les clés de `project_open`, l'objet vide de `project_close`, et
//! pour `timeline_inspect`, `media_list` et la ressource du projet les
//! réponses relevées sur le projet de la vidéo de test
//! (`domain/scene/tests/*.json`).

use std::env;
use std::error::Error as StdError;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::stub::{self, Answers, Mode, Reply, Script, Seeing, Stub};
use crate::client::{Link, Tenure, Terms, Wake, attach};
use crate::domain::{Call, Delivery, Listing, ProjectPath, Scene};

pub type TestResult = Result<(), Box<dyn StdError>>;

/// `timeline_inspect { limit: 100 }` sur le projet de test : une page.
pub const TEST_100: &str = include_str!("../../domain/scene/tests/test-100.json");
/// Les trois pages de `timeline_inspect { limit: 2 }` sur le même projet.
pub const TEST_2: &str = include_str!("../../domain/scene/tests/test-2.json");
/// `media_list` sur le même projet.
pub const TEST_MEDIA: &str = include_str!("../../domain/scene/tests/test-media.json");
/// La ressource du même projet, `svarog://project/current` : ce que le
/// serveur partagé rend à la lecture d'un tenant.
pub const TEST_CURRENT: &str = include_str!("../../domain/scene/tests/test-current.json");

/// Au-delà, la réponse ne viendra pas : l'épreuve tombe au lieu de pendre.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// Le délai de l'attache au banc : au-delà, un appel sans réponse tient le
/// bouchon pour perdu. Cent cinquante fois ce que le bouchon retient une
/// réponse, et moins que [`PATIENCE`], pour que l'épreuve voie la perte
/// avant de tomber sur son propre délai.
pub const ANSWER: Duration = Duration::from_secs(3);

/// Le réveil de la fenêtre, remplacé par une sonnette que l'épreuve
/// attend.
pub struct Bell(pub Sender<()>);

impl Wake for Bell {
    fn wake(&self) {
        // L'épreuve qui n'attend plus a lâché la sonnette.
        let _ = self.0.send(());
    }
}

/// Le client attaché au bouchon, et ce que l'épreuve en observe.
pub struct Bench {
    pub link: Link,
    pub rings: Receiver<()>,
    pub stub: Stub,
    // Dernier : le runtime s'arrête après que le client est lâché.
    pub runtime: Runtime,
}

impl Bench {
    pub fn new(mode: Mode, script: Script) -> Result<Self, Box<dyn StdError>> {
        Self::serving(mode, Answers::Each(script))
    }

    /// Un client à son propre serveur, qui ouvre et referme [`path`] à
    /// chaque échange.
    pub fn serving(mode: Mode, answers: Answers) -> Result<Self, Box<dyn StdError>> {
        Self::holding(mode, answers, Tenure::Own(path()?))
    }

    /// Un client qui a passé `initialize` contre le serveur partagé que le
    /// bouchon joue, et à qui l'on a donné `project`, ou aucun projet.
    pub fn shared(
        answers: Answers,
        project: Option<ProjectPath>,
    ) -> Result<Self, Box<dyn StdError>> {
        let mut bench = Self::holding(Mode::Serve, answers, Tenure::Shared(project))?;
        assert_eq!(bench.next()?, Delivery::Ready);
        Ok(bench)
    }

    /// Un client au serveur partagé que le bouchon joue, sans projet donné,
    /// dont la première réponse attend encore d'être lue.
    pub fn sharing(answers: Answers) -> Result<Self, Box<dyn StdError>> {
        Self::holding(Mode::Serve, answers, Tenure::Shared(None))
    }

    fn holding(mode: Mode, answers: Answers, tenure: Tenure) -> Result<Self, Box<dyn StdError>> {
        // Un fil, comme le runtime que la fenêtre aura.
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let (near, far) = tokio::io::duplex(64 * 1024);
        let stub = stub::serve(runtime.handle(), far, mode, answers);
        let (bell, rings) = mpsc::channel();
        let terms = Terms {
            tenure,
            patience: ANSWER,
        };
        let link = attach(runtime.handle(), tokio::io::split(near), Bell(bell), terms);
        Ok(Self {
            link,
            rings,
            stub,
            runtime,
        })
    }

    /// Un client qui a passé `initialize` contre un bouchon qui sert.
    pub fn ready(script: Script) -> Result<Self, Box<dyn StdError>> {
        Self::owning(path()?, script)
    }

    /// Le même, qui ouvre et referme `project` à chaque échange.
    pub fn owning(project: ProjectPath, script: Script) -> Result<Self, Box<dyn StdError>> {
        let answers = Answers::Each(script);
        let mut bench = Self::holding(Mode::Serve, answers, Tenure::Own(project))?;
        assert_eq!(bench.next()?, Delivery::Ready);
        Ok(bench)
    }

    /// Un client qui a passé `initialize` et garde [`path`] ouvert tant
    /// qu'il est là.
    pub fn held(answers: Answers) -> Result<Self, Box<dyn StdError>> {
        let mut bench = Self::holding(Mode::Serve, answers, Tenure::Held(path()?))?;
        assert_eq!(bench.next()?, Delivery::Ready);
        Ok(bench)
    }

    /// Un client qui a passé `initialize` contre un bouchon qui répond à
    /// chaque requête sachant celles qu'il a déjà reçues.
    pub fn seeing(script: Seeing) -> Result<Self, Box<dyn StdError>> {
        let mut bench = Self::serving(Mode::Serve, Answers::Seeing(script))?;
        assert_eq!(bench.next()?, Delivery::Ready);
        Ok(bench)
    }

    /// La réponse suivante, comme la fenêtre la lit : relue à chaque
    /// réveil.
    pub fn next(&mut self) -> Result<Delivery, Box<dyn StdError>> {
        loop {
            if let Some(delivery) = self.link.try_recv() {
                return Ok(delivery);
            }
            self.rings.recv_timeout(PATIENCE)?;
        }
    }

    pub fn ask(&mut self, call: Call) -> Result<Delivery, Box<dyn StdError>> {
        self.link.send(call);
        self.next()
    }

    /// Le nom de l'outil de chaque requête vue, ou sa méthode.
    pub fn asked(&self) -> Vec<String> {
        let record = self.stub.record();
        let named = |(method, params): &(String, Value)| {
            params["name"].as_str().unwrap_or(method).to_owned()
        };
        record.requests.iter().map(named).collect()
    }

    /// Les arguments de chaque appel de `tool`, dans l'ordre où ils sont
    /// partis.
    pub fn arguments(&self, tool: &str) -> Vec<Value> {
        let record = self.stub.record();
        record
            .requests
            .iter()
            .filter(|(_, params)| params["name"] == tool)
            .map(|(_, params)| params["arguments"].clone())
            .collect()
    }
}

/// Le projet de l'attache, qu'aucune épreuve n'écrit : la création, qui
/// regarde son fichier, le trouve absent (`client/create.rs`).
pub fn path() -> Result<ProjectPath, Box<dyn StdError>> {
    Ok(ProjectPath::new(env::temp_dir().join("test.svarog"))?)
}

/// Le résultat d'un outil : le contenu structuré, et son texte pour un
/// client qui ne lit que le texte, comme `svarog-mcp` l'écrit.
pub fn outcome(structured: &Value, is_error: bool) -> Reply {
    Reply::Result(json!({
        "content": [{ "type": "text", "text": structured.to_string() }],
        "structuredContent": structured,
        "isError": is_error,
    }))
}

/// Ce que `svarog-mcp` rend sur `main` au projet de la vidéo de test : sa
/// timeline tient sur une page, son catalogue aussi.
pub fn like_main(method: &str, params: &Value) -> Reply {
    match (method, params["name"].as_str()) {
        ("tools/list", _) => Reply::Result(json!({ "tools": [
            { "name": "project_open", "inputSchema": { "type": "object" } },
            { "name": "timeline_inspect", "inputSchema": { "type": "object" } },
        ] })),
        ("tools/call", Some("project_open")) => outcome(
            &json!({
                "autosave_available": false,
                "missing": [],
                "missing_total": 0,
                "violations": [],
                "violations_total": 0,
            }),
            false,
        ),
        ("tools/call", Some("project_close")) => outcome(&json!({}), false),
        ("tools/call", Some("timeline_inspect")) => recorded(TEST_100),
        ("tools/call", Some("media_list")) => recorded(TEST_MEDIA),
        ("resources/read", _) => resource(TEST_CURRENT),
        ("resources/subscribe", _) => Reply::Result(json!({})),
        _ => Reply::Error,
    }
}

/// La lecture de `svarog://project/current` qui rend `text`, comme
/// `svarog-mcp` la rend : un seul contenu, en texte JSON.
pub fn resource(text: &str) -> Reply {
    Reply::Result(json!({ "contents": [{
        "uri": "svarog://project/current",
        "mimeType": "application/json",
        "text": text,
    }] }))
}

/// La ressource du projet de test retouchée par `edit`, ou une erreur de
/// protocole si elle ne se fait pas.
pub fn current(edit: impl FnOnce(&mut Value)) -> Reply {
    let Ok(mut state) = serde_json::from_str::<Value>(TEST_CURRENT) else {
        return Reply::Error;
    };
    edit(&mut state);
    resource(&state.to_string())
}

/// Une réponse relevée sur le fil, rendue telle quelle.
pub fn recorded(reply: &str) -> Reply {
    match serde_json::from_str::<Value>(reply) {
        Ok(content) => outcome(&content, false),
        // Un relevé qui ne se lit pas ne se sert pas : le client lit
        // l'erreur de protocole, et l'épreuve tombe sur ce qu'il en fait.
        Err(_) => Reply::Error,
    }
}

/// Les deux outils de [`like_main`], tels que le modèle les reçoit : aucun
/// préréglage, `render_start` n'y étant pas.
pub fn two_tools() -> Delivery {
    Delivery::Listed(Listing {
        tools: vec!["project_open".to_owned(), "timeline_inspect".to_owned()],
        presets: Vec::new(),
    })
}

/// `page`, au rang d'historique que la ressource du projet de test porte.
///
/// Sur le serveur partagé, l'agent a écrit le projet et son historique en
/// garde la trace, que la ressource publie ; en attache enfant, le projet
/// rouvert naît sans historique, et sa page n'en porte aucun. Une scène
/// assemblée de la page ne se compare donc à celle de la ressource qu'à ce
/// rang : la page dit la timeline, la ressource dit le rang, ni l'une ni
/// l'autre ne passe par le décodeur de la ressource.
pub fn at_current_rank(mut page: Value) -> Result<Value, Box<dyn StdError>> {
    let current: Value = serde_json::from_str(TEST_CURRENT)?;
    for field in [
        "history_position",
        "redo_position",
        "next_undo",
        "next_redo",
    ] {
        page[field] = current[field].clone();
    }
    Ok(page)
}

/// La lecture du projet de test sur le serveur partagé : la page au rang
/// de la ressource ([`at_current_rank`]), et le catalogue.
pub fn shared_read() -> Result<Delivery, Box<dyn StdError>> {
    let page = at_current_rank(serde_json::from_str(TEST_100)?)?;
    let media = serde_json::from_str(TEST_MEDIA)?;
    Ok(Delivery::Read {
        name: None,
        scene: Scene::assemble(vec![serde_json::from_value(page)?], vec![media])?,
    })
}

/// La lecture du projet de test, telle que le modèle doit la recevoir :
/// assemblée de la réponse d'une page et du catalogue, indépendamment du
/// client.
pub fn test_read() -> Result<Delivery, Box<dyn StdError>> {
    let page = serde_json::from_str(TEST_100)?;
    let media = serde_json::from_str(TEST_MEDIA)?;
    Ok(Delivery::Read {
        name: None,
        scene: Scene::assemble(vec![page], vec![media])?,
    })
}
