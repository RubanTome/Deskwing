# Installer Deskwing

À faire une seule fois, sauf la signature de l'app iPad (voir l'étape 3).

## 1. Le service USB d'Apple (PC)

Installe **iTunes** et **iCloud** depuis les liens donnés sur [sideloadly.io](https://sideloadly.io), et non depuis le Microsoft Store : Sideloadly exige ces versions. iTunes installe aussi le service USB que Deskwing utilise.

Branche ensuite l'iPad, déverrouille-le et touche **Faire confiance**. Pour vérifier :

```powershell
cargo run --release -- devices
```

L'identifiant de l'iPad doit s'afficher.

## 2. L'app iPad

1. Sur GitHub, ouvre l'onglet **Actions**, workflow **iPad**, puis la dernière exécution réussie.
2. Télécharge **Deskwing-iPad** en bas de la page et décompresse-le : il contient `Deskwing.ipa`.
3. Ouvre [Sideloadly](https://sideloadly.io), choisis l'iPad et glisse-y `Deskwing.ipa`.
4. Saisis ton identifiant Apple et lance l'installation. Un compte gratuit suffit.
5. Sur l'iPad, active **Réglages → Confidentialité et sécurité → Mode développeur**.
6. Approuve ton compte dans **Réglages → Général → VPN et gestion de l'appareil**.

L'app n'est publiée nulle part : elle est signée pour toi, sur ton iPad.

## 3. La limite des 7 jours

Avec un compte Apple gratuit, l'app cesse de s'ouvrir après 7 jours et il faut la signer à nouveau. Sideloadly peut le faire tout seul quand l'iPad est branché : active le renouvellement automatique au moment de l'installation.

Un compte développeur Apple payant porte ce délai à un an.

## 4. L'écran virtuel (PC)

Sans lui, Deskwing diffuse une copie de l'écran principal. Pour **étendre** le bureau, il faut le pilote libre [Virtual Display Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver).

Une fois le pilote installé, un nouvel écran apparaît dans **Paramètres → Système → Affichage** de Windows. C'est là que tu choisis d'étendre ou de dupliquer, et que tu places l'écran à gauche, à droite, en haut ou en bas.

## 5. Utilisation

1. Branche l'iPad et ouvre Deskwing dessus.
2. Sur le PC :

```powershell
cargo run --release -- start
```

Deskwing choisit le premier écran secondaire, ou l'écran principal s'il est seul. Pour en choisir un autre, `monitors` donne les numéros et `start --monitor 2` sélectionne le deuxième.

## En cas de problème

| Message | Solution |
| --- | --- |
| service USB d'Apple introuvable | Installer iTunes (étape 1) puis redémarrer le PC |
| branche l'iPad en USB… | Changer de câble : certains ne font que la charge |
| l'app Deskwing n'est pas ouverte | L'ouvrir sur l'iPad et la garder au premier plan |
| Toucher refusé par Windows | Normal sur l'écran de verrouillage et les fenêtres lancées en administrateur |

`start --stats` affiche les fps, le débit et la latence.
