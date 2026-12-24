//! Wire protocol shared by the Windows host and the iPad app.
//!
//! The specification lives in `docs/protocol.md`. The Swift implementation in
//! `ios/Sources/Protocol.swift` must stay in sync with this one.

use std::io::{self, Read, Write};

pub const PROTOCOL_VERSION: u16 = 1;
/// Announced by the PC in `StreamConfig`. From version 2, it understands
/// `AppInfo` and `UpdateRequest`, which older programs would refuse.
pub const STREAM_VERSION: u16 = 2;
/// TCP port the iPad app listens on, reached through the USB tunnel.
pub const DEVICE_PORT: u16 = 7891;
/// Upper bound on a message body, to reject corrupted lengths early.
pub const MAX_BODY_LEN: usize = 16 * 1024 * 1024;

const TYPE_HELLO: u8 = 0x01;
const TYPE_STREAM_CONFIG: u8 = 0x02;
const TYPE_VIDEO_FRAME: u8 = 0x03;
const TYPE_TOUCH: u8 = 0x10;
const TYPE_FRAME_ACK: u8 = 0x11;
const TYPE_KEYFRAME_REQUEST: u8 = 0x12;
const TYPE_APP_INFO: u8 = 0x13;
const TYPE_UPDATE_REQUEST: u8 = 0x14;

const CODEC_H264: u8 = 1;
const FLAG_KEYFRAME: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

/// One finger. Coordinates are normalised to the video: 0 is left/top and
/// 65535 is right/bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchPoint {
    pub id: u8,
    pub phase: TouchPhase,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// iPad to PC, first message of a session.
    Hello {
        version: u16,
        width: u16,
        height: u16,
        max_fps: u8,
    },
    /// PC to iPad, answers `Hello`. The codec is always H.264 in version 1.
    StreamConfig {
        version: u16,
        width: u16,
        height: u16,
        fps: u8,
    },
    /// PC to iPad, one H.264 access unit in Annex B format.
    VideoFrame {
        id: u32,
        keyframe: bool,
        data: Vec<u8>,
    },
    /// iPad to PC, only the fingers that changed.
    Touch(Vec<TouchPoint>),
    /// iPad to PC, lets the PC bound the number of frames in flight.
    FrameAck { id: u32 },
    /// iPad to PC, sent when the decoder needs to restart.
    KeyframeRequest,
    /// iPad to PC, version of the app in UTF-8, such as `0.3.0`.
    AppInfo { version: String },
    /// iPad to PC, sent when the person asks there to update the iPad app.
    UpdateRequest,
}

fn invalid(reason: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason.into())
}

impl Message {
    /// Serialises the message, length prefix included.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![0; 4];
        match self {
            Message::Hello {
                version,
                width,
                height,
                max_fps,
            } => {
                out.push(TYPE_HELLO);
                out.extend(version.to_be_bytes());
                out.extend(width.to_be_bytes());
                out.extend(height.to_be_bytes());
                out.push(*max_fps);
            }
            Message::StreamConfig {
                version,
                width,
                height,
                fps,
            } => {
                out.push(TYPE_STREAM_CONFIG);
                out.extend(version.to_be_bytes());
                out.push(CODEC_H264);
                out.extend(width.to_be_bytes());
                out.extend(height.to_be_bytes());
                out.push(*fps);
            }
            Message::VideoFrame { id, keyframe, data } => {
                out.reserve(data.len() + 6);
                out.push(TYPE_VIDEO_FRAME);
                out.extend(id.to_be_bytes());
                out.push(if *keyframe { FLAG_KEYFRAME } else { 0 });
                out.extend(data);
            }
            Message::Touch(points) => {
                debug_assert!(points.len() <= u8::MAX as usize);
                out.push(TYPE_TOUCH);
                out.push(points.len() as u8);
                for point in points {
                    out.push(point.id);
                    out.push(match point.phase {
                        TouchPhase::Down => 0,
                        TouchPhase::Move => 1,
                        TouchPhase::Up => 2,
                        TouchPhase::Cancel => 3,
                    });
                    out.extend(point.x.to_be_bytes());
                    out.extend(point.y.to_be_bytes());
                }
            }
            Message::FrameAck { id } => {
                out.push(TYPE_FRAME_ACK);
                out.extend(id.to_be_bytes());
            }
            Message::KeyframeRequest => out.push(TYPE_KEYFRAME_REQUEST),
            Message::AppInfo { version } => {
                out.push(TYPE_APP_INFO);
                out.extend(version.as_bytes());
            }
            Message::UpdateRequest => out.push(TYPE_UPDATE_REQUEST),
        }
        let body_len = (out.len() - 4) as u32;
        out[..4].copy_from_slice(&body_len.to_be_bytes());
        out
    }

    /// Parses a message body, without its length prefix.
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut fields = Fields(body);
        let message = match fields.u8()? {
            TYPE_HELLO => Message::Hello {
                version: fields.u16()?,
                width: fields.u16()?,
                height: fields.u16()?,
                max_fps: fields.u8()?,
            },
            TYPE_STREAM_CONFIG => {
                let version = fields.u16()?;
                let codec = fields.u8()?;
                if codec != CODEC_H264 {
                    return Err(invalid(format!("unknown codec {codec}")));
                }
                Message::StreamConfig {
                    version,
                    width: fields.u16()?,
                    height: fields.u16()?,
                    fps: fields.u8()?,
                }
            }
            TYPE_VIDEO_FRAME => Message::VideoFrame {
                id: fields.u32()?,
                keyframe: fields.u8()? & FLAG_KEYFRAME != 0,
                data: std::mem::take(&mut fields.0).to_vec(),
            },
            TYPE_TOUCH => {
                let count = fields.u8()?;
                let mut points = Vec::with_capacity(count.into());
                for _ in 0..count {
                    points.push(TouchPoint {
                        id: fields.u8()?,
                        phase: match fields.u8()? {
                            0 => TouchPhase::Down,
                            1 => TouchPhase::Move,
                            2 => TouchPhase::Up,
                            3 => TouchPhase::Cancel,
                            other => return Err(invalid(format!("unknown touch phase {other}"))),
                        },
                        x: fields.u16()?,
                        y: fields.u16()?,
                    });
                }
                Message::Touch(points)
            }
            TYPE_FRAME_ACK => Message::FrameAck { id: fields.u32()? },
            TYPE_KEYFRAME_REQUEST => Message::KeyframeRequest,
            TYPE_APP_INFO => Message::AppInfo {
                version: String::from_utf8(std::mem::take(&mut fields.0).to_vec())
                    .map_err(|_| invalid("version is not UTF-8"))?,
            },
            TYPE_UPDATE_REQUEST => Message::UpdateRequest,
            other => return Err(invalid(format!("unknown message type {other:#04x}"))),
        };
        if !fields.0.is_empty() {
            return Err(invalid("trailing bytes after message"));
        }
        Ok(message)
    }

    pub fn write_to(&self, writer: &mut impl Write) -> io::Result<()> {
        writer.write_all(&self.encode())
    }

    pub fn read_from(reader: &mut impl Read) -> io::Result<Self> {
        let mut prefix = [0; 4];
        reader.read_exact(&mut prefix)?;
        let len = u32::from_be_bytes(prefix) as usize;
        if len == 0 || len > MAX_BODY_LEN {
            return Err(invalid(format!("invalid message length {len}")));
        }
        let mut body = vec![0; len];
        reader.read_exact(&mut body)?;
        Self::decode(&body)
    }
}

/// Cursor over the unread part of a message body.
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    fn take<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let (head, tail) = self
            .0
            .split_first_chunk::<N>()
            .ok_or_else(|| invalid("truncated message"))?;
        self.0 = tail;
        Ok(*head)
    }

    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take::<1>()?[0])
    }

    fn u16(&mut self) -> io::Result<u16> {
        self.take().map(u16::from_be_bytes)
    }

    fn u32(&mut self) -> io::Result<u32> {
        self.take().map(u32::from_be_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference bytes, repeated in the Swift tests to keep both sides in sync.
    fn vectors() -> Vec<(Message, &'static [u8])> {
        vec![
            (
                Message::Hello {
                    version: 1,
                    width: 2360,
                    height: 1640,
                    max_fps: 60,
                },
                &[0, 0, 0, 8, 0x01, 0, 1, 0x09, 0x38, 0x06, 0x68, 60],
            ),
            (
                Message::StreamConfig {
                    version: 1,
                    width: 1920,
                    height: 1080,
                    fps: 60,
                },
                &[0, 0, 0, 9, 0x02, 0, 1, 1, 0x07, 0x80, 0x04, 0x38, 60],
            ),
            (
                Message::VideoFrame {
                    id: 258,
                    keyframe: true,
                    data: vec![0xAA, 0xBB],
                },
                &[0, 0, 0, 8, 0x03, 0, 0, 1, 2, 1, 0xAA, 0xBB],
            ),
            (
                Message::Touch(vec![TouchPoint {
                    id: 3,
                    phase: TouchPhase::Up,
                    x: 65535,
                    y: 256,
                }]),
                &[0, 0, 0, 8, 0x10, 1, 3, 2, 0xFF, 0xFF, 1, 0],
            ),
            (
                Message::FrameAck { id: 258 },
                &[0, 0, 0, 5, 0x11, 0, 0, 1, 2],
            ),
            (Message::KeyframeRequest, &[0, 0, 0, 1, 0x12]),
            (
                Message::AppInfo {
                    version: "0.3.0".into(),
                },
                &[0, 0, 0, 6, 0x13, b'0', b'.', b'3', b'.', b'0'],
            ),
            (Message::UpdateRequest, &[0, 0, 0, 1, 0x14]),
        ]
    }

    #[test]
    fn matches_reference_bytes_both_ways() {
        for (message, bytes) in vectors() {
            assert_eq!(message.encode(), bytes);
            assert_eq!(Message::read_from(&mut &bytes[..]).unwrap(), message);
        }
    }

    #[test]
    fn rejects_every_truncated_body() {
        for (message, bytes) in vectors() {
            // Video data and text have no fixed size: only what comes before
            // them can be truncated.
            let fixed = match message {
                Message::VideoFrame { .. } => 6,
                Message::AppInfo { .. } => 1,
                _ => bytes.len() - 4,
            };
            for len in 0..fixed {
                assert!(Message::decode(&bytes[4..4 + len]).is_err());
            }
        }
    }

    #[test]
    fn rejects_invalid_input() {
        assert!(Message::decode(&[0x7F]).is_err());
        assert!(Message::decode(&[0x12, 0]).is_err());
        assert!(Message::read_from(&mut &[0u8, 0, 0, 0][..]).is_err());
        assert!(Message::read_from(&mut &[0xFFu8, 0xFF, 0xFF, 0xFF][..]).is_err());
    }
}
