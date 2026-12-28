//! The question or wait a Settings page shows over itself, as text: both
//! launchers draw it, each its own way.
use super::{Page, Settings};
use crate::{i18n::I18n, HintButton};

/// A dialog's answers: a button and its catalog key each.
pub type Hints = &'static [(HintButton, &'static str)];

impl Settings {
    /// The dialog open now: the question, its explanation and its answers
    /// (None while the host works).
    pub fn dialog(&self, catalog: &I18n) -> Option<(String, Option<String>, Option<Hints>)> {
        use crate::HintButton::Key;
        let tr = |text: &str| super::information::value(catalog, text);
        if let Some((question, detail, hints)) = self.battery_question() {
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
            Some((tr(question), Some(tr(detail)), Some(hints)))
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
            .store
            .detail
            .as_ref()
            .filter(|_| self.store.working.is_some() || self.store.confirm_remove)
        {
            let name = detail.card.title(catalog.language()).to_owned();
            Some(match self.store.working {
                Some(key) => (
                    catalog.format(key, &[("name", &name)]),
                    Some(tr("store.wait")),
                    None,
                ),
                None => (
                    catalog.format("store.remove_question", &[("name", &name)]),
                    Some(tr("store.remove_detail")),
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
            Some((tr(key), Some(tr("settings.wait_storage")), None))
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
