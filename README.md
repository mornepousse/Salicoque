# Salicoque

![](assets/icone.png)

Cinq jeux de solitaire (Klondike, Spider, FreeCell, Pyramid, TriPeaks) avec
5 000 niveaux par jeu, défis du jour, carrière, succès et statistiques.
La salicoque est un vieux nom normand de la crevette.

## Jouer

- **Dans le navigateur** : <https://mornepousse.github.io/Salicoque/>
  (la progression reste dans le navigateur utilisé).
- **Linux** : télécharger l'[AppImage](https://github.com/mornepousse/Salicoque/releases/latest/download/Salicoque-x86_64.AppImage),
  la rendre exécutable et l'ouvrir
  (sous NixOS : `appimage-run Salicoque-x86_64.AppImage`).
- **NixOS / Nix** : `nix run github:mornepousse/Salicoque`, ou ajouter
  `github:mornepousse/Salicoque` comme entrée de flake et installer
  `packages.<système>.default`.
- **Windows** : télécharger [Salicoque-windows.exe](https://github.com/mornepousse/Salicoque/releases/latest/download/Salicoque-windows.exe)
  et l'ouvrir. Le programme n'est pas signé : Windows peut demander une
  confirmation.

La progression est dans `~/.local/share/salicoque` sous Linux et dans
`%APPDATA%\salicoque` sous Windows. Celle de l'ancien nom, « Patience », est
reprise au premier lancement.

## Construire

- `cargo run` : le jeu ; `cargo test` : règles, donnes gagnables et parties
  jouées à la souris.
- `paquets/appimage.sh` et `paquets/web.sh` : l'AppImage et la version web,
  dans `dist/`.
- `--screenshot <fichier.png>` : enregistre l'image de la fenêtre et quitte.
- `--icone assets` : redessine l'icône ; `--forge <fils> <échelle>
  assets/donnes.bin` : refait la réserve de donnes ;
  `--niveaux <fils> assets/niveaux.bin` : refait les 25 000 niveaux, tous
  vérifiés gagnables.

Une étiquette `v…` publie les fichiers à télécharger ; la branche `main` met à
jour la version web.

Code sous licence MIT. Polices : Young Serif et Hanken Grotesk (licence
OFL, dans `assets/fonts`).
Cartes, dos, tables et sons sont dessinés ou fabriqués par le programme.
Projet indépendant, sans lien avec Microsoft.
