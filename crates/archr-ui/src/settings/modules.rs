//! System › Modules (Modulos), a module's details and its own declarative
//! pages, and the module store (Loja-modulos, Loja-modulo). Pure state and
//! input; the host runs modules and fetches the store.
use super::{Effect, Id, Kind, Page, Row, Settings};
use crate::{
    keyboard::Mode,
    modules::{Card, Module, Offer, Request, RowKind, Status, StoreAction, StoreReply, Tab, View},
    state::Button,
    HintButton,
};
use std::sync::Arc;

/// A module row's heading: its text comes from the module (`section_text`).
/// Headings in a row alternate the two, so the list draws each one.
pub const SECTION: &str = "@module-section";
pub const SECTION_NEXT: &str = "@module-section-next";

#[derive(Clone, Debug, Default)]
pub struct Modules {
    pub view: Arc<View>,
    /// The module whose details or pages are open.
    pub opened: usize,
    pub confirm_remove: bool,
    /// An action row's question, and the action A sends.
    pub confirm: Option<(String, String)>,
    pub tab: Tab,
    pub cards: [Vec<Card>; 3],
    pub loading: bool,
    /// Locale key of the last store failure.
    pub problem: Option<&'static str>,
    /// Just opened: without a network it shows the Installed tab, where the
    /// games card's files are.
    pub landing: bool,
    /// The tab it landed from, asked for again when the store next opens.
    pub landed: Option<Tab>,
    pub offer: Option<Offer>,
    /// The first permission shown on the permission page, and the last
    /// first one the page can show (the renderer knows the heights).
    pub asks_scroll: usize,
    pub asks_last: std::cell::Cell<usize>,
    /// The details page's buttons: Open (with pages), Remove, Remove with
    /// data; the chosen one.
    pub button: usize,
    /// Remove with the data, after the confirmation.
    pub remove_data: bool,
    /// The repository whose offer is awaited.
    pub wanted: String,
    /// An install runs.
    pub working: bool,
    /// The running install's progress, for its window.
    pub progress: Option<crate::progress::Progress>,
    /// The list item a detail page is about (API 3): its actions carry it,
    /// and the page shows only what the module sent for it.
    pub item: Option<String>,
    /// Pictures of the games items name (system, game key), found by the
    /// host in the library.
    pub images: std::collections::BTreeMap<(String, String), std::path::PathBuf>,
}
impl Modules {
    pub fn module(&self) -> Option<&Module> {
        self.view.modules.get(self.opened)
    }
    pub fn cards(&self) -> &[Card] {
        &self.cards[self.tab as usize]
    }
    /// The open page's module, by index.
    fn page_module(&self, page: Page) -> Option<&Module> {
        match page {
            Page::Module(m, _) => self.view.modules.get(usize::from(m)),
            _ => None,
        }
    }
    /// The open page as the module declared it.
    pub fn declared(&self, page: Page) -> Option<&crate::modules::Page> {
        match page {
            Page::Module(m, p) => self
                .view
                .modules
                .get(usize::from(m))
                .and_then(|module| module.pages.get(usize::from(p))),
            _ => None,
        }
    }
    /// The open page's rows, as the module declared them.
    fn page_rows(&self, page: Page) -> &[crate::modules::Row] {
        self.declared(page).map_or(&[], |page| &page.rows)
    }
    /// The items of every row of this kind on the open page, in order:
    /// what the cards, the heading and the facts draw.
    pub fn page_items(
        &self,
        page: Page,
        kind: impl Fn(&RowKind) -> bool,
    ) -> Vec<&crate::modules::Item> {
        self.page_rows(page)
            .iter()
            .filter_map(|r| match &r.kind {
                RowKind::Stats { id } | RowKind::Header { id } | RowKind::Facts { id }
                    if kind(&r.kind) =>
                {
                    Some(id.as_str())
                }
                _ => None,
            })
            .flat_map(|id| self.row_items(page, id))
            .collect()
    }
    /// A detail page's heading, once the module sent it for the open item.
    pub fn detail_header(&self, page: Page) -> Option<&crate::modules::Item> {
        let header = self
            .page_items(page, |k| matches!(k, RowKind::Header { .. }))
            .first()
            .copied()?;
        self.item
            .as_ref()
            .is_none_or(|i| *i == header.id)
            .then_some(header)
    }
    /// The items a module sent for one of the open page's rows.
    pub fn row_items(&self, page: Page, row: &str) -> &[crate::modules::Item] {
        self.page_module(page)
            .map_or(&[], |m| self.view.items(&m.id, &format!("row:{row}")))
    }
}

const fn empty_row(id: Id, kind: Kind) -> Row {
    Row {
        id,
        label: "",
        subtitle: None,
        kind,
        section: None,
    }
}

impl Settings {
    /// The host published modules: switches and open rows follow it.
    pub fn set_modules(&mut self, view: Arc<View>) {
        self.modules.view = view;
        self.sync_modules();
    }
    fn sync_modules(&mut self) {
        let view = self.modules.view.clone();
        for (n, module) in view.modules.iter().enumerate().take(256) {
            let on = if module.active() { "1" } else { "0" };
            self.values.insert(Id::ModuleEntry(n as u8), on.into());
        }
        if let Page::Module(m, _) = self.page() {
            let settings = view.modules.get(usize::from(m)).map(|m| &m.settings);
            for (n, row) in self.modules.page_rows(self.page()).iter().enumerate() {
                if let (Some(key), Some(settings)) = (row.kind.key(), settings) {
                    let value = settings.get(key).unwrap_or(&row.default).clone();
                    self.values.insert(Id::ModuleRow(n as u8), value);
                }
            }
        }
        if matches!(self.page(), Page::Modules) {
            self.cursor = self.cursor.min(view.modules.len() + 1);
        }
        if matches!(self.page(), Page::Module(..)) {
            self.cursor = self.cursor.min(self.module_rows().len().saturating_sub(1));
        }
    }
    /// Rows of the module pages, built from what the modules declared.
    pub(super) fn module_rows(&self) -> Vec<Row> {
        match self.page() {
            Page::Modules => {
                let mut rows: Vec<Row> = (0..self.modules.view.modules.len().min(256))
                    .map(|n| Row {
                        subtitle: Some(""),
                        ..empty_row(Id::ModuleEntry(n as u8), Kind::Toggle)
                    })
                    .collect();
                rows.push(Row {
                    label: "modules.auto",
                    subtitle: Some("modules.auto_detail"),
                    ..empty_row(Id::ModulesAuto, Kind::Toggle)
                });
                rows.push(Row {
                    label: "modules.store",
                    ..empty_row(Id::ModuleStoreLink, Kind::Action)
                });
                rows
            }
            page @ Page::Module(..) => {
                let module = self.modules.page_module(page);
                let detail = self.modules.declared(page).is_some_and(|p| p.detail);
                let mut rows = Vec::new();
                let mut marker = SECTION_NEXT;
                for (n, row) in self.modules.page_rows(page).iter().enumerate() {
                    let section = row.section.as_ref().map(|_| {
                        marker = if marker == SECTION {
                            SECTION_NEXT
                        } else {
                            SECTION
                        };
                        marker
                    });
                    // A detail page selects only its buttons; the API 3
                    // rows are drawn, never selected.
                    if detail && !matches!(row.kind, RowKind::Action { .. }) {
                        continue;
                    }
                    // A row the module hid (`ui.update`, API 3).
                    if let (Some(name), Some(module)) = (self.module_row_name(page, row), module) {
                        let target = (module.id.clone(), format!("row:{name}"));
                        if self.modules.view.hidden.contains(&target) {
                            continue;
                        }
                    }
                    let kind = match row.kind {
                        RowKind::Stats { .. }
                        | RowKind::Header { .. }
                        | RowKind::Bars { .. }
                        | RowKind::Facts { .. } => continue,
                        RowKind::Toggle { .. } => Kind::Toggle,
                        RowKind::Check { .. } => Kind::Check,
                        RowKind::Action { .. }
                        | RowKind::Keyboard { .. }
                        | RowKind::Page { .. } => Kind::Action,
                        RowKind::Value { .. } | RowKind::Text { .. } | RowKind::Progress { .. } => {
                            Kind::Value
                        }
                        RowKind::List { ref id, .. } => {
                            let items = module.map_or(&[][..], |m| {
                                self.modules.view.items(&m.id, &format!("row:{id}"))
                            });
                            for (i, item) in items.iter().enumerate() {
                                rows.push(Row {
                                    subtitle: (!item.subtitle.is_empty()).then_some(""),
                                    section: section.filter(|_| i == 0),
                                    ..empty_row(Id::ModuleItem(n as u8, i as u8), Kind::Action)
                                });
                            }
                            continue;
                        }
                    };
                    rows.push(Row {
                        // A bar takes the second line.
                        subtitle: match row.kind {
                            RowKind::Progress { .. } => Some(""),
                            _ if self
                                .module_row_state(page, row)
                                .is_some_and(|s| s.subtitle.is_some()) =>
                            {
                                Some("")
                            }
                            _ => row.subtitle.as_ref().map(|_| ""),
                        },
                        section,
                        ..empty_row(Id::ModuleRow(n as u8), kind)
                    });
                }
                rows
            }
            _ => Vec::new(),
        }
    }
    fn module_row(&self, id: Id) -> Option<&crate::modules::Row> {
        match id {
            Id::ModuleRow(n) | Id::ModuleItem(n, _) => {
                self.modules.page_rows(self.page()).get(usize::from(n))
            }
            _ => None,
        }
    }
    /// The item of a `list` row.
    pub fn module_item(&self, id: Id) -> Option<&crate::modules::Item> {
        let Id::ModuleItem(n, i) = id else {
            return None;
        };
        let module = self.modules.page_module(self.page())?;
        let RowKind::List { id, .. } = &self
            .modules
            .page_rows(self.page())
            .get(usize::from(n))?
            .kind
        else {
            return None;
        };
        self.modules
            .view
            .items(&module.id, &format!("row:{id}"))
            .get(usize::from(i))
    }
    /// A `progress` row: its bar (0–100), if the module sent one.
    pub fn module_progress(&self, id: Id) -> Option<u8> {
        let module = self.modules.page_module(self.page())?;
        match &self.module_row(id)?.kind {
            RowKind::Progress { id: row } if matches!(id, Id::ModuleRow(_)) => self
                .modules
                .view
                .progress(&module.id, &format!("row:{row}")),
            _ => None,
        }
    }
    /// Title of a module row or switch.
    pub(super) fn module_label(&self, id: Id) -> Option<String> {
        match id {
            Id::ModuleEntry(n) => self
                .modules
                .view
                .modules
                .get(usize::from(n))
                .map(|m| m.name.clone()),
            Id::ModuleItem(..) => self.module_item(id).map(|i| i.title.clone()),
            Id::ModuleRow(_) => self.module_row(id).map(|r| r.label.clone()),
            _ => None,
        }
    }
    pub(super) fn module_subtitle(&self, id: Id) -> Option<String> {
        if let Id::ModuleItem(..) = id {
            return self.module_item(id).map(|i| i.subtitle.clone());
        }
        let row = self.module_row(id)?;
        self.module_row_state(self.page(), row)
            .and_then(|s| s.subtitle.clone())
            .or_else(|| row.subtitle.clone())
    }
    /// What `ui.update` calls a row (`row:<name>`) to hide it or change its
    /// subtitle: a value's key, an action, the page it opens, a bar's id.
    fn module_row_name<'a>(&'a self, page: Page, row: &'a crate::modules::Row) -> Option<&'a str> {
        match &row.kind {
            RowKind::Value { key, .. } => Some(key),
            RowKind::Action { action, .. } => Some(action),
            RowKind::Progress { id } => Some(id),
            RowKind::Page { page: n } => {
                let module = self.modules.page_module(page)?;
                module.pages.get(usize::from(*n)).map(|p| p.id.as_str())
            }
            _ => None,
        }
    }
    /// What `ui.update` sent for a row of the open page (API 3).
    fn module_row_state(
        &self,
        page: Page,
        row: &crate::modules::Row,
    ) -> Option<&crate::modules::RowState> {
        let name = self.module_row_name(page, row)?;
        let module = self.modules.page_module(page)?;
        self.modules.view.row(&module.id, name)
    }
    /// A `value` row's choices and labels: the module's own from
    /// `ui.update` when it sent them, else the declared ones.
    fn module_choices<'a>(&'a self, row: &'a crate::modules::Row) -> (&'a [String], &'a [String]) {
        match (&row.kind, self.module_row_state(self.page(), row)) {
            (
                _,
                Some(crate::modules::RowState {
                    choices: Some((choices, labels)),
                    ..
                }),
            ) => (choices, labels),
            (
                RowKind::Value {
                    choices, labels, ..
                },
                _,
            ) => (choices, labels),
            _ => (&[], &[]),
        }
    }
    /// The tag before a `value` row's value, and its tone (API 3).
    pub fn module_badge(&self, id: Id) -> Option<(String, crate::modules::Tone)> {
        let state = self.module_row_state(self.page(), self.module_row(id)?)?;
        (!state.badge.is_empty()).then(|| (state.badge.clone(), state.tone))
    }
    /// A `value` row (API 3 draws it as the module pages' tuner rows).
    pub fn module_is_value(&self, id: Id) -> bool {
        matches!(
            (id, self.module_row(id).map(|r| &r.kind)),
            (Id::ModuleRow(_), Some(RowKind::Value { .. }))
        )
    }
    /// The heading above the module row with this id.
    pub fn section_text(&self, id: Id) -> String {
        self.module_row(id)
            .and_then(|r| r.section.clone())
            .unwrap_or_default()
    }
    /// The value text of a module row.
    pub(super) fn module_value(&self, id: Id, catalog: &crate::i18n::I18n) -> Option<String> {
        if let Id::ModuleItem(..) = id {
            return self.module_item(id).map(|i| i.value.clone());
        }
        let row = self.module_row(id)?;
        let module = self.modules.view.modules.get(match self.page() {
            Page::Module(m, _) => usize::from(m),
            _ => return None,
        })?;
        let value = self.value(id);
        Some(match &row.kind {
            RowKind::Value { .. } => {
                let (choices, labels) = self.module_choices(row);
                // `choices = []` until the module sends them.
                if choices.is_empty() {
                    return Some("…".into());
                }
                choices
                    .iter()
                    .position(|c| c == value)
                    .and_then(|n| labels.get(n))
                    .cloned()
                    .unwrap_or_else(|| value.to_owned())
            }
            RowKind::Text { id } | RowKind::Progress { id } => self
                .modules
                .view
                .value(&module.id, &format!("row:{id}"))
                .unwrap_or(&row.default)
                .to_owned(),
            RowKind::Action { action, .. }
                if self
                    .modules
                    .view
                    .busy
                    .contains(&(module.id.clone(), action.clone())) =>
            {
                "…".into()
            }
            RowKind::Keyboard { secret: true, .. } if !value.is_empty() => "•".repeat(8),
            RowKind::Keyboard { .. } if value.is_empty() => catalog.text("settings.define"),
            RowKind::Keyboard { .. } => value.to_owned(),
            // Opens another page, like the system's own links.
            RowKind::Page { .. } => "›".into(),
            _ => String::new(),
        })
    }
    /// Text and progress rows only show, and items without an action.
    pub(super) fn module_fixed(&self, id: Id) -> bool {
        if let Id::ModuleItem(..) = id {
            return self.module_item(id).is_none_or(|i| i.action.is_none());
        }
        matches!(
            self.module_row(id).map(|r| &r.kind),
            Some(RowKind::Text { .. } | RowKind::Progress { .. })
        )
    }
    pub(super) fn open_store_list(&mut self, tab: Tab, refresh: bool) -> Effect {
        self.modules.tab = tab;
        self.modules.loading = true;
        self.modules.problem = None;
        Effect::Module(Request::Store(StoreAction::List(tab, refresh)))
    }
    /// From a START tile: Settings opens on a module's page, over System ›
    /// Modules like the page opened from there, and B on it returns to START.
    pub fn open_module_page(&mut self, module: &str, page: u8) {
        if self.open_module_list(module) {
            self.open(Page::Module(self.modules.opened as u8, page));
            self.entry = Some(self.stack.len());
            self.sync_modules();
        }
    }
    /// The details of `module` (Modulo-detalhes) from outside Settings: B
    /// there closes Settings again.
    pub fn open_module_info(&mut self, module: &str) {
        if self.open_module_list(module) {
            self.open_info();
            self.entry = Some(self.stack.len());
        }
    }
    /// System, Modules with `module` selected under the categories, as if
    /// walked to; false when it is not installed.
    fn open_module_list(&mut self, module: &str) -> bool {
        let Some(index) = self
            .modules
            .view
            .modules
            .iter()
            .position(|m| m.id == module)
        else {
            return false;
        };
        self.home();
        self.cursor = super::CATEGORIES
            .iter()
            .position(|c| c.0 == Page::System)
            .unwrap_or(0);
        self.open(Page::System);
        self.cursor = Page::System
            .rows()
            .iter()
            .position(|r| r.id == Id::ModulesLink)
            .unwrap_or(0);
        self.open(Page::Modules);
        self.modules.opened = index;
        self.cursor = index;
        true
    }
    pub(super) fn modules_input(&mut self, button: Button) -> Option<Effect> {
        if self.modules.working {
            return Some(Effect::None);
        }
        if let Some((action, _)) = self.modules.confirm.take() {
            return Some(match (button, self.modules.module()) {
                (Button::A, Some(module)) => self.invoke(module.id.clone(), action),
                _ => Effect::None,
            });
        }
        if self.modules.confirm_remove {
            self.modules.confirm_remove = false;
            let module = self.modules.module()?.id.clone();
            let data = std::mem::take(&mut self.modules.remove_data);
            return Some(match button {
                Button::A | Button::X => {
                    // Opened from outside Settings too, the removal ends
                    // on the module list, without it.
                    if self.entry == Some(self.stack.len()) {
                        self.entry = None;
                    }
                    self.back();
                    Effect::Module(Request::Remove {
                        module,
                        data: data || button == Button::X,
                    })
                }
                _ => Effect::None,
            });
        }
        // The permission column scrolls on the permission and details pages.
        if matches!(self.page(), Page::ModuleInfo | Page::ModuleOffer) {
            let scroll = &mut self.modules.asks_scroll;
            match button {
                Button::Up => *scroll = scroll.saturating_sub(1),
                Button::Down => *scroll = (*scroll + 1).min(self.modules.asks_last.get()),
                _ => {}
            }
            if matches!(button, Button::Up | Button::Down) {
                return Some(Effect::None);
            }
        }
        match self.page() {
            Page::Modules => self.list_input(button),
            Page::ModuleInfo => Some(self.info_input(button)),
            Page::Module(..) => self.page_rows_input(button),
            Page::ModuleStore => Some(self.store_list_input(button)),
            Page::ModuleOffer => Some(self.offer_input(button)),
            _ => None,
        }
    }
    /// An action row's action; on a detail page, about its item.
    fn invoke(&mut self, module: String, action: String) -> Effect {
        let detail = self.modules.declared(self.page()).is_some_and(|p| p.detail);
        let item = self.modules.item.clone().filter(|_| detail);
        Effect::Module(Request::Invoke {
            module,
            action,
            call: item.map(|item| crate::modules::Call {
                item: Some(item),
                ..Default::default()
            }),
        })
    }
    /// An action row's own icon (the module's SVG).
    pub fn module_icon(&self, id: Id) -> Option<Arc<str>> {
        match &self.module_row(id)?.kind {
            RowKind::Action { icon, .. } => icon.clone(),
            _ => None,
        }
    }
    /// The selected `value` row's hints (API 3): what A and X send, by
    /// the texts the module gave.
    pub fn module_value_hints(&self) -> Option<(Option<String>, Option<String>)> {
        let id = self.module_rows().get(self.cursor)?.id;
        match &self.module_row(id)?.kind {
            RowKind::Value { action, alt, .. } if action.is_some() || alt.is_some() => Some((
                action.as_ref().map(|(_, label)| label.clone()),
                alt.as_ref().map(|(_, label)| label.clone()),
            )),
            _ => None,
        }
    }
    /// The selected list item's hints (API 3): A opens its page, X sends
    /// the row's other action, whose text the module gave.
    pub fn module_item_hints(&self) -> Option<(bool, Option<String>)> {
        let id = self.module_rows().get(self.cursor)?.id;
        let item = self.module_item(id)?;
        match &self.module_row(id)?.kind {
            RowKind::List { open, alt, .. } if !item.id.is_empty() => Some((
                open.is_some() && item.action.is_some() && !item.stay,
                alt.as_ref()
                    .filter(|_| !item.stay)
                    .map(|(_, label)| label.clone()),
            )),
            _ => None,
        }
    }
    pub(super) fn open_module_store(&mut self) -> Effect {
        self.open(Page::ModuleStore);
        self.modules.landing = true;
        let tab = self.modules.landed.take().unwrap_or(self.modules.tab);
        self.open_store_list(tab, false)
    }
    fn list_input(&mut self, button: Button) -> Option<Effect> {
        let count = self.modules.view.modules.len();
        // The automatic updates switch is an ordinary setting.
        if self.cursor == count {
            return None;
        }
        if self.cursor == count + 1 && button == Button::A {
            return Some(self.open_module_store());
        }
        let module = self.modules.view.modules.get(self.cursor)?.clone();
        match button {
            Button::Y => {
                self.modules.opened = self.cursor;
                self.open_info();
            }
            Button::A | Button::L | Button::R => {
                if matches!(module.status, Status::Invalid | Status::Incompatible) {
                    self.fail(None, "modules.cannot_run".into());
                } else if !module.granted {
                    // Its permissions come first (local folders, new grants).
                    self.modules.opened = self.cursor;
                    self.open_info();
                } else {
                    let on = !module.active();
                    self.values.insert(
                        Id::ModuleEntry(self.cursor as u8),
                        if on { "1" } else { "0" }.into(),
                    );
                    return Some(Effect::Module(Request::Enable {
                        module: module.id,
                        on,
                        grant: false,
                    }));
                }
            }
            _ => return None,
        }
        Some(Effect::None)
    }
    fn open_info(&mut self) {
        self.modules.asks_scroll = 0;
        self.modules.button = 0;
        self.open(Page::ModuleInfo);
    }
    /// The buttons of Modulo-detalhes, as locale keys.
    pub fn details_buttons(&self) -> &'static [&'static str] {
        let pages = self
            .modules
            .module()
            .is_some_and(|m| m.active() && !m.pages.is_empty());
        if pages {
            &["modules.open", "modules.remove", "modules.remove_all"]
        } else {
            &["modules.remove", "modules.remove_all"]
        }
    }
    /// Details of a module the user allowed: the buttons.
    fn details_input(&mut self, button: Button) -> Effect {
        let buttons = self.details_buttons();
        let at = self.modules.button.min(buttons.len() - 1);
        match button {
            Button::L => self.modules.button = at.saturating_sub(1),
            Button::R => self.modules.button = (at + 1).min(buttons.len() - 1),
            Button::X => self.modules.confirm_remove = true,
            Button::B => return self.back(),
            Button::A => match buttons[at] {
                "modules.open" => {
                    self.open(Page::Module(self.modules.opened as u8, 0));
                    self.sync_modules();
                }
                key => {
                    self.modules.remove_data = key == "modules.remove_all";
                    self.modules.confirm_remove = true;
                }
            },
            _ => {}
        }
        Effect::None
    }
    fn info_input(&mut self, button: Button) -> Effect {
        let Some(module) = self.modules.module().cloned() else {
            return self.back();
        };
        if module.granted && module.status == Status::Ready {
            return self.details_input(button);
        }
        match button {
            Button::A if !module.granted && module.status == Status::Ready => {
                self.back();
                return Effect::Module(Request::Enable {
                    module: module.id,
                    on: true,
                    grant: true,
                });
            }
            Button::A if !module.pages.is_empty() && module.active() => {
                self.open(Page::Module(self.modules.opened as u8, 0));
                self.sync_modules();
            }
            Button::X => self.modules.confirm_remove = true,
            Button::B => return self.back(),
            _ => {}
        }
        Effect::None
    }
    fn page_rows_input(&mut self, button: Button) -> Option<Effect> {
        if !matches!(button, Button::A | Button::L | Button::R | Button::X) {
            return None;
        }
        let Page::Module(m, _) = self.page() else {
            return None;
        };
        let id = self.module_rows().get(self.cursor)?.id;
        let module = self.modules.view.modules.get(usize::from(m))?.id.clone();
        let call = |item: String| {
            Some(crate::modules::Call {
                item: Some(item),
                ..Default::default()
            })
        };
        if let Id::ModuleItem(..) = id {
            let item = self.module_item(id)?.clone();
            let Some(RowKind::List { open, alt, .. }) = self.module_row(id).map(|r| &r.kind) else {
                return None;
            };
            let (open, alt) = (*open, alt.clone());
            let action = match button {
                Button::A => item.action.clone(),
                Button::X => alt.filter(|_| !item.stay).map(|(action, _)| action),
                _ => None,
            };
            let Some(action) = action.filter(|_| !item.id.is_empty()) else {
                return Some(Effect::None);
            };
            if let (Button::A, Some(page), false) = (button, open, item.stay) {
                // The detail page shows this item only.
                self.modules.item = Some(item.id.clone());
                self.open(Page::Module(m, page));
                self.sync_modules();
            }
            return Some(Effect::Module(Request::Invoke {
                module,
                action,
                call: call(item.id),
            }));
        }
        let row = self.module_row(id)?.clone();
        let old = self.value(id).to_owned();
        // A and X on a `value` row (API 3): its action, with its key and
        // the value shown.
        if let (
            RowKind::Value {
                key, action, alt, ..
            },
            Button::A | Button::X,
        ) = (&row.kind, button)
        {
            let chosen = if button == Button::A { action } else { alt };
            let Some((action, _)) = chosen else {
                return (button == Button::A).then_some(Effect::None);
            };
            return Some(Effect::Module(Request::Invoke {
                module,
                action: action.clone(),
                call: Some(crate::modules::Call {
                    setting: Some((key.clone(), old)),
                    ..Default::default()
                }),
            }));
        }
        if button == Button::X {
            return None;
        }
        let next = match &row.kind {
            RowKind::Toggle { .. } | RowKind::Check { .. }
                if button == Button::A || matches!(row.kind, RowKind::Toggle { .. }) =>
            {
                if old == "1" { "0" } else { "1" }.to_owned()
            }
            RowKind::Value { .. }
                if button != Button::A && !self.module_choices(&row).0.is_empty() =>
            {
                let choices = self.module_choices(&row).0;
                let at = choices.iter().position(|c| *c == old).unwrap_or(0);
                let step = if button == Button::L {
                    choices.len() - 1
                } else {
                    1
                };
                choices[(at + step) % choices.len()].clone()
            }
            RowKind::Action {
                action, confirm, ..
            } if button == Button::A => {
                return Some(match confirm {
                    Some(question) => {
                        self.modules.confirm = Some((action.clone(), question.clone()));
                        Effect::None
                    }
                    None => self.invoke(module, action.clone()),
                });
            }
            // Another page of the module (API 3); B comes back.
            RowKind::Page { page } if button == Button::A => {
                self.open(Page::Module(m, *page));
                self.sync_modules();
                return Some(Effect::None);
            }
            RowKind::Keyboard { max, secret, .. } if button == Button::A => {
                let mode = if *secret { Mode::Secret } else { Mode::Text };
                self.open_keyboard(id, mode, if *secret { String::new() } else { old });
                if let Some(keyboard) = &mut self.keyboard {
                    keyboard.max = usize::from(*max);
                    keyboard.optional = true;
                }
                return Some(Effect::None);
            }
            _ => return Some(Effect::None),
        };
        Some(self.module_set(id, next))
    }
    /// A module setting changes: shown at once, saved by the host.
    pub(super) fn module_set(&mut self, id: Id, value: String) -> Effect {
        let (Some(row), Page::Module(m, _)) = (self.module_row(id), self.page()) else {
            return Effect::None;
        };
        let (Some(key), Some(module)) = (
            row.kind.key().map(str::to_owned),
            self.modules.view.modules.get(usize::from(m)),
        ) else {
            return Effect::None;
        };
        let module = module.id.clone();
        self.values.insert(id, value.clone());
        Effect::Module(Request::Set { module, key, value })
    }
    fn store_list_input(&mut self, button: Button) -> Effect {
        let count = self.modules.cards().len();
        let tab = self.modules.tab as usize;
        match button {
            Button::Up | Button::Down => {
                self.cursor = super::step(self.cursor, count, button, self.held)
            }
            Button::L | Button::R => {
                let step = if button == Button::L { 2 } else { 1 };
                self.cursor = 0;
                (self.modules.landing, self.modules.landed) = (false, None);
                return self.open_store_list(Tab::ALL[(tab + step) % 3], false);
            }
            Button::Y => return self.open_store_list(self.modules.tab, true),
            Button::A => {
                let Some(card) = self.modules.cards().get(self.cursor).cloned() else {
                    return Effect::None;
                };
                self.modules.offer = None;
                self.modules.asks_scroll = 0;
                self.modules.wanted = card.source();
                self.modules.loading = true;
                self.modules.problem = None;
                self.open(Page::ModuleOffer);
                return Effect::Module(Request::Store(StoreAction::Open(Box::new(card))));
            }
            Button::B => return self.back(),
            _ => {}
        }
        Effect::None
    }
    fn offer_input(&mut self, button: Button) -> Effect {
        match (button, self.modules.offer.clone()) {
            (Button::A, Some(offer)) => {
                if let Some(blocked) = offer.blocked {
                    self.fail(None, blocked.into());
                } else if offer.installed.as_deref() != Some(offer.version.as_str()) {
                    self.modules.working = true;
                    self.modules.progress = Some(crate::progress::Progress::default());
                    return Effect::Module(Request::Store(StoreAction::Install(Box::new(offer))));
                }
                Effect::None
            }
            (Button::X, Some(offer)) if self.offer_uninstall() => {
                // A system app is on without its module: uninstalling only
                // switches it off, and the same page offers it again.
                if let Some(shown) = &mut self.modules.offer {
                    shown.installed = None;
                }
                Effect::Module(Request::Remove {
                    module: offer.card.id,
                    data: false,
                })
            }
            (Button::B, _) => self.back(),
            _ => Effect::None,
        }
    }
    /// The store page of a system app that is on (API 5): it can be
    /// uninstalled from there, which switches it off.
    fn offer_uninstall(&self) -> bool {
        self.page() == Page::ModuleOffer
            && self.offer_action() == Some("modules.installed")
            && self.modules.offer.as_ref().is_some_and(|offer| {
                crate::apps::SYSTEM_APPS
                    .iter()
                    .any(|(id, _)| *id == offer.card.id)
            })
    }
    /// The running install's steps.
    pub fn module_steps(&self) -> &'static [&'static str; 3] {
        match &self.modules.offer {
            Some(offer) if offer.card.on_card => &super::store::COPY_STEPS,
            _ => &super::store::INSTALL_STEPS,
        }
    }
    /// The main button of the permission page, as a locale key.
    pub fn offer_action(&self) -> Option<&'static str> {
        if self.page() == Page::ModuleInfo {
            // Details have their own buttons; only the consent page has one.
            let module = self.modules.module()?;
            return (!module.granted && module.status == Status::Ready)
                .then_some("modules.allow_enable");
        }
        let offer = self.modules.offer.as_ref()?;
        Some(match &offer.installed {
            _ if offer.blocked.is_some() => return None,
            Some(version) if *version == offer.version => "modules.installed",
            Some(_) if offer.added.is_empty() => "modules.update",
            Some(_) => "modules.allow_update",
            None => "modules.allow_install",
        })
    }
    pub(super) fn modules_hints(&self) -> Option<&'static [(HintButton, &'static str)]> {
        use HintButton::{Key, Pair};
        let modules = &self.modules;
        if modules.working {
            return Some(&[]);
        }
        let scroll = modules.asks_last.get() > 0;
        if modules.confirm.is_some() {
            return Some(&[(Key('A'), "hint.confirm"), (Key('B'), "hint.cancel")]);
        }
        if modules.confirm_remove {
            return Some(&[
                (Key('A'), "modules.remove"),
                (Key('X'), "modules.remove_all"),
                (Key('B'), "hint.cancel"),
            ]);
        }
        Some(match self.page() {
            Page::Modules if self.cursor == modules.view.modules.len() => {
                &[(Key('A'), "modules.toggle"), (Key('B'), "hint.back")]
            }
            Page::Modules if self.cursor < modules.view.modules.len() => &[
                (Key('A'), "modules.toggle"),
                (Key('Y'), "modules.details"),
                (Key('B'), "hint.back"),
            ],
            Page::Modules => &[(Key('A'), "hint.open"), (Key('B'), "hint.back")],
            Page::ModuleStore => &[
                (Pair('L', 'R'), "store.tab"),
                (Key('A'), "store.view"),
                (Key('Y'), "store.refresh"),
                (Key('B'), "hint.back"),
            ],
            Page::ModuleInfo => match (self.offer_action(), scroll) {
                (Some(_), true) => &[
                    (Key('↕'), "modules.see_permissions"),
                    (Key('A'), "modules.allow"),
                    (Key('X'), "modules.remove"),
                    (Key('B'), "hint.back"),
                ],
                (Some(_), false) => &[
                    (Key('A'), "modules.allow"),
                    (Key('X'), "modules.remove"),
                    (Key('B'), "hint.back"),
                ],
                (None, true) => &[
                    (Key('↕'), "modules.see_permissions"),
                    (Key('A'), "modules.choose"),
                    (Key('B'), "hint.back"),
                ],
                (None, false) => &[(Key('A'), "modules.choose"), (Key('B'), "hint.back")],
            },
            Page::ModuleOffer => match (self.offer_action(), scroll) {
                (Some("modules.installed"), _) if self.offer_uninstall() => {
                    &[(Key('X'), "store.uninstall"), (Key('B'), "hint.back")]
                }
                (Some("modules.installed") | None, _) => &[(Key('B'), "hint.back")],
                (Some("modules.update"), _) => {
                    &[(Key('A'), "store.update"), (Key('B'), "hint.back")]
                }
                (Some("modules.allow_update"), _) => {
                    &[(Key('A'), "store.update"), (Key('B'), "modules.keep")]
                }
                (Some(_), true) => &[
                    (Key('↕'), "modules.see_permissions"),
                    (Key('A'), "store.install"),
                    (Key('B'), "hint.back"),
                ],
                (Some(_), false) => &[(Key('A'), "store.install"), (Key('B'), "hint.back")],
            },
            _ => return None,
        })
    }
    /// A store answer; late ones for another tab or module are dropped.
    pub fn module_store_reply(&mut self, reply: StoreReply) {
        let page = self.page();
        let modules = &mut self.modules;
        match reply {
            StoreReply::Listed {
                tab,
                cards,
                problem,
            } => {
                if tab == modules.tab {
                    modules.loading = false;
                    // What is here says nothing of the network.
                    let offline = modules.problem.filter(|key| *key == "store.offline");
                    modules.problem = problem.or(offline.filter(|_| tab == Tab::Installed));
                    if tab != Tab::Installed
                        && std::mem::take(&mut modules.landing)
                        && problem == Some("store.offline")
                    {
                        modules.landed = Some(tab);
                        modules.tab = Tab::Installed;
                    }
                }
                modules.cards[tab as usize] = cards;
                if page == Page::ModuleStore {
                    self.cursor = self
                        .cursor
                        .min(self.modules.cards().len().saturating_sub(1));
                }
            }
            StoreReply::Card(card) => {
                for found in modules.cards.iter_mut().flatten() {
                    if found.source() == card.source() {
                        *found = Card {
                            reviewed: found.reviewed,
                            stars: found.stars,
                            ..card.clone()
                        };
                    }
                }
            }
            StoreReply::Offer(source, result) => {
                if page != Page::ModuleOffer || modules.offer.is_some() || source != modules.wanted
                {
                    return;
                }
                modules.loading = false;
                match result {
                    Ok(offer) => modules.offer = Some(*offer),
                    Err(key) => modules.problem = Some(key),
                }
            }
            StoreReply::Updated(..) | StoreReply::Checked(_) => {}
            StoreReply::Progress(progress) => {
                if modules.working {
                    modules.progress = Some(progress);
                }
            }
            StoreReply::Done(result) => {
                modules.working = false;
                modules.progress = None;
                let key = match result {
                    Ok(key) => {
                        if let Some(offer) = &mut modules.offer {
                            offer.installed = Some(offer.version.clone());
                        }
                        key
                    }
                    Err(key) => key,
                };
                self.fail(None, key.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::{Permission, Row as ModuleRow};

    fn view() -> Arc<View> {
        let module = Module {
            id: "bateria".into(),
            name: "Bateria detalhada".into(),
            version: "1.0.0".into(),
            enabled: true,
            granted: true,
            pages: vec![crate::modules::Page {
                id: "main".into(),
                title: "Bateria".into(),
                detail: false,
                hint: None,
                aside: Vec::new(),
                aside_note: None,
                rows: vec![
                    ModuleRow {
                        label: "Mostrar potência".into(),
                        subtitle: None,
                        section: Some("Opções".into()),
                        kind: RowKind::Toggle {
                            key: "watts".into(),
                        },
                        default: "1".into(),
                    },
                    ModuleRow {
                        label: "Atualizar a cada".into(),
                        subtitle: None,
                        section: None,
                        kind: RowKind::Value {
                            key: "intervalo".into(),
                            choices: vec!["5".into(), "15".into()],
                            labels: vec!["5 s".into(), "15 s".into()],
                            action: None,
                            alt: None,
                        },
                        default: "15".into(),
                    },
                    ModuleRow {
                        label: "Agora".into(),
                        subtitle: None,
                        section: None,
                        kind: RowKind::Text { id: "agora".into() },
                        default: String::new(),
                    },
                    ModuleRow {
                        label: "Atualizar agora".into(),
                        subtitle: None,
                        section: None,
                        kind: RowKind::Action {
                            action: "atualizar".into(),
                            confirm: Some("Certeza?".into()),
                            icon: None,
                        },
                        default: String::new(),
                    },
                ],
            }],
            permissions: vec![Permission {
                key: "modules.perm_none",
                detail: String::new(),
                sensitive: false,
            }],
            ..Module::default()
        };
        let local = Module {
            id: "copiado".into(),
            name: "Copiado".into(),
            ..Module::default()
        };
        let mut view = View {
            modules: vec![module, local],
            ..View::default()
        };
        view.values
            .insert(("bateria".into(), "row:agora".into()), "87 %".into());
        Arc::new(view)
    }
    fn settings() -> Settings {
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.set_modules(view());
        state.open(Page::System);
        state.open(Page::Modules);
        state
    }

    #[test]
    fn the_list_switches_modules_and_asks_before_a_first_run() {
        let mut state = settings();
        let rows = state.visible_rows();
        assert_eq!(
            rows.len(),
            4,
            "two modules, automatic updates and the store"
        );
        assert_eq!(rows[2].id, Id::ModulesAuto);
        assert_eq!(state.value(Id::ModuleEntry(0)), "1");
        assert_eq!(
            state.handle(Button::A),
            Effect::Module(Request::Enable {
                module: "bateria".into(),
                on: false,
                grant: false
            })
        );
        state.handle(Button::Down);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.page(), Page::ModuleInfo, "permissions first");
        assert_eq!(state.offer_action(), Some("modules.allow_enable"));
        assert_eq!(
            state.handle(Button::A),
            Effect::Module(Request::Enable {
                module: "copiado".into(),
                on: true,
                grant: true
            })
        );
        state.handle(Button::Down);
        assert_eq!(state.cursor, 2);
        // An ordinary launcher setting, off until the user turns it on.
        assert_eq!(state.value(Id::ModulesAuto), "0");
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::ModulesAuto, "1".into())
        );
        state.handle(Button::Down);
        let Effect::Module(Request::Store(StoreAction::List(Tab::Reviewed, false))) =
            state.handle(Button::A)
        else {
            panic!("no store");
        };
        assert_eq!(state.page(), Page::ModuleStore);
    }

    #[test]
    fn details_scroll_the_permissions_and_remove_with_or_without_data() {
        let mut state = settings();
        state.handle(Button::Y);
        assert_eq!(state.page(), Page::ModuleInfo);
        assert_eq!(state.offer_action(), None, "details have their own buttons");
        assert_eq!(
            state.details_buttons(),
            ["modules.open", "modules.remove", "modules.remove_all"]
        );
        // The renderer said three first cards are possible.
        state.modules.asks_last.set(2);
        for _ in 0..5 {
            state.handle(Button::Down);
        }
        assert_eq!(
            state.modules.asks_scroll, 2,
            "never past the last full column"
        );
        state.handle(Button::Up);
        assert_eq!(state.modules.asks_scroll, 1);
        state.handle(Button::R);
        state.handle(Button::R);
        state.handle(Button::R);
        assert_eq!(state.modules.button, 2);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert!(state.modules.confirm_remove);
        assert_eq!(
            state.handle(Button::A),
            Effect::Module(Request::Remove {
                module: "bateria".into(),
                data: true
            })
        );
        let mut state = settings();
        state.handle(Button::Y);
        state.handle(Button::A);
        assert_eq!(state.page(), Page::Module(0, 0), "Open goes to its page");
    }

    #[test]
    fn list_rows_show_the_module_items_and_send_the_chosen_one() {
        let mut view = (*view()).clone();
        view.modules[0].pages[0].rows.push(ModuleRow {
            label: String::new(),
            subtitle: None,
            section: Some("Jogos".into()),
            kind: RowKind::List {
                id: "jogos".into(),
                open: None,
                alt: None,
            },
            default: String::new(),
        });
        let item = |title: &str, action: Option<&str>| crate::modules::Item {
            id: title.to_lowercase(),
            title: title.into(),
            subtitle: "SNES".into(),
            value: "há 2 h".into(),
            action: action.map(Into::into),
            ..Default::default()
        };
        view.items.insert(
            ("bateria".into(), "row:jogos".into()),
            vec![item("Mario", Some("abrir")), item("Zelda", None)],
        );
        let mut state = settings();
        state.set_modules(Arc::new(view));
        state.open_module_page("bateria", 0);
        let rows = state.visible_rows();
        assert_eq!(rows.len(), 6, "four rows, the list as its two items");
        assert_eq!(rows[4].id, Id::ModuleItem(4, 0));
        assert_eq!(state.label(&rows[4]), "Mario");
        assert_eq!(state.section_text(rows[4].id), "Jogos");
        let catalog = crate::i18n::I18n::default();
        assert_eq!(state.display_value(rows[4].id, &catalog), "há 2 h");
        assert!(
            state.fixed(rows[5].id),
            "an item without an action only shows"
        );
        state.cursor = 4;
        assert_eq!(
            state.handle(Button::A),
            Effect::Module(Request::Invoke {
                module: "bateria".into(),
                action: "abrir".into(),
                call: Some(crate::modules::Call {
                    item: Some("mario".into()),
                    ..Default::default()
                })
            })
        );
    }

    #[test]
    fn a_list_item_opens_its_detail_page_whose_buttons_carry_it() {
        let mut view = (*view()).clone();
        let row = |kind| ModuleRow {
            label: String::new(),
            subtitle: None,
            section: None,
            kind,
            default: String::new(),
        };
        let module = &mut view.modules[0];
        module.pages[0].rows = vec![
            row(RowKind::Stats {
                id: "resumo".into(),
            }),
            row(RowKind::List {
                id: "jogos".into(),
                open: Some(1),
                alt: Some(("reaprender".into(), "Reaprender".into())),
            }),
        ];
        module.pages.push(crate::modules::Page {
            id: "jogo".into(),
            title: "Jogo".into(),
            detail: true,
            hint: None,
            aside: Vec::new(),
            aside_note: None,
            rows: vec![
                row(RowKind::Header {
                    id: "cabeca".into(),
                }),
                row(RowKind::Bars {
                    id: "barras".into(),
                }),
                row(RowKind::Action {
                    action: "reaprender".into(),
                    confirm: None,
                    icon: None,
                }),
                row(RowKind::Action {
                    action: "maximo".into(),
                    confirm: None,
                    icon: None,
                }),
            ],
        });
        let item = |id: &str| crate::modules::Item {
            id: id.into(),
            title: id.into(),
            action: Some("detalhes".into()),
            ..Default::default()
        };
        let next = crate::modules::Item {
            stay: true,
            ..item("pagina-seguinte")
        };
        view.items.insert(
            ("bateria".into(), "row:jogos".into()),
            vec![item("mario"), item("zelda"), next],
        );
        let mut state = settings();
        state.set_modules(Arc::new(view));
        state.open_module_page("bateria", 0);
        let rows = state.visible_rows();
        assert_eq!(rows.len(), 3, "the cards are never selected");
        let call = |item: &str| {
            Some(crate::modules::Call {
                item: Some(item.into()),
                ..Default::default()
            })
        };
        let invoke = |action: &str, item: &str| {
            Effect::Module(Request::Invoke {
                module: "bateria".into(),
                action: action.into(),
                call: call(item),
            })
        };
        // The next page: A sends its action and the page stays.
        state.cursor = 2;
        assert_eq!(state.module_item_hints(), Some((false, None)));
        assert_eq!(state.handle(Button::X), Effect::None);
        assert_eq!(
            state.handle(Button::A),
            invoke("detalhes", "pagina-seguinte")
        );
        assert_eq!(state.page(), Page::Module(0, 0));
        state.cursor = 1;
        assert_eq!(
            state.module_item_hints(),
            Some((true, Some("Reaprender".into())))
        );
        assert_eq!(state.handle(Button::X), invoke("reaprender", "zelda"));
        assert_eq!(state.page(), Page::Module(0, 0), "X stays");
        assert_eq!(state.handle(Button::A), invoke("detalhes", "zelda"));
        assert_eq!(state.page(), Page::Module(0, 1));
        assert_eq!(state.modules.item.as_deref(), Some("zelda"));
        let rows = state.visible_rows();
        assert_eq!(rows.len(), 2, "only the buttons are selected");
        assert_eq!(state.cursor, 0);
        state.handle(Button::Down);
        assert_eq!(state.handle(Button::A), invoke("maximo", "zelda"));
        state.handle(Button::B);
        assert_eq!(state.page(), Page::Module(0, 0));
        assert_eq!(state.cursor, 1, "back on the item it opened");
        assert_eq!(state.handle(Button::B), Effect::Close, "then START");
    }

    #[test]
    fn a_detail_page_draws_the_items_of_every_facts_row() {
        let mut view = (*view()).clone();
        let row = |kind| ModuleRow {
            label: String::new(),
            subtitle: None,
            section: None,
            kind,
            default: String::new(),
        };
        view.modules[0].pages[0].rows = vec![
            row(RowKind::Header {
                id: "cabeca".into(),
            }),
            row(RowKind::Facts { id: "teto".into() }),
            row(RowKind::Facts {
                id: "bateria".into(),
            }),
        ];
        let items = |n: usize| -> Vec<crate::modules::Item> {
            (0..n)
                .map(|i| crate::modules::Item {
                    title: format!("f{i}"),
                    ..Default::default()
                })
                .collect()
        };
        for (target, n) in [("row:cabeca", 1), ("row:teto", 3), ("row:bateria", 2)] {
            view.items
                .insert(("bateria".into(), target.into()), items(n));
        }
        let mut state = settings();
        state.set_modules(Arc::new(view));
        state.open_module_page("bateria", 0);
        let facts = state
            .modules
            .page_items(state.page(), |k| matches!(k, RowKind::Facts { .. }));
        assert_eq!(facts.len(), 5, "both facts rows, all their items");
        let heading = state
            .modules
            .page_items(state.page(), |k| matches!(k, RowKind::Header { .. }));
        assert_eq!(heading.len(), 1);
    }

    #[test]
    fn module_pages_edit_declared_rows_only() {
        let mut state = settings();
        state.open_module_page("bateria", 0);
        assert_eq!(state.page(), Page::Module(0, 0));
        assert_eq!(state.section_text(Id::ModuleRow(0)), "Opções");
        assert_eq!(state.value(Id::ModuleRow(1)), "15");
        let catalog = crate::i18n::I18n::default();
        assert_eq!(state.display_value(Id::ModuleRow(1), &catalog), "15 s");
        assert_eq!(state.display_value(Id::ModuleRow(2), &catalog), "87 %");
        assert_eq!(
            state.handle(Button::R),
            Effect::Module(Request::Set {
                module: "bateria".into(),
                key: "watts".into(),
                value: "0".into()
            })
        );
        state.handle(Button::Down);
        assert_eq!(
            state.handle(Button::L),
            Effect::Module(Request::Set {
                module: "bateria".into(),
                key: "intervalo".into(),
                value: "5".into()
            })
        );
        state.handle(Button::Down);
        assert_eq!(state.handle(Button::A), Effect::None, "text rows only show");
        state.handle(Button::Down);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert!(state.modules.confirm.is_some(), "asks first");
        assert_eq!(
            state.handle(Button::A),
            Effect::Module(Request::Invoke {
                module: "bateria".into(),
                action: "atualizar".into(),
                call: None
            })
        );
        assert_eq!(state.handle(Button::B), Effect::Close, "back to START");
    }

    /// API 3 (Modulo-tuner-tensao): a `page` row opens the module's other
    /// page; its `value` rows take choices, a tag, a subtitle and hiding
    /// from the module, and A and X send their actions with the setting.
    #[test]
    fn tuner_rows_follow_the_module_and_a_page_row_opens_their_page() {
        use crate::modules::{RowState, Tone};
        let value = |key: &str| ModuleRow {
            label: key.into(),
            subtitle: Some("declarado".into()),
            section: None,
            kind: RowKind::Value {
                key: key.into(),
                choices: Vec::new(),
                labels: Vec::new(),
                action: Some(("aplicar".into(), "Aplicar".into())),
                alt: Some(("todos".into(), "Todos".into())),
            },
            default: String::new(),
        };
        let page = |id: &str, rows| crate::modules::Page {
            id: id.into(),
            title: id.into(),
            rows,
            detail: false,
            hint: None,
            aside: Vec::new(),
            aside_note: None,
        };
        let module = Module {
            id: "desempenho".into(),
            enabled: true,
            granted: true,
            pages: vec![
                page(
                    "main",
                    vec![ModuleRow {
                        label: "Tensões".into(),
                        subtitle: None,
                        section: None,
                        kind: RowKind::Page { page: 1 },
                        default: String::new(),
                    }],
                ),
                page("tensoes", vec![value("cpu"), value("gpu")]),
            ],
            settings: [("cpu".to_owned(), "1325".to_owned())].into(),
            ..Module::default()
        };
        let mut view = View {
            modules: vec![module],
            ..View::default()
        };
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.set_modules(Arc::new(view.clone()));
        state.open_module_page("desempenho", 0);
        // It ends in the same mark as the system's own links.
        let catalog = crate::i18n::I18n::default();
        assert_eq!(state.display_value(Id::ModuleRow(0), &catalog), "›");
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.page(), Page::Module(0, 1));
        assert_eq!(state.display_value(Id::ModuleRow(0), &catalog), "…");
        assert_eq!(
            state.handle(Button::R),
            Effect::None,
            "nothing to choose yet"
        );
        let choices = vec!["1350".to_owned(), "1325".into(), "1300".into()];
        let labels = choices.iter().map(|c| format!("{c} mV")).collect();
        view.rows.insert(
            ("desempenho".into(), "cpu".into()),
            RowState {
                choices: Some((choices, labels)),
                badge: "novo".into(),
                tone: Tone::Info,
                subtitle: Some("padrão 1350 mV".into()),
            },
        );
        view.hidden.insert(("desempenho".into(), "row:gpu".into()));
        state.set_modules(Arc::new(view));
        assert_eq!(state.visible_rows().len(), 1, "the module hid the GPU row");
        assert_eq!(state.display_value(Id::ModuleRow(0), &catalog), "1325 mV");
        assert_eq!(
            state.module_badge(Id::ModuleRow(0)),
            Some(("novo".into(), Tone::Info))
        );
        assert_eq!(
            state.module_subtitle(Id::ModuleRow(0)).as_deref(),
            Some("padrão 1350 mV")
        );
        assert_eq!(
            state.handle(Button::R),
            Effect::Module(Request::Set {
                module: "desempenho".into(),
                key: "cpu".into(),
                value: "1300".into()
            })
        );
        assert_eq!(
            state.module_value_hints(),
            Some((Some("Aplicar".into()), Some("Todos".into())))
        );
        for (button, action) in [(Button::A, "aplicar"), (Button::X, "todos")] {
            assert_eq!(
                state.handle(button),
                Effect::Module(Request::Invoke {
                    module: "desempenho".into(),
                    action: action.into(),
                    call: Some(crate::modules::Call {
                        setting: Some(("cpu".into(), "1300".into())),
                        ..Default::default()
                    }),
                })
            );
        }
        state.handle(Button::B);
        assert_eq!(
            state.page(),
            Page::Module(0, 0),
            "B returns to the first page"
        );
        assert_eq!(state.module_value_hints(), None);
    }

    /// Issue #51: B on a module page opened from its START tile left for
    /// System › Modules, a page the user never saw.
    #[test]
    fn b_on_a_page_opened_from_start_returns_to_start() {
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.set_modules(view());
        state.open_module_page("bateria", 0);
        assert_eq!(state.page(), Page::Module(0, 0));
        assert_eq!(state.parent_page(), Page::Modules, "the same trail");
        state.handle(Button::Down);
        assert_eq!(state.handle(Button::B), Effect::Close);
        assert_eq!(state.page(), Page::Root, "Settings opens on the categories");
        let system = super::super::CATEGORIES
            .iter()
            .position(|c| c.0 == Page::System);
        assert_eq!(Some(state.cursor), system, "on System, the module's home");
        // Opened from START again, over a page Settings was left on.
        state.open(Page::Wifi);
        state.open_module_page("bateria", 0);
        assert_eq!(state.handle(Button::B), Effect::Close);
        assert_eq!(state.page(), Page::Root);
        // Settings opened normally walks back page by page.
        state.open(Page::System);
        state.open(Page::Modules);
        state.cursor = 0;
        state.handle(Button::Y);
        state.handle(Button::A);
        assert_eq!(state.page(), Page::Module(0, 0), "Open from the details");
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::ModuleInfo);
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::Modules);
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::System);
    }

    /// Every way into a module's details leaves with B, on the row it came
    /// from: the list (Y, and A before a first run) and the store.
    #[test]
    fn b_leaves_the_details_from_every_entry() {
        let mut state = settings();
        for (cursor, button) in [(0, Button::Y), (1, Button::Y), (1, Button::A)] {
            state.cursor = cursor;
            state.handle(button);
            assert_eq!(state.page(), Page::ModuleInfo);
            state.handle(Button::Down);
            assert_eq!(state.handle(Button::B), Effect::None);
            assert_eq!(state.page(), Page::Modules);
            assert_eq!(state.cursor, cursor);
        }
        // Remove asked, then cancelled: B still leaves.
        state.cursor = 0;
        state.handle(Button::Y);
        state.handle(Button::X);
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::ModuleInfo, "only the question went");
        state.handle(Button::B);
        assert_eq!(state.page(), Page::Modules);
        // The store's Reviewed tab: the installed module's offer.
        state.cursor = 3;
        state.handle(Button::A);
        assert_eq!(state.page(), Page::ModuleStore);
        let card = |repo: &str| Card {
            owner: "archr-linux".into(),
            repo: repo.into(),
            ..Card::default()
        };
        state.module_store_reply(StoreReply::Listed {
            tab: Tab::Reviewed,
            cards: vec![card("a"), card("archr-module-bateria-detalhada")],
            problem: None,
        });
        state.handle(Button::Down);
        state.handle(Button::A);
        assert_eq!(state.page(), Page::ModuleOffer);
        state.module_store_reply(StoreReply::Offer(
            "archr-linux/archr-module-bateria-detalhada".into(),
            Ok(Box::new(Offer {
                card: card("archr-module-bateria-detalhada"),
                version: "1.0.0".into(),
                installed: Some("1.0.0".into()),
                ..Offer::default()
            })),
        ));
        assert_eq!(state.offer_action(), Some("modules.installed"));
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::ModuleStore);
        assert_eq!(state.cursor, 1);
        // The Installed tab (L from Reviewed): the same module's offer.
        assert_eq!(
            state.handle(Button::L),
            Effect::Module(Request::Store(StoreAction::List(Tab::Installed, false)))
        );
        assert_eq!(state.modules.tab, Tab::Installed);
        state.module_store_reply(StoreReply::Listed {
            tab: Tab::Installed,
            cards: vec![
                card("archr-module-ajuste-cpu"),
                card("archr-module-bateria-detalhada"),
            ],
            problem: None,
        });
        state.handle(Button::Down);
        let Effect::Module(Request::Store(StoreAction::Open(opened))) = state.handle(Button::A)
        else {
            panic!("no open");
        };
        assert_eq!(opened.repo, "archr-module-bateria-detalhada");
        assert_eq!(state.page(), Page::ModuleOffer);
        state.module_store_reply(StoreReply::Offer(
            "archr-linux/archr-module-bateria-detalhada".into(),
            Ok(Box::new(Offer {
                card: card("archr-module-bateria-detalhada"),
                version: "1.0.0".into(),
                installed: Some("1.0.0".into()),
                ..Offer::default()
            })),
        ));
        assert_eq!(state.offer_action(), Some("modules.installed"));
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::ModuleStore);
        assert_eq!(state.modules.tab, Tab::Installed, "the tab stays");
        assert_eq!(state.cursor, 1);
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::Modules);
        assert_eq!(state.cursor, 3);
    }

    #[test]
    fn removing_asks_and_can_take_the_data_too() {
        let mut state = settings();
        state.handle(Button::Y);
        assert_eq!(state.page(), Page::ModuleInfo);
        state.handle(Button::X);
        assert!(state.modules.confirm_remove);
        assert_eq!(
            state.handle(Button::X),
            Effect::Module(Request::Remove {
                module: "bateria".into(),
                data: true
            })
        );
        assert_eq!(state.page(), Page::Modules);
    }

    #[test]
    fn without_a_network_the_module_store_lands_on_what_is_here() {
        let mut state = settings();
        state.open(Page::Modules);
        state.cursor = state.modules.view.modules.len() + 1;
        assert_eq!(
            state.handle(Button::A),
            Effect::Module(Request::Store(StoreAction::List(Tab::Reviewed, false)))
        );
        let item = Card {
            repo: "Cpu.tar.gz".into(),
            id: "ajuste-cpu".into(),
            on_card: true,
            ..Card::default()
        };
        let here = StoreReply::Listed {
            tab: Tab::Installed,
            cards: vec![item.clone()],
            problem: None,
        };
        let offline = |tab| StoreReply::Listed {
            tab,
            cards: Vec::new(),
            problem: Some("store.offline"),
        };
        state.module_store_reply(here.clone());
        assert!(state.modules.loading, "GitHub has not answered yet");
        state.module_store_reply(offline(Tab::Reviewed));
        assert_eq!(state.modules.tab, Tab::Installed);
        assert_eq!(state.modules.cards(), [item.clone()]);
        state.module_store_reply(here);
        assert_eq!(state.modules.problem, Some("store.offline"));
        state.handle(Button::A);
        state.module_store_reply(StoreReply::Offer(
            item.source(),
            Ok(Box::new(Offer {
                card: item,
                version: "1.0.0".into(),
                ..Offer::default()
            })),
        ));
        assert_eq!(state.offer_action(), Some("modules.allow_install"));
        assert_eq!(state.module_steps()[0], "store.step_copy");
        state.handle(Button::B);
        state.handle(Button::L);
        state.module_store_reply(offline(Tab::All));
        assert_eq!(state.modules.tab, Tab::All, "the person chose it");
        // A tab nobody left is asked for again when the store opens.
        let open = |state: &mut Settings| {
            state.handle(Button::B);
            state.cursor = state.modules.view.modules.len() + 1;
            state.handle(Button::A)
        };
        let list = |tab| Effect::Module(Request::Store(StoreAction::List(tab, false)));
        assert_eq!(open(&mut state), list(Tab::All));
        state.module_store_reply(offline(Tab::All));
        assert_eq!(state.modules.tab, Tab::Installed);
        assert_eq!(open(&mut state), list(Tab::All));
    }
    #[test]
    fn the_store_offers_install_update_and_drops_late_answers() {
        let mut state = settings();
        state.open(Page::ModuleStore);
        state.module_store_reply(StoreReply::Listed {
            tab: Tab::Reviewed,
            cards: vec![Card {
                owner: "kaio".into(),
                repo: "archr-bateria".into(),
                reviewed: true,
                ..Card::default()
            }],
            problem: None,
        });
        let Effect::Module(Request::Store(StoreAction::Open(card))) = state.handle(Button::A)
        else {
            panic!("no open");
        };
        state.module_store_reply(StoreReply::Offer("x/y".into(), Err("store.failed")));
        assert!(state.modules.problem.is_none(), "another module's answer");
        let offer = Offer {
            card: *card,
            version: "1.1.0".into(),
            installed: Some("1.0.0".into()),
            added: vec![Permission {
                key: "modules.perm_net",
                detail: String::new(),
                sensitive: true,
            }],
            ..Offer::default()
        };
        state.module_store_reply(StoreReply::Offer(
            "kaio/archr-bateria".into(),
            Ok(Box::new(offer.clone())),
        ));
        assert_eq!(state.offer_action(), Some("modules.allow_update"));
        assert_eq!(
            state.handle(Button::A),
            Effect::Module(Request::Store(StoreAction::Install(Box::new(offer))))
        );
        assert_eq!(
            state.handle(Button::B),
            Effect::None,
            "busy while installing"
        );
        state.module_store_reply(StoreReply::Done(Ok("modules.installed_ok")));
        assert_eq!(state.offer_action(), Some("modules.installed"));
        assert_eq!(state.error.as_ref().unwrap().1, "modules.installed_ok");
    }

    #[test]
    fn a_system_app_that_is_on_can_be_uninstalled_from_the_store() {
        let mut state = settings();
        state.open(Page::ModuleStore);
        let card = Card {
            owner: "archr-linux".into(),
            repo: "archr-module-arquivos".into(),
            id: "arquivos".into(),
            ..Card::default()
        };
        state.module_store_reply(StoreReply::Listed {
            tab: Tab::Reviewed,
            cards: vec![card.clone()],
            problem: None,
        });
        state.handle(Button::A);
        let offer = Offer {
            card,
            version: "1.0.0".into(),
            installed: Some("1.0.0".into()),
            ..Offer::default()
        };
        state.module_store_reply(StoreReply::Offer(
            "archr-linux/archr-module-arquivos".into(),
            Ok(Box::new(offer.clone())),
        ));
        assert_eq!(state.offer_action(), Some("modules.installed"));
        assert_eq!(
            state.modules_hints().unwrap(),
            &[
                (HintButton::Key('X'), "store.uninstall"),
                (HintButton::Key('B'), "hint.back")
            ]
        );
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(
            state.handle(Button::X),
            Effect::Module(Request::Remove {
                module: "arquivos".into(),
                data: false
            })
        );
        // Off now: the same page offers it again.
        assert_eq!(state.page(), Page::ModuleOffer);
        assert_eq!(state.offer_action(), Some("modules.allow_install"));
        assert_eq!(state.handle(Button::X), Effect::None);
        assert_eq!(
            state.handle(Button::A),
            Effect::Module(Request::Store(StoreAction::Install(Box::new(Offer {
                installed: None,
                ..offer
            }))))
        );
    }

    #[test]
    fn other_installed_modules_keep_their_store_page() {
        let mut state = settings();
        state.open(Page::ModuleStore);
        state.modules.offer = Some(Offer {
            card: Card {
                id: "bateria".into(),
                ..Card::default()
            },
            version: "1.0.0".into(),
            installed: Some("1.0.0".into()),
            ..Offer::default()
        });
        state.open(Page::ModuleOffer);
        assert_eq!(state.handle(Button::X), Effect::None);
        assert_eq!(state.offer_action(), Some("modules.installed"));
    }
    /// `ui.update` also hides an action, page or progress row, and gives an
    /// action or a page row another subtitle.
    #[test]
    fn action_page_and_progress_rows_hide_and_change_their_subtitle() {
        use crate::modules::{Module, Page as ModulePage, Row as ModuleRow, RowState, View};
        let row = |label: &str, kind| ModuleRow {
            label: label.into(),
            subtitle: Some("declarada".into()),
            section: None,
            kind,
            default: String::new(),
        };
        let page = |id: &str, rows| ModulePage {
            id: id.into(),
            title: id.into(),
            rows,
            detail: false,
            hint: None,
            aside: Vec::new(),
            aside_note: None,
        };
        let module = Module {
            id: "desempenho".into(),
            enabled: true,
            granted: true,
            pages: vec![
                page(
                    "main",
                    vec![
                        row(
                            "Testar",
                            RowKind::Action {
                                action: "ram_teste".into(),
                                confirm: None,
                                icon: None,
                            },
                        ),
                        row("Teste", RowKind::Progress { id: "ram".into() }),
                        row("Tensões", RowKind::Page { page: 1 }),
                    ],
                ),
                page("tensoes", Vec::new()),
            ],
            ..Module::default()
        };
        let mut view = View {
            modules: vec![module],
            ..View::default()
        };
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.set_modules(Arc::new(view.clone()));
        state.open_module_page("desempenho", 0);
        assert_eq!(state.visible_rows().len(), 3);
        for key in ["ram_teste", "tensoes"] {
            view.rows.insert(
                ("desempenho".into(), key.into()),
                RowState {
                    subtitle: Some(format!("agora {key}")),
                    ..RowState::default()
                },
            );
        }
        state.set_modules(Arc::new(view.clone()));
        for (n, text) in [(0, "agora ram_teste"), (2, "agora tensoes")] {
            assert_eq!(
                state.module_subtitle(Id::ModuleRow(n)).as_deref(),
                Some(text)
            );
        }
        for target in ["row:ram_teste", "row:ram", "row:tensoes"] {
            view.hidden.insert(("desempenho".into(), target.into()));
        }
        state.set_modules(Arc::new(view));
        assert_eq!(state.visible_rows().len(), 0, "the module hid them all");
    }
}
