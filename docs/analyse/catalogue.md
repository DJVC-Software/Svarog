# Le catalogue des accroches, des formats, des tons, des appels et des structures

Le vocabulaire commun (SV-438) qui nomme ce que fait un post, pour toute
niche. Les données font foi : `crates/review/src/insight/catalog/*.toml`,
embarquées dans Svarog et validées par les épreuves (identifiants uniques,
nom, définition et exemple dans les deux langues). Ce document en est la
lecture ; il se régénère depuis elles.

## Comment une étiquette est posée

Chaque post reçoit au plus une étiquette par axe : accroche, format, ton,
appel à l'action, structure, sujet. Trois sources, la plus sûre l'emporte
axe par axe, et l'écran dit laquelle :

1. **à la main**, dans l'écran Analyse — toujours prioritaire ;
2. **par l'agent** — « Faire étiqueter par l'agent » écrit un lot compact
   et relit le fichier d'étiquettes rendu (`etiquetage-agent.md`) ;
3. **devinée** par les indices ci-dessous, en dernier recours.

**Les indices** se cherchent en minuscules ; un mot fait de lettres se
cherche entier (« top » n'est pas dans « stop »). L'accroche se cherche
dans l'ouverture (la première ligne du texte et le texte des trois
premières secondes de la vidéo), le reste dans tout le texte. Un mot
trouvé vaut 1 point (3 au plus), un début 2, une question (« ? »), un
chiffre et un emoji 1 chacun ; une entrée est devinée à 2 points, la plus
forte l'emporte, la première du catalogue à égalité. Un sujet se devine
au plus grand nombre de ses mots trouvés, dans la niche du compte.

Ce ne sont que des indices : ils disent « devinée » et cèdent devant la
main et l'agent. Aucun chiffre de plateforme n'y est caché.


## Accroches (29)

Ce que font les premières secondes et la première ligne.

### Question directe — Direct question (`question`)

- **Définition** : La première phrase pose au spectateur une question à laquelle il veut la réponse.
- **Exemple** : Pourquoi tes pâtes collent toujours ?
- **Definition** : The opening line asks the viewer a question they want answered.
- **Example** : Why do your noodles always stick?
- **Indices** : commence par « pourquoi », « comment », « est-ce que », « tu sais », « savais-tu », « why », « how », « what if », « did you know », « do you » ; question

### Chiffre choc — Shock number (`shock-number`)

- **Définition** : Un nombre inattendu, énorme ou minuscule, ouvre le post.
- **Exemple** : 97 % des gens ratent cette étape.
- **Definition** : An unexpected, huge or tiny number opens the post.
- **Example** : 97% of people get this step wrong.
- **Indices** : mots « % », « millions », « milliard », « million », « billion », « x10 », « fois plus » ; chiffre

### Promesse de résultat — Result promise (`result-promise`)

- **Définition** : Le post annonce ce que le spectateur saura faire ou obtiendra à la fin.
- **Exemple** : À la fin de cette vidéo, tu sauras monter un short en dix minutes.
- **Definition** : The post states what the viewer will be able to do or get by the end.
- **Example** : By the end of this video you'll edit a short in ten minutes.
- **Indices** : mots « à la fin », « tu vas savoir », « tu sauras », « voici comment », « sans effort », « en une semaine », « by the end », « you'll learn », « here's how », « you will »

### Contre-intuition — Contrarian take (`contrarian`)

- **Définition** : L'ouverture contredit une idée reçue : « tout le monde se trompe ».
- **Exemple** : Le cardio ne fait pas maigrir. Voilà pourquoi.
- **Definition** : The opening contradicts a common belief: everyone has it wrong.
- **Example** : Cardio doesn't make you lose weight. Here's why.
- **Indices** : mots « tout le monde se trompe », « contrairement », « en fait », « personne ne », « on t'a menti », « ne fait pas », « everyone is wrong », « actually », « unpopular opinion », « nobody tells you », « lied to you »

### Interdiction — Stop doing (`stop-doing`)

- **Définition** : Un ordre négatif adressé au spectateur : « arrête de… », « ne fais jamais… ».
- **Exemple** : Arrête de laver ton riz comme ça.
- **Definition** : A negative order aimed at the viewer: stop doing, never do.
- **Example** : Stop washing your rice like that.
- **Indices** : commence par « arrête », « arrêtez », « ne fais jamais », « ne fais pas », « n'achète pas », « stop », « never », « don't » ; emojis 🛑 ⛔ ❌

### Erreur courante — Common mistake (`common-mistake`)

- **Définition** : L'ouverture nomme une erreur que le public fait sans le savoir.
- **Exemple** : L'erreur que font tous les débutants à la guitare.
- **Definition** : The opening names a mistake the audience makes without knowing.
- **Example** : The mistake every beginner guitarist makes.
- **Indices** : mots « erreur », « erreurs », « tu fais mal », « à éviter », « mistake », « mistakes », « doing it wrong », « avoid » ; emojis ❌ ⚠️

### Secret / révélation — Secret / reveal (`secret`)

- **Définition** : Le post promet une information cachée, réservée ou peu connue.
- **Exemple** : Le réglage caché que les pros activent.
- **Definition** : The post promises hidden, insider or little-known information.
- **Example** : The hidden setting the pros turn on.
- **Indices** : mots « secret », « caché », « personne ne sait », « peu de gens », « astuce de pro », « révélé », « hidden », « nobody knows », « insider », « revealed » ; emojis 🤫 🔒

### Boucle ouverte — Open loop (`open-loop`)

- **Définition** : L'ouverture pose une énigme dont la réponse n'arrive qu'à la fin.
- **Exemple** : Attends de voir ce qui se passe à la fin.
- **Definition** : The opening sets up a puzzle answered only at the end.
- **Example** : Wait until you see what happens at the end.
- **Indices** : mots « attends la fin », « regarde jusqu'à la fin », « tu ne devineras jamais », « la suite », « wait for it », « watch till the end », « you won't believe », « wait until » ; emojis 👀 ⏳

### Avant / après — Before / after (`before-after`)

- **Définition** : Le résultat final est montré face au point de départ, dès les premières secondes.
- **Exemple** : Mon salon il y a un an… et aujourd'hui.
- **Definition** : The end result is shown against the starting point in the first seconds.
- **Example** : My living room a year ago… and today.
- **Indices** : mots « avant », « après », « avant/après », « il y a un an », « transformation », « before », « after », « glow up », « glow-up » ; emojis ➡️ 🔄

### Défi — Challenge (`challenge`)

- **Définition** : Le créateur ou le spectateur est mis au défi d'une épreuve.
- **Exemple** : J'ai essayé de cuisiner avec 5 € pendant une semaine.
- **Definition** : The creator or the viewer takes on a challenge.
- **Example** : I tried cooking on $5 for a whole week.
- **Indices** : mots « défi », « challenge », « j'ai essayé », « pendant 30 jours », « pendant une semaine », « i tried », « for 30 days », « can you »

### POV — POV (`pov`)

- **Définition** : Le spectateur est placé dans un point de vue précis : « POV : tu es… ».
- **Exemple** : POV : tu es le seul à savoir réparer l'imprimante.
- **Definition** : The viewer is put in a precise point of view: POV, you are…
- **Example** : POV: you're the only one who can fix the printer.
- **Indices** : commence par « pov », « point de vue » ; mots « pov: », « pov : »

### Interpellation — Call-out (`callout`)

- **Définition** : L'ouverture s'adresse à un public précis : « si tu… », « toi qui… ».
- **Exemple** : Si tu travailles de nuit, cette vidéo est pour toi.
- **Definition** : The opening speaks to a precise audience: if you…, this is for you.
- **Example** : If you work night shifts, this one's for you.
- **Indices** : commence par « si tu », « si vous », « toi qui », « à tous les », « if you », « this is for », « attention à tous » ; mots « c'est pour toi », « for you if »

### Liste / top N — List / top N (`listicle`)

- **Définition** : Le post annonce un nombre d'éléments : trois astuces, cinq erreurs.
- **Exemple** : 3 applis qui m'ont fait gagner une heure par jour.
- **Definition** : The post announces a number of items: three tips, five mistakes.
- **Example** : 3 apps that save me an hour a day.
- **Indices** : mots « top », « astuces », « choses », « raisons », « façons », « étapes », « tips », « things », « reasons », « ways », « steps » ; chiffre

### Histoire personnelle — Personal story (`personal-story`)

- **Définition** : Le créateur ouvre sur un moment vécu : « le jour où… ».
- **Exemple** : Le jour où j'ai tout perdu en bourse.
- **Definition** : The creator opens on a lived moment: the day I…
- **Example** : The day I lost everything in the market.
- **Indices** : commence par « le jour où », « quand j'étais », « il y a », « hier j'ai », « j'ai failli », « the day i », « when i was », « yesterday i », « i almost » ; mots « mon histoire », « storytime », « my story »

### Conflit / débat — Debate (`debate`)

- **Définition** : L'ouverture prend parti sur un sujet qui divise et invite à répondre.
- **Exemple** : Ananas sur la pizza : vous avez tort.
- **Definition** : The opening takes a side on a divisive topic and invites replies.
- **Example** : Pineapple on pizza: you're all wrong.
- **Indices** : mots « vs », « team », « débat », « vous avez tort », « avis impopulaire », « d'accord ou pas », « change my mind », « hot take », « agree or not », « debate » ; question

### Urgence / actualité — News / urgency (`news`)

- **Définition** : Le post rattache le sujet à ce qui vient d'arriver ou qui presse.
- **Exemple** : Ce qui change pour ton compte dès lundi.
- **Definition** : The post ties the topic to something that just happened or is pressing.
- **Example** : What changes for your account from Monday.
- **Indices** : mots « nouveau », « nouvelle », « vient de », « dès lundi », « aujourd'hui », « urgent », « ça y est », « breaking », « just dropped », « new », « starting today » ; emojis 🚨 📢

### Preuve sociale — Social proof (`social-proof`)

- **Définition** : L'ouverture s'appuie sur ce que beaucoup font, ou sur une autorité.
- **Exemple** : La méthode qu'utilisent 10 000 étudiants.
- **Definition** : The opening leans on what many people do, or on an authority.
- **Example** : The method 10,000 students use.
- **Indices** : mots « tout le monde utilise », « les pros », « les experts », « abonnés », « élèves », « clients », « everyone uses », « experts », « pros use », « followers » ; chiffre

### Comparaison — Comparison (`comparison`)

- **Définition** : Deux choses sont mises face à face dès l'ouverture.
- **Exemple** : Poêle à 20 € contre poêle à 200 €.
- **Definition** : Two things face off from the opening.
- **Example** : $20 pan vs $200 pan.
- **Indices** : mots «  vs  », « contre », « ou bien », « lequel », « laquelle », « versus », « which one », « cheap vs »

### Démonstration immédiate — Instant demo (`instant-demo`)

- **Définition** : Le geste ou le produit est montré en action dès la première seconde, sans préambule.
- **Exemple** : (on voit le couteau trancher la tomate d'un coup)
- **Definition** : The gesture or product is shown in action from the first second, no preamble.
- **Example** : (the knife slices the tomato in one go)
- **Indices** : mots « regarde », « regardez », « comme ça », « en action », « watch this », « look at this », « like this » ; emojis 👇 👀

### Réaction — Reaction (`reaction`)

- **Définition** : Le créateur réagit à un contenu, un commentaire ou un événement montré à l'écran.
- **Exemple** : Je réagis aux pires conseils de cuisine d'internet.
- **Definition** : The creator reacts to a piece of content, a comment or an event on screen.
- **Example** : Reacting to the internet's worst cooking advice.
- **Indices** : mots « je réagis », « réaction », « ma réaction », « react », « reacting », « reaction » ; emojis 😱 🤯 😂

### Mise en situation — Relatable scenario (`scenario`)

- **Définition** : L'ouverture plonge dans une scène que le public reconnaît : « quand ton patron… ».
- **Exemple** : Quand ton chef t'appelle un vendredi à 17 h 59.
- **Definition** : The opening drops into a scene the audience recognizes: when your boss…
- **Example** : When your boss calls you Friday at 5:59 pm.
- **Indices** : commence par « quand ton », « quand ta », « quand tu », « quand on », « moi quand », « when your », « when you », « me when »

### Humour / chute — Punchline (`punchline`)

- **Définition** : La première ligne est déjà une blague, ou annonce une chute.
- **Exemple** : Mon chat a démissionné. Il a laissé une lettre.
- **Definition** : The opening line is already a joke, or sets up a punchline.
- **Example** : My cat quit. He left a letter.
- **Indices** : mots « mdr », « ptdr », « lol », « 😂 », « 🤣 », « blague », « joke », « lmao » ; emojis 😂 🤣 💀

### Choc visuel — Visual shock (`visual-shock`)

- **Définition** : Une image surprenante, spectaculaire ou incongrue ouvre la vidéo, sans parole.
- **Exemple** : (une voiture garée sur un toit)
- **Definition** : A surprising, spectacular or incongruous image opens the video, wordless.
- **Example** : (a car parked on a roof)
- **Indices** : mots « incroyable », « jamais vu », « impossible », « insane », « unbelievable », « never seen » ; emojis 🤯 😳 🔥

### Citation — Quote (`quote`)

- **Définition** : Le post s'ouvre sur une phrase rapportée, célèbre ou entendue.
- **Exemple** : « Tu ne seras jamais musicien », m'a dit mon prof.
- **Definition** : The post opens on a quoted line, famous or overheard.
- **Example** : "You'll never be a musician," my teacher said.
- **Indices** : commence par « « », « " », « “ » ; mots « a dit », « m'a dit », « said », « told me »

### Tutoriel express — Express tutorial (`express-tutorial`)

- **Définition** : Une promesse de savoir-faire en très peu de temps : « en 30 s ».
- **Exemple** : Un nœud de cravate parfait en 20 secondes.
- **Definition** : A promise of know-how in very little time: in 30 seconds.
- **Example** : A perfect tie knot in 20 seconds.
- **Indices** : mots « en 30 s », « en 30 secondes », « en 1 minute », « en une minute », « en 5 minutes », « rapide », « in 30 seconds », « in one minute », « quick », « in 60 seconds » ; chiffre

### Mythe démonté — Myth busting (`myth-busting`)

- **Définition** : Une croyance répandue est énoncée pour être réfutée.
- **Exemple** : Non, il ne faut pas attendre 2 h après manger pour nager.
- **Definition** : A widespread belief is stated in order to be debunked.
- **Example** : No, you don't need to wait 2 hours after eating to swim.
- **Indices** : mots « mythe », « faux », « idée reçue », « vrai ou faux », « c'est faux », « myth », « debunk », « true or false », « is it true » ; emojis ❌ ✅

### Coulisses — Behind the scenes (`behind-the-scenes`)

- **Définition** : Le post ouvre sur ce qu'on ne voit pas d'habitude : la fabrication, l'envers.
- **Exemple** : Ce que personne ne voit avant un concert.
- **Definition** : The post opens on what's usually unseen: the making-of, the backstage.
- **Example** : What nobody sees before a concert.
- **Indices** : mots « coulisses », « envers du décor », « making-of », « dans les coulisses », « comment on fait », « behind the scenes », « bts », « making of » ; emojis 🎬

### Résultat d'abord — Result first (`result-first`)

- **Définition** : Le résultat final est montré tout de suite, la méthode suit.
- **Exemple** : Voilà le gâteau. Maintenant, comment je l'ai fait.
- **Definition** : The final result is shown right away; the method follows.
- **Example** : Here's the cake. Now, how I made it.
- **Indices** : mots « voilà le résultat », « le résultat », « voici ce que », « here's the result », « this is what », « final result »

### Mise en garde — Warning (`warning`)

- **Définition** : L'ouverture alerte d'un risque ou d'une perte imminente.
- **Exemple** : Attention : ton mot de passe est peut-être déjà en vente.
- **Definition** : The opening warns of a risk or an imminent loss.
- **Example** : Warning: your password may already be for sale.
- **Indices** : commence par « attention », « alerte », « warning », « careful », « heads up » ; emojis ⚠️ 🚨


## Formats (18)

La forme d'ensemble du contenu.

### Tuto — Tutorial (`tutorial`)

- **Définition** : Apprendre à faire quelque chose, étape par étape.
- **Exemple** : Comment changer une chambre à air, de A à Z.
- **Definition** : Teaching how to do something, step by step.
- **Example** : How to change a bike inner tube, start to finish.
- **Indices** : mots « tuto », « tutoriel », « comment faire », « étape », « étapes », « apprends », « tutorial », « how to », « step by step », « learn » ; emojis 📝 👨‍🏫

### Storytime — Storytime (`storytime`)

- **Définition** : Le créateur raconte une histoire vécue, face caméra ou en voix off.
- **Exemple** : Storytime : le pire client de ma carrière.
- **Definition** : The creator tells a lived story, to camera or in voice-over.
- **Example** : Storytime: the worst client of my career.
- **Indices** : mots « storytime », « histoire vraie », « je vous raconte », « il m'est arrivé », « true story », « let me tell you »

### Sketch — Sketch (`sketch`)

- **Définition** : Une scène jouée et écrite, souvent comique, avec personnages.
- **Exemple** : Le client qui négocie le prix d'un café.
- **Definition** : A written, acted scene, often comic, with characters.
- **Example** : The customer haggling over a coffee price.
- **Indices** : mots « sketch », « parodie », « personnage », « skit », « parody », « character » ; emojis 🎭 😂

### Réaction — Reaction (`reaction`)

- **Définition** : Le créateur commente à chaud un contenu qu'on voit à l'écran.
- **Exemple** : Je réagis au nouveau trailer.
- **Definition** : The creator comments live on a piece of content shown on screen.
- **Example** : Reacting to the new trailer.
- **Indices** : mots « réaction », « je réagis », « react », « reaction », « reacting »

### Avant / après — Before / after (`before-after`)

- **Définition** : Une transformation montrée par ses deux états.
- **Exemple** : Rénovation de ma cuisine, avant et après.
- **Definition** : A transformation shown through its two states.
- **Example** : My kitchen renovation, before and after.
- **Indices** : mots « avant/après », « avant après », « transformation », « relooking », « before and after », « before/after », « glow up », « makeover »

### Top N — Top N (`top-list`)

- **Définition** : Une liste classée ou numérotée d'éléments.
- **Exemple** : Top 5 des jeux indés de l'année.
- **Definition** : A ranked or numbered list of items.
- **Example** : Top 5 indie games of the year.
- **Indices** : mots « top », « classement », « les meilleurs », « les pires », « ranking », « best », « worst » ; chiffre

### POV — POV (`pov`)

- **Définition** : Une scène filmée en point de vue, où le spectateur tient un rôle.
- **Exemple** : POV : ton premier jour en cuisine étoilée.
- **Definition** : A scene shot as a point of view where the viewer plays a role.
- **Example** : POV: your first day in a Michelin kitchen.
- **Indices** : commence par « pov » ; mots « pov: », « pov : »

### Vlog — Vlog (`vlog`)

- **Définition** : Le quotidien du créateur, filmé au fil d'une journée ou d'un moment.
- **Exemple** : Une journée dans ma vie de boulanger.
- **Definition** : The creator's daily life, filmed through a day or a moment.
- **Example** : A day in my life as a baker.
- **Indices** : mots « vlog », « une journée », « ma journée », « day in my life », « daily », « routine », « morning routine »

### Explication — Explainer (`explainer`)

- **Définition** : Un sujet expliqué simplement, souvent avec schémas ou visuels.
- **Exemple** : L'inflation expliquée en une minute.
- **Definition** : A topic explained simply, often with diagrams or visuals.
- **Example** : Inflation explained in one minute.
- **Indices** : mots « expliqué », « explication », « c'est quoi », « comprendre », « pourquoi », « explained », « what is », « understand », « why »

### Comparatif — Comparison (`comparison`)

- **Définition** : Deux options ou plus confrontées sur les mêmes critères.
- **Exemple** : iPhone contre Pixel : l'appareil photo.
- **Definition** : Two or more options compared on the same criteria.
- **Example** : iPhone vs Pixel: the camera.
- **Indices** : mots «  vs  », « versus », « comparatif », « comparaison », « contre », « compared », « comparison »

### Défi — Challenge (`challenge`)

- **Définition** : Une épreuve relevée, avec sa règle et son issue.
- **Exemple** : 30 jours sans sucre : le bilan.
- **Definition** : A challenge taken on, with its rule and its outcome.
- **Example** : 30 days without sugar: the results.
- **Indices** : mots « défi », « challenge », « jours sans », « pendant 30 jours », « days without », « for 30 days », « i tried »

### Coulisses — Behind the scenes (`behind-the-scenes`)

- **Définition** : La fabrication d'un contenu, d'un produit ou d'un événement.
- **Exemple** : Comment on a tourné ce clip en une nuit.
- **Definition** : How a piece of content, product or event gets made.
- **Example** : How we shot this music video in one night.
- **Indices** : mots « coulisses », « making-of », « making of », « envers du décor », « behind the scenes », « bts », « process »

### Réponse à un commentaire — Comment reply (`comment-reply`)

- **Définition** : Le contenu répond à un commentaire affiché à l'écran.
- **Exemple** : Réponse à @lucie : oui, ça marche aussi au four.
- **Definition** : The content answers a comment shown on screen.
- **Example** : Replying to @lucie: yes, it works in the oven too.
- **Indices** : commence par « réponse à », « replying to » ; mots « réponse à », « en réponse », « vous m'avez demandé », « replying to », « you asked », « reply to »

### Série à épisodes — Episodic series (`series-episode`)

- **Définition** : Un épisode numéroté d'une suite qui revient.
- **Exemple** : Épisode 12 : le dernier boss.
- **Definition** : A numbered episode of a recurring series.
- **Example** : Episode 12: the final boss.
- **Indices** : mots « épisode », « ep. », « partie », « part », « episode », « saison », « season », « suite » ; chiffre

### Compilation — Compilation (`compilation`)

- **Définition** : Un montage de moments courts autour d'un thème.
- **Exemple** : Les meilleurs fails de la semaine.
- **Definition** : An edit of short moments around a theme.
- **Example** : Best fails of the week.
- **Indices** : mots « compilation », « compil », « best of », « moments », « fails », « highlights »

### Test produit — Product test (`product-test`)

- **Définition** : Un produit essayé et jugé, avec un verdict.
- **Exemple** : J'ai testé l'aspirateur à 89 € : verdict.
- **Definition** : A product tried and judged, with a verdict.
- **Example** : I tested the $89 vacuum: verdict.
- **Indices** : mots « test », « testé », « avis », « verdict », « unboxing », « déballage », « review », « tested », « worth it »

### Débat — Debate (`debate`)

- **Définition** : Une prise de position argumentée sur une question qui divise.
- **Exemple** : Le télétravail rend-il moins productif ? Mon avis.
- **Definition** : An argued position on a divisive question.
- **Example** : Does remote work make us less productive? My take.
- **Indices** : mots « débat », « mon avis », « avis impopulaire », « pour ou contre », « debate », « my take », « hot take », « pros and cons »

### Tendance — Trend (`trend`)

- **Définition** : Le contenu reprend un son, un mème ou un format du moment, adapté à la niche.
- **Exemple** : La tendance « on ne parle pas de… » version comptable.
- **Definition** : The content rides a current sound, meme or format, adapted to the niche.
- **Example** : The "we don't talk about…" trend, accountant edition.
- **Indices** : mots « tendance », « trend », « mème », « meme », « challenge du moment », « trending »


## Tons (9)

Le registre du contenu.

### Humoristique — Humorous (`humorous`)

- **Définition** : Faire rire est le but premier, même sur un sujet sérieux.
- **Exemple** : La compta racontée comme un film d'horreur.
- **Definition** : Making people laugh comes first, even on a serious topic.
- **Example** : Accounting told as a horror movie.
- **Indices** : mots « mdr », « ptdr », « lol », « lmao », « drôle », « funny » ; emojis 😂 🤣 💀 😅

### Pédagogique — Educational (`educational`)

- **Définition** : Clair, posé, orienté vers ce que le spectateur retient.
- **Exemple** : Trois notions à connaître avant d'investir.
- **Definition** : Clear, measured, focused on what the viewer takes away.
- **Example** : Three ideas to know before investing.
- **Indices** : mots « apprendre », « comprendre », « explication », « à retenir », « learn », « understand », « lesson », « explained » ; emojis 📚 💡 🧠

### Inspirant — Inspiring (`inspiring`)

- **Définition** : Motiver, donner envie d'agir ou de croire en soi.
- **Exemple** : Il y a un an, je ne savais pas dessiner.
- **Definition** : Motivating; making people want to act or believe in themselves.
- **Example** : A year ago I couldn't draw.
- **Indices** : mots « motivation », « crois en toi », « n'abandonne », « rêve », « inspire », « never give up », « believe », « dream », « you can do it » ; emojis 💪 ✨ 🚀

### Provocateur — Provocative (`provocative`)

- **Définition** : Bousculer, prendre le contre-pied, assumer de diviser.
- **Exemple** : Ton diplôme ne vaut plus rien.
- **Definition** : Shaking things up, going against the grain, owning division.
- **Example** : Your degree is worthless now.
- **Indices** : mots « avis impopulaire », « personne n'ose », « j'assume », « désolé mais », « unpopular opinion », « hot take », « sorry but » ; emojis 🔥 😤

### Émouvant — Emotional (`emotional`)

- **Définition** : Toucher : tendresse, nostalgie, tristesse ou fierté.
- **Exemple** : La dernière recette de ma grand-mère.
- **Definition** : Moving people: tenderness, nostalgia, sadness or pride.
- **Example** : My grandmother's last recipe.
- **Indices** : mots « émouvant », « souvenir », « fier », « fière », « merci », « touching », « memory », « proud », « grateful » ; emojis 🥹 ❤️ 😢 🥲

### Calme / apaisant — Calm / soothing (`calm`)

- **Définition** : Lent, doux, sans pression : ASMR, ambiance, contemplation.
- **Exemple** : Dix minutes de pluie sur l'atelier.
- **Definition** : Slow, soft, pressure-free: ASMR, ambience, contemplation.
- **Example** : Ten minutes of rain over the workshop.
- **Indices** : mots « asmr », « relaxant », « apaisant », « ambiance », « calme », « relaxing », « satisfying », « chill » ; emojis 🌙 🌧️ 🍃

### Énergique — Energetic (`energetic`)

- **Définition** : Rythme haut, coupes rapides, voix forte, enthousiasme.
- **Exemple** : On part à fond : trois séries, zéro pause !
- **Definition** : High pace, fast cuts, loud voice, enthusiasm.
- **Example** : Let's go all out: three sets, zero rest!
- **Indices** : mots « à fond », « c'est parti », « go », « let's go », « hype » ; emojis 🔥 ⚡ 🚀 💥

### Expert — Expert (`expert`)

- **Définition** : Précis, technique, chiffré : l'autorité du spécialiste.
- **Exemple** : Ce que dit la norme ISO 9001, article par article.
- **Definition** : Precise, technical, data-driven: the specialist's authority.
- **Example** : What ISO 9001 says, clause by clause.
- **Indices** : mots « étude », « données », « selon », « analyse », « norme », « study », « data », « according to », « analysis »

### Spontané — Casual / authentic (`authentic`)

- **Définition** : Brut, sans mise en scène, comme entre amis.
- **Exemple** : Petit point du soir, pas maquillé, pas préparé.
- **Definition** : Raw, unstaged, as between friends.
- **Example** : Quick evening update, no makeup, no script.
- **Indices** : mots « sans filtre », « vrai », « honnêtement », « pas préparé », « no filter », « honestly », « real talk », « unfiltered »


## Appels à l'action (8)

Ce que le post demande au spectateur ; un post sans appel n'a pas d'étiquette.

### Abonne-toi — Follow (`follow`)

- **Définition** : Demander de suivre le compte.
- **Exemple** : Abonne-toi pour la partie 2.
- **Definition** : Asking people to follow the account.
- **Example** : Follow for part 2.
- **Indices** : mots « abonne-toi », « abonnez-vous », « abonne toi », « suis-moi », « suivez-moi », « follow », « subscribe » ; emojis 🔔

### Commente — Comment (`comment`)

- **Définition** : Demander une réponse en commentaire, souvent par une question.
- **Exemple** : Dis-moi en commentaire ta pire erreur.
- **Definition** : Asking for a reply in the comments, often via a question.
- **Example** : Tell me your worst mistake in the comments.
- **Indices** : mots « commentaire », « commente », « dis-moi », « dites-moi », « écris », « comment below », « tell me », « let me know », « drop a » ; emojis 👇 💬

### Partage — Share (`share`)

- **Définition** : Demander d'envoyer le post à quelqu'un ou de le partager.
- **Exemple** : Envoie ça à ton pote qui fait toujours ça.
- **Definition** : Asking people to send the post to someone or share it.
- **Example** : Send this to the friend who always does this.
- **Indices** : mots « partage », « envoie », « envoie ça », « share », « send this », « send it » ; emojis 📤 🔁

### Enregistre — Save (`save`)

- **Définition** : Demander d'enregistrer le post pour plus tard.
- **Exemple** : Enregistre-le pour ta prochaine séance.
- **Definition** : Asking people to save the post for later.
- **Example** : Save this for your next workout.
- **Indices** : mots « enregistre », « sauvegarde », « garde-le », « save this », « save it », « bookmark » ; emojis 📌 🔖

### Lien en bio — Link in bio (`link-in-bio`)

- **Définition** : Renvoyer vers un lien du profil ou de la description.
- **Exemple** : La recette complète est en bio.
- **Definition** : Sending people to a link in the profile or description.
- **Example** : Full recipe in bio.
- **Indices** : mots « lien en bio », « en bio », « lien dans la bio », « lien en description », « link in bio », « in bio », « link below » ; emojis 🔗

### Épisode suivant — Next episode (`next-episode`)

- **Définition** : Annoncer la suite pour faire revenir.
- **Exemple** : Partie 2 demain, même heure.
- **Definition** : Announcing what comes next to bring people back.
- **Example** : Part 2 tomorrow, same time.
- **Indices** : mots « partie 2 », « la suite », « épisode suivant », « demain », « part 2 », « next episode », « to be continued », « tomorrow »

### Identifie quelqu'un — Tag a friend (`tag-a-friend`)

- **Définition** : Demander de mentionner une personne en commentaire.
- **Exemple** : Identifie celui qui mange toujours tes frites.
- **Definition** : Asking people to mention someone in the comments.
- **Example** : Tag the one who always steals your fries.
- **Indices** : mots « identifie », « tague », « mentionne », « tag a friend », « tag someone », « tag the »

### Regarde jusqu'au bout — Watch till the end (`watch-till-end`)

- **Définition** : Inviter à rester jusqu'à la fin, où quelque chose attend.
- **Exemple** : Reste jusqu'au bout, la fin vaut le coup.
- **Definition** : Inviting people to stay to the end, where something waits.
- **Example** : Stay till the end, it's worth it.
- **Indices** : mots « jusqu'au bout », « jusqu'à la fin », « reste jusqu », « till the end », « until the end », « wait for the end »


## Structures (6)

L'ordre dans lequel le contenu avance.

### Accroche – contenu – chute — Hook – content – payoff (`hook-content-payoff`)

- **Définition** : Une ouverture qui retient, le contenu, puis une fin qui récompense.
- **Exemple** : Question, trois astuces, la meilleure gardée pour la fin.
- **Definition** : An opening that holds, the content, then a rewarding ending.
- **Example** : Question, three tips, the best one saved for last.
- **Indices** : mots « et le meilleur », « pour finir », « la dernière », « and the best », « last one », « finally »

### Problème – solution — Problem – solution (`problem-solution`)

- **Définition** : Un problème que le public connaît, puis sa solution.
- **Exemple** : Ta pâte colle ? Farine le plan de travail comme ça.
- **Definition** : A problem the audience knows, then its fix.
- **Example** : Dough sticking? Flour the counter like this.
- **Indices** : mots « problème », « solution », « règle », « résoudre », « fix », « problem », « solve », « solution »

### Boucle — Loop (`loop`)

- **Définition** : La fin s'enchaîne sur le début : la vidéo se revoit sans couture.
- **Exemple** : La dernière phrase reprend la première.
- **Definition** : The ending flows back into the start: the video replays seamlessly.
- **Example** : The last line picks up the first.
- **Indices** : mots « boucle », « loop », « en boucle », « on repart » ; emojis 🔁 ♾️

### Liste — List (`list`)

- **Définition** : Des éléments qui se suivent, chacun annoncé.
- **Exemple** : Un, deux, trois : chaque astuce a son titre.
- **Definition** : Items in sequence, each one announced.
- **Example** : One, two, three: each tip gets a title.
- **Indices** : mots « premièrement », « deuxièmement », « numéro », « 1. », « 2. », « first », « second », « number » ; chiffre

### Récit — Story arc (`story-arc`)

- **Définition** : Situation, complication, résolution : une histoire avec un tournant.
- **Exemple** : Tout allait bien… puis la panne… et l'idée qui a tout sauvé.
- **Definition** : Setup, complication, resolution: a story with a turn.
- **Example** : All was fine… then the breakdown… and the idea that saved it.
- **Indices** : mots « et puis », « soudain », « jusqu'au jour », « finalement », « and then », « suddenly », « until one day », « in the end »

### Question – réponse — Question – answer (`question-answer`)

- **Définition** : Une question posée d'entrée, la réponse développée.
- **Exemple** : Peut-on congeler du fromage ? Oui, mais…
- **Definition** : A question asked up front, the answer developed.
- **Example** : Can you freeze cheese? Yes, but…
- **Indices** : mots « réponse », « oui mais », « la réponse », « answer », « yes but », « the answer » ; question


## Profils de niche (10)

Une niche ajoute ses sujets et ses accroches propres au catalogue
commun. Un compte reçoit sa niche dans l'écran Analyse. L'utilisateur en
ajoute, ou complète une niche livrée, dans `niches.toml` du dossier de
données de Svarog (`~/.local/share/svarog/niches.toml` sous Linux, à côté de
`buffer.json`), de même forme que
`catalog/niches.toml` ; le fichier est relu dès qu'il change, sans
redémarrer, et un fichier faux est refusé avec sa raison, le catalogue
restant tel qu'il était.

```toml
[[niches]]
id = "pottery"
fr = "Poterie"
en = "Pottery"
topics = [{ id = "wheel", fr = "Tour", en = "Wheel", words = ["tour", "wheel"] }]

[[niches.hooks]]
id = "pottery-collapse"
fr = { name = "Pièce qui s'effondre", definition = "…", example = "…" }
en = { name = "Collapsing piece", definition = "…", example = "…" }
cues = { words = ["effondre", "collapse"] }
```

### Humour / sketch — Comedy / sketch (`humor`)

Sujets : Vie de bureau (`work-life` : bureau, patron, collègue, réunion, boss, office, coworker, meeting) ; Famille (`family` : maman, papa, mère, père, frère, sœur, mom, dad, sister, brother) ; Couple (`couple` : copine, copain, mon mec, ma meuf, couple, girlfriend, boyfriend) ; École (`school` : prof, école, lycée, fac, teacher, school, class)

Accroche propre : **Personnage récurrent** (`humor-character`) — Un personnage que le public reconnaît ouvre la scène dès la première image. Exemple : Le retour du stagiaire qui répond « ok » à tout. / *Recurring character* — A character the audience knows opens the scene from the first frame.

### Tech — Tech (`tech`)

Sujets : Smartphones (`smartphones` : iphone, android, pixel, samsung, smartphone, téléphone, phone) ; Outils d'IA (`ai-tools` : ia, ai, chatgpt, claude, gemini, prompt, llm) ; Setup et matériel (`setup` : setup, bureau, clavier, écran, pc, desk, keyboard, monitor) ; Programmation (`code` : code, coder, python, rust, javascript, dev, développeur, developer)

Accroche propre : **Fonction cachée** (`tech-hidden-feature`) — Une fonction méconnue d'un appareil ou d'un logiciel que le public possède déjà. Exemple : Ton iPhone sait faire ça depuis deux ans. / *Hidden feature* — A little-known feature of a device or app the audience already owns.

### Éducation — Education (`education`)

Sujets : Sciences (`science` : science, physique, chimie, biologie, physics, chemistry, biology) ; Histoire (`history` : histoire, siècle, guerre, roi, history, century, war, king) ; Langues (`languages` : anglais, espagnol, vocabulaire, grammaire, english, spanish, vocabulary, grammar) ; Méthodes d'étude (`study-tips` : réviser, examen, bac, mémoriser, study, exam, memorize)

Accroche propre : **Fait étonnant** (`education-fact`) — Un fait vrai et surprenant, énoncé sans préambule. Exemple : Les requins existaient avant les arbres. / *Surprising fact* — A true, surprising fact stated without preamble.

### Finance — Finance (`finance`)

Sujets : Investir (`investing` : bourse, etf, action, actions, investir, pea, stocks, invest, index) ; Budget (`budget` : budget, épargne, économiser, dépenses, savings, save money, spending) ; Crypto (`crypto` : bitcoin, crypto, ethereum, blockchain) ; Revenus complémentaires (`side-income` : side business, revenu passif, freelance, passive income, side hustle)

Accroche propre : **Montant concret** (`finance-money-amount`) — Une somme précise, gagnée, perdue ou économisée, ouvre le post. Exemple : J'ai mis 100 € par mois pendant 10 ans. Voilà le résultat. / *Concrete amount* — A precise amount, earned, lost or saved, opens the post.

### Cuisine — Food (`food`)

Sujets : Recette rapide (`quick-recipe` : rapide, minutes, facile, express, quick, easy, minute) ; Pâtisserie (`baking` : gâteau, pâtisserie, cookies, pain, brioche, cake, baking, bread) ; Petit budget (`budget-food` : pas cher, petit budget, €, cheap, budget) ; Équilibré (`healthy` : healthy, protéines, léger, équilibré, protein, light)

Accroche propre : **Plat fini d'abord** (`food-final-dish`) — Le plat terminé, en gros plan appétissant, avant toute étape. Exemple : (la lasagne coupée, le fromage qui file) / *Finished dish first* — The finished dish, in a mouth-watering close-up, before any step.

### Sport — Sport (`sport`)

Sujets : Entraînement (`workout` : séance, entraînement, muscu, exercice, workout, training, exercise, gym) ; Course à pied (`running` : course, running, marathon, km, footing, run) ; Nutrition sportive (`nutrition` : protéine, nutrition, repas, protein, meal, macros) ; Matchs et résultats (`matches` : match, but, score, victoire, goal, win, league)

Accroche propre : **Transformation physique** (`sport-transformation`) — Le corps ou la performance d'avant face à ceux d'aujourd'hui. Exemple : De 0 à 10 tractions en 8 semaines. / *Body transformation* — The body or performance of before against today's.

### Beauté / mode — Beauty / fashion (`beauty-fashion`)

Sujets : Maquillage (`makeup` : maquillage, makeup, fond de teint, mascara, rouge à lèvres, lipstick, foundation) ; Soin de la peau (`skincare` : skincare, peau, crème, sérum, routine soin, skin, serum) ; Tenues (`outfits` : tenue, look, outfit, ootd, style, mode, fashion) ; Cheveux (`hair` : cheveux, coiffure, hair, hairstyle, boucles, curls)

Accroche propre : **Prépare-toi avec moi** (`beauty-get-ready`) — Le créateur se prépare face caméra en parlant au spectateur (GRWM). Exemple : GRWM pour un premier rendez-vous. / *Get ready with me* — The creator gets ready on camera while talking to the viewer (GRWM).

### Musique — Music (`music`)

Sujets : Reprises (`covers` : reprise, cover, version) ; Production (`production` : beat, prod, mix, mastering, daw, ableton, fl studio, production) ; Instrument (`instrument` : guitare, piano, batterie, basse, guitar, drums, bass) ; Sortie (`release` : nouveau son, sortie, single, album, clip, new song, out now)

Accroche propre : **Le refrain d'abord** (`music-drop`) — Le passage le plus fort du morceau dès la première seconde. Exemple : (le drop, puis « comment je l'ai fait ») / *Drop first* — The strongest part of the track from the first second.

### Jeux vidéo — Gaming (`gaming`)

Sujets : Astuces de jeu (`tips` : astuce, build, stratégie, tips, strategy, guide) ; Actualité du jeu (`news` : sortie, trailer, mise à jour, patch, release, update) ; Moments de partie (`clips` : clip, kill, victoire, top 1, clutch, win, ranked) ; Rétro (`retro` : rétro, retro, nintendo, ps1, snes, n64)

Accroche propre : **Action décisive** (`gaming-clutch`) — Le moment le plus fou de la partie, montré tout de suite. Exemple : 1 contre 4, 2 PV restants. / *Clutch moment* — The game's wildest moment, shown right away.

### Animation / 3D — Animation / 3D (`animation-3d`)

Sujets : Fabrication (`process` : blender, modélisation, rendu, rig, modeling, render, process) ; Court métrage (`short-film` : court métrage, épisode, histoire, short film, episode, story) ; Personnages (`characters` : personnage, mascotte, character, mascot) ; Outils (`tools` : tuto blender, addon, plugin, logiciel, software, tool)

Accroche propre : **De l'ébauche au rendu** (`animation-wip-to-final`) — Le passage du fil de fer ou de la maquette au rendu final, en quelques secondes. Exemple : (gris → textures → lumière → rendu) / *Wireframe to final* — The jump from wireframe or blockout to final render, in seconds.
