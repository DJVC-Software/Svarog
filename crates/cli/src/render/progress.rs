//! Où en est le rendu, sur stderr : une barre si c'est un terminal, une
//! ligne JSON par bloc sinon.
//!
//! **Sur stderr, et non sur stdout** : stdout porte le résultat de la
//! commande, et rien d'autre (`result.rs`) ; un `svarog render … > final`
//! garde donc sa barre à l'écran. C'est aussi là que va le journal, dont
//! la forme se choisit de la même façon — `platform::log` lit
//! `io::stderr().is_terminal()`. Avec `--log-file`, stderr n'a plus que la
//! progression.
//!
//! **La forme se choisit sur le terminal, pas sur `--json`.** Un lot ou
//! une CI redirigent stderr ; ce qui s'y écrit alors doit se relire, pas
//! se regarder — et l'inverse vaut : un humain devant son terminal n'a que
//! faire d'un objet par bloc, fût-il sous `--json`.
//!
//! **Le bloc s'écrit tel que le domaine le sérialise**, sous la clé
//! `progress` : le chemin de `probe`, dont la ligne porte la `MediaInfo`
//! de `media` telle quelle. La clé distingue la ligne de celles du
//! journal, qui partagent stderr avec elle.
//!
//! La barre est écrite ici plutôt que prise à `indicatif`, que le jalon
//! nommait : elle tient en une ligne de largeur fixe, que son test compare
//! caractère par caractère, là où une barre de bibliothèque ne se juge
//! qu'à l'œil — et ce poste n'a pas de terminal à prêter à un test.
//! L'écart est consigné dans le journal des tickets.

use std::io::{self, IsTerminal, Write};

use serde_json::json;
use svarog_render::{Percent, Progress};

use crate::error::Error;

/// Cases de la jauge : assez pour qu'un centième se voie, assez peu pour
/// qu'une ligne tienne dans un terminal étroit.
const CELLS: usize = 30;

/// Ce qui est rendu.
const DONE: char = '#';
/// Ce qui reste.
const TODO: char = '.';

/// Comment la progression s'écrit sur stderr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// Une barre réécrite sur place, pour un terminal.
    Bar,
    /// Un objet JSON par bloc, pour ce qui relit.
    Lines,
}

/// Écrit la progression sur stderr, dans la forme que le terminal décide.
///
/// La destination est une couture : [`Reporter::show`] et
/// [`Reporter::finish`] ne font que poser `io::stderr()` devant
/// [`Reporter::show_on`] et [`Reporter::finish_on`], qui s'éprouvent sur
/// un tampon. Sans elle, ni le choix de la forme ni la clôture de la barre
/// ne seraient jugés : un test ne voit jamais de terminal, donc jamais de
/// barre.
#[derive(Debug)]
pub(super) struct Reporter {
    form: Form,
    /// Vrai dès qu'une barre est à l'écran : c'est elle, et elle seule,
    /// qu'il faudra clore d'un saut de ligne.
    drawn: bool,
}

impl Reporter {
    /// La forme que stderr appelle : une barre s'il est un terminal.
    pub(super) fn on_stderr() -> Self {
        Self::in_form(if io::stderr().is_terminal() {
            Form::Bar
        } else {
            Form::Lines
        })
    }

    const fn in_form(form: Form) -> Self {
        Self { form, drawn: false }
    }

    /// Montre `block` sur stderr.
    ///
    /// # Errors
    ///
    /// [`Error::Output`] si stderr ne s'écrit plus.
    pub(super) fn show(&mut self, block: Progress) -> Result<(), Error> {
        self.show_on(&mut io::stderr().lock(), block)
    }

    /// Clôt la barre sur stderr, s'il y en a une à l'écran.
    ///
    /// # Errors
    ///
    /// [`Error::Output`] si stderr ne s'écrit plus.
    pub(super) fn finish(&mut self) -> Result<(), Error> {
        self.finish_on(&mut io::stderr().lock())
    }

    /// Montre `block` dans `out`, sous la forme choisie.
    ///
    /// # Errors
    ///
    /// [`Error::Output`] si `out` ne prend plus ce qui s'écrit.
    fn show_on(&mut self, out: &mut impl Write, block: Progress) -> Result<(), Error> {
        let written = match self.form {
            Form::Bar => {
                self.drawn = true;
                write_bar(out, &block)
            }
            Form::Lines => write_line(out, &block),
        };
        written.map_err(|source| Error::Output { source })
    }

    /// Clôt dans `out` la barre laissée ouverte, s'il y en a une.
    ///
    /// # Errors
    ///
    /// [`Error::Output`] si `out` ne prend plus ce qui s'écrit.
    fn finish_on(&mut self, out: &mut impl Write) -> Result<(), Error> {
        if !self.drawn {
            return Ok(());
        }
        self.drawn = false;
        writeln!(out).map_err(|source| Error::Output { source })
    }
}

impl Drop for Reporter {
    /// Referme la barre qu'un chemin d'erreur a laissée ouverte : sans
    /// cela, le `error: …` de la frontière (`report.rs`) s'écrirait à sa
    /// suite, sur la même ligne, et cesserait d'être lisible.
    ///
    /// Le chemin nominal, lui, clôt avant d'écrire le résultat
    /// (`render.rs`) : il ne reste ici rien à faire.
    fn drop(&mut self) {
        // Une barre qu'on n'a pas pu refermer n'a plus de lecteur à qui le
        // dire : stderr vient précisément de refuser ce qu'on y écrivait.
        let _ = self.finish_on(&mut io::stderr().lock());
    }
}

/// Le retour chariot sans saut de ligne : la barre suivante réécrit
/// celle-ci, qui a toujours la même largeur.
fn write_bar(out: &mut impl Write, block: &Progress) -> io::Result<()> {
    write!(out, "\r{}", bar(block))
}

fn write_line(out: &mut impl Write, block: &Progress) -> io::Result<()> {
    let line = serde_json::to_string(&json!({ "progress": block }))?;
    writeln!(out, "{line}")
}

/// La barre d'un bloc : la jauge, l'avancement, l'instant atteint, la
/// vitesse.
///
/// Largeur fixe, mesures absentes comprises : une ligne plus courte que la
/// précédente en laisserait la fin à l'écran.
fn bar(block: &Progress) -> String {
    let percent = block.percent.map(Percent::value);
    let filled = usize::from(percent.unwrap_or(0)) * CELLS / 100;
    let gauge: String = (0..CELLS)
        .map(|cell| if cell < filled { DONE } else { TODO })
        .collect();
    let measured = percent.map_or_else(|| "-".to_owned(), |value| value.to_string());
    let at = block.out_time.to_string();
    let speed = block.speed.map_or_else(
        || "-".to_owned(),
        |speed| speed_cell(speed.num(), speed.den().get()),
    );
    format!("[{gauge}] {measured:>3} %  {at:>12}  {speed:>7}")
}

/// Une vitesse en centièmes, `1.02x` : la fraction exacte du domaine
/// rendue en décimal pour l'affichage seul (ADR 0003), sans jamais passer
/// par un flottant.
///
/// Aucun signe à traiter : la vitesse vient d'un `Ratio`, dont le
/// numérateur ne peut pas être négatif — ni par `Ratio::new`
/// (`Error::NegativeRatio`), ni par sa relecture, qui passe par le même
/// constructeur (`timeline/src/ratio.rs`, `serde(try_from)`).
fn speed_cell(num: i64, den: u32) -> String {
    let hundredths = num * 100 / i64::from(den);
    format!("{}.{:02}x", hundredths / 100, hundredths % 100)
}

#[cfg(test)]
mod tests;
