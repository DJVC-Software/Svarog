# ADR 0018 — Licence libre : GPL-3.0

statut: accepté
date: 2026-12-23
remplace: 0004
ticket: SV-392

## Contexte

L'ADR 0004 gardait Svarog propriétaire et son dépôt privé. Le propriétaire
décide de le publier pour une version 1 ouverte. Il fallait choisir entre
une licence permissive (MIT et Apache-2.0, la convention de Rust) et une
licence à réciprocité (GPL-3.0, AGPL-3.0).

## Décision

**Svarog est publié sous GPL-3.0 ou ultérieure.** `LICENSE` porte le texte
de la FSF, et le workspace déclare `license = "GPL-3.0-or-later"`. Le dépôt
devient public.

La réciprocité est voulue : quiconque distribue une version modifiée de
Svarog en publie le code. C'est le choix des monteurs libres du même domaine
(Kdenlive, Shotcut).

## Ce que cette décision coûte

- **Les dépendances doivent se combiner avec la GPL-3.0.** Toutes celles que
  la liste fermée de `deny.toml` admet le peuvent : MIT, Apache-2.0, BSD,
  ISC, Zlib, Unicode-3.0, BSL-1.0, Unlicense, et MPL-2.0 par son § 3.3. Une
  licence ajoutée à la liste doit l'être aussi.
- **ffmpeg reste un programme à part**, lancé par un tableau d'arguments et
  jamais lié : sa licence ne touche pas celle de Svarog. Le passage par FFI
  (réservé, ADR 0008) devra le revoir.
- **`NOTICE-TIERS.md` reste dû** : la GPL ne dispense d'aucune mention
  d'attribution des dépendances.
- **L'historique est public** avec le reste, adresses des auteurs comprises.
  Il a été relu avant la publication : aucun secret n'y figure, seulement une
  fausse clé de test.

## Alternatives écartées

- **MIT et Apache-2.0** : elles laissent quiconque reprendre Svarog dans un
  produit fermé.
- **AGPL-3.0** : la seule qui oblige aussi un service en ligne à publier ses
  modifications. Écartée par le propriétaire, au profit de la GPL-3.0.
- **Rester propriétaire** (ADR 0004) : contraire à la décision de publier.
