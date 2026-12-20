//! The player's key bindings, read from the game's Input.ini.
//!
//! The game takes its key bindings from a profile on the server (its config
//! set of key bindings) and writes them over Input.ini at each launch; an
//! empty profile resets them to the defaults. The bindings the player set
//! are the ones in their Input.ini, so before each launch the launcher reads
//! that file, turns each binding into the profile's string and uploads them
//! (`POST /rcps/bindings`); the key it gets back goes in the game's API
//! base, and the server stores the bindings when that game logs in.
//!
//! Input.ini only holds the bindings the player changed
//! (`KSCustomActionKeyMappings`, `KSCustomAxisKeyMappings` in
//! `[/Script/Killstreak.KSPlayerInput]`); the others are DefaultInput.ini's.
//! A binding's string is `"KBM1,KBM2,GP1,GP2"`: two keyboard and mouse keys,
//! then two gamepad keys, `None` for an empty slot.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// One binding of the profile: a `CustomInputActionKeys` (no scale) or
/// `CustomInputAxisKeys` entry of DefaultInput.ini, with its default string.
struct Binding {
    prop: u32,
    keyboard: &'static str,
    gamepad: &'static str,
    /// An axis binding's keyboard and gamepad scales.
    scales: Option<(f32, f32)>,
    default: &'static str,
}

const fn action(
    prop: u32,
    keyboard: &'static str,
    gamepad: &'static str,
    default: &'static str,
) -> Binding {
    Binding {
        prop,
        keyboard,
        gamepad,
        scales: None,
        default,
    }
}

const fn axis(
    prop: u32,
    name: &'static str,
    keyboard_scale: f32,
    default: &'static str,
) -> Binding {
    Binding {
        prop,
        keyboard: name,
        gamepad: name,
        scales: Some((keyboard_scale, 1.0)),
        default,
    }
}

/// DefaultInput.ini's bindings (`[/Script/Killstreak.KSPlayerInputDefault]`)
/// and their default keys (`[/Script/Engine.InputSettings]`).
const BINDINGS: &[Binding] = &[
    axis(14, "MoveForward", 1.0, "W,Up,Gamepad_LeftY,None"),
    axis(15, "MoveForward", -1.0, "S,Down,Gamepad_LeftY,None"),
    axis(16, "MoveRight", -1.0, "A,Left,Gamepad_LeftX,None"),
    axis(17, "MoveRight", 1.0, "D,Right,Gamepad_LeftX,None"),
    action(
        18,
        "Jump",
        "Jump",
        "SpaceBar,None,Gamepad_FaceButton_Bottom,None",
    ),
    action(
        19,
        "Sprint",
        "Sprint",
        "LeftShift,None,Gamepad_LeftThumbstick,None",
    ),
    action(
        20,
        "Crouch",
        "Crouch",
        "C,None,Gamepad_RightThumbstick,None",
    ),
    action(
        21,
        "DodgeRoll",
        "DodgeRoll",
        "LeftControl,ThumbMouseButton,Gamepad_FaceButton_Right,None",
    ),
    action(
        22,
        "Fire",
        "Fire",
        "LeftMouseButton,None,Gamepad_RightTrigger,None",
    ),
    action(23, "Belt", "Belt", "G,None,Gamepad_LeftShoulder,None"),
    action(
        26,
        "Reload",
        "ContextualAction",
        "R,None,Gamepad_FaceButton_Left,None",
    ),
    action(
        28,
        "AltFire",
        "AltFire",
        "RightMouseButton,None,Gamepad_LeftTrigger,None",
    ),
    action(
        29,
        "AbilityOne",
        "AbilityOne",
        "Q,None,Gamepad_LeftShoulder,Gamepad_RightShoulder",
    ),
    action(31, "SwapWeapon1", "SwapWeapon1", "One,None,None,None"),
    action(32, "SwapWeapon2", "SwapWeapon2", "Two,None,None,None"),
    action(33, "SwapWeapon3", "SwapWeapon3", "Three,None,None,None"),
    action(34, "SwapUp", "SwapUp", "MouseScrollUp,None,None,None"),
    action(
        35,
        "SwapDown",
        "SwapGamepad",
        "MouseScrollDown,None,Gamepad_FaceButton_Top,None",
    ),
    action(36, "OpenMap", "OpenMap", "M,None,None,None"),
    action(
        37,
        "Scoreboard",
        "Scoreboard",
        "Tab,None,Gamepad_Special_Left,None",
    ),
    action(40, "PushToTalk", "PushToTalk", "T,None,None,None"),
    action(
        67,
        "ContextualPing",
        "ContextualPing",
        "MiddleMouseButton,None,Gamepad_DPad_Down,None",
    ),
    action(
        68,
        "SwapGadget",
        "SwapGadget",
        "Five,None,Gamepad_LeftThumbstick,Gamepad_RightThumbstick",
    ),
    action(69, "GyroReset", "GyroReset", "None,None,None,None"),
    action(
        70,
        "Pickup",
        "ContextualAction",
        // DefaultInput.ini maps `PickUp` (a name the game matches whatever
        // its case) to F.
        "F,None,Gamepad_FaceButton_Left,None",
    ),
    action(71, "Shop", "Shop", "B,None,Gamepad_DPad_Up,None"),
    action(
        72,
        "ToggleShoulder",
        "ToggleShoulder",
        "E,None,Gamepad_RightShoulder,None",
    ),
    action(75, "Melee", "Melee", "V,None,Gamepad_DPad_Right,None"),
    action(76, "SwapWeapon4", "SwapWeapon4", "Four,None,None,None"),
    action(
        82,
        "EmoteSelect",
        "EmoteSelect",
        "Z,None,Gamepad_DPad_Left,None",
    ),
    action(101, "QuipSelect", "QuipSelect", "X,None,None,None"),
    action(
        102,
        "CommunicationSelect",
        "CommunicationSelect",
        "Y,None,None,None",
    ),
    action(103, "SpraySelect", "SpraySelect", "Zero,None,None,None"),
    action(
        104,
        "VoteLeftHeld",
        "VoteLeftHeld",
        "F6,None,Gamepad_Special_Left,None",
    ),
    action(
        105,
        "VoteRightHeld",
        "VoteRightHeld",
        "F7,None,Gamepad_Special_Right,None",
    ),
    action(
        106,
        "TouchDoubleTapBinding_Left",
        "TouchDoubleTapBinding_Left",
        "None,None,None,None",
    ),
    action(
        107,
        "TouchDoubleTapBinding_Right",
        "TouchDoubleTapBinding_Right",
        "None,None,None,None",
    ),
];

/// The game's Input.ini (`-homedir=RogueCompany`).
pub fn input_ini() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join(r"RogueCompany\Saved\Config\WindowsNoEditor\Input.ini"))
}

/// The profile of the player's Input.ini: the string of every binding; None
/// without the file or when it cannot be read.
pub fn read() -> Option<BTreeMap<u32, String>> {
    let bytes = std::fs::read(input_ini()?).ok()?;
    profile(&decode(&bytes))
}

/// The text of an ini file: UTF-16 with a byte order mark, else UTF-8.
fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xff, 0xfe, rest @ ..] => {
            let units: Vec<u16> = rest
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The profile of an Input.ini's text; None when its custom bindings do not
/// parse (the launch then leaves the profile as it is).
pub fn profile(ini: &str) -> Option<BTreeMap<u32, String>> {
    let actions = custom_mappings(ini, "KSCustomActionKeyMappings")?;
    let axes = custom_mappings(ini, "KSCustomAxisKeyMappings")?;
    let mut profile = BTreeMap::new();
    for binding in BINDINGS {
        let defaults: Vec<&str> = binding.default.split(',').collect();
        let (keyboard, gamepad) = match binding.scales {
            None => (
                action_keys(&actions, binding.keyboard, "KBM_Mappings"),
                action_keys(&actions, binding.gamepad, "GP_Mappings"),
            ),
            Some((keyboard_scale, gamepad_scale)) => (
                axis_keys(&axes, binding.keyboard, "KBM_Mappings", keyboard_scale),
                axis_keys(&axes, binding.gamepad, "GP_Mappings", gamepad_scale),
            ),
        };
        let keyboard = match keyboard {
            Some(keys) => slots(keys.iter().filter(|k| !is_gamepad(k) && !is_touch(k))),
            None => slots(defaults[..2].iter()),
        };
        let gamepad = match gamepad {
            Some(keys) => slots(keys.iter().filter(|k| is_gamepad(k))),
            None => slots(defaults[2..].iter()),
        };
        profile.insert(binding.prop, format!("{keyboard},{gamepad}"));
    }
    Some(profile)
}

fn is_gamepad(key: &str) -> bool {
    key.starts_with("Gamepad_")
}

fn is_touch(key: &str) -> bool {
    key.starts_with("Touch")
}

/// The first two keys of `keys`, `None` for a missing one, comma-separated.
fn slots<'a, S: AsRef<str> + 'a>(keys: impl Iterator<Item = &'a S>) -> String {
    let mut keys: Vec<&str> = keys
        .map(AsRef::as_ref)
        .filter(|k| !k.is_empty())
        .take(2)
        .collect();
    keys.resize(2, "None");
    keys.join(",")
}

/// A value of Unreal's config text: `(a, b, c)`, `Name=value`, an atom or a
/// quoted string.
#[derive(Debug, Clone, PartialEq)]
enum Node {
    Atom(String),
    Pair(String, Box<Node>),
    List(Vec<Node>),
}

impl Node {
    fn items(&self) -> &[Node] {
        match self {
            Node::List(items) => items,
            _ => &[],
        }
    }

    /// The value named `name` among this list's items.
    fn field(&self, name: &str) -> Option<&Node> {
        self.items().iter().find_map(|item| match item {
            Node::Pair(key, value) if key == name => Some(&**value),
            _ => None,
        })
    }

    fn atom(&self) -> Option<&str> {
        match self {
            Node::Atom(text) => Some(text),
            _ => None,
        }
    }

    /// Every `Key=...` under this node, in order.
    fn keys(&self, out: &mut Vec<String>) {
        match self {
            Node::Pair(name, value) if name == "Key" => {
                out.extend(value.atom().map(str::to_string))
            }
            Node::Pair(_, value) => value.keys(out),
            Node::List(items) => items.iter().for_each(|item| item.keys(out)),
            Node::Atom(_) => {}
        }
    }
}

/// The custom mappings of `name` in `ini`, by action or axis name: an empty
/// map without the line; None when it does not parse.
fn custom_mappings(ini: &str, name: &str) -> Option<BTreeMap<String, Node>> {
    let prefix = format!("{name}=");
    let Some(line) = ini
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(&prefix))
    else {
        return Some(BTreeMap::new());
    };
    let mut parser = Parser {
        text: &line.as_bytes()[prefix.len()..],
        at: 0,
    };
    let value = parser.value()?;
    let mut mappings = BTreeMap::new();
    for entry in value.items() {
        // ("Name", (KBM_Mappings=..., GP_Mappings=...))
        let [name, groups] = entry.items() else {
            return None;
        };
        // The game matches names whatever their case (`FName`).
        mappings.insert(name.atom()?.to_ascii_lowercase(), groups.clone());
    }
    Some(mappings)
}

/// The keys of the custom action `name` for one device (`KBM_Mappings` or
/// `GP_Mappings`); None when the player did not change them.
fn action_keys(actions: &BTreeMap<String, Node>, name: &str, device: &str) -> Option<Vec<String>> {
    let group = actions.get(&name.to_ascii_lowercase())?.field(device)?;
    let mut keys = Vec::new();
    group.keys(&mut keys);
    Some(keys)
}

/// The keys of the custom axis `name` at `scale` for one device; None when
/// the player did not change them.
fn axis_keys(
    axes: &BTreeMap<String, Node>,
    name: &str,
    device: &str,
    scale: f32,
) -> Option<Vec<String>> {
    let group = axes.get(&name.to_ascii_lowercase())?.field(device)?;
    let mut keys = Vec::new();
    // ((-1.000000, (InputAxisKeyMappings=(...))), (1.000000, (...)))
    for entry in group.items() {
        let [at, mappings] = entry.items() else {
            continue;
        };
        let at: f32 = at.atom().and_then(|s| s.parse().ok()).unwrap_or(f32::NAN);
        if (at - scale).abs() < 1e-3 {
            mappings.keys(&mut keys);
        }
    }
    Some(keys)
}

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn skip_spaces(&mut self) {
        while self
            .text
            .get(self.at)
            .is_some_and(|b| b.is_ascii_whitespace())
        {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_spaces();
        self.text.get(self.at).copied()
    }

    fn value(&mut self) -> Option<Node> {
        match self.peek()? {
            b'(' => {
                self.at += 1;
                let mut items = Vec::new();
                if self.peek()? == b')' {
                    self.at += 1;
                    return Some(Node::List(items));
                }
                loop {
                    items.push(self.item()?);
                    match self.peek()? {
                        b',' => self.at += 1,
                        b')' => {
                            self.at += 1;
                            return Some(Node::List(items));
                        }
                        _ => return None,
                    }
                }
            }
            b'"' => {
                self.at += 1;
                let start = self.at;
                while *self.text.get(self.at)? != b'"' {
                    self.at += 1;
                }
                let text = String::from_utf8_lossy(&self.text[start..self.at]).into_owned();
                self.at += 1;
                Some(Node::Atom(text))
            }
            _ => {
                let start = self.at;
                while self
                    .text
                    .get(self.at)
                    .is_some_and(|b| !b"(),=\"".contains(b) && !b.is_ascii_whitespace())
                {
                    self.at += 1;
                }
                (self.at > start).then(|| {
                    Node::Atom(String::from_utf8_lossy(&self.text[start..self.at]).into_owned())
                })
            }
        }
    }

    /// A list item: `Name=value` or a value.
    fn item(&mut self) -> Option<Node> {
        let value = self.value()?;
        if let Node::Atom(name) = &value {
            if self.peek() == Some(b'=') {
                self.at += 1;
                return Some(Node::Pair(name.clone(), Box::new(self.value()?)));
            }
        }
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An AZERTY player's Input.ini, as the game writes it.
    const AZERTY: &str = r#"[/Script/Killstreak.KSPlayerInput]
GamepadLookAcceleration=(X=3.000000,Y=3.000000)
KSCustomActionKeyMappings=(("AbilityOne", (KBM_Mappings=((Mapping=(ActionName="AbilityOne",Key=A))),GP_Mappings=((Mapping=(ActionName="AbilityOne",Key=Gamepad_FaceButton_Bottom)),(Mapping=(ActionName="AbilityOne",Key=Gamepad_FaceButton_Right))))),("DodgeRoll", (KBM_Mappings=((Mapping=(ActionName="DodgeRoll",Key=LeftControl)),(Mapping=(ActionName="DodgeRoll",Key=T))),GP_Mappings=((Mapping=(ActionName="DodgeRoll",Key=Gamepad_FaceButton_Right))))),("SwapWeapon2", (KBM_Mappings=((Mapping=(ActionName="SwapWeapon2",Key=E_AccentAigu))))),("EmoteSelect", (KBM_Mappings=((Mapping=(ActionName="EmoteSelect",Key=W))),GP_Mappings=((Mapping=(ActionName="EmoteSelect",Key=Gamepad_DPad_Left))))),("EmoteSelectHold", (KBM_Mappings=((Mapping=(ActionName="EmoteSelectHold",Key=W),Type=Hold)),GP_Mappings=((Mapping=(ActionName="EmoteSelectHold",Key=Gamepad_DPad_Left),Type=Hold)))))
KSCustomAxisKeyMappings=(("MoveForward", (KBM_Mappings=((-1.000000, (InputAxisKeyMappings=((AxisName="MoveForward",Scale=-1.000000,Key=S),(AxisName="MoveForward",Scale=-1.000000,Key=Down)))),(1.000000, (InputAxisKeyMappings=((AxisName="MoveForward",Key=Z),(AxisName="MoveForward",Key=Up))))),GP_Mappings=((1.000000, (InputAxisKeyMappings=((AxisName="MoveForward",Key=Gamepad_LeftY))))),Touch_Mappings=((1.000000, (InputAxisKeyMappings=((AxisName="MoveForward",Key=TouchRegion1_FullAxisY))))))),("MoveRight", (KBM_Mappings=((-1.000000, (InputAxisKeyMappings=((AxisName="MoveRight",Scale=-1.000000,Key=Q),(AxisName="MoveRight",Scale=-1.000000,Key=Left)))),(1.000000, (InputAxisKeyMappings=((AxisName="MoveRight",Key=D),(AxisName="MoveRight",Key=Right))))),GP_Mappings=((1.000000, (InputAxisKeyMappings=((AxisName="MoveRight",Key=Gamepad_LeftX))))),Touch_Mappings=((1.000000, (InputAxisKeyMappings=((AxisName="MoveRight",Key=TouchRegion1_FullAxisX))))))))
"#;

    #[test]
    fn every_binding_has_a_default_of_four_keys() {
        assert_eq!(BINDINGS.len(), 37);
        for binding in BINDINGS {
            assert_eq!(binding.default.split(',').count(), 4, "{}", binding.prop);
        }
    }

    #[test]
    fn the_players_changes_go_over_the_defaults() {
        let profile = profile(AZERTY).unwrap();
        assert_eq!(profile.len(), 37);
        assert_eq!(profile[&14], "Z,Up,Gamepad_LeftY,None");
        assert_eq!(profile[&15], "S,Down,Gamepad_LeftY,None");
        assert_eq!(profile[&16], "Q,Left,Gamepad_LeftX,None");
        assert_eq!(profile[&17], "D,Right,Gamepad_LeftX,None");
        assert_eq!(
            profile[&29],
            "A,None,Gamepad_FaceButton_Bottom,Gamepad_FaceButton_Right"
        );
        assert_eq!(profile[&21], "LeftControl,T,Gamepad_FaceButton_Right,None");
        assert_eq!(profile[&82], "W,None,Gamepad_DPad_Left,None");
        // Changed on the keyboard only: the gamepad keeps its default.
        assert_eq!(profile[&32], "E_AccentAigu,None,None,None");
        // Untouched.
        assert_eq!(profile[&18], "SpaceBar,None,Gamepad_FaceButton_Bottom,None");
        assert_eq!(profile[&26], "R,None,Gamepad_FaceButton_Left,None");
    }

    #[test]
    fn an_ini_without_changes_gives_the_defaults() {
        let ini = "[/Script/Killstreak.KSPlayerInput]\nKSCustomActionKeyMappings=()\nKSCustomAxisKeyMappings=()\n";
        let profile = profile(ini).unwrap();
        assert!(BINDINGS.iter().all(|b| profile[&b.prop] == b.default));
        assert_eq!(super::profile("").unwrap(), profile);
    }

    #[test]
    fn a_broken_line_gives_no_profile() {
        assert_eq!(
            profile("KSCustomActionKeyMappings=((\"Jump\", (KBM_Mappings=(\n"),
            None
        );
    }

    #[test]
    fn a_shared_gamepad_action_changes_both_bindings() {
        let ini = r#"KSCustomActionKeyMappings=(("ContextualAction", (GP_Mappings=((Mapping=(ActionName="ContextualAction",Key=Gamepad_FaceButton_Top))))))"#;
        let profile = profile(ini).unwrap();
        assert_eq!(profile[&26], "R,None,Gamepad_FaceButton_Top,None");
        assert_eq!(profile[&70], "F,None,Gamepad_FaceButton_Top,None");
    }

    /// The game matches action names whatever their case: a `PickUp` the
    /// player changed is the interact binding.
    #[test]
    fn names_match_whatever_their_case() {
        let ini = r#"KSCustomActionKeyMappings=(("PickUp", (KBM_Mappings=((Mapping=(ActionName="PickUp",Key=E))))))"#;
        let profile = profile(ini).unwrap();
        assert_eq!(profile[&70], "E,None,Gamepad_FaceButton_Left,None");
    }

    #[test]
    fn utf16_files_are_read() {
        let mut bytes = vec![0xff, 0xfe];
        for unit in "KSCustomActionKeyMappings=()".encode_utf16() {
            bytes.extend(unit.to_le_bytes());
        }
        assert_eq!(decode(&bytes), "KSCustomActionKeyMappings=()");
    }
}
