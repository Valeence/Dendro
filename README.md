<img src="shared/brand/icon-256.png" width="88" alt="">

# Dendro

Une petite application pour Windows, à compléter avec les modules de ton choix. Elle arrive sans aucun module : tu ajoutes ceux que tu veux, et tu les retires quand tu veux.

**[Télécharger Dendro](https://github.com/Valeence/Dendro/releases/latest/download/Dendro-Setup.exe)** · Windows 10 ou 11, 64 bits · gratuit · [English](#english)

![La fenêtre de Dendro](docs/dendro.png)

## Ce que fait Dendro

- **Luminosité** : un filtre assombrit tous tes écrans, même en dessous du minimum de l’écran. `Ctrl+Alt+L` l’active ou le coupe.
- **Modules** : tu choisis dans la liste, Dendro télécharge depuis GitHub, et chaque module s’ouvre depuis le haut de la fenêtre.
- **Mises à jour** : Dendro et ses modules se mettent à jour depuis l’application.

## Les modules

- **Capture** : capture ou filme une zone ou tout l’écran, annote, monte tes vidéos, exporte en GIF, compresse et retrouve une image grâce au texte qu’elle contient. Tes fichiers restent sur ton ordinateur, sauf si tu choisis Google Drive, Discord ou Dendro Studios.
- **Fenêtres** : donne à chaque application la largeur et la place que tu veux, avec ou sans bordures, à la demande ou dès qu’elle passe au premier plan. Pratique sur un écran large.
- **Mon PC** : montre les températures, la charge et les vitesses du processeur, de la carte graphique, de la mémoire et des disques. Certaines mesures demandent les droits d’administrateur et le pilote [PawnIO](https://pawnio.eu/), que tu installes toi-même. Les courbes de ventilation existent pour une seule carte mère, l’ASUS TUF GAMING B850-PLUS WIFI. Avec elle, le PC s’affiche aussi en 3D : un clic sur un ventilateur ouvre sa courbe.
- **Composants** : montre ce que contient ton PC et cherche le pilote de chaque composant, dans Windows Update et chez NVIDIA, AMD, Intel ou ASUS. Ceux de Windows Update s’installent depuis Dendro, après une copie des anciens. Les autres s’ouvrent sur le site du fabricant, sauf le Wi-Fi, l’Ethernet et le Bluetooth Realtek de l’ASUS TUF GAMING B850-PLUS WIFI, que Dendro installe aussi. Ces sites reçoivent au plus le modèle de ta carte mère, de ta carte graphique ou de ton processeur, et ta version de Windows. La page BIOS donne sa version et redémarre le PC dedans. Pour une seule carte mère, l’ASUS TUF GAMING B850-PLUS WIFI, elle prépare aussi le fichier de mise à jour. Dendro ne modifie jamais le BIOS : c’est toi qui lances la mise à jour, depuis le BIOS.
- **Périphériques** : règle la souris Logitech PRO X3 SUPERSTRIKE et le casque ASTRO A50 X sans ouvrir le logiciel de Logitech.
- **Accès distant** : retrouve ton Mac depuis ton PC, avec ses fichiers, un terminal, son état, son alimentation et son écran. Chez toi, ou de l’extérieur si tu as déjà un WireGuard. Pour voir l’écran, il faut [une petite app sur le Mac](modules/remote/macos/README.md).

## Installer Dendro

1. **Télécharge** [Dendro-Setup.exe](https://github.com/Valeence/Dendro/releases/latest/download/Dendro-Setup.exe). Si le navigateur hésite, choisis de conserver le fichier.
2. **Ouvre-le.** Windows affiche sans doute « Windows a protégé votre ordinateur ». Clique sur **Informations complémentaires**, puis sur **Exécuter quand même**.
3. **Ajoute tes modules** : dans la page **Modules**, clique sur **Installer** à côté de ceux que tu veux.

### Pourquoi Windows affiche ce message

Dendro n’est pas signé avec un certificat payant, donc Windows ne connaît pas son auteur. Le message ne dit pas qu’un virus a été trouvé, mais il ne garantit rien non plus : télécharge Dendro uniquement depuis cette page. Son code est public, et les mises à jour comme les modules sont vérifiés avec la clé de Dendro avant d’être installés.

Sur certains PC sous Windows 11, le **Contrôle intelligent des applications** (Smart App Control) bloque Dendro sans proposer de continuer. Il n’accepte pas d’exception pour une seule application : tant qu’il est activé, Dendro ne peut pas fonctionner. Le couper retirerait une protection à tout le PC, donc ne le fais pas seulement pour Dendro.

## Utiliser Dendro

**Où est passée la fenêtre ?** Quand tu la fermes, Dendro reste ouvert près de l’horloge. Clique sur son icône pour le retrouver, si besoin derrière la petite flèche **^**. Pour le quitter, fais un clic droit sur l’icône, puis **Quitter Dendro**.

**Les raccourcis** fonctionnent partout. Ceux de Capture se changent dans ses réglages :

| Raccourci | Action |
| --- | --- |
| `Ctrl+Alt+C` | Capturer une zone |
| `Alt+Shift+5` | Capturer l’écran |
| `Ctrl+Alt+V` | Filmer une zone |
| `Alt+Shift+6` | Filmer l’écran |
| `Ctrl+Alt+F` | Placer la fenêtre active avec Fenêtres, ou la rétablir |

**Mettre à jour.** Dendro cherche lui-même les nouvelles versions. Ouvre **Mises à jour**, puis clique sur **Mettre à jour**, ou sur **Tout mettre à jour** s’il y en a plusieurs.

**Désinstaller.** Dans les paramètres de Windows, ouvre **Applications**, trouve Dendro et choisis **Désinstaller**. Les modules partent avec lui. Tes captures restent dans leur dossier, `Images\Dendro Capture` si tu ne l’as pas changé. Coche **Supprimer les données de l’application** pour effacer aussi les réglages.

**Un problème ?** [Décris-le ici](https://github.com/Valeence/Dendro/issues/new) : ce que tu faisais, ce qui s’est passé, et la version affichée en bas des **Préférences**. La page est publique et demande un compte GitHub.

## English

A small app for Windows 10 or 11, 64-bit, that you complete with the modules you choose. It comes without any module and also dims your screens. Available modules:

- **Capture**: screenshots, recordings and GIFs, with editing and text search.
- **Windows**: gives each app the width and the place you want.
- **My PC**: shows temperatures and speeds, and sets the fans of one motherboard, the ASUS TUF GAMING B850-PLUS WIFI. With it, the PC is also shown in 3D: a click on a fan opens its curve.
- **Components**: shows what is inside your PC and looks for the driver of each component, in Windows Update and with NVIDIA, AMD, Intel or ASUS. Those from Windows Update are installed from Dendro, after a copy of the previous ones. The others open on the website of their maker, except the Realtek Wi-Fi, Ethernet and Bluetooth of the ASUS TUF GAMING B850-PLUS WIFI, which Dendro installs too. At most, these websites receive the model of your motherboard, graphics card or processor, and your version of Windows. It also restarts the PC into its BIOS and, for the ASUS TUF GAMING B850-PLUS WIFI only, prepares the file that updates it. You start that update yourself: Dendro never changes the BIOS.
- **Devices**: sets up the Logitech PRO X3 SUPERSTRIKE mouse and the ASTRO A50 X headset.
- **Remote access**: reaches your Mac from your PC: files, terminal, status, power and screen. The screen needs [a small app on the Mac](modules/remote/macos/README.md).

1. **Download** [Dendro-Setup.exe](https://github.com/Valeence/Dendro/releases/latest/download/Dendro-Setup.exe).
2. **Open it.** Windows will probably say “Windows protected your PC”, because Dendro is not signed with a paid certificate. Click **More info**, then **Run anyway**. Smart App Control, on some Windows 11 computers, blocks Dendro with no way to continue.
3. **Add your modules**: on the **Modules** page, click **Install** next to the ones you want.

When you close the window, Dendro stays next to the clock. Right-click its icon to quit. New versions appear under **Updates**. To uninstall, open **Apps** in the Windows settings: modules are removed, your captures stay in their folder. Something wrong? [Report it here](https://github.com/Valeence/Dendro/issues/new).

## Développer et publier

| Dossier | Contenu |
| --- | --- |
| `src`, `src-tauri` | Dendro : la page et le programme |
| `modules` | Un dossier par module : des programmes à part, que Dendro télécharge et ouvre |
| `link` | Ce que Dendro et ses modules se disent |
| `shared` | Ce que leurs pages ont en commun |
| `scripts` | Construction, vérification et publication |

### Développer

Il faut [Node.js](https://nodejs.org) 24.2 ou plus récent et [Rust](https://rustup.rs), puis `npm ci`. Sous Windows, ajoute les [outils de compilation C++](https://v2.tauri.app/fr/start/prerequisites/#windows), et [Go](https://go.dev/dl) pour `npm run build`, qui construit le WireGuard d’Accès distant.

| Commande | Effet |
| --- | --- |
| `npm run dev` | Prépare la page de Dendro, à ouvrir dans le navigateur, même sur Mac |
| `npm run dev -- --config modules/capture/vite.config.ts` | Pareil pour la page d’un module |
| `npx tauri dev` | Lance Dendro sous Windows |
| `npm test` | Vérifie les types et lance tous les tests |
| `npm run build` | Construit tout dans `release` sous Windows, avec une clé d’essai |
| `npm run feed` | Propose les modules de `release` au Dendro construit avec eux |

### La clé et FFmpeg

**La clé.** Le secret `TAURI_SIGNING_PRIVATE_KEY` du dépôt est la clé privée, sans mot de passe, qui correspond à la clé publique de `src-tauri/tauri.conf.json`. Garde deux copies hors de cet ordinateur, par exemple dans un gestionnaire de mots de passe et sur une clé USB rangée. GitHub ne la rend jamais. Si elle est perdue, les Dendro déjà installés ne pourront plus se mettre à jour. Si elle est volée, quelqu’un d’autre pourra signer à ta place.

**FFmpeg.** Capture l’utilise pour les vidéos. Le programme et ses sources restent dans [une version à part](https://github.com/Valeence/Dendro/releases/tag/ffmpeg-9.1-win64-1), qui ne devient jamais la dernière. Ne la supprime pas.

### Publier

Pour répéter sans rien publier, lance **Dendro** dans [Actions](https://github.com/Valeence/Dendro/actions/workflows/release.yml) avec **Run workflow**. Tout est construit, installé, essayé puis désinstallé sur un Windows de GitHub. Les fichiers restent cinq jours sur la page de l’exécution. Pour essayer sur ton PC, télécharge-y **Dendro-essai**, décompresse-le et ouvre `Essayer.cmd`. Réinstalle ensuite la version publiée : celle d’essai ne se met pas à jour.

Depuis `main`, une fois les changements envoyés :

```sh
npm run release -- --capture 1.0.2 --dry-run     # montre ce qui serait publié
npm run release -- --capture 1.0.2               # publie Capture, et Dendro garde sa version
npm run release -- 1.4.0                         # publie Dendro
npm run release -- 1.4.0 --capture 1.0.2         # publie les deux
```

Un module seul a son propre tag, comme `capture-1.0.2`, et reprend l’installateur déjà publié. Publie Dendro seulement si `src`, `src-tauri` ou `link` ont changé.

La commande écrit les versions, crée le commit et le tag, puis les envoie. GitHub construit, essaie et publie : personne ne voit la nouvelle version avant que l’essai ait réussi. Si une étape échoue à cause de GitHub, relance-la avec **Re-run failed jobs**. Si le code est en cause, corrige-le et publie un numéro plus grand.

Chaque module a son option, comme `--windows`. Sans elle, les amis gardent le module qu’ils ont, et la commande signale les changements qui ne seront pas publiés, dans Dendro comme dans les modules. Ne supprime pas une ancienne version : la dernière peut encore utiliser son fichier `capture-….zip`.

## Licence

Dendro et ses modules sont distribués sous [GPL-3.0](LICENSE). Les bibliothèques, polices et programmes qu’ils contiennent gardent leur propre licence, reprise dans le fichier `Notices.txt` installé avec chacun d’eux. FFmpeg et ses sources sont disponibles [ici](https://github.com/Valeence/Dendro/releases/tag/ffmpeg-9.1-win64-1).
