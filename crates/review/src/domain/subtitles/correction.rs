//! La correction d'une réplique depuis la fenêtre (SV-354) : son texte, son
//! début ou sa fin, changés dans l'inspecteur, et les sous-titres de sa
//! langue réécrits entiers par un seul `subtitles_set`, en clair, sous la
//! même langue et la même piste.
//!
//! **Un champ, une écriture, et une réplique seule.** Le texte réécrit est
//! celui qu'a rendu `subtitles_get`, où seul le champ validé change
//! (`srt.rs`) : les autres répliques restent octet pour octet, marque
//! d'ordre d'octets, fins de ligne et numéros compris.
//!
//! **La fenêtre n'anticipe aucune règle du serveur** : une fin tapée avant
//! le début, un texte vide ou une ligne vide qui couperait la réplique
//! partent tels quels, et le serveur les refuse, mot pour mot, sans rien
//! écrire. Ne part pas ce que `SubRip` n'écrit pas : un instant qui ne
//! s'écrit pas `HH:MM:SS.mmm` (`edit/clock.rs`), ou négatif ; ni un champ
//! validé tel qu'il montrait la réplique. Une borne tapée n'est pas posée
//! sur la trame : `SubRip` compte en millisecondes, et le serveur ne la
//! juge pas.
//!
//! **La garde** ([`Rewrite::holds`]) : `subtitles_set` remplace tout le
//! texte de la langue, et une correction calculée sur un texte que l'agent
//! a changé depuis la lecture effacerait sa correction à lui. L'échange
//! relit donc la langue avant d'écrire, et n'écrit rien si sa piste ou son
//! texte ont changé (`client/caption.rs`) : la course se rétrécit à un
//! aller-retour, comme celle d'un déplacement (`edit/guard.rs`), sans se
//! fermer, `subtitles_set` n'ayant pas de `seen`.

use svarog_timeline::Timecode;

use super::srt::{Change, rewritten};
use super::{SubtitleTrack, Subtitles};
use crate::domain::edit::clock;
use crate::domain::{Edit, Op};

/// `subtitles_set` : les sous-titres d'une langue réécrits entiers, et ce
/// que la fenêtre en avait lu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewrite {
    /// L'étiquette de la langue, telle que le serveur l'a rendue.
    pub language: String,
    /// La piste à écrire : celle qui a été lue, pour une correction ; son
    /// style changé, pour un nouveau style (`restyle.rs`, SV-424).
    pub track: SubtitleTrack,
    /// La piste lue, sur laquelle l'écriture a été calculée.
    pub seen_track: Box<SubtitleTrack>,
    /// Le texte à écrire.
    pub srt: String,
    /// Le texte lu, sur lequel la correction a été calculée.
    pub seen: String,
}

/// Le champ d'une réplique que l'inspecteur change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueField {
    /// Son texte.
    Text,
    /// Son début.
    Start,
    /// Sa fin.
    End,
}

impl Edit {
    /// Le champ `field` de la réplique de rang `cue` dans `subtitles`, lu de
    /// `typed` ; `None` si la réplique n'y est pas, si `typed` dit ce que le
    /// champ montrait, ou s'il dit un instant que `SubRip` n'écrit pas.
    ///
    /// Sans garde de scène : la réécriture porte la sienne, le texte lu.
    #[must_use]
    pub fn recaption(
        subtitles: &Subtitles,
        cue: usize,
        field: CueField,
        typed: &str,
    ) -> Option<Self> {
        let read = subtitles.cues().get(cue)?;
        let change = match field {
            CueField::Text => {
                // Un retour collé arrive en `\r\n` : la réplique écrit les
                // siens dans sa propre fin de ligne. Le texte lu se compare
                // de même : une ligne qui finit par `\r` s'y montre jointe
                // à la suivante en `\r\n`, et le champ validé tel quel
                // partirait, la ligne réécrite sans son `\r`.
                let text = typed.replace("\r\n", "\n");
                (text != read.text.replace("\r\n", "\n")).then_some(Change::Text(text))?
            }
            CueField::Start => Change::Start(moved(read.span.start(), typed)?),
            CueField::End => Change::End(moved(read.span.end(), typed)?),
        };
        let rewrite = Rewrite {
            language: subtitles.language.clone(),
            track: subtitles.track.clone(),
            seen_track: Box::new(subtitles.track.clone()),
            srt: rewritten(&subtitles.srt, read, &change)?,
            seen: subtitles.srt.clone(),
        };
        Some(Self {
            op: Op::Subtitles(rewrite),
            guard: Vec::new(),
        })
    }
}

impl Rewrite {
    /// Vrai si `now`, la langue relue avant d'écrire, porte encore la piste
    /// et le texte sur lesquels la correction a été calculée.
    #[must_use]
    pub fn holds(&self, now: &Subtitles) -> bool {
        now.track == *self.seen_track && now.srt == self.seen
    }
}

/// L'instant que `typed` écrit, s'il n'est pas celui que le champ montrait
/// de `shown`.
fn moved(shown: Timecode, typed: &str) -> Option<Timecode> {
    let typed = clock::read(typed)?;
    (clock::read(&shown.to_string()) != Some(typed)).then_some(typed)
}
