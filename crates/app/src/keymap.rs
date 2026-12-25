//! Optional aliases for physical navigation keys. Dispatch still belongs to the
//! active screen; editors and the Space command grammar receive raw input.
use crate::leader::{self, Command, Context};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Reading,
    Pdf,
    Images,
    Vim,
    Library,
    Dialogs,
}

type Rules = BTreeMap<Scope, BTreeMap<String, String>>;
type Key = (KeyCode, KeyModifiers);
type Aliases = HashMap<(Scope, Key), Target>;
type Legacy = BTreeMap<char, String>;

#[derive(Clone)]
enum Target {
    Key(Key),
    Shortcut(String),
    Nop,
}

// These static messages can be shown without leaking the TOML source.
const DUPLICATE: &str = "duplicate aliases for the same key in one keymap section";
const BAD_COMMAND: &str = "unknown or incomplete Space command for this keymap section";
const BAD_KEY: &str = "invalid alias key";
const BAD_TARGET: &str = "invalid destination key";
pub fn diagnostic(message: &str) -> Option<&'static str> {
    [DUPLICATE, BAD_COMMAND, BAD_KEY, BAD_TARGET]
        .into_iter()
        .find(|&m| m == message)
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(try_from = "Rules", into = "Rules")]
pub struct Keymap {
    rules: Rules,
    aliases: Aliases,
}

impl From<Keymap> for Rules {
    fn from(map: Keymap) -> Self {
        map.rules
    }
}
impl TryFrom<Rules> for Keymap {
    type Error = &'static str;
    fn try_from(rules: Rules) -> Result<Self, Self::Error> {
        let mut aliases = HashMap::new();
        for (&scope, section) in &rules {
            for (from, to) in section {
                let from = parse(from).ok_or(BAD_KEY)?;
                let to = if to.eq_ignore_ascii_case("nop") {
                    Target::Nop
                } else if to.starts_with("Space ") {
                    scope.label(to).ok_or(BAD_COMMAND)?;
                    Target::Shortcut(to.clone())
                } else {
                    Target::Key(parse(to).ok_or(BAD_TARGET)?)
                };
                if aliases.insert((scope, normalized(from)), to).is_some() {
                    return Err(DUPLICATE);
                }
            }
        }
        Ok(Self { rules, aliases })
    }
}

thread_local! { static ACTIVE: std::cell::RefCell<(Keymap, Legacy)> = Default::default(); }

pub fn active() -> (Keymap, Legacy) {
    ACTIVE.with_borrow(Clone::clone)
}

/// Validate both formats before switching either of them. A broken edit must
/// never leave the reader with a partially replaced set of shortcuts.
pub fn reload(term: &mut crate::AppTerminal) -> std::io::Result<Option<Legacy>> {
    let result = crate::settings::Settings::load().and_then(|settings| {
        crate::reader::validate_bindings(&settings.keys)?;
        Ok(settings)
    });
    match result {
        Ok(settings) => {
            crate::prompt::message(
                term,
                "Keyboard shortcuts",
                "Key bindings reloaded. Press F1 to see active shortcuts and conflicts.",
            )?;
            settings.keymap.activate(&settings.keys);
            Ok(Some(settings.keys))
        }
        Err(err) => {
            crate::prompt::message(term, "Key bindings unchanged", &err.to_string())?;
            Ok(None)
        }
    }
}

fn conflict(scope: Scope, key: Key, legacy: &Legacy) -> Option<&'static str> {
    if scope != Scope::Dialogs && key.0 == KeyCode::Char(' ') {
        Some("Space opens the command menu")
    } else if scope == Scope::Reading
        && key.1.is_empty()
        && matches!(key.0, KeyCode::Char(c) if legacy.contains_key(&c))
    {
        Some("[keys] takes priority")
    } else {
        None
    }
}

impl Keymap {
    pub fn activate(&self, legacy: &Legacy) {
        ACTIVE.with_borrow_mut(|(active, keys)| {
            active.clone_from(self);
            keys.clone_from(legacy);
            active
                .aliases
                .retain(|&(scope, key), _| conflict(scope, key, legacy).is_none());
        });
    }
    pub fn descriptions<'a>(
        &'a self,
        legacy: &'a Legacy,
    ) -> impl Iterator<Item = (String, String)> + 'a {
        self.rules.iter().flat_map(move |(&scope, rules)| {
            rules.iter().map(move |(from, to)| {
                let key = normalized(parse(from).expect("validated alias"));
                let detail = if let Some(reason) = conflict(scope, key, legacy) {
                    format!("conflict: {reason}")
                } else if to.eq_ignore_ascii_case("nop") {
                    "nop · disabled".into()
                } else if let Some(label) = scope.label(to) {
                    format!("{to} · {label}")
                } else {
                    to.clone()
                };
                (from.clone(), format!("{scope:?} · {detail}"))
            })
        })
    }
}

impl Scope {
    fn label(self, sequence: &str) -> Option<&'static str> {
        use Context::*;
        let contexts: &[Context] = match self {
            Self::Reading => &[Text, Markdown],
            Self::Pdf => &[Pdf, Djvu, Images],
            Self::Images => &[Images],
            Self::Vim => &[Text, Markdown, Pdf],
            Self::Library => &[Shelf],
            Self::Dialogs => &[],
        };
        contexts
            .iter()
            .find_map(|&ctx| leader::resolve(ctx, sequence).map(|(_, label)| label))
    }
    pub fn command(self, event: &Event, context: Context) -> Option<Command> {
        let Event::Key(key) = event else { return None };
        if key.kind == KeyEventKind::Release {
            return None;
        }
        ACTIVE.with_borrow(|(map, _)| {
            let source = normalized((key.code, key.modifiers));
            let Target::Shortcut(path) = map.aliases.get(&(self, source))? else {
                return None;
            };
            leader::resolve(context, path).map(|(command, _)| command)
        })
    }
    pub fn hint(self, context: Context, command: Command) -> Option<String> {
        ACTIVE.with_borrow(|(map, _)| {
            map.rules.get(&self)?.iter().find_map(|(from, to)| {
                let source = normalized(parse(from)?);
                (map.aliases.contains_key(&(self, source))
                    && leader::resolve(context, to)?.0 == command)
                    .then(|| from.clone())
            })
        })
    }
    pub fn event(self, mut event: Event) -> Event {
        if let Event::Key(key) = &mut event {
            ACTIVE.with_borrow(|(active, _)| translate(&active.aliases, self, key));
        }
        event
    }
}

fn translate(aliases: &Aliases, scope: Scope, key: &mut KeyEvent) {
    match aliases.get(&(scope, normalized((key.code, key.modifiers)))) {
        Some(Target::Key((code, modifiers))) => {
            key.code = *code;
            key.modifiers = *modifiers;
        }
        Some(Target::Nop | Target::Shortcut(_)) => {
            // A format-specific command might not apply in the current book.
            // Do not accidentally dispatch the original physical key.
            key.code = KeyCode::Null;
            key.kind = KeyEventKind::Release;
        }
        None => (),
    }
}

fn normalized((code, mut mods): Key) -> Key {
    // Terminals vary in whether they report Shift on an already uppercase
    // character, and on BackTab (the traditional encoding of Shift+Tab).
    if matches!(code, KeyCode::Char(c) if c.is_uppercase()) || code == KeyCode::BackTab {
        mods.remove(KeyModifiers::SHIFT);
    }
    if code == KeyCode::Tab && mods.contains(KeyModifiers::SHIFT) {
        return (KeyCode::BackTab, mods - KeyModifiers::SHIFT);
    }
    (code, mods)
}

fn parse(mut name: &str) -> Option<Key> {
    let mut mods = KeyModifiers::empty();
    while let Some((prefix, rest)) = name.split_once('+') {
        let modifier = match prefix.to_ascii_lowercase().as_str() {
            "ctrl" => KeyModifiers::CONTROL,
            "alt" => KeyModifiers::ALT,
            "shift" => KeyModifiers::SHIFT,
            _ => break,
        };
        if mods.contains(modifier) {
            return None;
        }
        mods.insert(modifier);
        name = rest;
    }
    let mut chars = name.chars();
    let first = chars.next()?;
    let code = if chars.next().is_none() && !first.is_control() {
        if mods.contains(KeyModifiers::SHIFT) && first.is_ascii_alphabetic() {
            KeyCode::Char(first.to_ascii_uppercase())
        } else {
            KeyCode::Char(first)
        }
    } else {
        match name.to_ascii_lowercase().as_str() {
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "pageup" | "pgup" => KeyCode::PageUp,
            "pagedown" | "pgdn" => KeyCode::PageDown,
            "enter" => KeyCode::Enter,
            "esc" | "escape" => KeyCode::Esc,
            "space" => KeyCode::Char(' '),
            "insert" => KeyCode::Insert,
            "delete" | "del" => KeyCode::Delete,
            "backspace" => KeyCode::Backspace,
            "tab" if mods.contains(KeyModifiers::SHIFT) => KeyCode::BackTab,
            "tab" => KeyCode::Tab,
            "backtab" => KeyCode::BackTab,
            f => KeyCode::F(
                f.strip_prefix('f')?
                    .parse()
                    .ok()
                    .filter(|n| (1..=24).contains(n))?,
            ),
        }
    };
    Some((code, mods))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEventKind, KeyEventState};

    #[test]
    fn commands_are_complete_and_only_run_in_the_current_context() {
        let settings = Keymap::try_from(BTreeMap::from([
            (
                Scope::Reading,
                BTreeMap::from([
                    ("b".into(), "Space b a".into()),
                    ("q".into(), "nop".into()),
                    ("z".into(), "Space z".into()),
                    ("Space".into(), "nop".into()),
                ]),
            ),
            (Scope::Pdf, BTreeMap::from([("p".into(), "Space P".into())])),
        ]))
        .unwrap();
        let legacy = Legacy::from([('z', "previous".into())]);
        settings.activate(&legacy);
        let key = |c| Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        let mut menu = leader::Leader::default();
        let mut send = |c| menu.scoped_input(&key(c), Context::Text, Scope::Reading);
        assert_eq!(send('b'), Some(Some(Command::Key(KeyCode::Char('B')))));
        assert_eq!(
            Scope::Reading
                .hint(Context::Text, Command::Key(KeyCode::Char('B')))
                .as_deref(),
            Some("b")
        );
        assert_eq!(send('z'), None);
        assert_eq!(send(' '), Some(None));
        assert_eq!(send('b'), Some(None));
        assert_eq!(send('a'), Some(Some(Command::Key(KeyCode::Char('B')))));
        assert!(matches!(Scope::Reading.event(key('q')), Event::Key(k) if k.code == KeyCode::Null));
        assert_eq!(Scope::Vim.event(key('q')), key('q'));
        assert_eq!(
            Scope::Pdf.command(&key('p'), Context::Pdf),
            Some(Command::Print)
        );
        assert_eq!(Scope::Pdf.command(&key('p'), Context::Djvu), None);
        let labels: BTreeMap<_, _> = settings.descriptions(&legacy).collect();
        assert!(labels["z"].contains("[keys] takes priority"));
        assert!(labels["Space"].contains("conflict"));
        assert!(labels["q"].contains("disabled"));
        assert!(labels["b"].contains("Add bookmark"));
        Keymap::default().activate(&Legacy::default());
        assert_eq!(Scope::Reading.event(key('q')), key('q'));
    }

    #[test]
    fn reject_unknown_sequences_and_duplicate_normalized_keys() {
        for (scope, value) in [
            (Scope::Library, "Space b a"),
            (Scope::Reading, "Space b"),
            (Scope::Reading, "Space b a a"),
            (Scope::Images, "Space P"),
            (Scope::Dialogs, "Space s"),
        ] {
            let rules = BTreeMap::from([(scope, BTreeMap::from([("x".into(), value.into())]))]);
            assert_eq!(Keymap::try_from(rules).err(), Some(BAD_COMMAND));
        }
        for (a, b) in [
            ("A", "Shift+a"),
            ("PgDn", "PageDown"),
            ("BackTab", "Shift+Tab"),
        ] {
            let section = BTreeMap::from([(a.into(), "nop".into()), (b.into(), "Right".into())]);
            assert_eq!(
                Keymap::try_from(BTreeMap::from([(Scope::Reading, section)])).err(),
                Some(DUPLICATE)
            );
        }
    }

    #[test]
    fn aliases_are_scoped_single_step_and_keep_repeat_information() {
        let rules = BTreeMap::from([
            (
                Scope::Reading,
                BTreeMap::from([("x".into(), "Right".into()), ("Right".into(), "F3".into())]),
            ),
            (
                Scope::Vim,
                BTreeMap::from([
                    ("x".into(), "k".into()),
                    ("Shift+A".into(), "Ctrl+b".into()),
                ]),
            ),
        ]);
        let aliases = Keymap::try_from(rules).unwrap().aliases;
        let original = KeyEvent::new_with_kind_and_state(
            KeyCode::Char('x'),
            KeyModifiers::NONE,
            KeyEventKind::Repeat,
            KeyEventState::CAPS_LOCK,
        );
        for (scope, code) in [
            (Scope::Reading, KeyCode::Right),
            (Scope::Vim, KeyCode::Char('k')),
            (Scope::Library, KeyCode::Char('x')),
        ] {
            let mut key = original;
            translate(&aliases, scope, &mut key);
            assert_eq!(
                (key.code, key.kind, key.state),
                (code, original.kind, original.state)
            );
        }
        let mut shifted = KeyEvent::new(KeyCode::Char('A'), KeyModifiers::NONE);
        translate(&aliases, Scope::Vim, &mut shifted);
        assert_eq!((shifted.code, shifted.modifiers), parse("Ctrl+b").unwrap());
        assert_eq!(
            normalized(parse("Shift+Tab").unwrap()),
            normalized(parse("BackTab").unwrap())
        );
        assert_eq!(
            parse("Ctrl++"),
            Some((KeyCode::Char('+'), KeyModifiers::CONTROL))
        );
        for bad in ["", "Ctrl+", "foo", "F256", "Ctrl+Ctrl+x"] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }
}
