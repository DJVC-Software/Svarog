//! L'ordre où une extension déclare les paramètres de ses outils (SV-549).
//!
//! **Seul le texte le porte.** `rmcp` lit le schéma d'un outil dans un
//! `serde_json::Map`, rangé par nom tant que la feature `preserve_order`
//! n'est pas active ; et l'activer changerait l'ordre de chaque carte de
//! l'arbre, trois contrats publiés compris (ticket SV-549). Cette lecture
//! se pose donc sur la sortie de l'extension, sous la borne de 1 Mio
//! (`bounded.rs`), garde ses lignes pendant la poignée de main, et y
//! relève les noms de `inputSchema.properties` dans l'ordre du texte.
//!
//! **Rien n'est gardé après.** Une fois les outils lus, [`take`] rend ce
//! qu'elle a relevé et la fait passer les octets sans les copier : les
//! réponses des appels, jusqu'à 1 Mio, ne sont pas lues deux fois.

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};

use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use tokio::io::{AsyncRead, ReadBuf};

/// Les noms des paramètres de chaque outil, par nom d'outil, dans l'ordre
/// de leur déclaration.
pub(crate) type Orders = HashMap<String, Vec<String>>;

/// Ce que la lecture a relevé ; `None` une fois rendu, et elle ne relève
/// plus rien.
pub(crate) type Heard = Arc<Mutex<Option<Orders>>>;

/// Une lecture qui relève l'ordre des paramètres tant que `heard` écoute.
pub(crate) struct Listening<R> {
    inner: R,
    line: Vec<u8>,
    heard: Heard,
}

impl<R> Listening<R> {
    /// `inner`, écouté ; ce qu'elle relève va dans `heard`.
    pub(crate) const fn new(inner: R, heard: Heard) -> Self {
        Self {
            inner,
            line: Vec::new(),
            heard,
        }
    }
}

/// Un `heard` neuf, qui écoute.
pub(crate) fn heard() -> Heard {
    Arc::new(Mutex::new(Some(Orders::new())))
}

/// Ce que `heard` a relevé ; il n'écoute plus.
pub(crate) fn take(heard: &Heard) -> Orders {
    heard
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_default()
}

impl<R: AsyncRead + Unpin> AsyncRead for Listening<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let before = buf.filled().len();
        let polled = Pin::new(&mut this.inner).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = &polled {
            let mut heard = this.heard.lock().unwrap_or_else(PoisonError::into_inner);
            match heard.as_mut() {
                Some(orders) => {
                    let fresh = buf.filled().get(before..).unwrap_or_default();
                    listen(&mut this.line, fresh, orders);
                }
                None => this.line = Vec::new(),
            }
        }
        polled
    }
}

/// Ajoute `fresh` à `line`, et relève dans `orders` l'ordre que chaque
/// ligne finie déclare.
fn listen(line: &mut Vec<u8>, fresh: &[u8], orders: &mut Orders) {
    for &byte in fresh {
        if byte == b'\n' {
            orders.extend(declared(line));
            line.clear();
        } else {
            line.push(byte);
        }
    }
}

/// Les outils que la ligne `line` liste, chacun avec ses paramètres dans
/// l'ordre du texte ; rien si elle n'est pas une réponse à `tools/list`.
fn declared(line: &[u8]) -> Vec<(String, Vec<String>)> {
    serde_json::from_slice::<Message>(line)
        .map(|message| {
            message
                .result
                .tools
                .into_iter()
                .map(|tool| (tool.name, tool.input_schema.properties.0))
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Deserialize)]
struct Message {
    result: Listed,
}

#[derive(Deserialize)]
struct Listed {
    tools: Vec<Listing>,
}

#[derive(Deserialize)]
struct Listing {
    name: String,
    #[serde(rename = "inputSchema")]
    input_schema: Schema,
}

#[derive(Deserialize)]
struct Schema {
    #[serde(default)]
    properties: Keys,
}

/// Les clés d'un objet JSON dans l'ordre du texte, ses valeurs sautées.
#[derive(Default)]
struct Keys(Vec<String>);

impl<'de> Deserialize<'de> for Keys {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(KeysVisitor)
    }
}

struct KeysVisitor;

impl<'de> Visitor<'de> for KeysVisitor {
    type Value = Keys;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("un objet")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Keys, A::Error> {
        let mut keys = Vec::new();
        while let Some((key, IgnoredAny)) = map.next_entry::<String, IgnoredAny>()? {
            keys.push(key);
        }
        Ok(Keys(keys))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'ordre du texte, pas celui des noms ; une autre réponse, ou une
    /// ligne illisible, ne déclare rien.
    #[test]
    fn the_listed_parameters_are_read_in_the_order_of_the_text() {
        let line = br#"{"jsonrpc":"2.0","id":1,"result":{"tools":[
            {"name":"track","inputSchema":{"properties":{"use":{},"box":{"type":"string"}}}},
            {"name":"bare","inputSchema":{"type":"object"}}]}}"#;
        let expected = vec![
            ("track".to_owned(), vec!["use".to_owned(), "box".to_owned()]),
            ("bare".to_owned(), Vec::new()),
        ];
        assert_eq!(declared(line), expected);
        assert!(declared(br#"{"jsonrpc":"2.0","id":2,"result":{}}"#).is_empty());
        assert!(declared(b"{pas du json").is_empty());
    }
}
