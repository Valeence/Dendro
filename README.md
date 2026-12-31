<img src="shared/brand/icon-256.png" width="88" alt="">

# Dendro

Dendro assombrit tes écrans et installe les modules dont tu as besoin, sous Windows. Le premier est **Capture** : images, vidéos et GIF de ton écran.

**[Télécharger Dendro](https://github.com/Valeence/Dendro/releases/latest/download/Dendro-Setup.exe)** · Windows 10 ou 11, 64 bits · gratuit · [English](#english)

![La fenêtre de Dendro](docs/dendro.png)

## Ce que fait Dendro

- **Luminosité** : un filtre assombrit tous tes écrans, même en dessous du minimum de l’écran. `Ctrl+Alt+L` l’active ou le coupe.
- **Modules** : tu installes ce qui te sert, tu retires le reste, et tout s’utilise dans la même fenêtre.
- **Capture** : capture ou filme une zone ou tout l’écran, annote, monte tes vidéos, exporte en GIF, compresse et retrouve une image grâce au texte qu’elle contient. Tes fichiers restent sur ton ordinateur, sauf si tu choisis Google Drive, Discord ou Dendro Studios.

## Installer Dendro

1. **Télécharge** [Dendro-Setup.exe](https://github.com/Valeence/Dendro/releases/latest/download/Dendro-Setup.exe). Si le navigateur hésite, choisis de conserver le fichier.
2. **Ouvre-le.** Windows affiche sans doute « Windows a protégé votre ordinateur ». Clique sur **Informations complémentaires**, puis sur **Exécuter quand même**.
3. **Choisis Capture** dans la page Modules de Dendro, puis clique sur **Installer**.

### Pourquoi Windows affiche ce message

Dendro n’est pas signé avec un certificat payant, donc Windows ne connaît pas son auteur. Le message ne dit pas qu’un virus a été trouvé, mais il ne garantit rien non plus : télécharge Dendro uniquement depuis cette page. Son code est public, et les mises à jour comme les modules sont vérifiés avec la clé de Dendro avant d’être installés.

Sur certains PC sous Windows 11, le **Contrôle intelligent des applications** (Smart App Control) bloque Dendro sans proposer de continuer. Il n’accepte pas d’exception pour une seule application : tant qu’il est activé, Dendro ne peut pas fonctionner. Le couper retirerait une protection à tout le PC, donc ne le fais pas seulement pour Dendro.

## Utiliser Dendro

**Où est passée la fenêtre ?** Quand tu la fermes, Dendro reste ouvert près de l’horloge. Clique sur son icône pour le retrouver, si besoin derrière la petite flèche **^**. Pour le quitter, fais un clic droit sur l’icône, puis **Quitter Dendro**.

**Les raccourcis de Capture** fonctionnent partout, et tu peux les changer :

| Raccourci | Action |
| --- | --- |
| `Ctrl+Alt+C` | Capturer une zone |
| `Alt+Shift+5` | Capturer l’écran |
| `Ctrl+Alt+V` | Filmer une zone |
| `Alt+Shift+6` | Filmer l’écran |

**Mettre à jour.** Dendro cherche lui-même les nouvelles versions. Ouvre **Mises à jour**, puis clique sur **Mettre à jour**, ou sur **Tout mettre à jour** s’il y en a plusieurs.

**Désinstaller.** Dans les paramètres de Windows, ouvre **Applications**, trouve Dendro et choisis **Désinstaller**. Les modules partent avec lui. Tes captures restent dans leur dossier, `Images\Dendro Capture` si tu ne l’as pas changé. Coche **Supprimer les données de l’application** pour effacer aussi les réglages.

**Un problème ?** [Décris-le ici](https://github.com/Valeence/Dendro/issues/new) : ce que tu faisais, ce qui s’est passé, et la version affichée en bas des **Préférences**. La page est publique et demande un compte GitHub.

## English

Dendro dims your screens and installs the modules you need, on Windows 10 or 11, 64-bit. The first one is **Capture**: screenshots, recordings and GIFs, with editing and text search.

1. **Download** [Dendro-Setup.exe](https://github.com/Valeence/Dendro/releases/latest/download/Dendro-Setup.exe).
2. **Open it.** Windows will probably say “Windows protected your PC”, because Dendro is not signed with a paid certificate. Click **More info**, then **Run anyway**. Smart App Control, on some Windows 11 computers, blocks Dendro with no way to continue.
3. **Choose Capture** on the Modules page, then click **Install**.

When you close the window, Dendro stays next to the clock. Right-click its icon to quit. New versions appear under **Updates**. To uninstall, open **Apps** in the Windows settings: modules are removed, your captures stay in their folder. Something wrong? [Report it here](https://github.com/Valeence/Dendro/issues/new).

## Développer et publier

| Dossier | Contenu |
| --- | --- |
| `src`, `src-tauri` | Dendro : la page et le programme |
| `modules/capture` | Capture, un programme à part que Dendro télécharge et ouvre |
| `link` | Ce que Dendro et ses modules se disent |
| `shared` | Ce que leurs pages ont en commun |
| `scripts` | Construction, vérification et publication |

### Développer

Il faut [Node.js](https://nodejs.org) 24.2 ou plus récent et [Rust](https://rustup.rs), puis `npm ci`. Sous Windows, ajoute les [outils de compilation C++](https://v2.tauri.app/fr/start/prerequisites/#windows).

| Commande | Effet |
| --- | --- |
| `npm run dev`, `npm run dev:capture` | Prépare une page seule, à ouvrir dans le navigateur, même sur Mac |
| `npx tauri dev` | Lance Dendro sous Windows |
| `npm test` | Vérifie les types et lance tous les tests |
| `npm run build` | Construit tout dans `release` sous Windows, avec une clé d’essai |
| `npm run feed` | Propose les modules de `release` au Dendro construit avec eux |

### Avant la première publication

1. **La clé.** `TAURI_SIGNING_PRIVATE_KEY` est la clé privée, sans mot de passe, qui correspond à la clé publique de `src-tauri/tauri.conf.json`. Ajoute-la aux secrets du dépôt, avec le chemin de ton fichier :

   ```sh
   gh secret set TAURI_SIGNING_PRIVATE_KEY --repo Valeence/Dendro < chemin/de/la/cle
   ```

   Garde deux copies hors de cet ordinateur, par exemple dans un gestionnaire de mots de passe et sur une clé USB rangée. GitHub ne la rend jamais. Si elle est perdue, les Dendro déjà installés ne pourront plus se mettre à jour. Si elle est volée, quelqu’un d’autre pourra signer à ta place.

2. **FFmpeg.** Capture l’utilise pour les vidéos. Le programme et ses sources restent dans une version à part, qui ne devient jamais la dernière. Dans un dossier vide :

   ```sh
   gh release download ffmpeg-9.1-win64-1 --repo Valeence/Dendro-Capture --pattern ffmpeg.exe --pattern ffmpeg-9.1-sources.tar.gz
   shasum -a 256 -c <<'FIN'
   65270c1c76792b90381c3d26668a1e0a30fa0cf91428603338843f7fef619dd1  ffmpeg.exe
   61527d7a68fb448f228ccfeefee7b180e8e7c6bfe19d47214e372fcd1ba54819  ffmpeg-9.1-sources.tar.gz
   FIN
   gh release create ffmpeg-9.1-win64-1 ffmpeg.exe ffmpeg-9.1-sources.tar.gz --repo Valeence/Dendro --target main --prerelease --latest=false --title "FFmpeg 9.1" --notes "Le programme utilisé par Capture et ses sources. / The program used by Capture and its sources."
   ```

3. **La répétition.** Dans [Actions](https://github.com/Valeence/Dendro/actions/workflows/release.yml), lance **Dendro** sur `main` avec **Run workflow**. Tout est construit, installé, essayé puis désinstallé sur un Windows de GitHub, et rien n’est publié. Les fichiers restent cinq jours sur la page de l’exécution.

### Publier

Depuis `main`, une fois les changements envoyés :

```sh
npm run release -- 1.0.1 --dry-run           # montre ce qui serait publié
npm run release -- 1.0.1                     # publie Dendro
npm run release -- 1.0.1 --capture 1.0.1     # publie aussi une nouvelle version de Capture
```

La commande écrit les versions, crée le commit et le tag, puis les envoie. GitHub construit, essaie et publie : personne ne voit la nouvelle version avant que l’essai ait réussi. Si une étape échoue à cause de GitHub, relance-la avec **Re-run failed jobs**. Si le code est en cause, corrige-le et publie un numéro plus grand.

Sans `--capture`, les amis gardent le Capture qu’ils ont, et la commande signale les changements qui ne seront pas publiés. Ne supprime pas une ancienne version : la dernière peut encore utiliser son fichier `capture-….zip`.

## Licence

Dendro et Capture sont distribués sous [GPL-3.0](LICENSE). Les bibliothèques, polices et programmes qu’ils contiennent gardent leur propre licence, reprise dans le fichier `Notices.txt` installé avec chacun d’eux. FFmpeg et ses sources sont disponibles [ici](https://github.com/Valeence/Dendro/releases/tag/ffmpeg-9.1-win64-1).
