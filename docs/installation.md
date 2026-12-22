# Installer Deskwing

À faire une seule fois, sauf la signature de l'app iPad (voir l'étape 3).

## 1. Le programme PC

Télécharge `Deskwing-PC.zip` depuis la [dernière version](https://github.com/RubanTome/Deskwing/releases/latest). Décompresse-le dans un dossier où il restera, puis double-clique sur `Deskwing.exe`. Une icône apparaît près de l'horloge : son menu montre l'état de l'iPad et permet de choisir l'écran, de démarrer avec Windows ou de quitter.

Le programme n'est pas signé par un certificat payant. Si Windows affiche « Windows a protégé votre ordinateur », clique sur **Informations complémentaires** puis **Exécuter quand même**.

Il faut aussi **iTunes** et **iCloud**, depuis les liens donnés sur [sideloadly.io](https://sideloadly.io) et non depuis le Microsoft Store : iTunes apporte le service USB d'Apple, et Sideloadly exige ces versions. Branche ensuite l'iPad, déverrouille-le et touche **Faire confiance**.

## 2. L'app iPad

1. Télécharge `Deskwing.ipa` depuis la [dernière version](https://github.com/RubanTome/Deskwing/releases/latest).
2. Ouvre [Sideloadly](https://sideloadly.io), choisis l'iPad et glisse-y `Deskwing.ipa`.
3. Saisis ton identifiant Apple et lance l'installation. Un compte gratuit suffit.
4. Sur l'iPad, active **Réglages → Confidentialité et sécurité → Mode développeur**.
5. Approuve ton compte dans **Réglages → Général → VPN et gestion de l'appareil**.

L'app n'est publiée nulle part : elle est signée pour toi, sur ton iPad.

## 3. La limite des 7 jours

Avec un compte Apple gratuit, l'app cesse de s'ouvrir après 7 jours et il faut la signer à nouveau. Sideloadly peut le faire tout seul quand l'iPad est branché : active le renouvellement automatique au moment de l'installation.

Un compte développeur Apple payant porte ce délai à un an.

## 4. L'écran virtuel (PC)

Sans lui, Deskwing diffuse une copie de l'écran principal. Pour **étendre** le bureau, il faut le pilote libre [Virtual Display Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver).

Une fois le pilote installé, un nouvel écran apparaît dans **Paramètres → Système → Affichage** de Windows. C'est là que tu choisis d'étendre ou de dupliquer, et que tu places l'écran à gauche, à droite, en haut ou en bas.

## 5. Utilisation

1. Lance Deskwing sur le PC, si ce n'est pas déjà fait.
2. Branche l'iPad et ouvre Deskwing dessus. L'image apparaît toute seule.

Deskwing choisit le premier écran secondaire, ou l'écran principal s'il est seul. Le menu de l'icône permet d'en choisir un autre.

## En cas de problème

| Message | Solution |
| --- | --- |
| iTunes n'est pas installé | Installer iTunes (étape 1) puis redémarrer le PC |
| branche l'iPad en USB… | Changer de câble : certains ne font que la charge |
| l'app Deskwing n'est pas ouverte | L'ouvrir sur l'iPad et la garder au premier plan |
| Toucher refusé par Windows | Normal sur l'écran de verrouillage et les fenêtres lancées en administrateur |

Pour aller plus loin, `cargo run --release --bin deskwing-cli -- start --stats` affiche les fps, le débit et la latence.
