# Installer Deskwing

À faire une seule fois, sauf la signature de l'app iPad (voir l'étape 3).

## 1. L'app PC

Télécharge `Deskwing-Setup.exe` depuis la [dernière version](https://github.com/RubanTome/Deskwing/releases/latest) et lance-le. Il installe l'app et l'écran virtuel, puis ajoute Deskwing au menu Démarrer.

Deskwing cherche ensuite les nouvelles versions tout seul : quand il en trouve une, clique sur **Mettre à jour** dans sa fenêtre et accepte la demande de Windows. L'app iPad se met à jour à part, avec Sideloadly.

Le programme n'est pas signé par un certificat payant. Si Windows affiche « Windows a protégé votre ordinateur », clique sur **Informations complémentaires** puis **Exécuter quand même**.

Fermer la fenêtre laisse Deskwing actif près de l'horloge. Pour l'arrêter, fais un clic droit sur son icône puis **Quitter**.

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

## 4. Utilisation

1. Lance Deskwing sur le PC, si ce n'est pas déjà fait.
2. Branche l'iPad et ouvre Deskwing dessus. L'image apparaît toute seule, en écran étendu.

Pour changer de mode, utilise **Windows + P** ou la fenêtre de Deskwing :

| Mode | L'iPad montre |
| --- | --- |
| Écran du PC uniquement | rien |
| Dupliquer | la même chose que le PC |
| Étendre | la suite du bureau |
| Deuxième écran uniquement | tout le bureau, le PC s'éteint |

L'iPad figure aussi dans **Paramètres → Système → Affichage** sous le nom « ParsecVDA ». Tu peux y changer sa position, sa résolution et la taille du texte, et Windows retient tes choix.

L'écran numéro 1 de Deskwing est l'écran principal, celui de la barre des tâches. Windows attribue ses propres numéros et ne permet pas de les modifier : seuls ceux de Deskwing suivent ton choix.

L'écran disparaît de Windows une dizaine de secondes après la fermeture de l'app iPad.

## Désinstaller

Dans **Paramètres → Applications**, retire **Deskwing** et **Parsec Virtual Display Driver**.

## En cas de problème

| Message | Solution |
| --- | --- |
| L'écran virtuel n'est pas installé | Relancer `Deskwing-Setup.exe` avec une connexion internet |
| Une ancienne version de Deskwing est encore ouverte | La quitter avec son icône près de l'horloge |
| iTunes n'est pas installé | Installer iTunes (étape 1) puis redémarrer le PC |
| branche l'iPad en USB… | Changer de câble : certains ne font que la charge |
| l'app Deskwing n'est pas ouverte | L'ouvrir sur l'iPad et la garder au premier plan |
| Toucher refusé par Windows | Normal sur l'écran de verrouillage et les fenêtres lancées en administrateur |

Pour aller plus loin, `cargo run --release --bin deskwing-cli -- start --stats` affiche les fps, le débit et la latence.
