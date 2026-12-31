//! Une extension en mémoire : le serveur bouchon du client
//! (`client/tests/stub.rs`) au bout d'un tube ; un lancement est un tube
//! neuf et un bouchon neuf, comme un processus neuf.

use std::error::Error as StdError;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};
use tokio::io::{DuplexStream, ReadHalf, WriteHalf};
use tokio::runtime::{Builder, Runtime};

use crate::client::Wake;
use crate::client::tests::stub::{self, Answers, Mode, Stub};
use crate::extension::runner::Bounds;
use crate::extension::start::{Pipe, Start};
use crate::extension::{Bench, Here, Manifest, Request, Session, Standing};

/// Ce qu'une épreuve attend au plus qu'une extension change d'état.
pub(crate) const PATIENCE: Duration = Duration::from_secs(5);

/// Personne à réveiller : l'épreuve lit le tableau en boucle.
struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

/// Ce que les lancements ont laissé : leur nombre, et chaque bouchon.
#[derive(Clone, Default)]
pub(crate) struct Launches {
    pub(crate) count: Arc<AtomicUsize>,
    pub(crate) stubs: Arc<Mutex<Vec<Stub>>>,
}

impl Launches {
    /// Les requêtes que le bouchon du lancement `index` a reçues.
    pub(crate) fn asked(&self, index: usize) -> Vec<(String, Value)> {
        let stubs = self.stubs.lock().unwrap_or_else(PoisonError::into_inner);
        stubs
            .get(index)
            .map(|stub| stub.record().requests.clone())
            .unwrap_or_default()
    }
}

/// Un lancement : un tube neuf, servi par un bouchon neuf.
pub(crate) struct Memory {
    pub(crate) runtime: tokio::runtime::Handle,
    pub(crate) answers: Answers,
    pub(crate) launches: Launches,
}

impl Start for Memory {
    type Read = ReadHalf<DuplexStream>;
    type Write = WriteHalf<DuplexStream>;

    fn start(&mut self) -> io::Result<Pipe<Self::Read, Self::Write>> {
        let (near, far) = tokio::io::duplex(1 << 20);
        let stub = stub::serve(&self.runtime, far, Mode::Serve, self.answers);
        self.launches.count.fetch_add(1, Ordering::AcqRel);
        let mut stubs = self
            .launches
            .stubs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        stubs.push(stub);
        let (read, write) = tokio::io::split(near);
        Ok(Pipe {
            read,
            write,
            keep: Box::new(()),
        })
    }
}

/// Une extension sur le bouchon, son runtime, et ce que ses lancements
/// ont laissé.
pub(crate) struct Mounted {
    pub(crate) bench: Bench,
    pub(crate) launches: Launches,
    // Dernier : le runtime s'arrête après que le banc est lâché.
    pub(crate) runtime: Runtime,
}

impl Mounted {
    /// L'extension qui répond par `script`, aux bornes `bounds`.
    pub(crate) fn new(script: stub::Script, bounds: Bounds) -> Result<Self, Box<dyn StdError>> {
        Self::with(Answers::Each(script), bounds, (MANIFEST, "marqueur"))
    }

    /// L'extension du manifeste `text`, dans le dossier `folder`, qui
    /// répond par `answers`.
    pub(crate) fn with(
        answers: Answers,
        bounds: Bounds,
        (text, folder): (&str, &str),
    ) -> Result<Self, Box<dyn StdError>> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let launches = Launches::default();
        let start = Memory {
            runtime: runtime.handle().clone(),
            answers,
            launches: launches.clone(),
        };
        let manifest = Manifest::parse(text, folder)?;
        let wake: Arc<dyn Wake> = Arc::new(Asleep);
        let bench = Bench::mount(
            runtime.handle(),
            vec![(manifest, start)],
            (session(), wake),
            bounds,
        );
        Ok(Self {
            bench,
            launches,
            runtime,
        })
    }

    /// L'extension relancée, qui répond désormais par `script` : un code
    /// modifié, que Recharger reprend (SV-498).
    pub(crate) fn remount(&mut self, script: stub::Script) -> Result<(), Box<dyn StdError>> {
        let start = Memory {
            runtime: self.runtime.handle().clone(),
            answers: Answers::Each(script),
            launches: self.launches.clone(),
        };
        let manifest = Manifest::parse(MANIFEST, "marqueur")?;
        self.bench.remount(vec![(manifest, start)]);
        Ok(())
    }

    /// Le tableau de l'extension, une fois que `ready` le dit.
    pub(crate) fn until(
        &self,
        ready: impl Fn(&Standing) -> bool,
    ) -> Result<Standing, Box<dyn StdError>> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let standing = self.bench.reports().remove(0).1;
            if ready(&standing) {
                return Ok(standing);
            }
            if Instant::now() > deadline {
                return Err(format!("attendu en vain ; tableau : {standing:?}").into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Appelle `tool` sans argument, à la tête de lecture 5/2.
    pub(crate) fn call(&self, tool: &str) {
        let here = Here {
            playhead: "5/2".into(),
            selection: vec!["clip-7".into()],
        };
        let request = Request {
            tool: tool.into(),
            arguments: Map::new(),
        };
        self.bench.call(0, request, &here);
    }
}

pub(crate) const MANIFEST: &str =
    "name = \"marqueur\"\ntitle = \"Marqueur\"\nversion = \"1\"\ncommand = [\"marqueur\"]\n";

fn session() -> Session {
    Session {
        server: "http://127.0.0.1:7777/mcp".into(),
        token: Some(svarog_platform::secret::SecretString::new("jeton-7")),
        project: "/films/essai.svarog".into(),
    }
}
