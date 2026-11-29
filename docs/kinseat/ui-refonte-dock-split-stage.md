# Mission : Refonte UI/UX complète de Kinseat Hôte et Kinseat Client (Architecture « Dock & Split-Stage »)

Tu dois refondre entièrement l'interface graphique de **Kinseat Hôte** (`app/kinseat`) et de **Kinseat Client** (`app/kinseat-client`, y compris l'overlay `Alt+K` dans `stream_panel.rs`) en Rust avec **`egui 0.32.3` / `eframe 0.32.3`**.

⚠️ **Règle absolue** : Ne casse aucune logique métier, aucun appel IPC (`kinseat-ipc`), aucune règle de sécurité, aucun raccourci clavier existant (`Échap` ferme/annule les modales, `Entrée` valide l'action principale non destructrice, `Alt+K` ouvre/ferme l'overlay en flux, `F11` plein écran), ni les modes démonstration (`scripts/ui-screenshots.sh`). Respecte strictement l'option de mouvement réduit (`reduced` / animations réduites) partout.

---

## 1. Direction Artistique & Design System unifié (Hôte + Client)

Applique exactement la même palette et les mêmes tokens dans `app/kinseat/src/theme.rs` et `app/kinseat-client/src/theme.rs` :

### Palette de couleurs (`Color32::from_rgb`)
- `TITLEBAR` : `#08090c` (`0x08, 0x09, 0x0c`)
- `CANVAS` (fond principal) : `#0c0d11` (`0x0c, 0x0d, 0x11`)
- `PANEL` (dock, panneaux latéraux, cartes principales, modales) : `#14161c` (`0x14, 0x16, 0x1c`)
- `SURFACE` (surfaces surélevées, cartes sélectionnées, champs, tuiles stats) : `#1b1e27` (`0x1b, 0x1e, 0x27`)
- `HOVER` : `#222633` (`0x22, 0x26, 0x33`)
- `BORDER` : `#252935` (`0x25, 0x29, 0x35`)
- `BORDER_STRONG` : `#363c4e` (`0x36, 0x3c, 0x4e`)
- `PRIMARY` (texte principal) : `#f4f4f6` (`0xf4, 0xf4, 0xf6`)
- `SECONDARY` (texte secondaire) : `#9ca3af` (`0x9c, 0xa3, 0xaf`)
- `FAINT` (légendes, métadonnées discrètes) : `#6b7280` (`0x6b, 0x72, 0x80`)
- `ACCENT` (action principale, sélection active) : `#38bdf8` (`0x38, 0xbd, 0xf8`)
- `ACCENT_SOFT` : `ACCENT` à 14 % d'opacité (`from_rgba_unmultiplied(0x38, 0xbd, 0xf8, 36)`)
- `ACCENT_BORDER` : `ACCENT` à 45 % d'opacité (`from_rgba_unmultiplied(0x38, 0xbd, 0xf8, 115)`)
- `ON_ACCENT` (texte sur bouton accent) : `#051923` (`0x05, 0x19, 0x23`)
- `OK` : `#10b981` (`0x10, 0xb9, 0x81`) + `OK_SOFT` (14 % alpha)
- `WARN` : `#f59e0b` (`0xf5, 0x9e, 0x0b`) + `WARN_SOFT` (13 % alpha) + `WARN_BORDER` (40 % alpha)
- `ERR` : `#f43f5e` (`0xf4, 0x3f, 0x5e`) + `ERR_SOFT` (14 % alpha)
- `INFO` : `#818cf8` (`0x81, 0x8c, 0xf8`)
- `MEMBERS` : conserver les 6 couleurs stables par hash du nom (`member_color`), utilisées en teinte de fond à 18–22 % d'opacité + texte plein.

### Typographie, géométrie & identité
- **Titres** : `Segoe UI Semibold` sous Windows (`title_family()`), proportionnelle sinon.
- **Chiffres techniques** : utiliser `FontFamily::Monospace` systématiquement pour toutes les données numériques/techniques (résolutions `1920×1080 · 60 i/s`, latence `11 ms`, débit `28 Mb/s`, pourcentages CPU/GPU/VRAM, compte à rebours `04:11`, adresses IP, codes PIN, numéros de session `n° 3`).
- **Rayons (`CornerRadius`)** :
  - Cartes / Inspecteur / Modales / Tiroir `Alt+K` : `14` à `16` px
  - Boutons / Tuiles internes / Champs : `8` à `10` px
  - Pastilles d'état et filtres joueurs : `99` (pill)
- **Emblème Kinseat** : 2 pilules verticales cyan (`ACCENT` à droite, `ACCENT` à 65 % d'opacité à gauche, légèrement plus courte).
- **Avatars monogrammes** : remplacer les anciennes silhouettes bonhomme par des **avatars circulaires à initiales (2 lettres majuscules)** sur fond `member_color` (20 % alpha), texte `member_color`, entourés d'un **double anneau d'état** (espace de `2 px` couleur `PANEL`, puis anneau `1.5 px` couleur `OK` si en jeu, `WARN` si préavis actif, `BORDER` si prêt/inactif).

---

## 2. Système d'animations `egui` (à centraliser dans `theme.rs`)

Crée des helpers réutilisables dans `theme.rs` (Hôte et Client) basés sur `ctx.animate_value_with_time` / `ctx.animate_bool_with_time` et `ctx.request_repaint()` pendant les transitions. Si `reduced_motion` est actif, renvoie directement `1.0` (ou `0.0`) sans interpolation :

1. **Courbes d'easing** :
   - `ease_out_cubic(t: f32) -> f32` : `1.0 - (1.0 - t).powi(3)`
   - `ease_out_back(t: f32) -> f32` (léger ressort pour les pop-ups) : `1.0 + 2.70158 * (t - 1.0).powi(3) + 1.70158 * (t - 1.0).powi(2)`
2. **Transition de page / onglet (`240 ms`)** :
   - À chaque changement de page/écran, animer `t: 0.0 -> 1.0` (`ease_out_cubic`) : fondu d'opacité (`ui.multiply_opacity(t)`) + léger glissement vertical (`(1.0 - t) * 10.0 px` vers le haut).
3. **Transition du panneau Inspecteur Split-Stage (`220 ms`)** :
   - À chaque changement d'élément sélectionné (place, PC hôte, membre, jeu), animer l'apparition du panneau droit : fondu `0.0 -> 1.0` + glissement horizontal `(1.0 - t) * 14.0 px` depuis la droite.
4. **Pop-ups / Modales animées (`260 ms` entrée / `170 ms` sortie)** :
   - Voile d'arrière-plan sombre (`rgba(0,0,0,0.58 * alpha)`) qui apparaît/disparaît en fondu.
   - Fenêtre modale qui entre avec `ease_out_back` : translation verticale `(1.0 - t) * 16.0 px` + opacité + léger effet d'échelle visuelle sur le cadre (`PANEL`, bordure `BORDER_STRONG`, rayon `16 px`).
   - À la fermeture (`Échap`, bouton Annuler ou clic sur le voile), jouer l'animation de sortie (`170 ms`) avant de détruire l'état de la modale.
5. **Notifications Toast glissées (`280 ms`)** :
   - Pour les demandes d'accès réseau local côté Hôte et les confirmations d'actions : carte flottante en bas à droite (`egui::Area` en `Order::Foreground`) qui glisse depuis la droite (`translateX 36px -> 0`) avec bouton `Examiner` (ouvre la modale d'appairage) et `Ignorer`, ou auto-fermeture après 3 s pour les toasts d'info.
6. **Tiroir latéral `Alt+K` (`260 ms`)** :
   - Glissement horizontal depuis le bord droit (`translateX 340px -> 0`) à l'ouverture et inverse à la fermeture.
7. **Micro-interactions** :
   - Survol de carte (`card_hover`) : élévation `-2.5 px` + éclaircissement subtil de bordure (`180 ms`).
   - Pastilles d'état actives (`Joue`, `En ligne`, `Service actif`, étape d'appairage en cours) : pulsation douce (`pulse()`).
   - Interrupteurs toggle (ex: *Partir de la sauvegarde hôte* dans Bibliothèque) : bille qui glisse horizontalement de gauche à droite (`180 ms`) avec interpolation de couleur `SURFACE -> OK`.

---

## 3. Spécification détaillée — Kinseat Hôte (`app/kinseat/src/`)

### A. Navigation : Mini-Dock d'icônes à gauche (`64 px` de large)
Remplace la grande barre latérale texte actuelle dans `main.rs` par un **mini-dock vertical fixe de `64 px`** (fond `PANEL`, bordure droite `BORDER`) :
- **Haut** : emblème Kinseat (2 pilules cyan).
- **Milieu** : boutons carrés `40×40 px` (rayon `12 px`) avec icônes vectorielles dessinées proprement au `Painter` (traits `1.8 px`, `Stroke`) et infobulle (`.on_hover_text(...)`) pour :
  1. `Vue d'ensemble` (grille 2×2)
  2. `Places` (moniteur)
  3. `Membres` (utilisateurs)
  4. `Appareils` (PC + mobile)
  5. `Bibliothèque` (manette)
  6. `Paramètres` (engrenage)
  - État actif : fond `ACCENT_SOFT`, icône `ACCENT`, bordure `1 px ACCENT_BORDER`.
  - État inactif : transparent, icône `FAINT`, survol `SURFACE`.
- **Bas** : voyant circulaire pulsant `OK` (ou `WARN`/`ERR` selon l'état du service) avec infobulle indiquant le statut du service local et la version.

### B. Vue d'ensemble (`overview.rs`) — Architecture Split-Stage (7/12 gauche · 5/12 droite)
Divise la zone principale en **2 colonnes** (si la fenêtre est trop étroite `< 900 px`, empile les 2 colonnes verticalement) :

1. **Colonne gauche — Maître (~58 % de largeur)** :
   - **En-tête** : titre « Console de contrôle » + sous-titre « Cliquez sur une place pour l'inspecter en direct à droite » + bouton primaire `+ Place` (`ACCENT`, texte `ON_ACCENT`, rayon `8 px`).
   - **Liste compacte des places (cliquables)** :
     - Chaque ligne est une carte (`PANEL`, ou `SURFACE` + bordure `ACCENT` si sélectionnée) affichant :
       - Gauche : avatar monogramme (`36 px`), nom du joueur en gras + puce `PLACE N` en monospace (`CANVAS`), jeu en cours (ou *En attente de connexion*) en dessous.
       - Droite : résolution en monospace discret + **pastille d'état** (`● Joue` en `OK_SOFT`/`OK`, `● 04:11` en `WARN_SOFT`/`WARN` si préavis actif, `● Prêt` en `CANVAS`/`FAINT`).
     - En bas de la liste, si une place est libre : carte discrète en pointillés (`BORDER_STRONG`) « + Ajouter une place libre ».
   - **Bandeau « Charge PC hôte » (en bas de la colonne gauche)** :
     - Carte `PANEL` avec ligne d'en-tête (`Charge PC hôte` à gauche, résumé monospace `CPU 78% · GPU 62% · VRAM 6,2/10 Go` à droite).
     - **3 mini-courbes temps réel (sparklines)** côte à côte : **CPU**, **GPU**, **Encodeur** (historique glissant ~20–30 derniers échantillons stocké en mémoire dans l'état de l'app, tracé via `Painter::line` + polygone semi-transparent à 16 % d'opacité sous la courbe).
     - Si alerte ressource active : bandeau compact `WARN_SOFT` / `WARN_BORDER` juste dessous.

2. **Colonne droite — Inspecteur Live (~42 % de largeur)** :
   - Carte pleine hauteur (`PANEL`, bordure `BORDER`, rayon `16 px`), animée en `inspectorSlide` lors du changement de place sélectionnée :
     - **En-tête** : avatar monogramme + `Inspecteur · <Nom>` + nom de l'appareil associé + bouton icône `Aperçu` (œil) à droite.
     - **Vignette d'aperçu cliquable** (`hauteur ~145 px`, rayon `12 px`, fond dégradé subtil selon l'état/couleur du membre, bordure `BORDER`) affichant le jeu en cours (ou *Session en veille*), les specs monospace (`1920×1080 · 60 i/s · débit`), et un badge centré « Cliquer pour ouvrir l'aperçu complet » qui déclenche la modale `Aperçu`.
     - **Grille de télémétrie 2 colonnes** (tuiles `SURFACE`, rayon `8 px`) : `Latence flux` (ou état connexion) et `VRAM estimée` (ou budget profil), valeurs en monospace.
     - **Bandeau préavis actif** (uniquement si un préavis de fin tourne sur cette place) : fond `WARN_SOFT`, bordure `WARN_BORDER`, chrono monospace `⏱ Fin dans MM:SS` + bouton `Annuler`.
     - **Actions rapides en pied de panneau** (grille 2 colonnes, séparée par un trait `BORDER`) : bouton `Envoyer un message` (`SURFACE`) et bouton `Préavis 5 min` / `Annuler préavis` (`WARN_SOFT`, texte `WARN`).

### C. Autres pages Hôte (harmonisées sur la même DA)
- **Places (`views.rs`)**, **Membres**, **Appareils** : cartes `PANEL` (rayon `14 px`, bordure `BORDER`), avatars monogrammes avec anneau d'état, suppression totale des anciens cadres rectangulaires autour des résolutions (remplacés par du texte monospace propre), boutons `Aperçu` / `Fermer` / `Annuler` allégés.
- **Bibliothèque (`library.rs`)** : cartes `PANEL` avec badge source coloré (`ACCENT_SOFT` / `ACCENT` en monospace : `Steam`, `Epic`, `GOG`, `Manuel`), chemin en monospace `FAINT`, **interrupteur toggle animé** pour « Partir de la sauvegarde hôte », et **pastilles joueurs arrondies cliquables** (actif = plein `ACCENT` + texte `ON_ACCENT` + `✓`, inactif = `SURFACE` + bordure `BORDER` + texte `SECONDARY`).
- **Modales (`+ Nouvelle place`, `Aperçu`, `Demande d'accès` dans `join.rs` / `main.rs`)** : toutes migrées vers le wrapper de modale animée (voile fondu + carte ressort `PANEL` / `BORDER_STRONG`, rayon `16 px`). Dans `+ Nouvelle place`, afficher la barre de **Budget VRAM projeté** qui interpole sa largeur en douceur lors du choix du profil (*Éco / Équilibré / Qualité*).
- **Notification de demande d'accès** : lorsqu'une demande réseau local arrive, afficher le **toast glissé en bas à droite** avec bouton `Examiner` (ouvrant la modale animée `Demande d'accès`).

---

## 4. Spécification détaillée — Kinseat Client (`app/kinseat-client/src/`)

Applique exactement la même architecture **Mini-Dock (`64 px`) + Split-Stage** et la même DA obsidienne/cyan :

### A. Mini-Dock Client (`64 px` à gauche)
- Icônes vectorielles `40×40 px` en haut : `Découverte (Radar)`, `Appairage`, `Profil joueur`, `Mes jeux`, `Flux`.
- En bas : bouton `Paramètres` (engrenage, ouvre la modale animée ou vue Paramètres) + voyant réseau local pulsant (`OK`).
- Barre d'en-tête discrète (ou intégrée) affichant le logo Kinseat + badge `Client` (`ACCENT_SOFT`/`ACCENT`) et raccourcis utiles (`F11 : plein écran`).

### B. Les 5 écrans Client
1. **`Screen::Search` (01 · Découverte réseau local — Split-Stage 6/12 · 6/12)** :
   - *Gauche* : carte `PANEL` contenant le titre `01 / DÉCOUVERTE RÉSEAU LOCAL` + **radar circulaire animé** dessiné au `Painter` (3 cercles concentriques, secteur conique rotatif cyan faisant 1 tour en `3.6 s`, icône centrale écran dans un carré arrondi bordé `ACCENT`, points cliquables pour chaque PC trouvé avec onde `ping` animée autour du PC sélectionné). En pied de carte : compteur `N PC détectés` + bouton lien `Saisir une adresse IP` (ouvre modale ressort).
   - *Droite* : liste des PC disponibles (`PANEL` / `SURFACE` + bordure `ACCENT` sur le sélectionné, badge `En ligne`, IP + latence en monospace) + **carte Inspecteur CTA** en bas avec récapitulatif et bouton pleine largeur `Demander l'accès à <Nom> →` (`ACCENT`).
2. **`Screen::Pair` / `Screen::Waiting` (02 · Demande d'accès)** :
   - Carte centrée `PANEL` avec **stepper vertical en 3 étapes** :
     1. Connexion au PC (canal chiffré établi)
     2. Validation sur le PC hôte (en surbrillance `SURFACE` + `ACCENT_BORDER` + point pulsant)
     3. Appairage sécurisé (certificat unique)
   - Bouton `← Annuler (Échap)` en bas.
3. **`Screen::Members` + `Screen::Pin` (03 · Profil joueur — Split-Stage 6/12 · 6/12)** :
   - *Gauche* : liste des profils/places disponibles (avatar monogramme avec double anneau, icône cadenas si protégé par PIN, dernier jeu, résolution en monospace).
   - *Droite (Inspecteur de connexion)* :
     - Si la place n'a pas de code PIN : état `● Session prête`, rappel d'isolation des sauvegardes/manettes, bouton pleine largeur `Ouvrir l'espace de <Nom> →`.
     - Si la place a un code PIN à 4 chiffres : **4 cases PIN** en monospace (bordure `ACCENT` dès que remplies) + **pavé numérique 3×4 cliquable** (`1–9`, `⌫`, `0`, `OK`) fonctionnant aussi au clavier physique.
4. **`Screen::Home` (04 · Bibliothèque joueur — Split-Stage 7/12 · 5/12)** :
   - *Gauche* : en-tête `ESPACE DE <NOM>` + pastille état manette (`● Manette détectée` en `OK_SOFT`/`OK`), puis **grille 2 colonnes de tuiles de jeux** (bandeau supérieur dégradé coloré + badge source `Steam`/`Epic`/`Manuel`/`Windows`, titre du jeu, métadonnée discrète).
   - *Droite (Inspecteur de lancement)* : bannière haute du jeu sélectionné, tableau récapitulatif propre (`Sauvegardes`, `Contrôleur`, `Qualité flux` en monospace), gros CTA `▶ Lancer <Jeu>` (`ACCENT`) + bouton secondaire `Régler qualité & audio`.
5. **`Screen::Stream` + Overlay `Alt+K` (`stream_panel.rs`)** :
   - Refondre `stream_panel.rs` en **tiroir latéral droit animé** (`largeur 340 px`, marge `12 px` des bords, rayon `16 px`, fond `rgba(20, 22, 28, 0.94)`, bordure `BORDER_STRONG`) glissant depuis la droite à l'ouverture/fermeture :
     - **En-tête** : emblème Kinseat cyan + `Kinseat · Session` + pastille latence monospace (`OK_SOFT`/`OK`).
     - **Grille compacte 2×2** (`SURFACE`, bordure `BORDER`, rayon `10 px`) : `Place`, `PC hôte`, `Durée`, `Profil` (labels `FAINT` 10 px, valeurs `PRIMARY` monospace).
     - **Tuile Manettes** sur toute la largeur si disponible.
     - **Actions rapides** : boutons pleine largeur alignés gauche/droite avec le libellé à gauche et le raccourci monospace `FAINT` à droite (`Libérer la souris` / `Alt+M`, `Plein écran / Fenêtré` / `F11`, `Coller le presse-papiers` / `Ctrl+V`, `Réduire`).
     - **Pied de tiroir** : bouton principal `Reprendre le jeu (Alt+K)` (`ACCENT`) + bouton `Quitter le flux` (`ERR_SOFT`, texte `ERR`, bordure `ERR` à 35 %).

---

## 5. Plan d'exécution & Validation obligatoire

Procède par étapes propres et vérifiables :
1. Mettre à jour `theme.rs` (palette B + helpers d'easing, animations modales/pages/inspecteur, avatars monogrammes, icônes vectorielles `Painter`, sparklines) dans `app/kinseat` et `app/kinseat-client`.
2. Migrer l'architecture de navigation vers le Mini-Dock (`64 px`) et le Split-Stage dans `app/kinseat` (`main.rs`, `overview.rs`, `views.rs`, `library.rs`, `join.rs`).
3. Migrer l'architecture de `app/kinseat-client` (`main.rs`, `join.rs`, `settings.rs`, `stream_panel.rs`).
4. Vérifier que tout compile et passe sans erreur ni warning :
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets`
   - `cargo test --workspace`
5. Si disponible dans l'environnement, régénérer et vérifier les captures en mode démonstration (`scripts/ui-screenshots.sh`).