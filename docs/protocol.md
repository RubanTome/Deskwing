# Deskwing protocol

The iPad app listens on TCP port **7891**, on its loopback interface only. The PC reaches it through Apple's USB tunnel (`usbmux`).

All integers are big-endian. Every message has this form:

| Field | Type | Content |
| --- | --- | --- |
| length | `u32` | size of `type` + `content`, 16 MiB at most |
| type | `u8` | see below |
| content | bytes | depends on the type |

## Messages

| Type | Name | Direction | Content |
| --- | --- | --- | --- |
| `0x01` | Hello | iPad → PC | version `u16` (1), width `u16`, height `u16`, maximum fps `u8` |
| `0x02` | StreamConfig | PC → iPad | version `u16`, codec `u8` (1 = H.264), width `u16`, height `u16`, fps `u8` |
| `0x03` | VideoFrame | PC → iPad | identifier `u32`, flags `u8` (bit 0 = keyframe), H.264 Annex B |
| `0x10` | Touch | iPad → PC | count `u8`, then for each finger: id `u8`, phase `u8`, x `u16`, y `u16` |
| `0x11` | FrameAck | iPad → PC | identifier `u32` of the received frame |
| `0x12` | KeyframeRequest | iPad → PC | empty |
| `0x13` | AppInfo | iPad → PC | version of the iPad app, in UTF-8 |
| `0x14` | UpdateRequest | iPad → PC | empty |

## Session

1. The PC connects, and the iPad sends `Hello` with its landscape resolution.
2. The PC answers with `StreamConfig`, then sends frames. The first one is a keyframe.
3. The iPad acknowledges each frame. The PC limits the number of unacknowledged frames: when the iPad slows down, frames are skipped instead of adding delay.
4. If the decoder fails, the iPad sends `KeyframeRequest`.

## Versions

The version in `Hello` must be 1, or the PC refuses the session. The one in `StreamConfig` tells what the PC understands: the iPad only sends `AppInfo` and `UpdateRequest` from version 2. An iPad app that never sends `AppInfo` is older than 0.3.0.

`UpdateRequest` asks the PC to prepare the update of the iPad app, which the person then confirms there.

## Touch

- Phases: 0 = down, 1 = moved, 2 = up, 3 = cancelled.
- Coordinates go from 0 to 65535 and are relative to the video picture, without the black bars.
- A message only contains the fingers that changed.
