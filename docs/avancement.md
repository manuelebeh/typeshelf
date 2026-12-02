# Avancement : ce qui reste à faire face à RightFont

Suivi du chantier lancé d'après « Typeshelf : ce qui reste à faire » (28 novembre 2026).
Ce fichier se met à jour **à chaque PR** : statut, ce qui n'est pas fait, ce qu'il reste à vérifier.

Dernière mise à jour : 2 décembre 2026.

## Légende

| Statut | Sens |
|---|---|
| ✅ Fait | Fusionné dans `main` |
| 🔵 En revue | PR ouverte, pas encore fusionnée |
| ⬜ À faire | Pas commencé |
| ⚠️ Partiel | Fait en partie : voir « Pas fait » |

## Règles de livraison

- Une branche et une PR par point, depuis `main`, commits conventionnels en anglais, sans mention de Claude ni d'Anthropic.
- Avant chaque PR : `cargo fmt --check`, `cargo clippy --all-targets` (aucun avertissement), `cargo test`, `npm run build`, `npm run i18n:check`.
- Toute commande Tauri nouvelle a son pendant dans `src/dev/mock.ts` et ses textes dans `src/locales/fr.ts`.
- Le push par SSH échoue dans l'environnement de l'assistant : push en HTTPS avec le jeton de `gh`.

## Aperçu et liste

| # | Point | Statut | PR | Vérifié | Pas fait / à vérifier |
|---|---|---|---|---|---|
| 1 | Parcours des styles au survol | ✅ Fait | #54 | Aperçu navigateur (Arial : Regular, Italic, Bold selon la position) | Rien |
| 2 | Caractères manquants marqués | ✅ Fait | #55 | Test Rust sur Arial ; aperçu navigateur (liste et panneau d'infos) | Pas de marque dans l'aperçu « dans votre design » (texte du document). Aperçu dans l'écriture propre à la police : non fait |
| 3 | Colonnes de la vue liste au choix | ⚠️ Partiel | #56 | Aperçu navigateur (menu, glisser, lignes de styles) | Tri par format, créateur, version… non fait (seuls date d'ajout, dernière utilisation et nombre de styles trient) |
| 4 | Contours des glyphes | ✅ Fait | #57 | Test Rust sur Arial ; aperçu avec un contour de démonstration | **À essayer dans l'app Tauri** : vrais contours TrueType et CFF, police variable |

## Sources et formats

| # | Point | Statut | PR | Vérifié | Pas fait / à vérifier |
|---|---|---|---|---|---|
| 5 | Google Fonts : mises à jour et espace disque | 🔵 En revue | #58 | 128 tests Rust (remplacement sur place sur une copie d'Arial) ; aperçu navigateur avec données de démonstration | **Jamais essayé avec le vrai Google** (téléchargement, réactivation par le système). Bouton « Afficher le dossier » non fait. Tri par tendance et choix statique ou variable : non faits |
| 6 | Source Adobe Fonts (lecture du cache Creative Cloud) | ⬜ À faire | | | À vérifier d'abord : chemins du cache `livetype` sur macOS et Windows, fichiers cachés. Garde-fou de licence : ces polices ne sont jamais copiées |
| 7 | Bibliothèques de polices d'icônes recherchables | ⬜ À faire | | | Dépend du point 4 (`glyph_outline`) |
| 8 | Polices Mac classiques (valises, `.dfont`) | ⬜ À faire | | | À vérifier : lecture du fork de ressources, copie à l'import qui garde le fork |
| 9 | Type 1 | ⬜ À faire | | | Dépend du point 8. Activation Windows par `.pfm\|.pfb`, support macOS à tester |
| – | WOFF et WOFF2 | ⬜ À faire | | | Mentionné par le PDF, absent du plan : décision à prendre (lire, ou continuer à refuser) |

## Plugins

Aucune de ces apps n'est installée sur la machine de développement : chaque PR contiendra une liste de tests manuels, et aucun plugin ne pourra être exécuté par l'assistant.

| # | Point | Statut | PR | À vérifier d'abord |
|---|---|---|---|---|
| 10 | InCopy (et application dans InDesign) | ⬜ À faire | | Le plugin InDesign lui-même n'a jamais tourné dans InDesign |
| 11 | Premiere Pro | ⬜ À faire | | Ce que l'API UXP de Premiere expose sur les polices |
| 12 | QuarkXPress | ⬜ À faire | | Ce que l'API JavaScript de QuarkXPress permet |
| 13 | Apps pilotées par script sur macOS (Pages, Keynote, Numbers, Pixelmator Pro, Office) | ⬜ À faire | | Permission Apple Events, ce que chaque app expose |
| 14 | Office sous Windows (COM) | ⬜ À faire | | |
| 15 | Affinity | ⬜ À faire | | Existence d'une API de script. Sinon : limite notée dans le README |

## Confort et distribution

| # | Point | Statut | PR | À vérifier d'abord |
|---|---|---|---|---|
| 16 | Raccourcis d'action, liste, raccourci global | ⬜ À faire | | |
| 17 | Icône de barre de menus, ouverture à la connexion | ⬜ À faire | | Comportement à la fermeture : l'API des plugins et les activations temporaires restent en vie |
| 18 | Migration depuis les autres gestionnaires | ⬜ À faire | | Formats exacts des bibliothèques à étudier sur de vrais exemplaires |
| 19 | Guide de premier lancement | ⬜ À faire | | Après les points 17 et 18 |
| 20 | Réglages d'entreprise | ⬜ À faire | | Après le point 17. Profil MDM, registre Windows, fichier `/etc` |
| 21 | Installation des plugins sur Linux | ⬜ À faire | | Seul Figma a un sens sous Linux |
| 22 | Langues de l'interface (14 en plus) | ⬜ À faire | | En dernier. Traductions faites par l'assistant : **à faire relire par des locuteurs natifs** |

## À vérifier à la main dans l'application (hors aperçu navigateur)

L'aperçu de développement (`npm run dev`) utilise des données de démonstration : il ne lit pas les fichiers de polices et ne parle ni à Google ni au système.

- [ ] Point 2 : marques sur une vraie bibliothèque, avec une police sans caractères non latins
- [ ] Point 4 : contours d'une police TrueType, d'une police CFF et d'une police variable
- [ ] Point 5 : « Mettre à jour » sur une famille Google réellement active, puis vérifier qu'elle reste active
- [ ] Plugins InDesign et Figma : jamais essayés dans leur application

## Hors plan, à noter

- Photoshop et After Effects appliquent la police au calque entier, pas à la sélection de caractères.
- Les builds ne sont pas signés (signature et mises à jour automatiques : « avant toute diffusion large »).
- Publier le plugin Figma : il s'importe aujourd'hui depuis un manifeste.
- Une police absente n'est trouvée sur Google Fonts que si le début de son nom PostScript correspond au nom de la famille.
- Classification fine et nouveaux filtres, comparaison de polices, sélection multiple et collections imbriquées : hors de ce chantier (voir le PDF d'origine).
