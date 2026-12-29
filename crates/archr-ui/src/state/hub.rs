//! START hub navigation, separate from the systems and game list cursors.
use super::{App, Button, DataSource, Outcome, Screen};
use crate::modules::{Request, Target};
use crate::shortcuts::{Builtin, Shortcut};

/// Recent, Games and Tools; module tiles follow.
const TILES: usize = 3;

/// One line of the Clássico's START menu (m11), in its fixed order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HubLine<'a> {
    /// "Go to": a tile (0 Recent, 1 Games, 2 Tools, then the modules').
    Tile(usize),
    /// A built-in or a module's shortcut.
    Shortcut(Shortcut<'a>),
    /// A module's widget, by its place in `View::widgets`.
    Widget(usize),
    /// Eject this card or pendrive (m24f), by its place in `App::removables`,
    /// before Suspend while it is plugged.
    Eject(usize),
}

/// The built-ins of the Clássico's START menu, in order (spec §10.1); the
/// theme store is not among them (the Clássico has no themes).
const CLASSIC_SHORTCUTS: [Builtin; 6] = [
    Builtin::Settings,
    Builtin::Update,
    Builtin::Wifi,
    Builtin::Bluetooth,
    Builtin::Levels,
    Builtin::Modules,
];
const CLASSIC_CONSOLE: [Builtin; 3] = [Builtin::Suspend, Builtin::Reboot, Builtin::Shutdown];

impl App {
    /// What choosing a module's tile or shortcut asks for.
    fn module_target(&self, module: usize, target: &Target) -> Outcome {
        let module = self.modules.modules[module].id.clone();
        Outcome::Module(match target {
            Target::Page(page) => Request::Open {
                module,
                page: *page,
            },
            Target::Action(action) => Request::Invoke {
                module,
                action: action.clone(),
                call: None,
            },
        })
    }
    /// Recent and Tools are offered only when they would list something.
    pub(crate) fn hub_tile_enabled(&self, data: &dyn DataSource, tile: usize) -> bool {
        match tile {
            0 => data.collection_len("@recent") > 0,
            2 => data
                .systems()
                .iter()
                .any(|s| s.name == "tools" && s.game_count > 0),
            _ => true,
        }
    }
    /// The shortcut row as the user arranged it, without the switch of a
    /// radio the console lacks.
    pub fn hub_shortcuts(&self) -> Vec<Shortcut<'_>> {
        let mut row = crate::shortcuts::row(&self.shortcuts, &self.modules);
        row.retain(|item| match item {
            Shortcut::Builtin(Builtin::Wifi) => self.radios.wifi,
            Shortcut::Builtin(Builtin::Bluetooth) => self.radios.bluetooth,
            _ => true,
        });
        // Eject while something removable is plugged (m24f): before the
        // first of Suspend, Reboot and Shutdown the row has, else last.
        if !self.removables.is_empty() {
            let power = [Builtin::Suspend, Builtin::Reboot, Builtin::Shutdown];
            let at = power
                .iter()
                .find_map(|b| row.iter().position(|i| *i == Shortcut::Builtin(*b)))
                .unwrap_or(row.len());
            row.insert(at, Shortcut::Builtin(Builtin::Eject));
        }
        row
    }
    /// The START menu's Eject: the one removable at once, or the question
    /// of which with more (m24g). Ignored while an eject runs.
    fn hub_eject(&mut self) -> Outcome {
        if self.ejecting.is_some() {
            return Outcome::None;
        }
        match self.removables.as_slice() {
            [] => Outcome::None,
            [one] => Outcome::Eject(one.clone()),
            _ => {
                self.eject_pick = Some(0);
                Outcome::None
            }
        }
    }
    /// "Eject which?": ↑↓ choose, A ejects, B (or START) closes it.
    fn handle_eject_pick(&mut self, button: Button, at: usize) -> Outcome {
        let last = self.removables.len().saturating_sub(1);
        match button {
            Button::Up => self.eject_pick = Some(at.saturating_sub(1)),
            Button::Down => self.eject_pick = Some((at + 1).min(last)),
            Button::B | Button::Start => self.eject_pick = None,
            Button::A => {
                self.eject_pick = None;
                if let Some(drive) = self.removables.get(at.min(last)) {
                    return Outcome::Eject(drive.clone());
                }
            }
            _ => {}
        }
        Outcome::None
    }
    /// An eject asked here ended (called before `removables` is read
    /// again): with the icon leaving the row, the focus on it goes back to
    /// Games (m24h).
    pub fn hub_ejected(&mut self) {
        self.ejecting = None;
        if let Screen::StartHub {
            row: 1, shortcut, ..
        } = self.screen
        {
            let on_eject = self.hub_shortcuts().get(shortcut).copied()
                == Some(Shortcut::Builtin(Builtin::Eject));
            if on_eject {
                self.screen = Screen::StartHub {
                    row: 0,
                    tile: 1,
                    shortcut: 0,
                };
            }
        }
    }
    /// The caption of the Eject shortcut: what it ejects, or that it is
    /// ejecting (catalog references: name, detail).
    pub fn eject_caption(&self) -> (String, String) {
        if let Some(drive) = self
            .ejecting
            .as_ref()
            .and_then(|m| self.removables.iter().find(|r| r.mount == *m))
        {
            let key = if drive.usb {
                "settings.ejecting_usb"
            } else {
                "settings.ejecting"
            };
            return (key.into(), "settings.ejecting_detail".into());
        }
        match self.removables.as_slice() {
            [one] => (one.eject_name().into(), one.summary()),
            many => (
                "start.eject".into(),
                many.iter()
                    .map(|r| r.label.as_str())
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
            ),
        }
    }
    /// The Clássico's START menu (m11): where to go (Games, Recent, Tools,
    /// the modules' tiles), the shortcuts in a fixed order with the
    /// modules' shortcuts and widgets after them, then the console's.
    pub fn hub_lines(&self, data: &dyn DataSource) -> Vec<HubLine<'_>> {
        let mut lines: Vec<HubLine<'_>> = [1, 0, 2]
            .into_iter()
            .chain(TILES..TILES + self.modules.tiles().len())
            .filter(|&t| self.hub_tile_enabled(data, t))
            .map(HubLine::Tile)
            .collect();
        let radio = |b: &Builtin| match b {
            Builtin::Wifi => self.radios.wifi,
            Builtin::Bluetooth => self.radios.bluetooth,
            _ => true,
        };
        lines.extend(
            CLASSIC_SHORTCUTS
                .iter()
                .filter(|b| radio(b))
                .map(|b| HubLine::Shortcut(Shortcut::Builtin(*b))),
        );
        lines.extend(
            self.modules
                .shortcuts()
                .into_iter()
                .map(|(n, e)| HubLine::Shortcut(Shortcut::Module(n, e))),
        );
        lines.extend((0..self.modules.widgets().len()).map(HubLine::Widget));
        // One Eject line each (m24f), before Suspend.
        lines.extend((0..self.removables.len()).map(HubLine::Eject));
        lines.extend(
            CLASSIC_CONSOLE
                .iter()
                .map(|b| HubLine::Shortcut(Shortcut::Builtin(*b))),
        );
        lines
    }
    /// START, or B, closes the menu: back where it was opened.
    fn leave_hub(&mut self) {
        self.eject_pick = None;
        match self.hub_from.take() {
            Some((screen, cursor)) => {
                self.screen = screen;
                self.cursor = cursor;
            }
            None => self.screen = self.root(),
        }
    }
    /// The Clássico's START menu: one list, `row` its cursor.
    fn handle_hub_lines(&mut self, button: Button, data: &dyn DataSource) -> Outcome {
        let Screen::StartHub { row, .. } = self.screen else {
            unreachable!()
        };
        let lines = self.hub_lines(data);
        let last = lines.len().saturating_sub(1);
        let row = match button {
            Button::Start | Button::B => {
                self.leave_hub();
                return Outcome::None;
            }
            Button::Up => row.saturating_sub(1),
            Button::Down => row + 1,
            Button::L => row.saturating_sub(5),
            Button::R => row + 5,
            Button::A => {
                return match lines.get(row.min(last)).copied() {
                    Some(HubLine::Tile(tile)) if tile >= TILES => {
                        match self.modules.tiles().get(tile - TILES) {
                            Some((module, entry)) => self.module_target(*module, &entry.target),
                            None => Outcome::None,
                        }
                    }
                    Some(HubLine::Tile(tile)) => {
                        self.screen = self.root();
                        match tile {
                            0 => self.enter(Screen::games("@recent")),
                            2 => self.enter(Screen::games("tools")),
                            _ => {}
                        }
                        Outcome::None
                    }
                    Some(HubLine::Shortcut(Shortcut::Builtin(builtin))) => builtin.outcome(),
                    Some(HubLine::Shortcut(Shortcut::Module(module, entry))) => {
                        self.module_target(module, &entry.target)
                    }
                    Some(HubLine::Widget(n)) => match self.modules.widgets().get(n) {
                        Some((module, entry)) => self.module_target(*module, &entry.target),
                        None => Outcome::None,
                    },
                    Some(HubLine::Eject(_)) if self.ejecting.is_some() => Outcome::None,
                    Some(HubLine::Eject(n)) => match self.removables.get(n) {
                        Some(drive) => Outcome::Eject(drive.clone()),
                        None => Outcome::None,
                    },
                    None => Outcome::None,
                };
            }
            _ => row,
        }
        .min(last);
        self.screen = Screen::StartHub {
            row,
            tile: 0,
            shortcut: 0,
        };
        Outcome::None
    }
    pub(super) fn handle_hub(&mut self, button: Button, data: &dyn DataSource) -> Outcome {
        if self.classic {
            return self.handle_hub_lines(button, data);
        }
        // Unplugged under the question: it closes.
        if self.removables.len() < 2 {
            self.eject_pick = None;
        }
        if let Some(at) = self.eject_pick {
            return self.handle_eject_pick(button, at);
        }
        let Screen::StartHub {
            mut row,
            mut tile,
            mut shortcut,
        } = self.screen
        else {
            unreachable!()
        };
        // Rows: 0 tiles, 2 module widgets (between, when there are any),
        // 1 shortcuts.
        let widgets = self.modules.widgets();
        // The widgets went away (a module switched off) under the focus:
        // it goes back to the tiles; the chosen widget stays in range.
        if row == 2 && widgets.is_empty() {
            row = 0;
        }
        self.hub_widget = self.hub_widget.min(widgets.len().saturating_sub(1));
        // The row may have lost shortcuts (a module switched off).
        let shortcuts = self.hub_shortcuts().len();
        shortcut = shortcut.min(shortcuts.saturating_sub(1));
        match button {
            Button::Start | Button::B => {
                self.leave_hub();
                return Outcome::None;
            }
            Button::Up => {
                row = if row == 1 && !widgets.is_empty() {
                    2
                } else {
                    0
                }
            }
            Button::Down => {
                row = if row == 0 && !widgets.is_empty() {
                    2
                } else if shortcuts > 0 {
                    1
                } else {
                    row
                }
            }
            Button::L | Button::R if row == 2 => {
                let last = widgets.len().saturating_sub(1);
                self.hub_widget = if button == Button::R {
                    (self.hub_widget + 1).min(last)
                } else {
                    self.hub_widget.saturating_sub(1)
                };
            }
            Button::A if row == 2 => {
                let Some((module, entry)) =
                    widgets.get(self.hub_widget.min(widgets.len().saturating_sub(1)))
                else {
                    return Outcome::None;
                };
                return self.module_target(*module, &entry.target);
            }
            Button::L | Button::R => {
                let forward = button == Button::R;
                if row == 0 {
                    // Focus skips tiles that are not offered.
                    let mut reachable = (0..TILES + self.modules.tiles().len()).filter(|&t| {
                        (t > tile) == forward && t != tile && self.hub_tile_enabled(data, t)
                    });
                    tile = if forward {
                        reachable.next()
                    } else {
                        reachable.next_back()
                    }
                    .unwrap_or(tile);
                } else if forward {
                    shortcut = (shortcut + 1).min(shortcuts.saturating_sub(1));
                } else {
                    shortcut = shortcut.saturating_sub(1);
                }
            }
            Button::A if row == 0 && tile >= TILES => {
                let tiles = self.modules.tiles();
                let Some((module, entry)) = tiles.get(tile - TILES) else {
                    return Outcome::None;
                };
                return self.module_target(*module, &entry.target);
            }
            Button::A if row == 0 => {
                self.screen = self.root();
                match tile {
                    0 => self.enter(Screen::games("@recent")),
                    2 => self.enter(Screen::games("tools")),
                    _ => {}
                }
                return Outcome::None;
            }
            Button::A => {
                return match self.hub_shortcuts().get(shortcut).copied() {
                    Some(Shortcut::Builtin(Builtin::Eject)) => self.hub_eject(),
                    Some(Shortcut::Builtin(builtin)) => builtin.outcome(),
                    Some(Shortcut::Module(module, entry)) => {
                        self.module_target(module, &entry.target)
                    }
                    None => Outcome::None,
                };
            }
            _ => {}
        }
        if matches!(self.screen, Screen::StartHub { .. }) {
            self.screen = Screen::StartHub {
                row,
                tile,
                shortcut,
            };
        }
        Outcome::None
    }
}
