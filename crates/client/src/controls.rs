//! Keyboard and gamepad, read through the player's bindings (Settings >
//! Keys and Gamepad). The left stick of a gamepad always steers and
//! thrusts; everything else comes from the bindings.

use crate::options::{bindable, Action, Key, KeyBind, KeyState, Options, PadButton};
use macroquad::prelude::*;
use sim::ship::Input;
use std::collections::HashSet;

/// The keyboard this frame.
pub struct Keyboard {
    down: HashSet<KeyCode>,
    pressed: HashSet<KeyCode>,
    backspaces: u32,
}

impl Keyboard {
    pub fn now(backspace_repeat: &mut KeyRepeat) -> Self {
        let down = get_keys_down();
        let pressed = get_keys_pressed();
        let backspaces = backspace_repeat.update(
            pressed.contains(&KeyCode::Backspace),
            down.contains(&KeyCode::Backspace),
            get_frame_time(),
        );
        Self {
            down,
            pressed,
            backspaces,
        }
    }

    /// Backward deletions due this frame. Binding capture still sees raw presses.
    pub fn backspaces(&self) -> u32 {
        self.backspaces
    }

    fn any(set: &HashSet<KeyCode>, key: Key) -> bool {
        match key {
            Key::Code(c) => set.contains(&c),
            Key::Shift => set.contains(&KeyCode::LeftShift) || set.contains(&KeyCode::RightShift),
            Key::Ctrl => {
                set.contains(&KeyCode::LeftControl) || set.contains(&KeyCode::RightControl)
            }
            Key::Alt => set.contains(&KeyCode::LeftAlt) || set.contains(&KeyCode::RightAlt),
        }
    }

    /// Keys pressed this frame that Settings can bind.
    pub fn pressed_keys(&self) -> Vec<Key> {
        self.pressed.iter().filter_map(|&c| bindable(c)).collect()
    }
}

impl KeyState for Keyboard {
    fn down(&self, key: Key) -> bool {
        Self::any(&self.down, key)
    }
    fn pressed(&self, key: Key) -> bool {
        Self::any(&self.pressed, key)
    }
}

/// What each action is doing this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Actions {
    pub held: [bool; 35],
    pub pressed: [bool; 35],
}

impl Default for Actions {
    fn default() -> Self {
        Self {
            held: [false; 35],
            pressed: [false; 35],
        }
    }
}

impl Actions {
    pub fn held(&self, a: Action) -> bool {
        self.held[a.index()]
    }
    pub fn pressed(&self, a: Action) -> bool {
        self.pressed[a.index()]
    }

    /// The ship's controls: held (`.0`) and pressed this frame (`.1`).
    pub fn ship_input(&self) -> (Input, Input) {
        use Action as A;
        let h = |a| self.held(a);
        let p = |a| self.pressed(a);
        let held = Input {
            forward: h(A::Forward),
            backward: h(A::Backward),
            left: h(A::Left),
            right: h(A::Right),
            afterburner: h(A::Afterburner),
            bullet: h(A::Gun),
            bomb: h(A::Bomb),
            mine: h(A::Mine),
            ..Input::NONE
        };
        let pressed = Input {
            repel: p(A::Repel),
            burst: p(A::Burst),
            thor: p(A::Thor),
            decoy: p(A::Decoy),
            brick: p(A::Brick),
            rocket: p(A::Rocket),
            portal: p(A::Portal),
            warp: p(A::Warp),
            multifire: p(A::Multifire),
            stealth: p(A::Stealth),
            cloak: p(A::Cloak),
            xradar: p(A::Xradar),
            antiwarp: p(A::Antiwarp),
            ..Input::NONE
        };
        (held, pressed)
    }

    /// The keys that act on the player selected in the roster: Attach
    /// (F7) with `selected`, Detach turrets (Ctrl+F7).
    pub fn roster_input(&self, selected: Option<u16>) -> Input {
        // Ctrl+F7 (Detach turrets) wins over F7 when both match.
        let detach = self.pressed(Action::DetachTurrets);
        Input {
            attach: if self.pressed(Action::Attach) && !detach {
                selected
            } else {
                None
            },
            detach_turrets: detach,
            ..Input::NONE
        }
    }
}

/// Actions from the keyboard alone (pure, for tests).
pub fn keyboard_actions(o: &Options, keys: &impl KeyState) -> Actions {
    let mut a = Actions::default();
    for action in Action::ALL {
        let binds: &[KeyBind] = o.binds(action);
        a.held[action.index()] = binds.iter().any(|b| b.held(keys));
        a.pressed[action.index()] = binds.iter().any(|b| b.pressed(keys));
    }
    a
}

/// Gamepads, if the system has any (none is fine).
pub struct Gamepads {
    gilrs: Option<gilrs::Gilrs>,
    down: HashSet<PadButton>,
    stick: (f32, f32),
}

/// How far the left stick must lean to count.
const STICK: f32 = 0.5;

fn pad_button(b: gilrs::Button) -> Option<PadButton> {
    use gilrs::Button as B;
    Some(match b {
        B::South => PadButton::South,
        B::East => PadButton::East,
        B::West => PadButton::West,
        B::North => PadButton::North,
        B::DPadUp => PadButton::DpadUp,
        B::DPadDown => PadButton::DpadDown,
        B::DPadLeft => PadButton::DpadLeft,
        B::DPadRight => PadButton::DpadRight,
        B::LeftTrigger => PadButton::L1,
        B::RightTrigger => PadButton::R1,
        B::LeftTrigger2 => PadButton::L2,
        B::RightTrigger2 => PadButton::R2,
        B::LeftThumb => PadButton::L3,
        B::RightThumb => PadButton::R3,
        B::Select => PadButton::Select,
        B::Start => PadButton::Start,
        B::Mode => PadButton::Mode,
        _ => return None,
    })
}

impl Gamepads {
    pub fn new() -> Self {
        Self {
            gilrs: gilrs::Gilrs::new().ok(),
            down: HashSet::new(),
            stick: (0.0, 0.0),
        }
    }

    /// Read the gamepads; returns the buttons pressed since last frame.
    pub fn poll(&mut self) -> Vec<PadButton> {
        let Some(g) = self.gilrs.as_mut() else {
            return Vec::new();
        };
        while g.next_event().is_some() {}
        let mut down = HashSet::new();
        let mut stick = (0.0f32, 0.0f32);
        for (_, pad) in g.gamepads() {
            for b in PadButton::ALL {
                let gb = match b {
                    PadButton::South => gilrs::Button::South,
                    PadButton::East => gilrs::Button::East,
                    PadButton::West => gilrs::Button::West,
                    PadButton::North => gilrs::Button::North,
                    PadButton::DpadUp => gilrs::Button::DPadUp,
                    PadButton::DpadDown => gilrs::Button::DPadDown,
                    PadButton::DpadLeft => gilrs::Button::DPadLeft,
                    PadButton::DpadRight => gilrs::Button::DPadRight,
                    PadButton::L1 => gilrs::Button::LeftTrigger,
                    PadButton::R1 => gilrs::Button::RightTrigger,
                    PadButton::L2 => gilrs::Button::LeftTrigger2,
                    PadButton::R2 => gilrs::Button::RightTrigger2,
                    PadButton::L3 => gilrs::Button::LeftThumb,
                    PadButton::R3 => gilrs::Button::RightThumb,
                    PadButton::Select => gilrs::Button::Select,
                    PadButton::Start => gilrs::Button::Start,
                    PadButton::Mode => gilrs::Button::Mode,
                };
                debug_assert_eq!(pad_button(gb), Some(b));
                if pad.is_pressed(gb) {
                    down.insert(b);
                }
            }
            let x = pad.value(gilrs::Axis::LeftStickX);
            let y = pad.value(gilrs::Axis::LeftStickY);
            if x.abs() > stick.0.abs() {
                stick.0 = x;
            }
            if y.abs() > stick.1.abs() {
                stick.1 = y;
            }
        }
        let pressed = down.difference(&self.down).copied().collect();
        self.down = down;
        self.stick = stick;
        pressed
    }

    /// Add the gamepads to the keyboard's actions.
    pub fn add_to(&self, o: &Options, pressed: &[PadButton], a: &mut Actions) {
        for action in Action::ALL {
            let i = action.index();
            for b in o.pad_buttons(action) {
                a.held[i] |= self.down.contains(b);
                a.pressed[i] |= pressed.contains(b);
            }
        }
        // The left stick: up thrusts, down reverses, sideways turns.
        let (x, y) = self.stick;
        a.held[Action::Forward.index()] |= y > STICK;
        a.held[Action::Backward.index()] |= y < -STICK;
        a.held[Action::Left.index()] |= x < -STICK;
        a.held[Action::Right.index()] |= x > STICK;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::Mod;

    struct Held(Vec<Key>, Vec<Key>);
    impl KeyState for Held {
        fn down(&self, key: Key) -> bool {
            self.0.contains(&key)
        }
        fn pressed(&self, key: Key) -> bool {
            self.1.contains(&key)
        }
    }

    #[test]
    fn attach_key_uses_roster_selection() {
        let o = Options::default();
        let f7 = Key::Code(KeyCode::F7);
        let a = keyboard_actions(&o, &Held(vec![f7], vec![f7]));
        let input = a.roster_input(Some(5));
        assert_eq!(input.attach, Some(5));
        assert!(!input.detach_turrets);
        // Nobody selected: nothing to attach to.
        assert_eq!(a.roster_input(None).attach, None);
    }

    #[test]
    fn detach_turrets_key_maps() {
        let o = Options::default();
        let f7 = Key::Code(KeyCode::F7);
        let a = keyboard_actions(&o, &Held(vec![f7, Key::Ctrl], vec![f7]));
        let input = a.roster_input(Some(5));
        assert!(input.detach_turrets, "Ctrl+F7");
        assert_eq!(input.attach, None);
    }

    #[test]
    fn every_bindable_action_has_an_effect() {
        for a in crate::options::Action::ALL {
            assert!(a.built(), "{a:?} does nothing yet");
        }
    }

    #[test]
    fn default_keys_fly_as_continuum() {
        let o = Options::default();
        let tab = Key::Code(KeyCode::Tab);
        let up = Key::Code(KeyCode::Up);
        let (held, pressed) =
            keyboard_actions(&o, &Held(vec![up, Key::Shift, tab], vec![tab])).ship_input();
        assert!(held.forward && held.afterburner && held.mine && !held.bomb);
        assert!(!pressed.repel);
        let ins = Key::Code(KeyCode::Insert);
        let (_, pressed) = keyboard_actions(&o, &Held(vec![ins], vec![ins])).ship_input();
        assert!(pressed.warp && !pressed.portal);
        let (_, pressed) =
            keyboard_actions(&o, &Held(vec![ins, Key::Shift], vec![ins])).ship_input();
        assert!(pressed.portal && !pressed.warp);
    }

    #[test]
    fn rebinding_moves_an_action() {
        let mut o = Options::default();
        let f = Key::Code(KeyCode::F);
        o.keys[Action::Gun.index()] = vec![KeyBind {
            key: f,
            shift: Mod::Any,
            ctrl: Mod::Any,
            alt: Mod::Any,
        }];
        let (held, _) = keyboard_actions(&o, &Held(vec![f], vec![f])).ship_input();
        assert!(held.bullet);
        let (held, _) = keyboard_actions(&o, &Held(vec![Key::Ctrl], vec![])).ship_input();
        assert!(!held.bullet);
    }
}

/// A held key that repeats, as Windows repeats a held key: one step when
/// pressed, then after [`KeyRepeat::DELAY`] a step every
/// [`KeyRepeat::RATE`] seconds while it stays down (the roster's PgUp /
/// PgDn: owner, 2026-12-03).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyRepeat {
    /// Seconds held so far.
    held_for: f32,
    /// Steps taken since it was pressed (the first included).
    steps: u32,
}

impl KeyRepeat {
    /// Windows' default keyboard delay (the second of four settings).
    pub const DELAY: f32 = 0.5;
    /// Windows' default repeat rate, about 30 a second.
    pub const RATE: f32 = 1.0 / 30.0;

    /// Steps to take this frame of `dt` seconds.
    pub fn update(&mut self, pressed: bool, held: bool, dt: f32) -> u32 {
        if pressed {
            *self = Self {
                held_for: 0.0,
                steps: 1,
            };
            return 1;
        }
        if !held || self.steps == 0 {
            *self = Self::default();
            return 0;
        }
        self.held_for += dt;
        if self.held_for < Self::DELAY {
            return 0;
        }
        // Steps due so far: the first, then one per RATE after DELAY.
        let due = 1 + ((self.held_for - Self::DELAY) / Self::RATE) as u32 + 1;
        let n = due.saturating_sub(self.steps);
        self.steps = due;
        n
    }
}

#[cfg(test)]
mod repeat_tests {
    use super::KeyRepeat;

    #[test]
    fn a_tap_steps_once() {
        let mut r = KeyRepeat::default();
        assert_eq!(r.update(true, true, 0.016), 1);
        assert_eq!(r.update(false, false, 0.016), 0);
        assert_eq!(r.update(false, false, 0.016), 0);
    }

    #[test]
    fn holding_repeats_after_the_delay() {
        let mut r = KeyRepeat::default();
        let dt = 1.0 / 60.0;
        let mut steps = r.update(true, true, dt);
        // Nothing more until half a second has passed.
        for _ in 0..29 {
            steps += r.update(false, true, dt);
        }
        assert_eq!(steps, 1);
        // Then about 30 a second.
        for _ in 0..60 {
            steps += r.update(false, true, dt);
        }
        assert!((30..=33).contains(&steps), "{steps}");
        // Let go: it stops.
        assert_eq!(r.update(false, false, dt), 0);
        assert_eq!(r.update(false, true, dt), 0, "held without a new press");
    }
}
