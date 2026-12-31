# ADR 0004 — Licence

statut: remplacé par 0018
date: 2026-09-25
remplace: —
ticket: SV-020

## Contexte

`docs/INGENIERIE.md` § 9 exige une licence avant la première release
(SV-224) et avant toute contribution externe. Le champ `license` du workspace
valait `TBD` depuis le premier commit, et aucun fichier `LICENSE` n'existait.

Le ticket demandait de comparer AGPL-3.0, Apache-2.0, MIT et EUPL-1.2 sur
trois axes : l'usage en service hébergé, la compatibilité avec les crates
consommés, et les objectifs du propriétaire.

**La compatibilité ne contraint rien, et c'est mesuré.** La liste fermée de
`deny.toml` n'autorise que des licences permissives — MIT, Apache-2.0,
BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, MPL-2.0 — et son
commentaire écrit que « toute autre licence copyleft (GPL, LGPL, AGPL, EUPL)
est refusée par absence de la liste ». Aucune dépendance copyleft n'entre
donc dans l'arbre, et les quatre candidates étaient toutes juridiquement
ouvertes. L'axe technique était neutre ; il ne restait que les objectifs du
propriétaire.

## Décision

**Svarog n'est pas publié sous licence libre.** Le code reste propriétaire,
le dépôt reste privé, et aucun crate ne part vers crates.io.

- `LICENSE` porte une notice de droits d'auteur — « tous droits réservés » —
  et dit explicitement qu'elle **ne tient pas lieu de contrat de licence
  utilisateur** : une distribution à un tiers demande des conditions rédigées
  pour cet usage, qui relèvent d'un juriste et non de ce dépôt.
- `license = "LicenseRef-Proprietary"` au workspace. C'est la forme SPDX
  d'une licence qui n'est pas au registre ; elle est acceptée par Cargo parce
  que chaque crate porte `publish = false` et que rien n'est validé par
  crates.io.
- Le dépôt reste **privé**, ce qu'il est déjà (`gh repo view` : `PRIVATE`,
  aucune licence déclarée).

## Ce que cette décision coûte, dit plutôt que découvert

**Les obligations d'attribution des dépendances subsistent.** Être
propriétaire n'en dispense pas : Apache-2.0 § 4(d) impose de reproduire le
fichier `NOTICE` des crates qui en ont un, et MIT, BSD et ISC imposent de
joindre leur mention de copyright — **y compris dans une distribution binaire
fermée**. `NOTICE-TIERS.md` porte ces mentions, et toute archive livrée par
M12 doit l'emporter. Une release qui l'oublierait violerait les licences des
crates qu'elle embarque.

**Trois des cinq canaux d'installation prévus par M12 changent de nature :**

- `winget` (SV-226) et `Scoop` (SV-227) **acceptent** du logiciel
  propriétaire ; leurs manifestes pointent une archive et une empreinte, pas
  une licence libre. Ces deux tickets tiennent.
- **Homebrew core refuse** le logiciel non libre : SV-227 doit viser un *tap*
  privé, pas la formule officielle. Écart à écrire sur le ticket.
- **L'archive Debian refuse** le non-libre, et `debian/copyright` suppose des
  termes publiables : SV-225 vise donc un dépôt apt privé, pas Debian.
- L'**image Docker** (SV-228) et le **site de documentation** (SV-229)
  supposaient tous deux une publication ouverte ; ils deviennent privés ou
  restreints.

**Aucune contribution externe n'est possible**, ce qui rend SV-021
(CODEOWNERS et politique de sécurité) plus simple, et le canal de divulgation
de vulnérabilités interne.

## Alternatives écartées

- **Apache-2.0 ou MIT** — la convention de l'écosystème Rust, adoption
  maximale, clause de brevets pour Apache. Écartées parce qu'elles laissent
  quiconque héberger Svarog en service fermé sans contrepartie.
- **AGPL-3.0** — la seule qui couvre l'usage en réseau et obligerait un
  hébergeur à publier ses modifications. Écartée parce qu'elle publie le code,
  ce que la décision refuse.
- **EUPL-1.2** — même clause de réseau, texte européen, écartée pour la même
  raison.

## Conséquences sur les critères de SV-020

- « `cargo deny check licenses` passe avec la licence choisie déclarée » :
  la politique de `deny.toml` porte sur les **dépendances**, toutes
  permissives ; `LicenseRef-Proprietary` au workspace ne s'y heurte pas,
  `unused-allowed-license = "allow"` étant déjà posé.
- « Aucun fichier ne mentionne plus `TBD` » : le champ du workspace et son
  commentaire sont réécrits.
