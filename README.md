# Kinseat

**Un seul PC de jeu, plusieurs joueurs en même temps.**

Kinseat transforme un PC Windows puissant en console partagée pour la famille ou la maison : chaque joueur reçoit sa propre **place**, c'est-à-dire une session Windows à lui, avec son écran virtuel, son son, sa manette et ses jeux. Il y joue depuis un autre appareil (PC portable, mini-PC Windows x64/ARM64, Linux ou Mac) grâce au streaming, pendant que la personne assise devant le PC continue de l'utiliser normalement.

> Version actuelle : **0.3.28** (nouvelle interface, thèmes clair et sombre). Les installateurs sont sur la page des [versions (Releases)](https://github.com/HatiFlash/kinseat/releases). Kinseat est testé sur un laboratoire de machines virtuelles et sur un vrai PC familial ; les limites connues sont dans chaque note de version (voir [docs/release-notes/0.3.28.md](docs/release-notes/0.3.28.md)).

![Kinseat Hôte : les places et l'état du PC](docs/images/0.3.28/host-overview.jpg)
![Le même écran en thème sombre](docs/images/0.3.28/host-overview-sombre.jpg)
*Kinseat Hôte, en thème clair et en thème sombre : une carte par place, les ressources du PC à droite. (Captures prises en mode démonstration, données fictives.)*

---

## Ce que fait Kinseat

- **Plusieurs joueurs sur un seul PC** : plusieurs places simultanées, chacune dans sa propre session Windows, en parallèle de la console de l'hôte.
- **Rien à configurer pour le joueur** : il installe *Kinseat Client* (Windows x64, Windows ARM64, Linux ou macOS), trouve le PC automatiquement sur le réseau local, demande l'accès et joue.
- **L'hôte garde la main** : il accepte ou refuse les demandes d'accès, crée les membres et leurs places en un clic, choisit les jeux autorisés joueur par joueur, surveille les ressources et peut fermer une session avec préavis.
- **Isolation complète de chaque joueur** :
  - **manettes** : chaque manette va uniquement à la session de son joueur (ViGEmBus + HidHide), pas aux autres ni à la console ;
  - **sauvegardes** : un jeu lancé par Kinseat écrit dans un dossier propre au joueur grâce au moteur natif `Kinseat.GameFiles` — les sauvegardes de l'hôte ne sont jamais modifiées ;
  - **bureau** : le joueur ne voit que les jeux qu'on lui a autorisés ;
  - **sécurité des places** : un compte de place géré par Kinseat ne peut ouvrir ni les Paramètres, ni le Panneau de configuration, ni regedit, ni les réglages réseau, ni les outils système, ni arrêter le PC par les menus (en 0.3.22 : durcissement réversible des droits d'arrêt machine et relocalisation des 4 raccourcis publics Kinseat/HidHide vers une sauvegarde administrateur, restaurés à la désinstallation — qualification finale en attente ; le Gestionnaire des tâches reste permis pour fermer un jeu figé) — voir [docs/kinseat/securite-places.md](docs/kinseat/securite-places.md) ;
  - **Steam** : prise en charge d'une instance Steam isolée par joueur (`Kinseat.SteamLauncher` / `Kinseat.SteamHook`).
- **Bibliothèque de jeux centralisée** : détection automatique de Steam, Epic, GOG, EA, Ubisoft, des émulateurs, des navigateurs et de la bureautique, ou ajout manuel d'un programme, avec autorisation joueur par joueur et copie initiale optionnelle de la sauvegarde hôte.
- **Ressources maîtrisées** : processeur, carte graphique, mémoire vidéo (VRAM), encodeur (NVENC/AMF) et RAM sont surveillés en continu avec barres de progression et alertes contextuelles ; un profil graphique et un budget VRAM sont proposés dès la création d'une place.
- **Clair ou sombre** : un bouton dans la barre du haut change de thème, dans l'Hôte et dans le Client.

## Comment ça marche

```
PC hôte (Kinseat Hôte — Windows x64)
├── Console de l'hôte  → la personne devant le PC
├── Place « Camille »  → session Windows + écran virtuel + Apollo → Kinseat Client (Windows / Linux / Mac)
└── Place « Yanis »    → session Windows + écran virtuel + Apollo → Kinseat Client (portable / mini-PC)
```

1. **Kinseat Hôte** s'installe sur le PC de jeu. Il installe et pilote les composants nécessaires : serveur de streaming Apollo, écran virtuel, pilotes de manette virtuelle et d'isolation (ViGEmBus, HidHide), multi-session Windows.
2. Pour chaque membre, Kinseat crée un compte Windows dédié (sans droits administrateur) et une **place**, qui démarre sa session et son serveur de streaming.
3. **Kinseat Client** s'installe sur l'appareil du joueur, sans droits administrateur. Il détecte le PC sur le réseau local, demande l'accès avec suivi animé de l'appairage, puis ouvre le flux avec Moonlight (inclus sur Windows x64).

## Le parcours en images

### 1. Le joueur trouve le PC et demande l'accès

![Client : recherche du PC sur le réseau local](docs/images/0.3.28/client-search.jpg)
*Le Client trouve le PC Kinseat du réseau local ; le joueur demande l'accès.*

![Client : demande en attente de réponse](docs/images/0.3.28/client-waiting.jpg)
*La demande reste en attente tant que l'hôte ne l'a pas acceptée.*

### 2. L'hôte reçoit la demande et attribue une place

![Hôte : demande d'accès d'un appareil](docs/images/0.3.28/host-join.jpg)
*L'accès n'est accordé que par un clic explicite sur « Accepter » : la touche Entrée ne suffit pas.*

### 3. L'hôte choisit les jeux de chaque joueur

![Hôte : l'écran d'applications d'un joueur](docs/images/0.3.28/host-library.jpg)
*Comme un écran de téléphone : un clic ajoute ou retire un jeu, un émulateur, un navigateur ou une application.*

### 4. Le joueur joue

![Client : code PIN](docs/images/0.3.28/client-pin.jpg)
*Le code PIN du joueur, facultatif.*

![Client : accueil en thème sombre](docs/images/0.3.28/client-home-sombre.jpg)
*L'accueil du Client, en thème sombre.*

![Client : menu en jeu](docs/images/0.3.28/client-menu.jpg)
*Pendant le jeu, **Alt+K** ouvre ce menu par-dessus le flux : statistiques, libérer la souris, plein écran, coller le presse-papiers, réduire, quitter.*

## Les autres pages de Kinseat Hôte

### Une place

![Hôte : page d'une place](docs/images/0.3.28/host-seats.jpg)
*Voir l'écran, prévenir le joueur avant la fin de sa session, régler l'image ou le démarrage.*

### Membres

![Hôte : membres](docs/images/0.3.28/host-members.jpg)
*Un membre sans place se voit proposer « Créer sa place ».*

### Appareils

![Hôte : appareils associés](docs/images/0.3.28/host-devices.jpg)
*Les appareils reconnus pour chaque place, et l'association avec un code.*

### Paramètres

![Hôte : paramètres](docs/images/0.3.28/host-settings.jpg)
*Mises à jour, ouverture avec Windows, thème, fluidité, mémoire vidéo gardée pour l'hôte, allumage à distance.*

Dans toutes les fenêtres de dialogue, **Échap** annule et **Entrée** valide l'action principale (jamais une action destructrice comme Supprimer ou Retirer, ni l'acceptation d'une demande d'accès).


## Installation

Téléchargez les installateurs depuis la page des [versions (Releases)](https://github.com/HatiFlash/kinseat/releases) :

| Fichier | Plateforme / Rôle | Droits |
|---|---|---|
| `Kinseat-Host-Setup-<version>.exe` | **PC hôte** — Windows 10/11 x64 | administrateur (une seule demande) |
| `Kinseat-Client-Setup-<version>.exe` | **Client** — Windows x64 (Moonlight intégré) | utilisateur normal |
| `Kinseat-Client-Setup-<version>-arm64.exe` / `.zip` | **Client** — Windows ARM64 (installateur ou portable) | utilisateur normal |
| `kinseat-client_<version>_amd64.deb` / `_linux-x64.tar.gz` | **Client** — Linux x64 (Debian 12 / Ubuntu 22.04 et plus récents, ou portable) | utilisateur normal |
| `Kinseat-Client-<version>-macos-arm64.tar.gz` / `-x64.tar.gz` | **Client** — macOS Apple Silicon & Intel (`.app`) | utilisateur normal |

Vérifiez les fichiers avec `SHA256SUMS`, publié avec chaque version et signé (`SHA256SUMS.sig`) depuis la 0.3.25. Pour mettre à jour depuis la 0.3.24 ou une version antérieure, installez la nouvelle version par-dessus l'ancienne, sans désinstaller d'abord. À partir de la 0.3.25, Kinseat cherche les nouvelles versions à chaque ouverture et propose un bouton **Mettre à jour** dans Paramètres (Hôte et Client, sous Windows).

### Configuration recommandée pour le PC hôte

- Windows 11 Pro / Entreprise (ou Windows 10 Pro récent), 64 bits *(Windows Famille n'est pas pris en charge pour les sessions simultanées)*.
- Une carte graphique avec encodeur matériel (NVIDIA NVENC ou AMD AMF) et assez de mémoire vidéo pour chaque place.
- Au moins 4 cœurs et 4 Go de mémoire vive par place en plus de la console de l'hôte.
- Réseau local filaire ou Wi-Fi 5/6 de bonne qualité.

En cas de problème, les journaux à joindre sont décrits dans [docs/kinseat/journaux.md](docs/kinseat/journaux.md).

## Sécurité et respect du PC hôte

- Kinseat ne supprime jamais un compte qu'il n'a pas créé et ne modifie pas les fichiers de jeux ni les sauvegardes de l'hôte.
- Les places utilisent des comptes Windows dédiés sans privilèges administrateur. Un mot de passe « sans mot de passe » est en réalité aléatoire, chiffré via DPAPI (`SYSTEM`) et jamais affiché.
- La multi-session Windows n'est activée que si la version exacte de `termsrv.dll` est reconnue (empreinte SHA-256). Sinon, Kinseat affiche un échec clair au lieu de bricoler.
- Le canal d'administration local (`Kinseat.Admin.v1`) refuse explicitement tout accès réseau (`NetworkSid`), les diagnostics bloquent les liens symboliques et expurgent automatiquement les secrets connus, et l'accès client sur le réseau local exige l'acceptation explicite de l'hôte + un appairage à tentative unique.

## Limites connues

- Les captures de ce README sont prises en mode démonstration (données fictives).
- Version 0.3.22 : un compte ajouté comme place sans avoir été créé par Kinseat n'est pas protégé ; une place disposant d'attributions LSA directes ou membre de groupes privilégiés (`Administrators`, `Backup Operators`) reste non protégée (signalée en avertissement) ; un compte Microsoft, Entra ID ou domaine non encore connu sur la machine n'obtient le droit d'arrêt qu'après sa première connexion (≤ 60 s).
- Le partage de la carte graphique ne garantit pas une réservation stricte de mémoire vidéo par joueur : Kinseat surveille et prévient, il ne promet pas que tous les jeux lourds tourneront en même temps.
- Les jeux à anti-triche noyau ou à DRM strict peuvent refuser de tourner dans une session secondaire.
- Chaque version liste ses limites et ce qui a été réellement testé dans ses notes de publication.

## Pour les développeurs

| Dossier | Contenu |
|---|---|
| `src/Kinseat.Service` | service Windows (.NET 10) : places, sessions, manettes, bibliothèque, IPC d'administration |
| `src/Kinseat.Shared` | modèles et constantes partagés (.NET 10) |
| `src/Kinseat.SteamIsolation` | composant natif (C++) : isolation de Steam (`Kinseat.SteamHook`) et redirection des sauvegardes (`Kinseat.GameFiles`) |
| `src/Kinseat.Tests` | suite de tests unitaires et d'intégration (2 280 tests) |
| `app/kinseat` | application Kinseat Hôte (Rust, egui) |
| `app/kinseat-client` | Kinseat Client multi-plateformes (Rust, egui) et overlay `Alt+K` |
| `app/kinseat-setup`, `app/kinseat-client-setup` | installateurs Windows autonomes |
| `installer/`, `packaging/` | assemblage des installateurs Windows et paquets Linux/macOS |

Captures de toutes les pages en mode démonstration : `scripts/ui-screenshots.sh` (aussi produites à chaque CI dans l'artefact `ui-screenshots`).

Contrôles courants : `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` dans `app/`, et `dotnet test src/Kinseat.slnx`. La CI valide automatiquement `.NET 10`, `Rust`, `C++ (x64/x86)` et `PowerShell 5.1/7`.

## Licence

Licence : MIT pour Kinseat Hôte et le service, voir [LICENSE](LICENSE) (et GPL-3.0 pour `kinseat-client`, compatible avec Moonlight).

Kinseat s'appuie sur [Apollo](https://github.com/ClassicOldSong/Apollo), [Moonlight](https://moonlight-stream.org/), ViGEmBus et HidHide (Nefarius), ainsi que sur un pilote d'écran virtuel. Leurs mentions de licence sont regroupées dans `installer/licenses/THIRD-PARTY-NOTICES.txt`.
