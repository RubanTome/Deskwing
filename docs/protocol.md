# Protocole Deskwing (version 1)

L'app iPad écoute en TCP sur le port **7891**, uniquement sur son interface locale. Le PC s'y connecte à travers le tunnel USB d'Apple (`usbmux`).

Tous les entiers sont en big-endian. Chaque message a la forme :

| Champ | Type | Contenu |
| --- | --- | --- |
| longueur | `u32` | taille de `type` + `contenu`, 16 Mio maximum |
| type | `u8` | voir ci-dessous |
| contenu | octets | dépend du type |

## Messages

| Type | Nom | Sens | Contenu |
| --- | --- | --- | --- |
| `0x01` | Hello | iPad → PC | version `u16`, largeur `u16`, hauteur `u16`, fps max `u8` |
| `0x02` | StreamConfig | PC → iPad | version `u16`, codec `u8` (1 = H.264), largeur `u16`, hauteur `u16`, fps `u8` |
| `0x03` | VideoFrame | PC → iPad | identifiant `u32`, drapeaux `u8` (bit 0 = image clé), H.264 Annex B |
| `0x10` | Touch | iPad → PC | nombre `u8`, puis pour chaque doigt : id `u8`, phase `u8`, x `u16`, y `u16` |
| `0x11` | FrameAck | iPad → PC | identifiant `u32` de l'image reçue |
| `0x12` | KeyframeRequest | iPad → PC | vide |

## Déroulement

1. Le PC se connecte, l'iPad envoie `Hello` avec sa résolution en paysage.
2. Le PC répond `StreamConfig`, puis envoie les images. La première est une image clé.
3. L'iPad acquitte chaque image. Le PC limite le nombre d'images non acquittées : si l'iPad ralentit, des images sont sautées au lieu d'accumuler du retard.
4. Si le décodeur échoue, l'iPad envoie `KeyframeRequest`.

## Tactile

- Phases : 0 = posé, 1 = déplacé, 2 = levé, 3 = annulé.
- Les coordonnées vont de 0 à 65535 et sont relatives à l'image vidéo, sans les bandes noires.
- Un message ne contient que les doigts qui ont changé.
