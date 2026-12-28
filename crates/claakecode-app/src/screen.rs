//! Screens made in Rust. A screen keeps its state, decides, and draws itself in HTML. The window
//! (`src/components/RustScreen.tsx`) only puts the drawing in place, and tells what the user did.

use serde::{Deserialize, Serialize};

pub mod icons;

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// What the user did. `on` is a value that the drawing gave to an element: it comes back as it went. The places are on the
/// stage, the part of a screen where things are moved by hand, from its top left corner.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Event<Action, Grab> {
    /// A button or a key was pressed, or a field was changed.
    Act {
        on: Action,
        #[serde(default)]
        value: String,
    },
    Press {
        on: Option<Grab>,
        at: Point,
    },
    Move {
        at: Point,
    },
    Release {
        at: Point,
    },
    /// The system took the pointer away.
    Cancel,
    Scroll {
        by: Point,
    },
    Zoom {
        by: f64,
        at: Point,
    },
    Size {
        width: f64,
        height: f64,
    },
    /// The screen is no longer shown.
    Gone,
}

#[derive(Debug, Clone, Serialize)]
pub struct Drawing {
    /// Its number: an older drawing that comes late is not shown.
    pub at: u64,
    pub html: String,
}

/// A value for `data-act`, `data-grab` or `data-keys`.
pub fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// `850 ms`, `4,2 s`, `2 min 05`.
pub fn lapse(ms: u64, french: bool) -> String {
    if ms < 1_000 {
        return format!("{ms} ms");
    }
    if ms < 60_000 {
        let tenths = (ms + 50) / 100;
        let comma = if french { ',' } else { '.' };
        return if tenths % 10 == 0 { format!("{} s", tenths / 10) } else { format!("{}{comma}{} s", tenths / 10, tenths % 10) };
    }
    let seconds = (ms + 500) / 1_000;
    format!("{} min {:02}", seconds / 60, seconds % 60)
}

/// `7 400` or `7,400`.
pub fn thousands(count: u32, french: bool) -> String {
    let digits = count.to_string();
    let mut written = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place) % 3 == 0 {
            written.push(if french { '\u{202f}' } else { ',' });
        }
        written.push(digit);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_the_user_writes_them() {
        let lapses = [850, 2_000, 4_240, 59_960, 125_000].map(|ms| lapse(ms, true));
        assert_eq!(lapses, ["850 ms", "2 s", "4,2 s", "60 s", "2 min 05"]);
        assert_eq!(lapse(4_240, false), "4.2 s");
        assert_eq!([7, 7_400, 1_234_567].map(|count| thousands(count, false)), ["7", "7,400", "1,234,567"]);
        assert_eq!(thousands(7_400, true), "7\u{202f}400");
    }
}
