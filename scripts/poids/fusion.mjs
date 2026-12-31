// Le modèle de fusion : ce qu'un outil composé pèse, et ce que ses op
// pèseraient séparées.
//
// Le modèle n'est pas cru sur parole. `eclater` puis `fusionner` sur
// `timeline_edit` doit rendre l'objet publié **clé pour clé** ; c'est ce
// que `poids-outils.mjs --validation` exige avant d'imprimer un chiffre.

const SCHEMA = '$schema';
const DEFS = '$defs';

/** Le nom des `$defs` qu'une valeur référence, transitivement. */
function refsDe(valeur, defs, vus = new Set()) {
  const visiter = (v) => {
    if (Array.isArray(v)) return v.forEach(visiter);
    if (!v || typeof v !== 'object') return;
    for (const [cle, val] of Object.entries(v)) {
      if (cle === '$ref' && typeof val === 'string') {
        const nom = val.replace('#/$defs/', '');
        if (!vus.has(nom) && defs?.[nom]) {
          vus.add(nom);
          visiter(defs[nom]);
        }
      } else visiter(val);
    }
  };
  visiter(valeur);
  return vus;
}

/** Une branche `oneOf` bâtie depuis le schéma d'un outil séparé. */
function brancher(outil, op) {
  const { [SCHEMA]: _s, [DEFS]: _d, ...reste } = outil.inputSchema;
  return {
    ...reste,
    description: outil.description,
    properties: { ...reste.properties, op: { const: op, type: 'string' } },
    required: ['op', ...(reste.required ?? [])],
  };
}

/**
 * Un outil composé bâti depuis des outils séparés.
 *
 * `ops` donne le nom d'op de chaque outil, dans l'ordre ; `umbrella` est la
 * description de l'outil composé — la chaîne vide mesure la fusion « au
 * plus favorable », une description réelle mesure ce qu'elle coûte.
 */
export function fusionner({ outils, ops, nom, umbrella = '' }) {
  const defs = {};
  for (const outil of outils) Object.assign(defs, outil.inputSchema[DEFS] ?? {});
  const schema = {
    [SCHEMA]: outils[0].inputSchema[SCHEMA],
    oneOf: outils.map((outil, i) => brancher(outil, ops[i])),
    type: 'object',
  };
  if (Object.keys(defs).length > 0) schema[DEFS] = defs;
  return { description: umbrella, inputSchema: schema, name: nom };
}

/**
 * Les outils séparés qu'un outil composé porte. Chacun reçoit le `$schema`
 * du composé et le sous-ensemble de `$defs` que sa branche référence — un
 * outil séparé n'emporte pas les `$defs` des autres.
 */
export function eclater(outil, nommer) {
  const defs = outil.inputSchema[DEFS] ?? {};
  return outil.inputSchema.oneOf.map((branche) => {
    const { description, properties, required, ...reste } = branche;
    const { op, ...champs } = properties;
    const schema = {
      [SCHEMA]: outil.inputSchema[SCHEMA],
      ...reste,
      properties: champs,
      required: required.filter((nom) => nom !== 'op'),
    };
    const utilises = refsDe({ properties: champs }, defs);
    if (utilises.size > 0) {
      schema[DEFS] = Object.fromEntries(
        [...utilises].map((nom) => [nom, defs[nom]]),
      );
    }
    return { description, inputSchema: schema, name: nommer(op.const) };
  });
}

/**
 * Le tronc d'un outil composé : tout sauf ses branches et ses `$defs`.
 * C'est la prose qui départage les op, plus l'enveloppe de l'outil.
 */
export function umbrella(outil) {
  const copie = structuredClone(outil);
  copie.inputSchema.oneOf = [];
  if (copie.inputSchema[DEFS]) copie.inputSchema[DEFS] = {};
  return copie;
}

/**
 * Donne à un outil composé la prose que la densité mesurée lui prédit :
 * `densite` octets de description par op. Le remplissage est un caractère
 * ASCII répété — seul son poids est en jeu, jamais son texte.
 *
 * La densité se mesure sur la seule umbrella que le dépôt publie, celle de
 * `timeline_edit` : sa description divisée par son nombre d'op.
 */
export function garnirDescription(outil, densite) {
  const cible = Math.round(densite * outil.inputSchema.oneOf.length);
  return { ...outil, description: 'x'.repeat(cible) };
}
