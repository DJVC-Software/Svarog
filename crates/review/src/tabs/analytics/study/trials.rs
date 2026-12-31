//! La carte « Essais » de l'Analyse (SV-462) : le calculateur, « quoi
//! essayer ensuite », la déclaration d'un essai et ceux en cours.
//!
//! Un post A contre un post B ne prouve rien : le calculateur dit, d'après
//! le bruit mesuré du compte, combien de posts il faut par variante pour
//! voir un écart, et ce qu'on verra avec dix. Un essai déclaré tire l'ordre
//! de ses variantes ; Svarog marque les posts du compte au fil de leur
//! publication, et le juge à ses contrôles annoncés d'avance.

mod declare;
mod declared;

use egui::{ComboBox, RichText, Ui};

use super::lab::Lab;
use super::named::times;
use crate::buffer::Account;
use crate::insight::catalog::Catalog;
use crate::insight::engine::trial::Kind;
use crate::insight::engine::trial::cuped::noise;
use crate::insight::engine::trial::power::{detectable, per_arm};
use crate::insight::engine::{Factor, Study};
use crate::insight::trials::Declared;
use crate::window::style;

/// Le titre de la carte.
pub(super) const TITLE: &str = "Essais";
/// Les écarts visés qu'on peut choisir.
const TARGETS: [f64; 4] = [1.2, 1.3, 1.5, 2.0];
/// Les posts par variante de la phrase « avec 10 posts… ».
const FEW: usize = 10;

/// Ce que la carte garde d'une image à l'autre : le compte et l'écart
/// visés, et l'essai qu'on déclare.
#[derive(Debug)]
pub(super) struct Form {
    account: Option<String>,
    target: f64,
    reels: bool,
    pub(super) draft: declare::Draft,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            account: None,
            target: 1.3,
            reels: false,
            draft: declare::Draft::default(),
        }
    }
}

/// Ce que la carte a demandé, appliqué après elle.
pub(super) enum Act {
    Declare(Owned),
    Stop(usize),
}

/// Un essai à déclarer.
pub(super) struct Owned {
    account: String,
    factor: Factor,
    levels: [String; 2],
    target: f64,
    noise: f64,
    kind: Kind,
}

/// Ce que la carte lit, et ce qu'elle demande.
pub(super) struct Desk<'a> {
    pub lab: &'a Lab,
    pub form: &'a mut Form,
    pub accounts: &'a [Account],
    /// L'instant de l'analyse : un essai déclaré marque les posts publiés
    /// après lui.
    pub at: i64,
    pub act: Option<Act>,
}

/// Le bruit choisi pour le compte, et d'où il vient.
pub(super) struct Noise {
    pub sigma: f64,
    pub said: String,
}

/// La carte.
pub(super) fn card(ui: &mut Ui, desk: &mut Desk<'_>, study: &Study, catalog: &Catalog) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, TITLE);
        let said = "Un post A contre un post B ne prouve rien. Un essai publie deux variantes \
                    dans un ordre tiré au hasard, par blocs ABBA : c'est la seule façon de dire \
                    qu'une variante cause un écart, et pas seulement qu'elle va avec.";
        ui.label(small(said));
        ui.add_space(6.0);
        let Some(account) = chosen(ui, desk, study) else {
            ui.label(RichText::new("Aucun compte n'a encore de post.").color(style::MUTED));
            return;
        };
        let noise = measured(study, &account.id, desk.at);
        calculator(ui, desk.form, noise.as_ref());
        ui.add_space(8.0);
        let kind = if desk.form.reels {
            Kind::Reels
        } else {
            Kind::Order
        };
        let context = declare::Context {
            account: &account,
            noise: noise.as_ref(),
            kind,
        };
        declare::proposals(ui, desk, study, (catalog, &context));
        declare::form(ui, desk, study, (catalog, &context));
        declared::show(ui, desk, study, catalog);
    });
    ui.add_space(16.0);
}

/// Le compte visé, choisi parmi ceux qui ont des posts, et la case des
/// Trial Reels pour Instagram.
fn chosen(ui: &mut Ui, desk: &mut Desk<'_>, study: &Study) -> Option<Account> {
    let posted: Vec<&Account> = (desk.accounts.iter())
        .filter(|a| study.samples.iter().any(|s| s.account == a.id))
        .collect();
    let form = &mut *desk.form;
    if form
        .account
        .as_ref()
        .is_none_or(|id| !posted.iter().any(|a| &a.id == id))
    {
        form.account = posted.first().map(|a| a.id.clone());
    }
    let account = posted
        .iter()
        .find(|a| form.account.as_ref() == Some(&a.id))
        .copied()?
        .clone();
    ui.horizontal(|ui| {
        ComboBox::from_id_salt("essai-compte")
            .selected_text(format!("Compte : {}", account.name))
            .show_ui(ui, |ui| {
                for each in &posted {
                    ui.selectable_value(&mut form.account, Some(each.id.clone()), &each.name);
                }
            });
        if account.network == "instagram" {
            ui.checkbox(&mut form.reels, "En Trial Reels, par paires");
        } else {
            form.reels = false;
        }
    });
    Some(account)
}

/// Le bruit du compte `account` : l'écart type des résidus de ses posts
/// corrigés par son ordinaire ; sans 10 posts, celui du modèle (SV-458),
/// plus optimiste, et dit comme tel.
fn measured(study: &Study, account: &str, at: i64) -> Option<Noise> {
    if let Some(found) = noise(&study.samples, account, at + 1) {
        return Some(Noise {
            sigma: found.sigma,
            said: format!(
                "un post s'écarte d'en général {} de son ordinaire (σ = {} en log, {} posts \
                 du compte)",
                times(found.sigma.exp()),
                format!("{:.2}", found.sigma).replace('.', ","),
                found.posts
            ),
        });
    }
    let model = study.model.noise;
    (model > 0.0).then(|| Noise {
        sigma: model,
        said: format!(
            "moins de 10 posts du compte : le bruit du modèle, σ = {} en log, \
             sans doute trop optimiste : il ne compte pas ce que font les autres facteurs",
            format!("{model:.2}").replace('.', ",")
        ),
    })
}

/// Le calculateur : l'écart visé, les posts qu'il faut, ce qu'on voit
/// avec dix.
fn calculator(ui: &mut Ui, form: &mut Form, noise: Option<&Noise>) {
    let Some(noise) = noise else {
        let said = "Bruit du compte : pas encore mesuré, il faut 10 posts comparables à leur \
                    compte (vues à J+7).";
        ui.label(RichText::new(said).color(style::MUTED));
        return;
    };
    ui.label(small(&format!("Bruit du compte : {}.", noise.said)));
    let kind = if form.reels { Kind::Reels } else { Kind::Order };
    ui.horizontal(|ui| {
        ComboBox::from_id_salt("essai-ecart")
            .selected_text(format!("Écart visé : {}", times(form.target)))
            .show_ui(ui, |ui| {
                for target in TARGETS {
                    ui.selectable_value(&mut form.target, target, times(target));
                }
            });
        if let Some(n) = per_arm(noise.sigma, form.target, kind) {
            let said = format!(
                "{n} posts par variante, {} en tout · 5 % de risque de conclure à tort, 8 chances \
                 sur 10 de le voir s'il est là",
                2 * n
            );
            ui.label(RichText::new(said).color(style::BRIGHT));
        }
    });
    let few = format!(
        "Avec {FEW} posts par variante, tu ne verrais qu'un écart d'au moins {}.",
        times(detectable(noise.sigma, FEW, kind))
    );
    ui.label(small(&few));
}

/// Applique `act` aux essais de `lab`, déclarés à l'instant `at`.
pub(super) fn apply(lab: &mut Lab, act: Act, at: i64) {
    match act {
        Act::Declare(owned) => {
            let declared = Declared {
                account: &owned.account,
                factor: owned.factor,
                levels: owned.levels,
                target: owned.target,
                noise: owned.noise,
                kind: owned.kind,
            };
            if lab.trials.declare(&declared, at) {
                let n = per_arm(owned.noise, owned.target, owned.kind).unwrap_or_default();
                let target = times(owned.target);
                lab.told = Some((
                    true,
                    format!("Essai déclaré : {n} posts par variante pour voir {target}."),
                ));
            }
        }
        Act::Stop(rank) if rank < lab.trials.plans.len() => {
            lab.trials.plans.remove(rank);
        }
        Act::Stop(_) => return,
    }
    lab.keep_trials();
}

fn small(text: &str) -> RichText {
    RichText::new(text).size(style::DETAIL).color(style::MUTED)
}
