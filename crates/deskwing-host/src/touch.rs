//! Replays the fingers of the iPad as native Windows touch input.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use deskwing_protocol::{TouchPhase, TouchPoint};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Controls::{
    CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE,
    POINTER_FEEDBACK_DEFAULT, POINTER_TYPE_INFO, POINTER_TYPE_INFO_0,
};
use windows::Win32::UI::Input::Pointer::{
    InjectSyntheticPointerInput, POINTER_FLAGS, POINTER_FLAG_CANCELED, POINTER_FLAG_DOWN,
    POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE, POINTER_FLAG_UP, POINTER_FLAG_UPDATE,
    POINTER_INFO, POINTER_TOUCH_INFO,
};
use windows::Win32::UI::WindowsAndMessaging::{PT_TOUCH, TOUCH_MASK_CONTACTAREA};

use crate::monitor::Bounds;

const MAX_FINGERS: usize = 10;
/// Windows cancels a finger that stays still without being refreshed.
const REFRESH_PERIOD: Duration = Duration::from_millis(50);
/// Half the side of the contact area reported to Windows, in pixels.
const CONTACT_RADIUS: i32 = 2;

/// Injects touches until the sender is dropped, then lifts every finger.
pub fn run(touches: Receiver<Vec<TouchPoint>>, bounds: Bounds) -> windows::core::Result<()> {
    let device = PointerDevice::new()?;
    let mut fingers = Fingers::new(bounds);
    let mut failing = false;
    loop {
        let message = if fingers.down.is_empty() {
            touches.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            touches.recv_timeout(REFRESH_PERIOD)
        };
        let contacts = match message {
            Ok(points) => fingers.apply(&points),
            Err(RecvTimeoutError::Timeout) => fingers.apply(&[]),
            Err(RecvTimeoutError::Disconnected) => {
                // The device may be refusing input, and is destroyed anyway.
                let _ = device.inject(&fingers.cancel_all());
                return Ok(());
            }
        };
        match device.inject(&contacts) {
            Ok(()) => failing = false,
            Err(error) => {
                // Expected on the lock screen or above an administrator window.
                if !failing {
                    eprintln!("Toucher refusé par Windows : {}", error.message());
                }
                failing = true;
                fingers.down.clear();
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Contact {
    id: u8,
    phase: TouchPhase,
    x: i32,
    y: i32,
}

/// Fingers currently on the glass. Windows wants all of them in each update,
/// while the iPad only sends those that changed.
struct Fingers {
    bounds: Bounds,
    down: BTreeMap<u8, (i32, i32)>,
}

impl Fingers {
    fn new(bounds: Bounds) -> Self {
        Self {
            bounds,
            down: BTreeMap::new(),
        }
    }

    fn apply(&mut self, points: &[TouchPoint]) -> Vec<Contact> {
        let mut changed = BTreeMap::new();
        for point in points {
            let position = self.to_pixels(point);
            let known = self.down.contains_key(&point.id);
            let phase = match point.phase {
                TouchPhase::Down if !known && self.down.len() < MAX_FINGERS => TouchPhase::Down,
                // A finger whose start was missed or refused does not exist.
                _ if !known => continue,
                TouchPhase::Down => TouchPhase::Move,
                other => other,
            };
            match phase {
                TouchPhase::Down | TouchPhase::Move => self.down.insert(point.id, position),
                TouchPhase::Up | TouchPhase::Cancel => self.down.remove(&point.id),
            };
            changed.insert(point.id, contact(point.id, phase, position));
        }
        for (&id, &position) in &self.down {
            changed
                .entry(id)
                .or_insert_with(|| contact(id, TouchPhase::Move, position));
        }
        changed.into_values().collect()
    }

    fn cancel_all(&mut self) -> Vec<Contact> {
        std::mem::take(&mut self.down)
            .into_iter()
            .map(|(id, position)| contact(id, TouchPhase::Cancel, position))
            .collect()
    }

    fn to_pixels(&self, point: &TouchPoint) -> (i32, i32) {
        let scale = |value: u16, side: u32| {
            (u64::from(value) * u64::from(side.saturating_sub(1)) / u64::from(u16::MAX)) as i32
        };
        (
            self.bounds.left + scale(point.x, self.bounds.width),
            self.bounds.top + scale(point.y, self.bounds.height),
        )
    }
}

fn contact(id: u8, phase: TouchPhase, (x, y): (i32, i32)) -> Contact {
    Contact { id, phase, x, y }
}

struct PointerDevice(HSYNTHETICPOINTERDEVICE);

impl PointerDevice {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            CreateSyntheticPointerDevice(PT_TOUCH, MAX_FINGERS as u32, POINTER_FEEDBACK_DEFAULT)
        }
        .map(Self)
    }

    fn inject(&self, contacts: &[Contact]) -> windows::core::Result<()> {
        if contacts.is_empty() {
            return Ok(());
        }
        let pointers: Vec<_> = contacts.iter().map(pointer_info).collect();
        unsafe { InjectSyntheticPointerInput(self.0, &pointers) }
    }
}

impl Drop for PointerDevice {
    fn drop(&mut self) {
        unsafe { DestroySyntheticPointerDevice(self.0) };
    }
}

fn flags(phase: TouchPhase) -> POINTER_FLAGS {
    let touching = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
    match phase {
        TouchPhase::Down => POINTER_FLAG_DOWN | touching,
        TouchPhase::Move => POINTER_FLAG_UPDATE | touching,
        TouchPhase::Up => POINTER_FLAG_UP,
        TouchPhase::Cancel => POINTER_FLAG_UP | POINTER_FLAG_CANCELED,
    }
}

fn pointer_info(contact: &Contact) -> POINTER_TYPE_INFO {
    let &Contact { id, phase, x, y } = contact;
    POINTER_TYPE_INFO {
        r#type: PT_TOUCH,
        Anonymous: POINTER_TYPE_INFO_0 {
            touchInfo: POINTER_TOUCH_INFO {
                pointerInfo: POINTER_INFO {
                    pointerType: PT_TOUCH,
                    pointerId: id.into(),
                    pointerFlags: flags(phase),
                    ptPixelLocation: POINT { x, y },
                    ..Default::default()
                },
                touchMask: TOUCH_MASK_CONTACTAREA,
                rcContact: RECT {
                    left: x - CONTACT_RADIUS,
                    top: y - CONTACT_RADIUS,
                    right: x + CONTACT_RADIUS,
                    bottom: y + CONTACT_RADIUS,
                },
                ..Default::default()
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fingers() -> Fingers {
        // A second screen placed on the left of the main one.
        Fingers::new(Bounds {
            left: -1920,
            top: 100,
            width: 1920,
            height: 1080,
        })
    }

    fn point(id: u8, phase: TouchPhase, x: u16, y: u16) -> TouchPoint {
        TouchPoint { id, phase, x, y }
    }

    #[test]
    fn corners_map_to_the_first_and_last_pixels() {
        let fingers = fingers();
        let corner = |value| fingers.to_pixels(&point(0, TouchPhase::Down, value, value));
        assert_eq!(corner(0), (-1920, 100));
        assert_eq!(corner(u16::MAX), (-1, 1179));
    }

    #[test]
    fn repeats_the_fingers_that_did_not_change() {
        let mut fingers = fingers();
        fingers.apply(&[point(0, TouchPhase::Down, 0, 0)]);
        assert_eq!(
            fingers.apply(&[point(1, TouchPhase::Down, u16::MAX, 0)]),
            [
                contact(0, TouchPhase::Move, (-1920, 100)),
                contact(1, TouchPhase::Down, (-1, 100)),
            ]
        );
        assert_eq!(
            fingers.apply(&[point(0, TouchPhase::Up, 0, 0)]),
            [
                contact(0, TouchPhase::Up, (-1920, 100)),
                contact(1, TouchPhase::Move, (-1, 100)),
            ]
        );
        assert_eq!(
            fingers.cancel_all(),
            [contact(1, TouchPhase::Cancel, (-1, 100))]
        );
        assert_eq!(fingers.apply(&[]), []);
    }

    #[test]
    fn ignores_fingers_that_never_landed() {
        let mut fingers = fingers();
        assert_eq!(fingers.apply(&[point(4, TouchPhase::Move, 0, 0)]), []);
        assert_eq!(fingers.apply(&[point(4, TouchPhase::Up, 0, 0)]), []);
    }
}
