//! L'envoi d'une demande du fil et son retour (SV-472, SV-473) : un son
//! écrit à côté du fil, un texte gardé dans le fil, un style relu et jugé
//! avant d'y entrer.

use super::brief::{Brief, brief};
use super::thread::{Outcome, Request};
use super::{Forge, slug, store, style, to_millis};
use crate::provider::{Ask, Capability, Made, SoundAsk};

impl Forge {
    /// `request` ouverte dans le fil et partie chez son fournisseur.
    pub(super) fn dispatch(&mut self, request: Request) {
        let ask = if request.kind == Capability::Text {
            Ask::Text(self.brief(&request).ask)
        } else {
            Ask::Sound(SoundAsk {
                kind: request.kind,
                prompt: request.prompt.clone(),
                voice: request.voice.clone(),
                millis: request.millis,
                reference: request.reference.clone(),
            })
        };
        let account = request.account.clone();
        let id = self.thread.open(request);
        let sent = self
            .providers
            .try_borrow_mut()
            .map(|mut providers| providers.send(&account, ask));
        let Ok(ticket) = sent else {
            return self.failed(id, "fournisseurs occupés : réessayer".into());
        };
        self.tickets.push((id, ticket));
        self.kept();
    }

    /// Ce qui part pour la demande de texte `request` : les exemples de sa
    /// chaîne et son accroche, lus maintenant.
    pub(crate) fn brief(&self, request: &Request) -> Brief {
        let writing = &request.writing;
        let examples = match (&self.writer.pen, &writing.channel) {
            (Some(pen), Some(channel)) => pen.examples(channel),
            _ => Vec::new(),
        };
        let hook = writing
            .hook
            .as_ref()
            .and_then(|id| self.writer.catalog.hooks.iter().find(|hook| hook.id == *id));
        brief(request, &examples, hook)
    }

    /// La demande que le brouillon décrit, ou ce qui lui manque.
    pub(crate) fn request(&self) -> Result<Request, String> {
        let draft = &self.draft;
        let prompt = draft.prompt.trim();
        let text = draft.kind == Capability::Text;
        if prompt.is_empty() {
            return Err(if text {
                "décrire ce qu'il faut écrire".into()
            } else {
                "décrire le son, ou écrire la phrase à dire".into()
            });
        }
        let (offer, terms) = self.offer()?;
        let voice = Some(draft.voice.trim().to_owned()).filter(|voice| !voice.is_empty());
        if voice.is_none() && terms.voice.is_some_and(|term| term.required) {
            return Err(format!("{} demande une voix", offer.name));
        }
        if draft.reference.is_some() && !terms.reference {
            return Err(format!("{} ne prend pas de son d'exemple", offer.name));
        }
        Ok(Request {
            kind: draft.kind,
            account: offer.account.clone(),
            provider: offer.name.clone(),
            prompt: prompt.to_owned(),
            millis: terms.millis.and(draft.seconds).map(to_millis),
            voice: terms.voice.and(voice),
            reference: draft.reference.clone(),
            writing: if text {
                draft.writing.clone()
            } else {
                super::Writing::default()
            },
        })
    }

    /// Le fournisseur choisi pour la sorte du brouillon, ou le premier qui
    /// la fait, et ce qu'il accepte.
    fn offer(&self) -> Result<(crate::provider::Offer, crate::provider::Terms), String> {
        let draft = &self.draft;
        let providers = self
            .providers
            .try_borrow()
            .map_err(|_| "occupé".to_owned())?;
        let offers = providers.able(draft.kind);
        let offer = offers
            .iter()
            .find(|offer| Some(&offer.account) == draft.account.as_ref())
            .or_else(|| offers.first())
            .cloned()
            .ok_or_else(|| format!("aucun fournisseur branché ne fait : {}", draft.kind.name()))?;
        let terms = providers.terms(&offer.account, draft.kind);
        Ok((offer, terms))
    }

    /// Les envois arrivés depuis la dernière image : leur fichier écrit à
    /// côté du fil, leur texte dans le fil, et le fil gardé.
    pub(crate) fn settle(&mut self) {
        let mut arrived = Vec::new();
        self.tickets.retain_mut(|(id, ticket)| match ticket.poll() {
            Some(made) => {
                arrived.push((*id, made));
                false
            }
            None => true,
        });
        for (id, made) in arrived {
            match made {
                Ok(Made::Sound(media)) => self.made(id, &media.mime, &media.bytes),
                Ok(Made::Text(text)) => self.written(id, &text),
                Ok(Made::Image(_)) => self.failed(id, "le fournisseur a rendu une image".into()),
                Err(error) => self.failed(id, error.to_string()),
            }
        }
    }

    /// Le texte du tour `id` : gardé tel quel, ou relu comme un style.
    fn written(&mut self, id: u32, text: &str) {
        let Some(turn) = self.thread.turn(id) else {
            return;
        };
        let outcome = if turn.request.kind != Capability::Text {
            Outcome::Failed("le fournisseur n'a pas rendu de son".into())
        } else if turn.request.writing.style {
            style::parse(text).map_or_else(Outcome::Failed, Outcome::Styled)
        } else if text.trim().is_empty() {
            Outcome::Failed("le fournisseur n'a rien écrit".into())
        } else {
            Outcome::Written(text.trim().to_owned())
        };
        self.settled(id, outcome);
    }

    /// Le son du tour `id` écrit à côté du fil.
    fn made(&mut self, id: u32, mime: &str, bytes: &[u8]) {
        let Some(ext) = store::extension(mime) else {
            return self.failed(id, format!("son d'un type inconnu : {mime}"));
        };
        let stem = self
            .thread
            .turn(id)
            .map(|turn| format!("{id}-{}", slug(&turn.request.prompt)));
        let stem = stem.unwrap_or_else(|| id.to_string());
        match store::written(&self.dir, (&stem, ext), bytes) {
            Ok(path) => {
                let file = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned());
                let file = file.unwrap_or_default();
                self.settled(id, Outcome::Made { file });
            }
            Err(error) => self.failed(id, format!("son non écrit : {error}")),
        }
    }
}
