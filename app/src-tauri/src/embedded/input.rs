//! Keyboard -> DS button mapping for the embedded core.
//!
//! The frontend sends raw `KeyboardEvent.code` strings (layout-independent
//! physical key identifiers) and this module owns the translation to
//! [`melonds_sys::Keys`]. Keeping the mapping on the Rust side rather than in
//! the Svelte component means it is unit-testable without a browser, and the
//! bit layout stays in exactly one place.
//!
//! # Bindings
//!
//! These follow melonDS's own desktop frontend, which is the convention a DS
//! emulator user will already have in their fingers:
//!
//! | DS button | Keys |
//! | --- | --- |
//! | D-pad | arrow keys |
//! | A | `X` |
//! | B | `Z` |
//! | X | `S` |
//! | Y | `A` |
//! | L | `Q` |
//! | R | `W` |
//! | Start | `Enter` / `Return` |
//! | Select | `Backspace` / right `Shift` |
//!
//! `Z`/`X` for B/A is the part people get wrong in both directions: melonDS
//! maps **A to the `X` key** (the right-hand one of the pair, matching the
//! DS's physical layout where A sits right of B), not to `Z`.

use std::collections::BTreeSet;

use melonds_sys::Keys;

/// Translates one `KeyboardEvent.code` into the DS button it drives, or
/// `None` if the key isn't bound.
pub fn key_for_code(code: &str) -> Option<Keys> {
    Some(match code {
        "ArrowUp" => Keys::UP,
        "ArrowDown" => Keys::DOWN,
        "ArrowLeft" => Keys::LEFT,
        "ArrowRight" => Keys::RIGHT,
        "KeyX" => Keys::A,
        "KeyZ" => Keys::B,
        "KeyS" => Keys::X,
        "KeyA" => Keys::Y,
        "KeyQ" => Keys::L,
        "KeyW" => Keys::R,
        "Enter" | "NumpadEnter" => Keys::START,
        "Backspace" | "ShiftRight" => Keys::SELECT,
        _ => return None,
    })
}

/// Also accepts plain button names (`"a"`, `"start"`, `"dpad_up"`, ...) so
/// tests, scripted input and any future gamepad layer can address buttons
/// directly instead of pretending to be a keyboard.
pub fn key_for_button_name(name: &str) -> Option<Keys> {
    Some(match name.to_ascii_lowercase().as_str() {
        "a" => Keys::A,
        "b" => Keys::B,
        "x" => Keys::X,
        "y" => Keys::Y,
        "l" => Keys::L,
        "r" => Keys::R,
        "start" => Keys::START,
        "select" => Keys::SELECT,
        "up" | "dpad_up" => Keys::UP,
        "down" | "dpad_down" => Keys::DOWN,
        "left" | "dpad_left" => Keys::LEFT,
        "right" | "dpad_right" => Keys::RIGHT,
        _ => return None,
    })
}

/// Resolves either spelling of an input token. Keyboard codes and button
/// names can share one namespace because no `KeyboardEvent.code` is also a
/// bare button name -- codes are `KeyA`/`ArrowUp`/`Enter`, names are
/// `a`/`up`/`start`.
pub fn key_for_token(token: &str) -> Option<Keys> {
    key_for_code(token).or_else(|| key_for_button_name(token))
}

/// The set of physically-held keys, kept as tokens rather than as a folded
/// bitmask.
///
/// Holding the *codes* rather than accumulating a mask matters because the
/// webview can drop a `keyup` entirely -- the window losing focus mid-press is
/// the common case, and on macOS a Cmd-chord swallows the release. With the
/// codes retained, [`Self::clear`] on blur restores a known-good state, and a
/// duplicate `keydown` from auto-repeat is idempotent instead of being
/// double-counted.
#[derive(Debug, Default)]
pub struct HeldKeys {
    codes: BTreeSet<String>,
}

impl HeldKeys {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a press/release of a keyboard code or a bare button name.
    /// Returns `true` if the held set changed, so the caller can skip pushing
    /// an identical mask to the emulator thread on every auto-repeat
    /// `keydown`.
    pub fn apply(&mut self, token: &str, pressed: bool) -> bool {
        if key_for_token(token).is_none() {
            return false;
        }
        if pressed {
            self.codes.insert(token.to_owned())
        } else {
            self.codes.remove(token)
        }
    }

    /// Releases everything. Called when the emulator view loses focus.
    pub fn clear(&mut self) -> bool {
        let changed = !self.codes.is_empty();
        self.codes.clear();
        changed
    }

    /// The mask to hand to `Emulator::set_keys`.
    pub fn mask(&self) -> Keys {
        self.codes
            .iter()
            .filter_map(|c| key_for_token(c))
            .fold(Keys::none(), |acc, k| acc | k)
    }

    /// Bound keys currently held, for the UI's on-screen button readout.
    pub fn held_codes(&self) -> Vec<String> {
        self.codes.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_and_b_are_not_swapped() {
        // The single easiest thing to get wrong. melonDS binds A (the
        // right-hand DS face button) to the X key and B to Z.
        assert_eq!(key_for_code("KeyX"), Some(Keys::A));
        assert_eq!(key_for_code("KeyZ"), Some(Keys::B));
        // ...and the DS's own X/Y are a separate pair on S/A.
        assert_eq!(key_for_code("KeyS"), Some(Keys::X));
        assert_eq!(key_for_code("KeyA"), Some(Keys::Y));
    }

    #[test]
    fn dpad_maps_to_the_arrow_keys() {
        assert_eq!(key_for_code("ArrowUp"), Some(Keys::UP));
        assert_eq!(key_for_code("ArrowDown"), Some(Keys::DOWN));
        assert_eq!(key_for_code("ArrowLeft"), Some(Keys::LEFT));
        assert_eq!(key_for_code("ArrowRight"), Some(Keys::RIGHT));
    }

    #[test]
    fn unbound_keys_are_ignored_rather_than_defaulting_to_something() {
        assert_eq!(key_for_code("KeyP"), None);
        assert_eq!(key_for_code("Escape"), None);
        assert_eq!(key_for_code(""), None);
    }

    #[test]
    fn held_set_folds_into_a_combined_mask() {
        let mut held = HeldKeys::new();
        assert_eq!(held.mask(), Keys::none());

        assert!(held.apply("ArrowUp", true));
        assert!(held.apply("KeyX", true));
        let mask = held.mask();
        assert!(mask.contains(Keys::UP));
        assert!(mask.contains(Keys::A));
        assert!(!mask.contains(Keys::B));

        assert!(held.apply("ArrowUp", false));
        assert!(!held.mask().contains(Keys::UP));
        assert!(held.mask().contains(Keys::A));
    }

    #[test]
    fn repeated_keydown_does_not_report_a_change() {
        // Browsers fire keydown repeatedly while a key is held. Treating each
        // one as a change would spam the command channel at the OS repeat rate.
        let mut held = HeldKeys::new();
        assert!(held.apply("KeyX", true));
        assert!(!held.apply("KeyX", true));
        assert!(!held.apply("KeyX", true));
        assert_eq!(held.mask(), Keys::A);
    }

    #[test]
    fn unbound_keys_never_mark_the_set_dirty() {
        let mut held = HeldKeys::new();
        assert!(!held.apply("KeyP", true));
        assert!(!held.apply("KeyP", false));
        assert_eq!(held.mask(), Keys::none());
        assert!(held.held_codes().is_empty());
    }

    #[test]
    fn clear_releases_everything_and_reports_whether_it_had_to() {
        let mut held = HeldKeys::new();
        held.apply("ArrowLeft", true);
        held.apply("KeyZ", true);
        assert!(held.clear());
        assert_eq!(held.mask(), Keys::none());
        // Clearing an already-empty set is not a change, so blur events while
        // nothing is held don't generate traffic.
        assert!(!held.clear());
    }

    #[test]
    fn releasing_a_key_that_was_never_pressed_is_harmless() {
        let mut held = HeldKeys::new();
        assert!(!held.apply("KeyZ", false));
        assert_eq!(held.mask(), Keys::none());
    }

    #[test]
    fn button_names_cover_every_ds_button() {
        for (name, expected) in [
            ("a", Keys::A),
            ("B", Keys::B),
            ("x", Keys::X),
            ("y", Keys::Y),
            ("l", Keys::L),
            ("r", Keys::R),
            ("start", Keys::START),
            ("select", Keys::SELECT),
            ("up", Keys::UP),
            ("dpad_down", Keys::DOWN),
            ("left", Keys::LEFT),
            ("RIGHT", Keys::RIGHT),
        ] {
            assert_eq!(key_for_button_name(name), Some(expected), "for {name}");
        }
        assert_eq!(key_for_button_name("turbo"), None);
    }

    #[test]
    fn codes_and_button_names_share_one_namespace_without_colliding() {
        // The keyboard code "KeyA" drives the DS's Y button; the button name
        // "a" drives A. Both must survive going through one resolver.
        assert_eq!(key_for_token("KeyA"), Some(Keys::Y));
        assert_eq!(key_for_token("a"), Some(Keys::A));
        assert_eq!(key_for_token("start"), Some(Keys::START));
        assert_eq!(key_for_token("Enter"), Some(Keys::START));
        assert_eq!(key_for_token("nonsense"), None);
    }

    #[test]
    fn on_screen_buttons_and_the_keyboard_can_be_held_together() {
        // An on-screen D-pad press and a keyboard A press have to combine,
        // not replace each other.
        let mut held = HeldKeys::new();
        assert!(held.apply("up", true));
        assert!(held.apply("KeyX", true));
        let mask = held.mask();
        assert!(mask.contains(Keys::UP) && mask.contains(Keys::A));

        // Releasing the on-screen one leaves the keyboard one held.
        assert!(held.apply("up", false));
        assert_eq!(held.mask(), Keys::A);
    }
}
