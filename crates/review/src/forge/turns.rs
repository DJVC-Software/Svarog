//! Les gestes d'une carte du fil (SV-472). Encore et Plus court renvoient
//! la demande d'un tour, un clic valant un envoi ; Variante la remet dans
//! le champ, à changer avant de l'envoyer ; Ajouter la range dans la
//! bibliothèque.

use std::path::Path;

use super::{Draft, Forge, store};

/// La part de sa durée qu'un tour garde à « Plus court ».
const SHORTER: u32 = 2;

impl Forge {
    /// La demande du tour `id` renvoyée telle quelle : une autre prise.
    pub(crate) fn again(&mut self, id: u32) {
        if let Some(turn) = self.thread.turn(id) {
            let request = turn.request.clone();
            self.dispatch(request);
        }
    }

    /// La demande du tour `id` renvoyée deux fois plus courte, bornée à ce
    /// que le fournisseur prend ; rien sans durée demandée.
    pub(crate) fn shorter(&mut self, id: u32) {
        let Some(turn) = self.thread.turn(id) else {
            return;
        };
        let mut request = turn.request.clone();
        let Some(millis) = request.millis else {
            return;
        };
        let floor = self
            .providers
            .try_borrow()
            .ok()
            .and_then(|providers| providers.terms(&request.account, request.kind).millis)
            .map_or(0, |(least, _)| least);
        request.millis = Some((millis / SHORTER).max(floor));
        self.dispatch(request);
    }

    /// La demande du tour `id` remise dans le champ, à varier.
    pub(crate) fn vary(&mut self, id: u32) {
        let Some(turn) = self.thread.turn(id) else {
            return;
        };
        let request = &turn.request;
        self.draft = Draft {
            kind: request.kind,
            account: Some(request.account.clone()),
            prompt: request.prompt.clone(),
            seconds: request.millis.map(super::seconds),
            voice: request.voice.clone().unwrap_or_default(),
            reference: request.reference.clone(),
            writing: request.writing.clone(),
        };
    }

    /// Le résultat du tour `id` copié dans la bibliothèque `library`,
    /// rangé sous `name` ; la place retenue dans le fil.
    pub(crate) fn shelve(&mut self, id: u32, library: &Path, name: &str) {
        let (Some(file), Some(turn)) = (self.file(id), self.thread.turn(id)) else {
            return;
        };
        match store::shelve(&file, library, (id, name), &turn.request) {
            Ok(place) => {
                if let Some(turn) = self.thread.turn_mut(id) {
                    turn.shelved = Some(place);
                }
                self.kept();
            }
            Err(error) => self.told = Some(format!("non rangé : {error}")),
        }
    }
}
