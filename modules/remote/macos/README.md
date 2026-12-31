# L’écran du Mac

[English](#the-screen-of-the-mac)

Le module « Accès distant » fonctionne sans cette app : fichiers, terminal, état et alimentation n’ont besoin que de la « Session à distance » du Mac. Elle sert seulement à voir l’écran du Mac depuis le PC, et à le contrôler.

Il faut macOS 14 ou plus récent, et les outils d’Apple (`xcode-select --install` dans le Terminal).

1. Sur le Mac, télécharge ce dépôt (bouton **Code**, puis **Download ZIP**) et ouvre le ZIP.
2. Dans le Terminal, tape `sh ` avec une espace, glisse le fichier `modules/remote/macos/install.sh` dans la fenêtre, puis appuie sur Entrée.
3. La fenêtre « Dendro Remote » s’ouvre. Autorise l’enregistrement de l’écran, et l’accessibilité si tu veux aussi la souris et le clavier.
4. Sur le PC, ouvre la page « Écran » du module.

L’app est compilée sur ton Mac et rangée dans `~/Applications`. Elle ne démarre jamais seule et n’écoute pas le réseau : c’est le PC qui la lance, par la connexion SSH, et elle vérifie qu’il a bien la clé que tu as acceptée. Un panneau avec un bouton « Arrêter » reste sur l’écran du Mac tant qu’il est partagé. Le Mac doit être allumé, avec ta session ouverte et déverrouillée.

Après une mise à jour, macOS redemande les deux autorisations. Pour tout enlever, mets l’app à la corbeille.

# The screen of the Mac

The “Remote access” module works without this app: files, terminal, status and power only need the Remote Login of the Mac. It is only for seeing the screen of the Mac from the PC, and for controlling it.

It needs macOS 14 or later, and Apple’s tools (`xcode-select --install` in Terminal).

1. On the Mac, download this repository (**Code** button, then **Download ZIP**) and open the ZIP.
2. In Terminal, type `sh ` with a space, drag the file `modules/remote/macos/install.sh` into the window, then press Return.
3. The “Dendro Remote” window opens. Allow screen recording, and accessibility if you also want the mouse and the keyboard.
4. On the PC, open the “Screen” page of the module.

The app is built on your Mac and kept in `~/Applications`. It never starts by itself and does not listen on the network: the PC starts it, through the SSH connection, and it checks that the PC has the key you accepted. A panel with a “Stop” button stays on the screen of the Mac as long as it is shared. The Mac has to be on, with your session open and unlocked.

After an update, macOS asks for both rights again. To remove everything, put the app in the bin.

`sh test.sh` checks what needs neither the screen nor the rights of macOS.
