//! Apps (API 4): a module's own screens, drawn by the launcher with the
//! games and details layouts (docs/modulos.md, section 10). The host checks
//! and resolves what the module sends (texts, pictures inside its folder);
//! this keeps the screen stack and turns buttons into what the module hears.
use crate::keyboard::{Keyboard, Mode};
use crate::modules::{Call, Tone};
use crate::state::{Button, DataSource};
use archr_index::{cache::SystemEntry, Game};
use serde_json::{json, Value as Json};
use std::{path::PathBuf, sync::Arc};

/// Carousel rows of apps: `@app:<module id>`.
pub const PREFIX: &str = "@app:";
/// Reserved id: a module id cannot contain a colon.
pub const PLAYER: &str = ":archer-player";
/// System apps (module API 5): code the system ships, switched on and off
/// by a codeless module of the same id. Id and start script; the row is
/// `@app:<id>` and no other module may take the id.
pub const SYSTEM_APPS: &[(&str, &str)] = &[("arquivos", "/usr/bin/start_archfiles.sh")];
/// The system app a start script belongs to.
pub fn system_app_of(start: &std::path::Path) -> Option<&'static str> {
    SYSTEM_APPS
        .iter()
        .find(|(_, s)| std::path::Path::new(s) == start)
        .map(|(id, _)| *id)
}

pub(crate) fn open(id: &str) -> crate::state::Outcome {
    use crate::state::Outcome;
    if id == PLAYER {
        Outcome::ArcherPlayer
    } else if let Some((_, start)) = SYSTEM_APPS.iter().find(|(app, _)| *app == id) {
        // Never a module process: the system's own program takes the screen.
        Outcome::SystemApp(PathBuf::from(start))
    } else {
        Outcome::Module(crate::modules::Request::OpenApp(id.to_owned()))
    }
}

/// Items one screen holds, and one `screen.show` or `append` brings.
pub const ITEMS: usize = 1000;
pub const PAGE: usize = 50;
pub const CHIPS: usize = 8;
pub const FACTS: usize = 8;
pub const BUTTONS: usize = 4;
pub const GALLERY: usize = 8;
/// Screens on the stack; a deeper `screen.show` takes the top's place.
pub const STACK: usize = 8;
/// `screen.more` goes this close to the end of the list.
const NEAR_END: usize = 5;
/// The search text, in bytes.
const SEARCH: usize = 64;

pub fn row(module: &str) -> String {
    format!("{PREFIX}{module}")
}
pub fn module_of(row: &str) -> Option<&str> {
    row.strip_prefix(PREFIX)
}

/// An app's carousel row, from its manifest and its `app:summary`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// `@app:<module id>`.
    pub key: String,
    pub name: String,
    pub subtitle: String,
    pub summary: String,
    /// The module's Lucide SVG.
    pub icon: Option<Arc<str>>,
    /// The module's own carousel picture.
    pub art: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub tone: Tone,
    pub image: Option<PathBuf>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chip {
    pub id: String,
    pub label: String,
    pub selected: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fact {
    pub title: String,
    pub value: String,
    pub tone: Tone,
}
/// A button of a detail screen, or X and Y of a collection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub icon: Option<Arc<str>>,
    pub action: String,
    /// 0–100 while the module works on it.
    pub progress: Option<u8>,
    /// What A says on it, when not its label ("Cancel download" on a
    /// button that reads "Downloading 58%").
    pub hint: Option<String>,
    /// Shown dimmed, A does nothing: it keeps its place while a wait runs.
    pub disabled: bool,
}

/// A detail screen's wait as the module tells it (`transfer`): its steps,
/// the one running and, while it moves bytes, how many of how many.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prep {
    pub steps: Vec<String>,
    pub step: usize,
    pub done: u64,
    pub total: u64,
}
/// The wait as drawn: the module's numbers with the speed worked out here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub steps: Vec<String>,
    pub step: usize,
    pub now: crate::progress::Transfer,
    meter: crate::progress::Meter,
}
impl Transfer {
    pub fn new(prep: Prep) -> Self {
        let mut meter = crate::progress::Meter::new(prep.total);
        let now = meter.read(prep.done);
        Self {
            steps: prep.steps,
            step: prep.step,
            now,
            meter,
        }
    }
    /// The next reading: the same step goes on measuring; another step or
    /// fewer bytes (a new file) starts again.
    fn update(&mut self, prep: Prep) {
        if prep.step != self.step || prep.done < self.now.done || prep.total != self.now.total {
            *self = Self::new(prep);
            return;
        }
        self.steps = prep.steps;
        self.now = self.meter.read(prep.done);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Collection,
    Detail,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    pub id: String,
    pub title: String,
    pub layout: Layout,
    pub chips: Vec<Chip>,
    pub items: Vec<Item>,
    pub more: bool,
    pub x: Option<Action>,
    pub y: Option<Action>,
    pub footer: String,
    pub image: Option<PathBuf>,
    pub gallery: Vec<PathBuf>,
    pub subtitle: String,
    pub facts: Vec<Fact>,
    pub text: String,
    pub buttons: Vec<Action>,
    /// A wait shown by the buttons: its steps above, its bytes below.
    pub transfer: Option<Transfer>,
    /// The selected item, the focused button, the text's first line and
    /// the picture shown (0 is `image`, then the gallery).
    pub cursor: usize,
    pub focus: usize,
    pub scroll: usize,
    pub picture: usize,
    /// Lines of text below the view, as last drawn.
    pub overflow: usize,
    /// `screen.more` was sent for the items there are now; kept by the session.
    pub asked: bool,
    /// The items as the games renderer reads them; made by the session.
    pub games: Vec<Game>,
}
impl Screen {
    /// The items as games: the id is the path, the key of covers and fades.
    fn mirror(&mut self) {
        self.games = self.items.iter().map(game).collect();
    }
    /// The picture the detail shows now.
    pub fn shown(&self) -> Option<&PathBuf> {
        self.image
            .iter()
            .chain(&self.gallery)
            .nth(self.picture)
            .or(self.image.as_ref())
    }
    pub fn pictures(&self) -> usize {
        usize::from(self.image.is_some()) + self.gallery.len()
    }
}
fn game(item: &Item) -> Game {
    Game {
        path: PathBuf::from(&item.id),
        name: item.title.clone(),
        image: item.image.clone(),
        video: None,
        favorite: false,
        last_played: None,
        year: None,
        players: None,
        details: Default::default(),
    }
}

/// What a `screen.patch` changes in an item or a button.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub label: Option<String>,
    pub subtitle: Option<String>,
    pub badge: Option<String>,
    pub tone: Option<Tone>,
    pub image: Option<PathBuf>,
    /// `Some(None)` takes the bar away.
    pub progress: Option<Option<u8>>,
    pub action: Option<String>,
    /// `Some(None)` takes the hint away.
    pub hint: Option<Option<String>>,
    pub disabled: Option<bool>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Item(String),
    Button(String),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Patch {
    /// The screen it is for; the top one when absent.
    pub screen: Option<String>,
    pub append: Vec<Item>,
    pub more: Option<bool>,
    pub chips: Option<Vec<Chip>>,
    pub footer: Option<String>,
    pub target: Option<(Target, Change)>,
    /// `Some(None)` takes the wait away.
    pub transfer: Option<Option<Prep>>,
}

/// What the module sends, checked by the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Show(Box<Screen>),
    Patch(Box<Patch>),
    Toast(String, Tone),
    Confirm(Ask),
    Busy(Option<String>),
    Offline(Option<String>),
    /// `port.progress` of a PortMaster install: the name and 0–100.
    Port(String, u8),
    /// `screen.qr`: a code for the phone over the screen.
    Qr(Qr),
    /// `screen.qr` with `value: null`: that code goes away.
    QrClose(String),
}

/// `screen.qr`: a QR code the launcher draws over the app's screen, to open a
/// page or approve a sign-in on the phone. B or A closes it
/// (`screen.dismissed`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Qr {
    pub id: String,
    pub title: String,
    /// What the code holds (a URL), already checked to fit a code.
    pub value: String,
    pub text: String,
    /// A short code to compare on the phone (a sign-in), in large type.
    pub code: String,
}

/// `screen.confirm`: the launcher's question, answered with `screen.answer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub id: String,
    pub text: String,
    pub yes: String,
    pub no: String,
    pub on_yes: bool,
    /// The launcher's own question (a removal): its words, its answer.
    pub launcher: bool,
}

/// What a button does for the module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// An event to the app: `screen.select`, `screen.chip`...
    Event(&'static str, Json),
    Invoke(String, Call),
    /// START: the module's pages in Settings.
    Settings,
    /// B on the first screen.
    Close,
}

/// One open app.
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub module: String,
    pub name: String,
    /// The module has pages in Settings, which START opens.
    pub settings: bool,
    pub stack: Vec<Screen>,
    /// `screen.busy`, until the next show or patch.
    pub busy: Option<String>,
    pub offline: Option<String>,
    pub ask: Option<Ask>,
    /// A question asked while another was open.
    waiting: Option<Ask>,
    pub qr: Option<Qr>,
    pub keyboard: Option<Keyboard>,
    /// When the app was opened, for its first screen's wait.
    pub opened: Option<std::time::Instant>,
}
/// An app that shows no screen this long after opening is not responding.
pub const SILENT: std::time::Duration = std::time::Duration::from_secs(30);
impl Session {
    pub fn new(module: &str, name: &str, settings: bool) -> Self {
        Self {
            module: module.to_owned(),
            name: name.to_owned(),
            settings,
            opened: Some(std::time::Instant::now()),
            ..Self::default()
        }
    }
    /// Opened and still without a screen: `Some(true)` once it has waited
    /// `SILENT` (the app is not responding).
    pub fn waiting(&self, now: std::time::Instant) -> Option<bool> {
        let opened = self.opened.filter(|_| self.stack.is_empty())?;
        Some(now.saturating_duration_since(opened) >= SILENT)
    }
    pub fn top(&self) -> Option<&Screen> {
        self.stack.last()
    }
    pub fn top_mut(&mut self) -> Option<&mut Screen> {
        self.stack.last_mut()
    }
    /// The key the renderer knows the top screen by.
    pub fn key(&self) -> String {
        let screen = self.top().map_or("", |s| s.id.as_str());
        format!("{}/{screen}", row(&self.module))
    }
    pub fn apply(&mut self, message: Message) {
        match message {
            Message::Show(screen) => self.show(*screen),
            Message::Patch(patch) => self.patch(*patch),
            // The launcher's question is never hidden by the module's: the
            // one asked second waits for the first to be answered.
            Message::Confirm(ask) => match &self.ask {
                Some(open) if open.launcher && !ask.launcher => self.waiting = Some(ask),
                Some(open) if ask.launcher && !open.launcher => {
                    self.waiting = self.ask.replace(ask);
                }
                _ => self.ask = Some(ask),
            },
            Message::Qr(qr) => self.qr = Some(qr),
            Message::QrClose(id) => {
                if self.qr.as_ref().is_some_and(|qr| qr.id == id) {
                    self.qr = None;
                }
            }
            Message::Busy(text) => self.busy = text,
            Message::Offline(text) => self.offline = text,
            // The main loop shows these in its banner.
            Message::Toast(..) | Message::Port(..) => {}
        }
    }
    /// A screen already on the stack is replaced where it is, keeping the
    /// user's place and the screens above it; a new one goes on top.
    fn show(&mut self, mut screen: Screen) {
        self.busy = None;
        screen.mirror();
        if let Some(old) = self.stack.iter_mut().find(|s| s.id == screen.id) {
            screen.cursor = old.cursor.min(screen.items.len().saturating_sub(1));
            screen.focus = old.focus.min(screen.buttons.len().saturating_sub(1));
            screen.picture = old.picture.min(screen.pictures().saturating_sub(1));
            *old = screen;
            return;
        }
        if self.stack.len() >= STACK {
            self.stack.pop();
        }
        self.stack.push(screen);
    }
    fn patch(&mut self, patch: Patch) {
        self.busy = None;
        let screen = match &patch.screen {
            Some(id) => self.stack.iter_mut().find(|s| s.id == *id),
            None => self.stack.last_mut(),
        };
        let Some(screen) = screen else { return };
        if !patch.append.is_empty() {
            let room = ITEMS.saturating_sub(screen.items.len());
            let new: Vec<Item> = patch.append.into_iter().take(room).collect();
            screen.games.extend(new.iter().map(game));
            screen.items.extend(new);
            screen.asked = false;
        }
        if let Some(more) = patch.more {
            screen.more = more;
        }
        if let Some(chips) = patch.chips {
            screen.chips = chips;
        }
        if let Some(footer) = patch.footer {
            screen.footer = footer;
        }
        match (patch.transfer, &mut screen.transfer) {
            (Some(Some(prep)), Some(shown)) => shown.update(prep),
            (Some(prep), _) => screen.transfer = prep.map(Transfer::new),
            (None, _) => {}
        }
        match patch.target {
            Some((Target::Item(id), change)) => {
                if let Some(at) = screen.items.iter().position(|i| i.id == id) {
                    let item = &mut screen.items[at];
                    let Change {
                        label,
                        subtitle,
                        badge,
                        tone,
                        image,
                        ..
                    } = change;
                    item.title = label.unwrap_or(std::mem::take(&mut item.title));
                    item.subtitle = subtitle.unwrap_or(std::mem::take(&mut item.subtitle));
                    item.badge = badge.unwrap_or(std::mem::take(&mut item.badge));
                    item.tone = tone.unwrap_or(item.tone);
                    if image.is_some() {
                        item.image = image;
                    }
                    // Only the changed item, never the whole list again.
                    screen.games[at] = game(item);
                }
            }
            Some((Target::Button(id), change)) => {
                let all = screen
                    .buttons
                    .iter_mut()
                    .chain(screen.x.as_mut())
                    .chain(screen.y.as_mut());
                for button in all.filter(|b| b.id == id) {
                    if let Some(label) = &change.label {
                        button.label.clone_from(label);
                    }
                    if let Some(action) = &change.action {
                        button.action.clone_from(action);
                    }
                    if let Some(progress) = change.progress {
                        button.progress = progress;
                    }
                    if let Some(hint) = &change.hint {
                        button.hint.clone_from(hint);
                    }
                    if let Some(disabled) = change.disabled {
                        button.disabled = disabled;
                    }
                }
            }
            None => {}
        }
    }

    /// What the top screen shows now, for `screen.visible`: a collection's
    /// drawn items (0-based, inclusive; `page` rows each side of the cursor
    /// covers any way the list scrolls), or the detail's picture.
    pub fn visible(&self, page: usize) -> Option<(String, usize, usize)> {
        let screen = self.top()?;
        match screen.layout {
            Layout::Collection if !screen.items.is_empty() => {
                let last = screen.items.len() - 1;
                let from = screen.cursor.saturating_sub(page);
                Some((screen.id.clone(), from, (screen.cursor + page).min(last)))
            }
            Layout::Collection => None,
            Layout::Detail => Some((screen.id.clone(), screen.picture, screen.picture)),
        }
    }

    /// A button press: what the module should hear, if anything. `page` is
    /// how many rows the list shows, for L and R without chips.
    pub fn handle(&mut self, button: Button, page: usize) -> Option<Effect> {
        let button = button.shoulder();
        if let Some(keyboard) = &mut self.keyboard {
            if button == Button::B {
                self.keyboard = None;
                return None;
            }
            let text = keyboard.handle(button)?;
            self.keyboard = None;
            let screen = self.top()?.id.clone();
            return Some(Effect::Event(
                "screen.search",
                json!({"screen": screen, "text": text}),
            ));
        }
        if let Some(ask) = &mut self.ask {
            let yes = match button {
                Button::L | Button::R | Button::Up | Button::Down => {
                    ask.on_yes = !ask.on_yes;
                    return None;
                }
                Button::A => ask.on_yes,
                Button::B => false,
                _ => return None,
            };
            let ask = std::mem::replace(&mut self.ask, self.waiting.take()).unwrap_or_default();
            if ask.launcher {
                return Some(Effect::Event("launcher.answer", json!({"yes": yes})));
            }
            let id = ask.id;
            return Some(Effect::Event(
                "screen.answer",
                json!({"id": id, "yes": yes}),
            ));
        }
        // A code for the phone: only B and A count, and both close it.
        if self.qr.is_some() {
            if !matches!(button, Button::A | Button::B) {
                return None;
            }
            let id = self.qr.take().map(|qr| qr.id).unwrap_or_default();
            return Some(Effect::Event("screen.dismissed", json!({"id": id})));
        }
        // Until its first screen, only B (leave) counts.
        if self.stack.is_empty() {
            return (button == Button::B).then_some(Effect::Close);
        }
        if button == Button::Start && self.settings {
            return Some(Effect::Settings);
        }
        let Some(screen) = self.stack.last_mut() else {
            return (button == Button::B).then_some(Effect::Close);
        };
        if button == Button::B {
            let closed = self.stack.pop().map(|s| s.id).unwrap_or_default();
            self.busy = None;
            return Some(if self.stack.is_empty() {
                Effect::Close
            } else {
                Effect::Event("screen.back", json!({"screen": closed}))
            });
        }
        let id = screen.id.clone();
        let call = |item: Option<String>, button: Option<String>| Call {
            screen: Some(id.clone()),
            item,
            button,
            ..Call::default()
        };
        match screen.layout {
            Layout::Collection => {
                let last = screen.items.len().saturating_sub(1);
                let item = screen.items.get(screen.cursor).map(|i| i.id.clone());
                match button {
                    Button::Up => screen.cursor = screen.cursor.saturating_sub(1),
                    Button::Down => screen.cursor = (screen.cursor + 1).min(last),
                    Button::L | Button::R if !screen.chips.is_empty() => {
                        let at = screen.chips.iter().position(|c| c.selected).unwrap_or(0);
                        let to = if button == Button::L {
                            at.saturating_sub(1)
                        } else {
                            (at + 1).min(screen.chips.len() - 1)
                        };
                        if to == at {
                            return None;
                        }
                        for (n, chip) in screen.chips.iter_mut().enumerate() {
                            chip.selected = n == to;
                        }
                        screen.cursor = 0;
                        let chip = screen.chips[to].id.clone();
                        return Some(Effect::Event(
                            "screen.chip",
                            json!({"screen": id, "chip": chip}),
                        ));
                    }
                    Button::L => screen.cursor = screen.cursor.saturating_sub(page.max(1)),
                    Button::R => screen.cursor = (screen.cursor + page.max(1)).min(last),
                    Button::A => {
                        return item.map(|item| {
                            Effect::Event("screen.select", json!({"screen": id, "item": item}))
                        })
                    }
                    Button::X | Button::Y => {
                        let key = if button == Button::X {
                            &screen.x
                        } else {
                            &screen.y
                        };
                        let action = key.as_ref()?.action.clone();
                        return Some(Effect::Invoke(action, call(item, None)));
                    }
                    Button::Select => {
                        let mut keyboard = Keyboard::new(Mode::Text, String::new());
                        keyboard.max = SEARCH;
                        self.keyboard = Some(keyboard);
                        return None;
                    }
                    _ => return None,
                }
                let near = screen.cursor + NEAR_END >= screen.items.len();
                if near && screen.more && !screen.asked {
                    screen.asked = true;
                    let count = screen.items.len();
                    return Some(Effect::Event(
                        "screen.more",
                        json!({"screen": id, "count": count}),
                    ));
                }
                None
            }
            Layout::Detail => {
                let last = screen.buttons.len().saturating_sub(1);
                match button {
                    Button::Up => screen.scroll = screen.scroll.saturating_sub(1),
                    Button::Down => screen.scroll = (screen.scroll + 1).min(screen.overflow),
                    Button::L => screen.focus = screen.focus.saturating_sub(1),
                    Button::R => screen.focus = (screen.focus + 1).min(last),
                    Button::X if screen.pictures() > 1 => {
                        screen.picture = (screen.picture + 1) % screen.pictures();
                    }
                    Button::A => {
                        let action = screen.buttons.get(screen.focus).filter(|b| !b.disabled)?;
                        let (name, button) = (action.action.clone(), action.id.clone());
                        return Some(Effect::Invoke(name, call(None, Some(button))));
                    }
                    _ => {}
                }
                None
            }
        }
    }
}

/// The library seen through an app screen: its items are the games of the
/// session's key, so the games list, cover and details draw them.
pub struct Screens<'a> {
    pub data: &'a dyn DataSource,
    pub screen: &'a Screen,
    systems: Vec<SystemEntry>,
}
impl<'a> Screens<'a> {
    pub fn new(data: &'a dyn DataSource, session: &'a Session, screen: &'a Screen) -> Self {
        Self {
            data,
            screen,
            systems: vec![SystemEntry {
                name: session.key(),
                // The header names the screen; the app's name is the fallback.
                fullname: if screen.title.is_empty() {
                    session.name.clone()
                } else {
                    screen.title.clone()
                },
                game_count: screen.items.len() as u32,
                dir_mtime: 0,
                source_fingerprint: 0,
            }],
        }
    }
}
impl DataSource for Screens<'_> {
    fn systems(&self) -> &[SystemEntry] {
        &self.systems
    }
    fn games(&self, system: &str) -> &[Game] {
        if system == self.systems[0].name {
            &self.screen.games
        } else {
            self.data.games(system)
        }
    }
    fn origin(&self, _system: &str, _game: usize) -> Option<(String, usize)> {
        None
    }
    fn cores(&self, _system: &str) -> Vec<(String, String)> {
        Vec::new()
    }
    fn current_core(&self, _system: &str, _game: usize) -> Option<(String, String)> {
        None
    }
    fn badge(&self, _system: &str, game: usize) -> Option<(&str, Tone)> {
        let item = self.screen.items.get(game)?;
        (!item.badge.is_empty()).then_some((item.badge.as_str(), item.tone))
    }
    fn subtitle(&self, _system: &str, game: usize) -> Option<&str> {
        let item = self.screen.items.get(game)?;
        (!item.subtitle.is_empty()).then_some(item.subtitle.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_for_the_phone_closes_with_a_or_b_and_says_so() {
        let mut session = Session::new("itch", "Itch.io", false);
        session.apply(Message::Show(Box::new(catalog(3))));
        let qr = Qr {
            id: "page".into(),
            value: "https://example.com".into(),
            ..Qr::default()
        };
        session.apply(Message::Qr(qr.clone()));
        // Other buttons do nothing while it is open, and the list stays put.
        assert_eq!(session.handle(Button::Down, 5), None);
        assert_eq!(session.top().unwrap().cursor, 0);
        assert!(session.qr.is_some());
        assert_eq!(
            session.handle(Button::B, 5),
            Some(Effect::Event("screen.dismissed", json!({"id": "page"})))
        );
        assert!(session.qr.is_none());
        assert_eq!(session.stack.len(), 1, "B closed the code, not the screen");
        // A closes it too; the module's own close only takes its code away.
        session.apply(Message::Qr(qr.clone()));
        session.apply(Message::QrClose("other".into()));
        assert!(session.qr.is_some());
        session.apply(Message::QrClose("page".into()));
        assert!(session.qr.is_none());
        session.apply(Message::Qr(qr));
        assert_eq!(
            session.handle(Button::A, 5),
            Some(Effect::Event("screen.dismissed", json!({"id": "page"})))
        );
        // A question asked over the code is answered first.
        session.apply(Message::Qr(Qr {
            id: "again".into(),
            ..Qr::default()
        }));
        session.apply(Message::Confirm(Ask {
            id: "q".into(),
            ..Ask::default()
        }));
        assert_eq!(
            session.handle(Button::B, 5),
            Some(Effect::Event(
                "screen.answer",
                json!({"id": "q", "yes": false})
            ))
        );
        assert!(session.qr.is_some());
    }

    fn item(id: &str) -> Item {
        Item {
            id: id.into(),
            title: id.to_uppercase(),
            ..Item::default()
        }
    }
    fn catalog(items: usize) -> Screen {
        Screen {
            id: "catalog".into(),
            title: "Catalog".into(),
            chips: ["all", "gb"]
                .iter()
                .enumerate()
                .map(|(n, c)| Chip {
                    id: (*c).into(),
                    label: c.to_uppercase(),
                    selected: n == 0,
                })
                .collect(),
            items: (0..items).map(|n| item(&format!("g{n}"))).collect(),
            more: true,
            y: Some(Action {
                id: "y".into(),
                label: "Sort".into(),
                action: "sort".into(),
                ..Action::default()
            }),
            ..Screen::default()
        }
    }
    fn detail() -> Screen {
        Screen {
            id: "game:g1".into(),
            layout: Layout::Detail,
            image: Some("/home/a.png".into()),
            gallery: vec!["/home/b.png".into()],
            buttons: ["get", "page"]
                .iter()
                .map(|id| Action {
                    id: (*id).into(),
                    label: id.to_uppercase(),
                    action: format!("do-{id}"),
                    ..Action::default()
                })
                .collect(),
            ..Screen::default()
        }
    }
    fn event(effect: Option<Effect>) -> (&'static str, Json) {
        match effect {
            Some(Effect::Event(name, data)) => (name, data),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_wait_measures_its_bytes_and_a_disabled_button_does_nothing() {
        let mut session = Session::new("demo", "Demo", false);
        let mut screen = detail();
        screen.buttons[1].disabled = true;
        screen.transfer = Some(Transfer::new(Prep {
            steps: vec!["Baixar".into(), "Instalar".into()],
            step: 0,
            done: 0,
            total: 100,
        }));
        session.apply(Message::Show(Box::new(screen)));
        let prep = |step, done| Patch {
            transfer: Some(Some(Prep {
                steps: vec!["Baixar".into(), "Instalar".into()],
                step,
                done,
                total: 100,
            })),
            ..Patch::default()
        };
        session.apply(Message::Patch(Box::new(prep(0, 40))));
        let shown = session.top().unwrap().transfer.clone().unwrap();
        assert_eq!((shown.step, shown.now.done, shown.now.total), (0, 40, 100));
        // Another step starts measuring again.
        session.apply(Message::Patch(Box::new(prep(1, 0))));
        assert_eq!(session.top().unwrap().transfer.as_ref().unwrap().step, 1);
        session.apply(Message::Patch(Box::new(Patch {
            transfer: Some(None),
            ..Patch::default()
        })));
        assert!(session.top().unwrap().transfer.is_none());
        // A on the dimmed button: nothing for the module.
        session.handle(Button::R, 8);
        assert_eq!(session.handle(Button::A, 8), None);
        session.handle(Button::L, 8);
        assert!(matches!(
            session.handle(Button::A, 8),
            Some(Effect::Invoke(..))
        ));
    }

    #[test]
    fn the_stack_opens_replaces_and_closes_with_b() {
        let mut session = Session::new("demo", "Demo", true);
        assert_eq!(
            session.handle(Button::B, 8),
            Some(Effect::Close),
            "nothing shown yet"
        );
        session.apply(Message::Show(Box::new(catalog(10))));
        session.handle(Button::Down, 8);
        session.handle(Button::Down, 8);
        let (name, data) = event(session.handle(Button::A, 8));
        assert_eq!((name, data["item"].as_str()), ("screen.select", Some("g2")));
        session.apply(Message::Show(Box::new(detail())));
        assert_eq!(session.stack.len(), 2);
        assert_eq!(session.key(), "@app:demo/game:g1");
        // The catalog shown again (its settings changed) keeps the user's
        // place, and the detail stays on top.
        let mut again = catalog(4);
        again.title = "Again".into();
        session.apply(Message::Show(Box::new(again)));
        assert_eq!(session.stack.len(), 2);
        assert_eq!(session.stack[0].cursor, 2);
        assert_eq!(session.stack[0].title, "Again");
        assert_eq!(session.top().unwrap().id, "game:g1");
        let (name, data) = event(session.handle(Button::B, 8));
        assert_eq!(
            (name, data["screen"].as_str()),
            ("screen.back", Some("game:g1"))
        );
        assert_eq!(session.handle(Button::Start, 8), Some(Effect::Settings));
        assert_eq!(session.handle(Button::B, 8), Some(Effect::Close));
        assert!(session.stack.is_empty());
        for n in 0..STACK + 2 {
            let mut screen = detail();
            screen.id = format!("s{n}");
            session.apply(Message::Show(Box::new(screen)));
        }
        assert_eq!(
            session.stack.len(),
            STACK,
            "a deeper show takes the top's place"
        );
    }

    #[test]
    fn collections_ask_for_more_switch_chips_and_search() {
        let mut session = Session::new("demo", "Demo", false);
        session.apply(Message::Show(Box::new(catalog(8))));
        assert_eq!(
            session.handle(Button::Start, 8),
            None,
            "no pages in Settings"
        );
        assert_eq!(session.handle(Button::Down, 8), None);
        assert_eq!(session.handle(Button::Down, 8), None);
        let (name, data) = event(session.handle(Button::Down, 8));
        assert_eq!((name, data["count"].as_u64()), ("screen.more", Some(8)));
        assert_eq!(session.handle(Button::Down, 8), None, "asked once");
        session.apply(Message::Patch(Box::new(Patch {
            append: (8..12).map(|n| item(&format!("g{n}"))).collect(),
            more: Some(false),
            ..Patch::default()
        })));
        assert_eq!(
            session.top().unwrap().games.len(),
            12,
            "mirrored for the list"
        );
        assert_eq!(session.handle(Button::Down, 8), None, "no more");
        let (name, data) = event(session.handle(Button::R, 8));
        assert_eq!((name, data["chip"].as_str()), ("screen.chip", Some("gb")));
        assert_eq!(session.top().unwrap().cursor, 0);
        assert_eq!(session.handle(Button::R, 8), None, "the last chip");
        match session.handle(Button::Y, 8) {
            Some(Effect::Invoke(action, call)) => {
                assert_eq!(action, "sort");
                assert_eq!(call.screen.as_deref(), Some("catalog"));
                assert_eq!(call.item.as_deref(), Some("g0"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(session.handle(Button::X, 8), None, "no X action");
        session.handle(Button::Select, 8);
        assert!(session.keyboard.is_some());
        session.handle(Button::A, 8);
        let (name, data) = event(session.handle(Button::Start, 8));
        assert_eq!((name, data["text"].as_str()), ("screen.search", Some("q")));
        assert!(session.keyboard.is_none());
    }

    #[test]
    fn details_move_between_buttons_pictures_and_patches() {
        let mut session = Session::new("demo", "Demo", false);
        session.apply(Message::Show(Box::new(detail())));
        session.apply(Message::Busy(Some("…".into())));
        session.handle(Button::R, 8);
        session.handle(Button::R, 8);
        match session.handle(Button::A, 8) {
            Some(Effect::Invoke(action, call)) => {
                assert_eq!(action, "do-page");
                assert_eq!(call.button.as_deref(), Some("page"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            session.top().unwrap().shown().unwrap().to_str(),
            Some("/home/a.png")
        );
        session.handle(Button::X, 8);
        assert_eq!(
            session.top().unwrap().shown().unwrap().to_str(),
            Some("/home/b.png")
        );
        session.handle(Button::X, 8);
        assert_eq!(session.top().unwrap().picture, 0, "round again");
        session.apply(Message::Patch(Box::new(Patch {
            target: Some((
                Target::Button("get".into()),
                Change {
                    label: Some("Downloading".into()),
                    progress: Some(Some(42)),
                    ..Change::default()
                },
            )),
            ..Patch::default()
        })));
        assert!(session.busy.is_none(), "a patch ends the wait");
        let get = &session.top().unwrap().buttons[0];
        assert_eq!(
            (get.label.as_str(), get.progress),
            ("Downloading", Some(42))
        );
        session.apply(Message::Patch(Box::new(Patch {
            screen: Some("elsewhere".into()),
            footer: Some("x".into()),
            ..Patch::default()
        })));
        assert!(
            session.top().unwrap().footer.is_empty(),
            "another screen's patch"
        );
    }

    #[test]
    fn the_launchers_question_is_never_hidden() {
        let mut session = Session::new("demo", "Demo", false);
        session.apply(Message::Show(Box::new(detail())));
        let ours = Ask {
            text: "Pixel Hop".into(),
            launcher: true,
            ..Ask::default()
        };
        session.apply(Message::Confirm(ours.clone()));
        session.apply(Message::Confirm(Ask {
            id: "module".into(),
            ..Ask::default()
        }));
        assert!(
            session.ask.as_ref().unwrap().launcher,
            "still the launcher's"
        );
        let (name, _) = event(session.handle(Button::A, 8));
        assert_eq!(name, "launcher.answer");
        assert_eq!(
            session.ask.as_ref().unwrap().id,
            "module",
            "then the module's"
        );
        // Asked while the module's is open, the launcher's comes first.
        session.apply(Message::Confirm(ours));
        let (name, _) = event(session.handle(Button::B, 8));
        assert_eq!(name, "launcher.answer");
        let (name, data) = event(session.handle(Button::B, 8));
        assert_eq!(
            (name, data["id"].as_str()),
            ("screen.answer", Some("module"))
        );
        assert!(session.ask.is_none());
    }

    #[test]
    fn the_visible_window_follows_the_cursor() {
        let mut session = Session::new("demo", "Demo", false);
        assert_eq!(session.visible(4), None);
        session.apply(Message::Show(Box::new(catalog(20))));
        assert_eq!(session.visible(4), Some(("catalog".into(), 0, 4)));
        for _ in 0..10 {
            session.handle(Button::Down, 4);
        }
        assert_eq!(session.visible(4), Some(("catalog".into(), 6, 14)));
        session.apply(Message::Show(Box::new(detail())));
        session.handle(Button::X, 4);
        assert_eq!(session.visible(4), Some(("game:g1".into(), 1, 1)));
    }

    #[test]
    fn until_its_first_screen_only_b_counts() {
        let mut session = Session::new("demo", "Demo", true);
        let now = std::time::Instant::now();
        assert_eq!(session.waiting(now), Some(false));
        assert_eq!(session.waiting(now + SILENT), Some(true), "not responding");
        for button in [
            Button::A,
            Button::Start,
            Button::Down,
            Button::Select,
            Button::Y,
        ] {
            assert_eq!(session.handle(button, 8), None, "{button:?}");
        }
        assert!(session.keyboard.is_none());
        session.apply(Message::Show(Box::new(catalog(3))));
        assert_eq!(session.waiting(now + SILENT), None, "its screen came");
        assert_eq!(session.handle(Button::Start, 8), Some(Effect::Settings));
        let mut fresh = Session::new("demo", "Demo", true);
        assert_eq!(fresh.handle(Button::B, 8), Some(Effect::Close));
    }

    #[test]
    fn a_question_answers_once() {
        let mut session = Session::new("demo", "Demo", false);
        session.apply(Message::Show(Box::new(detail())));
        session.apply(Message::Confirm(Ask {
            id: "remove".into(),
            text: "Remove?".into(),
            ..Ask::default()
        }));
        assert_eq!(session.handle(Button::Down, 8), None);
        let (name, data) = event(session.handle(Button::A, 8));
        assert_eq!(name, "screen.answer");
        assert_eq!(data, json!({"id": "remove", "yes": true}));
        assert!(session.ask.is_none());
        session.apply(Message::Confirm(Ask {
            id: "again".into(),
            ..Ask::default()
        }));
        let (_, data) = event(session.handle(Button::B, 8));
        assert_eq!(data["yes"], false);
        assert_eq!(session.stack.len(), 1, "B answered, it did not go back");
    }
}
