//! The question or wait a Settings page shows over itself, as text: both
//! launchers draw it, each its own way.
use super::{Page, Settings};
use crate::{i18n::I18n, HintButton};

/// A dialog's answers: a button and its catalog key each.
pub type Hints = &'static [(HintButton, &'static str)];

/// The icon a themed question shows on its disc, and in which tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The warning triangle, in the warning colour (every question so far).
    Warning,
    /// Ejecting: the drive with its arrow out, in the accent.
    Eject,
    /// Working: the turning circle, in the accent.
    Working,
}

impl Settings {
    /// An eject is running on this page.
    fn ejecting(&self) -> bool {
        matches!(
            self.storage.working,
            Some("settings.ejecting" | "settings.ejecting_usb")
        )
    }
    /// The disc's icon for the dialog open now: an eject's question and
    /// wait have their own; everything else keeps the warning.
    pub fn dialog_mark(&self) -> Mark {
        use super::storage::Confirm;
        match &self.storage.confirm {
            Some(Confirm::Eject(_)) => Mark::Eject,
            None if self.ejecting() => Mark::Working,
            _ => Mark::Warning,
        }
    }
    /// The dialog open now: the question, its explanation and its answers
    /// (None while the host works).
    pub fn dialog(&self, catalog: &I18n) -> Option<(String, Option<String>, Option<Hints>)> {
        use crate::HintButton::Key;
        let tr = |text: &str| super::information::value(catalog, text);
        if let Some((question, detail)) = self.refresh_question(catalog) {
            Some((question, Some(detail), self.refresh_hints()))
        } else if let Some((question, detail, hints)) = self.battery_question() {
            Some((tr(question), detail.map(tr), hints))
        } else if let Some(key) = self.reboot_prompt {
            Some((
                tr(key),
                None,
                Some(&[(Key('A'), "menu.reboot"), (Key('B'), "settings.later")]),
            ))
        } else if let Some(name) = &self.confirm_forget {
            let bluetooth = self.page() == Page::Bluetooth;
            let name = self
                .bt
                .iter()
                .find(|d| bluetooth && d.addr == *name)
                .map_or(name, |d| &d.name);
            let key = if bluetooth {
                "settings.bt_forget_question"
            } else {
                "settings.forget_question"
            };
            Some((
                catalog.format(key, &[("name", name)]),
                None,
                Some(&[(Key('A'), "settings.forget"), (Key('B'), "hint.cancel")]),
            ))
        } else if let Some(confirm) = &self.storage.confirm {
            let (question, detail, hints) = confirm.dialog();
            let detail = self.eject_explain().unwrap_or_else(|| detail.into());
            Some((tr(question), Some(tr(&detail)), Some(hints)))
        } else if let Some(card) = self
            .updates
            .card
            .as_ref()
            .filter(|_| self.updates.confirm_card)
        {
            Some((
                catalog.format("updates.card_question", &[("id", &card.id)]),
                Some(tr("updates.card_what")),
                Some(&[(Key('A'), "hint.confirm"), (Key('B'), "hint.cancel")]),
            ))
        } else if self.diag.confirm_send {
            Some((
                tr("diag.send_question"),
                Some(tr("diag.send_what")),
                Some(crate::settings::diag::SEND_HINTS),
            ))
        } else if let Some((question, detail)) = self.launcher_question() {
            Some((
                crate::settings::information::value(catalog, &question),
                Some(tr(detail)),
                Some(crate::settings::launcher::CONFIRM_HINTS),
            ))
        } else if let Some((question, detail, hints)) = self.remote_question() {
            Some((tr(question), Some(tr(detail)), Some(hints)))
        } else if let Some((question, detail)) = self.compat_question() {
            Some((
                crate::settings::information::value(catalog, &question),
                Some(tr(detail)),
                Some(crate::settings::compat::CONFIRM_HINTS),
            ))
        } else if let Some((title, detail)) = self.hotkey_prompt() {
            Some((
                tr(&title),
                Some(tr(&detail)),
                Some(&[(Key('B'), "hint.cancel")]),
            ))
        } else if let Some(detail) = self
            .shop()
            .detail
            .as_ref()
            .filter(|_| self.shop().working.is_some() || self.shop().confirm_remove)
        {
            let shelf = self.shop().shelf;
            let name = detail.card.title(catalog.language()).to_owned();
            Some(match self.shop().working {
                Some(key) => (
                    catalog.format(key, &[("name", &name)]),
                    Some(tr("store.wait")),
                    None,
                ),
                None => (
                    catalog.format(shelf.key("store.remove_question"), &[("name", &name)]),
                    Some(tr(shelf.key("store.remove_detail"))),
                    Some(&[(Key('A'), "store.remove"), (Key('B'), "hint.cancel")]),
                ),
            })
        } else if let Some((_, question)) = &self.modules.confirm {
            Some((
                question.clone(),
                None,
                Some(&[(Key('A'), "hint.confirm"), (Key('B'), "hint.cancel")]),
            ))
        } else if let Some(module) = self
            .modules
            .module()
            .filter(|_| self.modules.confirm_remove)
        {
            Some((
                catalog.format("modules.remove_question", &[("name", &module.name)]),
                Some(tr("modules.remove_detail")),
                Some(&[
                    (Key('A'), "modules.remove"),
                    (Key('X'), "modules.remove_all"),
                    (Key('B'), "hint.cancel"),
                ]),
            ))
        } else if let Some(offer) = self.modules.offer.as_ref().filter(|_| self.modules.working) {
            Some((
                catalog.format("store.installing", &[("name", offer.card.title())]),
                Some(tr("store.wait")),
                None,
            ))
        } else if let Some(name) = self
            .bios_system()
            .filter(|_| self.bios.installing)
            .map(|s| s.name.clone())
        {
            Some((
                catalog.format("bios.installing", &[("name", &name)]),
                Some(tr("bios.wait")),
                None,
            ))
        } else if let Some(key) = self.storage.working {
            // An eject asks for the card or pendrive to stay in a moment.
            let wait = if self.ejecting() {
                "settings.ejecting_detail"
            } else {
                "settings.wait_storage"
            };
            Some((tr(key), Some(tr(wait)), None))
        } else if self.converting {
            Some((tr("convert.working"), Some(tr("convert.wait")), None))
        } else if let Some(adapter) = self.usb_adapter().filter(|_| self.usb_details) {
            let chips = self
                .adapters
                .as_ref()
                .map_or(&[][..], |u| &u.table.chips[..]);
            Some((
                adapter.name.clone(),
                Some(adapter.advice(chips, catalog)),
                Some(&[(Key('B'), "hint.back")]),
            ))
        } else {
            // The rejoin after the switch went on can be cancelled.
            const CANCEL: &[(crate::HintButton, &str)] =
                &[(crate::HintButton::Key('B'), "hint.cancel")];
            self.connecting.as_ref().map(|ssid| {
                (
                    catalog.format("settings.connecting", &[("name", ssid)]),
                    Some(tr("settings.wait")),
                    self.rejoining.then_some(CANCEL),
                )
            })
        }
    }
}
