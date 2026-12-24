# Installing Deskwing

You only do this once, except for signing the iPad app (see step 3). The interface is in French, so its labels are quoted in French here.

## 1. The PC app

Download `Deskwing-Setup.exe` from the [latest release](https://github.com/RubanTome/Deskwing/releases/latest) and run it. It installs the app and the virtual screen, and adds Deskwing to the Start menu.

The program is not signed with a paid certificate. If Windows says it protected your PC, click **More info**, then **Run anyway**.

Closing the window leaves Deskwing running next to the clock. To stop it, right-click its icon, then **Quitter**.

You also need **iTunes** and **iCloud**, from the links on [sideloadly.io](https://sideloadly.io) rather than the Microsoft Store: iTunes brings Apple's USB service, and Sideloadly requires these versions. Then plug in the iPad, unlock it and tap **Trust**.

## 2. The iPad app

1. Download `Deskwing.ipa` from the [latest release](https://github.com/RubanTome/Deskwing/releases/latest).
2. Open [Sideloadly](https://sideloadly.io), choose the iPad and drop `Deskwing.ipa` in it.
3. Enter your Apple ID and start the installation. A free account is enough.
4. On the iPad, turn on **Settings → Privacy & Security → Developer Mode**.
5. Approve your account in **Settings → General → VPN & Device Management**.

The app is not published anywhere else: it is signed for you, on your iPad.

## 3. The 7-day limit

With a free Apple account, the app stops opening after 7 days and has to be signed again. Sideloadly can do it by itself when the iPad is plugged in: turn on automatic refresh when you install the app.

A paid Apple developer account extends this to one year.

## 4. Using it

1. Start Deskwing on the PC, if it is not running yet.
2. Plug in the iPad and open Deskwing on it. The picture appears by itself, as an extended desktop.

To change the mode, use **Windows + P** or the Deskwing window:

| Mode | The iPad shows |
| --- | --- |
| Écran du PC uniquement (PC screen only) | nothing |
| Dupliquer (Duplicate) | the same as the PC |
| Étendre (Extend) | more of the desktop |
| Deuxième écran uniquement (Second screen only) | the whole desktop, and the PC screen turns off |

The iPad is also in **Settings → System → Display**, under the name "ParsecVDA". You can change its position, resolution and text size there, and Windows remembers your choices.

Screen number 1 in Deskwing is the main screen, the one with the taskbar. Windows gives its own numbers and does not let anyone change them: only those of Deskwing follow your choice.

The screen leaves Windows about ten seconds after the iPad app is closed.

## 5. Updating

Both apps look for a new version when they start. **Rechercher les mises à jour** looks right away.

**On the PC**, click **Mettre à jour** in the window and accept the Windows prompt. Deskwing restarts up to date.

**On the iPad**, tap **Mettre à jour** on the card. iPadOS does not let an app install itself, so what follows depends on what you have:

- With [SideStore](https://sidestore.io) or [AltStore](https://altstore.io) on the iPad, the update opens there and installs without the PC.
- Otherwise, Deskwing opens the update in Sideloadly on the PC. Click **Start** there, then open Deskwing again on the iPad.

The Deskwing window on the PC offers the update of the iPad app too, once the iPad has been connected. An iPad app older than 0.3.0 cannot offer it by itself: start from the PC the first time.

Use the same tool and the same Apple ID as for the first installation, or iPadOS may treat the update as another app.

## Uninstalling

In **Settings → Apps**, remove **Deskwing** and **Parsec Virtual Display Driver**.

## Troubleshooting

| Message | Solution |
| --- | --- |
| L'écran virtuel n'est pas installé | Run `Deskwing-Setup.exe` again with an internet connection |
| Une ancienne version de Deskwing est encore ouverte | Quit it from its icon next to the clock |
| Il manque iTunes | Install iTunes (step 1), then restart the PC |
| Branche ton iPad | Try another cable: some only charge |
| Ouvre Deskwing sur l'iPad | Open it on the iPad and keep it in front |
| Il faut Sideloadly pour l'installer | Install Sideloadly (step 2), then open the Deskwing window again |
| Touch does nothing | Expected on the lock screen and in windows running as administrator |

To go further, `cargo run --release --bin deskwing-cli -- start --stats` prints the frame rate, bitrate and latency.
