//! Storage page: both cards, mount options, backup, root password and reset.
//! Every action that changes data asks first; the host runs it off SDL's thread.
use super::{described, Effect, Id, Kind, Row, Settings};
use crate::{state::Button, HintButton};

pub const STORAGE: &[Row] = &[
    // Shown only while unified storage joins the two cards.
    described(Id::UnifiedCard, "settings.merged", "")
        .kind(Kind::Action)
        .under("settings.games_card"),
    described(Id::StorageCard, "settings.card_internal", "")
        .kind(Kind::Action)
        .under("settings.games_card"),
    // Shown only while a second card is mounted.
    described(Id::SecondCard, "settings.card_microsd", "").kind(Kind::Action),
    // Shown only while pendrives are mounted (udevil, /var/media), one row
    // each: two fit a hub on the console's one USB port.
    described(Id::UsbDrive(0), "arquivos.storage_usb", "").kind(Kind::Action),
    described(Id::UsbDrive(1), "arquivos.storage_usb", "").kind(Kind::Action),
    // Shown only where the card can have, or has, the ROMs partition.
    described(Id::RomsLink, "roms.title", "").kind(Kind::Action),
    described(
        Id::Automount,
        "settings.automount",
        "settings.automount_detail",
    )
    .kind(Kind::Toggle)
    .under("settings.options"),
    described(
        Id::MergedStorage,
        "settings.merged",
        "settings.merged_detail",
    )
    .kind(Kind::Toggle),
    described(Id::SaveSyncLink, "savesync.title", "savesync.link_detail")
        .kind(Kind::Action)
        .under("settings.section_saves_backup"),
    described(Id::Backup, "settings.backup", "settings.backup_detail").kind(Kind::Action),
    described(
        Id::RestoreBackup,
        "settings.restore_backup",
        "settings.restore_none",
    )
    .kind(Kind::Action),
];

/// Where automount mounts the second card.
pub const EXTERNAL: &str = "/storage/games-external";

/// A card as the host found it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    /// Catalog reference for the row title ("microSD (ROMS)").
    pub name: String,
    /// Catalog reference: filesystem and usage.
    pub detail: String,
    pub percent: u8,
}
/// Something that can be ejected: the second card (automount,
/// /storage/games-external) or a pendrive (udevil, /var/media/<label>).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Removable {
    pub usb: bool,
    /// Where it is mounted: what archr-eject is given.
    pub mount: String,
    /// The partition's label, or empty.
    pub label: String,
    pub fs: String,
    /// The printed size in GB (16, 128); 0 when unknown.
    pub gb: u64,
}
impl Removable {
    /// Catalog reference of its name: "Pendrive (KINGSTON)", "Segundo
    /// cartão (ROMS)".
    pub fn name(&self) -> String {
        match (self.usb, self.label.is_empty()) {
            (true, false) => format!("settings.card_usb|label={}", self.label),
            (true, true) => "arquivos.storage_usb".into(),
            (false, false) => format!("settings.card_external|label={}", self.label),
            (false, true) => "settings.card_microsd".into(),
        }
    }
    /// The printed size as a catalog number ("@16 GB"), or empty.
    pub fn size(&self) -> String {
        if self.gb == 0 {
            String::new()
        } else {
            format!("@{} GB", self.gb)
        }
    }
    /// Its label and size: "KINGSTON · 16 GB" (the START menu's caption).
    pub fn summary(&self) -> String {
        join(&[self.label.clone(), self.size()])
    }
    /// Its filesystem and size: "vfat · 16 GB" (the "Eject which?" list).
    pub fn kind_size(&self) -> String {
        join(&[self.fs.clone(), self.size()])
    }
    /// Catalog reference of the START menu shortcut's name.
    pub fn eject_name(&self) -> &'static str {
        if self.usb {
            "start.eject_usb"
        } else {
            "start.eject_card"
        }
    }
    /// The notice once it is out: title and detail (the label).
    pub fn ejected(&self) -> (&'static str, String) {
        let title = if self.usb {
            "toast.eject_usb"
        } else {
            "toast.eject_card"
        };
        (title, self.label.clone())
    }
    /// The page's banner once it is out (catalog reference).
    fn done(&self) -> String {
        match (self.usb, self.label.is_empty()) {
            (true, false) => format!("settings.eject_usb_done|label={}", self.label),
            (true, true) => "settings.eject_usb_done_plain".into(),
            (false, _) => "settings.eject_done".into(),
        }
    }
}
/// Parts joined with " · ", the empty ones left out.
fn join(parts: &[String]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ")
}
/// What keeps a card or pendrive from being ejected, as archr-eject names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// The Archer Player plays (or shows) a file from it.
    Player,
    /// A game runs from it.
    Game,
    /// A computer has it open over the network (Samba, the web share, MTP).
    Share,
    /// Something else.
    Other,
}
impl Holder {
    /// archr-eject's first line on a busy exit; anything else is Other.
    pub fn parse(stdout: &str) -> Self {
        match stdout.lines().next().map(str::trim) {
            Some("player") => Self::Player,
            Some("game") => Self::Game,
            Some("share") => Self::Share,
            _ => Self::Other,
        }
    }
    /// What to do about it, in words.
    pub fn advice(self) -> &'static str {
        match self {
            Self::Player => "settings.eject_busy_player",
            Self::Game => "settings.eject_busy_game",
            Self::Share => "settings.eject_busy_share",
            Self::Other => "settings.eject_busy",
        }
    }
}
/// The title of the "in use" question or notice.
pub fn busy_title(usb: bool) -> &'static str {
    if usb {
        "settings.eject_busy_title"
    } else {
        "settings.eject_busy_card_title"
    }
}
/// How an eject ended, for the host's notice: asked from the START menu
/// (`start`), or from this page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ejected {
    pub drive: Removable,
    pub result: Result<(), Holder>,
    pub start: bool,
}
/// A pendrive's row: what it is and its usage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drive {
    pub drive: Removable,
    pub card: Card,
}
#[derive(Clone, Debug, Default)]
pub struct Storage {
    /// The system card (/storage).
    pub card: Option<Card>,
    /// The second card (/storage/games-external).
    pub second: Option<Card>,
    /// The second card as something to eject.
    pub second_drive: Option<Removable>,
    /// The pendrives udevil mounted, in mount order.
    pub usb: Vec<Drive>,
    /// The last eject's end, until the host tells it.
    pub ejected: Option<Ejected>,
    /// Both cards as one /storage/roms: their sizes and usage summed.
    pub unified: Option<Card>,
    /// Subtitle reference naming the newest backup's time, if one exists.
    pub backup: Option<String>,
    /// root.password as setrootpass saved it; shown so it can be used.
    pub password: String,
    /// The ROMs partition: moved to it, being moved, or not yet.
    pub roms: super::roms::Status,
    pub confirm: Option<Confirm>,
    /// Locale key of the running action; input waits for the host's reply.
    pub working: Option<&'static str>,
}
/// Work the host runs for this page. `Debug` never shows the password.
#[derive(Clone, PartialEq, Eq)]
pub enum Action {
    /// archr-eject: sync and unmount; `start` when asked from the START menu.
    Eject {
        drive: Removable,
        start: bool,
    },
    Backup {
        wifi: bool,
    },
    Restore {
        wifi: bool,
    },
    RootPassword(String),
    FactoryReset,
    /// archr-roms-migrate: arm the move for the next boot, disarm it, or
    /// copy again after it stalled.
    /// `files`: the previewed count, for the notice after the move.
    RomsStart {
        files: u64,
    },
    RomsCancel,
    RomsRetry,
}
impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Eject { drive, start } => {
                write!(f, "Eject {{ mount: {:?}, start: {start} }}", drive.mount)
            }
            Self::Backup { wifi } => write!(f, "Backup {{ wifi: {wifi} }}"),
            Self::Restore { wifi } => write!(f, "Restore {{ wifi: {wifi} }}"),
            Self::RootPassword(_) => write!(f, "RootPassword(<hidden>)"),
            Self::FactoryReset => write!(f, "FactoryReset"),
            Self::RomsStart { files } => write!(f, "RomsStart {{ files: {files} }}"),
            Self::RomsCancel => write!(f, "RomsCancel"),
            Self::RomsRetry => write!(f, "RomsRetry"),
        }
    }
}
impl Action {
    /// Locale key shown while the host works.
    pub fn progress(&self) -> &'static str {
        match self {
            Self::Eject { drive, .. } if drive.usb => "settings.ejecting_usb",
            Self::Eject { .. } => "settings.ejecting",
            Self::Backup { .. } => "settings.backing_up",
            Self::Restore { .. } => "settings.restoring",
            Self::RootPassword(_) => "settings.saving_password",
            Self::FactoryReset => "settings.resetting",
            Self::RomsStart { .. } | Self::RomsRetry => "roms.arming",
            Self::RomsCancel => "roms.cancelling",
        }
    }
}
/// A question on screen. The typed password lives here until confirmed.
#[derive(Clone, PartialEq, Eq)]
pub enum Confirm {
    Eject(Removable),
    /// It could not be ejected: who uses it (OK closes).
    Busy {
        usb: bool,
        holder: Holder,
    },
    /// Turning unified storage off.
    Separate,
    Backup,
    BackupWifi,
    Restore,
    RootPassword(String),
    Reset,
    ResetFinal,
    /// Moving the ROMs to the exFAT partition: restarts the device.
    RomsMove {
        files: u64,
    },
    /// Turning the experimental real sleep on (Battery and power).
    KernelSleep,
}
impl std::fmt::Debug for Confirm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RootPassword(_) => write!(f, "RootPassword(<hidden>)"),
            Self::Eject(drive) => write!(f, "Eject({:?})", drive.mount),
            Self::Busy { usb, holder } => write!(f, "Busy {{ usb: {usb}, holder: {holder:?} }}"),
            Self::Separate => write!(f, "Separate"),
            Self::Backup => write!(f, "Backup"),
            Self::BackupWifi => write!(f, "BackupWifi"),
            Self::Restore => write!(f, "Restore"),
            Self::Reset => write!(f, "Reset"),
            Self::ResetFinal => write!(f, "ResetFinal"),
            Self::RomsMove { files } => write!(f, "RomsMove {{ files: {files} }}"),
            Self::KernelSleep => write!(f, "KernelSleep"),
        }
    }
}
type Hints = &'static [(HintButton, &'static str)];
impl Confirm {
    /// Question, explanation and the buttons that answer it.
    pub fn dialog(&self) -> (&'static str, &'static str, Hints) {
        use HintButton::Key;
        const CANCEL: (HintButton, &str) = (Key('B'), "hint.cancel");
        match self {
            Self::Eject(drive) if drive.usb => (
                "settings.eject_usb_question",
                "settings.eject_usb_explain",
                &[(Key('A'), "settings.eject"), CANCEL],
            ),
            Self::Eject(_) => (
                "settings.eject_question",
                "settings.eject_explain",
                &[(Key('A'), "settings.eject"), CANCEL],
            ),
            Self::Busy { usb, holder } => (
                busy_title(*usb),
                holder.advice(),
                &[(Key('A'), "settings.ok")],
            ),
            Self::Separate => (
                "settings.separate_question",
                "settings.separate_explain",
                &[(Key('A'), "settings.separate"), CANCEL],
            ),
            Self::Backup => (
                "settings.backup_question",
                "settings.backup_explain",
                &[
                    (Key('A'), "settings.backup"),
                    (Key('X'), "settings.include_wifi"),
                    CANCEL,
                ],
            ),
            Self::BackupWifi => (
                "settings.wifi_backup_question",
                "settings.wifi_backup_explain",
                &[(Key('A'), "settings.include_wifi"), CANCEL],
            ),
            Self::Restore => (
                "settings.restore_question",
                "settings.restore_explain",
                &[
                    (Key('A'), "settings.restore_short"),
                    (Key('X'), "settings.restore_wifi"),
                    CANCEL,
                ],
            ),
            Self::RootPassword(_) => (
                "settings.password_question",
                "settings.password_explain",
                &[(Key('A'), "settings.change"), CANCEL],
            ),
            Self::Reset => (
                "settings.reset_question",
                "settings.reset_explain",
                &[(Key('A'), "settings.continue"), CANCEL],
            ),
            // A different button: a doubled A press never erases anything.
            Self::ResetFinal => (
                "settings.reset_final_question",
                "settings.reset_final_explain",
                &[(Key('X'), "settings.erase"), CANCEL],
            ),
            Self::RomsMove { .. } => (
                "roms.move_question",
                "roms.move_explain",
                &[(Key('A'), "roms.move_short"), CANCEL],
            ),
            Self::KernelSleep => (
                "power.kernel_question",
                "power.kernel_explain",
                &[(Key('A'), "power.kernel_enable"), CANCEL],
            ),
        }
    }
    /// The answer to a button; None leaves the question up.
    fn answer(self, button: Button) -> Option<Answer> {
        Some(match (self, button) {
            (_, Button::B) => Answer::Cancel,
            (Self::Eject(drive), Button::A) => Answer::Run(Action::Eject {
                drive,
                start: false,
            }),
            (Self::Busy { .. }, Button::A) => Answer::Cancel,
            (Self::Separate, Button::A) => Answer::Set(Id::MergedStorage, "0"),
            (Self::Backup, Button::A) => Answer::Run(Action::Backup { wifi: false }),
            (Self::Backup, Button::X) => Answer::Ask(Self::BackupWifi),
            (Self::BackupWifi, Button::A) => Answer::Run(Action::Backup { wifi: true }),
            (Self::Restore, Button::A) => Answer::Run(Action::Restore { wifi: false }),
            (Self::Restore, Button::X) => Answer::Run(Action::Restore { wifi: true }),
            (Self::RootPassword(password), Button::A) => {
                Answer::Run(Action::RootPassword(password))
            }
            (Self::Reset, Button::A) => Answer::Ask(Self::ResetFinal),
            (Self::ResetFinal, Button::X) => Answer::Run(Action::FactoryReset),
            (Self::RomsMove { files }, Button::A) => Answer::Run(Action::RomsStart { files }),
            (Self::KernelSleep, Button::A) => Answer::Set(Id::SuspendKernel, "1"),
            _ => return None,
        })
    }
}
enum Answer {
    Cancel,
    Ask(Confirm),
    Run(Action),
    Set(Id, &'static str),
}
/// Characters that survive setrootpass, get_setting's unquoted echo, Samba's
/// `echo -e` and simple-http-server's `-a root:<password>` argument.
pub fn root_password_valid(password: &str) -> bool {
    (4..=64).contains(&password.len())
        && password != "default"
        && password
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.@#%+=,:!^~/".contains(&b))
}

impl Settings {
    pub(super) fn storage_input(&mut self, button: Button) -> Option<Effect> {
        if self.storage.working.is_some() {
            return Some(Effect::None);
        }
        let confirm = self.storage.confirm.take()?;
        Some(match confirm.clone().answer(button) {
            None => {
                self.storage.confirm = Some(confirm);
                Effect::None
            }
            Some(Answer::Cancel) => Effect::None,
            Some(Answer::Ask(next)) => {
                self.storage.confirm = Some(next);
                Effect::None
            }
            Some(Answer::Run(action)) => {
                self.storage.working = Some(action.progress());
                Effect::Storage(action)
            }
            Some(Answer::Set(id, value)) => {
                self.pending = Some(id);
                Effect::Set(id, value.into())
            }
        })
    }
    /// Turning unified storage off asks first; turning it on does not.
    /// The experimental real sleep asks before it goes on, never off.
    pub(super) fn storage_switch(&mut self, id: Id) -> Option<Effect> {
        let confirm = match id {
            Id::MergedStorage if self.value(id) == "1" => Confirm::Separate,
            Id::SuspendKernel if self.value(id) != "1" => Confirm::KernelSleep,
            _ => return None,
        };
        self.storage.confirm = Some(confirm);
        Some(Effect::None)
    }
    /// A on a storage row: every action asks before it runs.
    pub(super) fn storage_activate(&mut self, id: Id) -> Option<Effect> {
        if id.roms() {
            return self.roms_activate(id);
        }
        self.storage.confirm = Some(match id {
            Id::SecondCard if self.storage.second.is_some() => Confirm::Eject(
                self.storage
                    .second_drive
                    .clone()
                    .unwrap_or_else(|| Removable {
                        mount: EXTERNAL.into(),
                        ..Removable::default()
                    }),
            ),
            Id::UsbDrive(n) => Confirm::Eject(self.storage.usb.get(usize::from(n))?.drive.clone()),
            Id::Backup => Confirm::Backup,
            Id::RestoreBackup => Confirm::Restore,
            Id::FactoryReset => Confirm::Reset,
            _ => return None,
        });
        Some(Effect::None)
    }
    /// The typed password is only held for the confirmation question.
    pub(super) fn root_password_typed(&mut self, password: String) {
        self.storage.confirm = Some(Confirm::RootPassword(password));
    }
    /// The eject questions' buttons as the Clássico draws them (m24b,
    /// m24e): the one A takes lit.
    pub fn eject_buttons(&self) -> Option<(&'static [&'static str], Option<usize>)> {
        match self.storage.confirm.as_ref()? {
            Confirm::Eject(_) => Some((&["hint.cancel", "settings.eject"][..], Some(1))),
            Confirm::Busy { .. } => Some((&["settings.ok"][..], Some(0))),
            _ => None,
        }
    }
    /// What A does on a removable's row, for the Clássico's side panel.
    pub fn eject_help(&self, id: Id) -> Option<&'static str> {
        match id {
            Id::SecondCard if self.storage.second.is_some() => Some("mini.eject_card_help"),
            Id::UsbDrive(_) => self.usb_drive(id).map(|_| "mini.eject_usb_help"),
            _ => None,
        }
    }
    /// The pendrive behind a row.
    pub fn usb_drive(&self, id: Id) -> Option<&Drive> {
        match id {
            Id::UsbDrive(n) => self.storage.usb.get(usize::from(n)),
            _ => None,
        }
    }
    /// The eject question's explanation, with the pendrive's label and
    /// size (a catalog reference).
    pub(super) fn eject_explain(&self) -> Option<String> {
        match &self.storage.confirm {
            Some(Confirm::Eject(drive)) if drive.usb => {
                Some(if drive.label.is_empty() || drive.gb == 0 {
                    "settings.eject_usb_explain_plain".into()
                } else {
                    format!(
                        "settings.eject_usb_explain|label={}|size={}",
                        drive.label,
                        drive.size()
                    )
                })
            }
            _ => None,
        }
    }
    /// An eject's end. From this page: the banner says it can come out,
    /// or a question says who uses it; nothing is shown here for one asked
    /// from the START menu. The host takes `ejected` for its notice.
    pub fn eject_done(&mut self, drive: Removable, result: Result<(), Holder>, start: bool) {
        if !start {
            self.storage.working = None;
            match result {
                Ok(()) => {
                    // Its row went with it: the one above takes the focus.
                    if self.page() == super::Page::Storage {
                        self.cursor = self.cursor.saturating_sub(1);
                    }
                    self.note(drive.done())
                }
                Err(holder) => {
                    self.storage.confirm = Some(Confirm::Busy {
                        usb: drive.usb,
                        holder,
                    })
                }
            }
        }
        self.storage.ejected = Some(Ejected {
            drive,
            result,
            start,
        });
    }
    /// Settles a storage action. Ok carries a message key or a reboot question.
    pub fn storage_done(&mut self, result: Result<&'static str, String>) {
        self.storage.working = None;
        // ROMs on the PC looks again at what the action changed.
        self.roms.scan = None;
        match result {
            Ok(key) if key.ends_with("_reboot_question") => self.reboot_prompt = Some(key),
            Ok(key) => self.fail(None, key.into()),
            Err(error) => self.fail(None, error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Page;
    fn storage() -> Settings {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Storage);
        state.storage.card = Some(Card::default());
        state.storage.second = Some(Card::default());
        state.storage.backup = Some("settings.backup_today|time=14:42".into());
        state
    }
    fn at(state: &mut Settings, id: Id) {
        state.cursor = state
            .visible_rows()
            .iter()
            .position(|r| r.id == id)
            .unwrap();
    }
    #[test]
    fn wifi_goes_into_a_backup_only_after_the_unencrypted_warning() {
        let mut state = storage();
        at(&mut state, Id::Backup);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.storage.confirm, Some(Confirm::Backup));
        assert_eq!(state.handle(Button::X), Effect::None);
        assert_eq!(state.storage.confirm, Some(Confirm::BackupWifi));
        assert_eq!(
            state.storage.confirm.as_ref().unwrap().dialog().1,
            "settings.wifi_backup_explain"
        );
        assert_eq!(
            state.handle(Button::A),
            Effect::Storage(Action::Backup { wifi: true })
        );
        assert_eq!(state.storage.working, Some("settings.backing_up"));
        // Input waits for the reply.
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::Storage);
        state.storage_done(Ok("settings.backup_done"));
        assert!(state.storage.working.is_none());
        at(&mut state, Id::Backup);
        state.handle(Button::A);
        assert_eq!(
            state.handle(Button::A),
            Effect::Storage(Action::Backup { wifi: false })
        );
    }
    #[test]
    fn factory_reset_needs_two_different_confirmations() {
        // On System › Maintenance since 0.8.0; the dialogs are the same.
        let mut state = storage();
        assert!(!state
            .visible_rows()
            .iter()
            .any(|r| r.id == Id::FactoryReset));
        state.open(Page::System);
        at(&mut state, Id::FactoryReset);
        state.handle(Button::A);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.storage.confirm, Some(Confirm::ResetFinal));
        // A doubled A press does not erase; B cancels.
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.handle(Button::B), Effect::None);
        assert!(state.storage.confirm.is_none());
        state.handle(Button::A);
        state.handle(Button::A);
        assert_eq!(
            state.handle(Button::X),
            Effect::Storage(Action::FactoryReset)
        );
    }
    #[test]
    fn root_password_charset_is_checked() {
        for bad in [
            "abc",
            "has space",
            "back\\slash",
            "star*",
            "default",
            "pé12",
        ] {
            assert!(!root_password_valid(bad), "{bad}");
        }
        assert!(root_password_valid("Archr-2026#ok"));
    }
    #[test]
    fn eject_only_for_the_second_card_and_restore_only_with_a_backup() {
        let mut state = storage();
        at(&mut state, Id::SecondCard);
        state.handle(Button::A);
        let card = Removable {
            mount: EXTERNAL.into(),
            ..Removable::default()
        };
        assert_eq!(state.storage.confirm, Some(Confirm::Eject(card.clone())));
        assert_eq!(
            state.handle(Button::A),
            Effect::Storage(Action::Eject {
                drive: card.clone(),
                start: false
            })
        );
        assert_eq!(state.storage.working, Some("settings.ejecting"));
        state.eject_done(card.clone(), Err(Holder::Game), false);
        assert_eq!(
            state.storage.confirm,
            Some(Confirm::Busy {
                usb: false,
                holder: Holder::Game
            })
        );
        assert_eq!(
            state.storage.confirm.as_ref().unwrap().dialog().0,
            "settings.eject_busy_card_title"
        );
        // OK closes it; nothing else ran.
        assert_eq!(state.handle(Button::A), Effect::None);
        assert!(state.storage.confirm.is_none() && state.storage.working.is_none());
        // Ejected: its row goes away.
        state.storage.second = None;
        assert!(!state.visible_rows().iter().any(|r| r.id == Id::SecondCard));
        state.storage.backup = None;
        for id in [Id::StorageCard, Id::RestoreBackup] {
            at(&mut state, id);
            assert_eq!(state.handle(Button::A), Effect::None);
            assert!(state.storage.confirm.is_none());
            assert_eq!(state.hints().len(), 1);
        }
    }
    fn kingston() -> Removable {
        Removable {
            usb: true,
            mount: "/var/media/KINGSTON".into(),
            label: "KINGSTON".into(),
            fs: "vfat".into(),
            gb: 16,
        }
    }
    #[test]
    fn a_pendrive_has_its_row_its_question_and_its_notice() {
        let mut state = storage();
        let drive = kingston();
        assert!(!state.visible_rows().iter().any(|r| r.id == Id::UsbDrive(0)));
        state.storage.usb = vec![Drive {
            drive: drive.clone(),
            card: Card {
                name: drive.name(),
                detail: "settings.card_detail|fs=vfat|used=@3.2 GB|total=@14.9 GB".into(),
                percent: 21,
            },
        }];
        let rows = state.visible_rows();
        let at_second = rows.iter().position(|r| r.id == Id::SecondCard).unwrap();
        assert_eq!(
            rows[at_second + 1].id,
            Id::UsbDrive(0),
            "after the second card"
        );
        assert!(!rows.iter().any(|r| r.id == Id::UsbDrive(1)));
        let row = rows[at_second + 1];
        assert_eq!(state.label(&row), "settings.card_usb|label=KINGSTON");
        let catalog = crate::i18n::I18n::default();
        assert_eq!(
            state.display_value(row.id, &catalog),
            catalog.text("settings.eject_link")
        );
        at(&mut state, Id::UsbDrive(0));
        state.handle(Button::A);
        assert_eq!(state.storage.confirm, Some(Confirm::Eject(drive.clone())));
        assert_eq!(state.dialog_mark(), super::super::dialog::Mark::Eject);
        assert_eq!(
            state.eject_explain().as_deref(),
            Some("settings.eject_usb_explain|label=KINGSTON|size=@16 GB")
        );
        assert_eq!(state.eject_buttons().unwrap().1, Some(1), "Ejetar lit");
        let (question, detail, _) = state.dialog(&catalog).unwrap();
        assert_eq!(question, catalog.text("settings.eject_usb_question"));
        assert!(detail.unwrap().starts_with("KINGSTON · 16 GB. "));
        assert_eq!(
            state.handle(Button::A),
            Effect::Storage(Action::Eject {
                drive: drive.clone(),
                start: false
            })
        );
        assert_eq!(state.storage.working, Some("settings.ejecting_usb"));
        assert_eq!(state.dialog_mark(), super::super::dialog::Mark::Working);
        let (_, wait, hints) = state.dialog(&catalog).unwrap();
        assert_eq!(wait.unwrap(), catalog.text("settings.ejecting_detail"));
        assert!(hints.is_none() && state.hints().is_empty());
        // Out: the banner names it, the host hears of it.
        state.eject_done(drive.clone(), Ok(()), false);
        assert_eq!(
            state.error,
            Some((None, "settings.eject_usb_done|label=KINGSTON".into()))
        );
        assert!(state.brief, "a confirmation, not a failure");
        assert_eq!(
            state.storage.ejected,
            Some(Ejected {
                drive: drive.clone(),
                result: Ok(()),
                start: false
            })
        );
        // Asked from the START menu: nothing on this page.
        state.error = None;
        state.eject_done(drive.clone(), Err(Holder::Player), true);
        assert!(state.error.is_none() && state.storage.confirm.is_none());
        assert_eq!(state.storage.ejected.unwrap().result, Err(Holder::Player));
    }
    #[test]
    fn holders_and_names_in_words() {
        assert_eq!(Holder::parse("player\nshare\n"), Holder::Player);
        assert_eq!(Holder::parse("share\n"), Holder::Share);
        assert_eq!(Holder::parse("game"), Holder::Game);
        assert_eq!(Holder::parse(""), Holder::Other);
        let drive = kingston();
        assert_eq!(drive.ejected(), ("toast.eject_usb", "KINGSTON".into()));
        assert_eq!(busy_title(true), "settings.eject_busy_title");
        let plain = Removable {
            label: String::new(),
            ..drive
        };
        assert_eq!(plain.done(), "settings.eject_usb_done_plain");
    }
    #[test]
    fn unified_storage_asks_before_separating_and_applies_at_once() {
        let mut state = storage();
        at(&mut state, Id::MergedStorage);
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::MergedStorage, "1".into())
        );
        state.complete(Id::MergedStorage, Ok("1".into()));
        assert_eq!(state.reboot_prompt, None, "applied without a reboot");
        // Off: a question first, for every button that flips it.
        for button in [Button::A, Button::L, Button::R] {
            assert_eq!(state.handle(button), Effect::None);
            assert_eq!(state.storage.confirm, Some(Confirm::Separate));
            assert_eq!(state.handle(Button::B), Effect::None);
            assert_eq!(state.value(Id::MergedStorage), "1");
        }
        state.handle(Button::A);
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::MergedStorage, "0".into())
        );
        assert_eq!(state.pending, Some(Id::MergedStorage));
        // The union's row is there only while the cards are joined.
        assert!(!state.visible_rows().iter().any(|r| r.id == Id::UnifiedCard));
        state.storage.unified = Some(Card::default());
        assert_eq!(state.visible_rows()[0].id, Id::UnifiedCard);
        assert!(state.fixed(Id::UnifiedCard));
    }
    #[test]
    fn restore_and_mount_options_ask_to_reboot() {
        let mut state = storage();
        state.storage_done(Ok("settings.restore_reboot_question"));
        assert_eq!(
            state.reboot_prompt,
            Some("settings.restore_reboot_question")
        );
        state.handle(Button::B);
        at(&mut state, Id::Automount);
        assert_eq!(
            state.handle(Button::R),
            Effect::Set(Id::Automount, "0".into())
        );
        state.complete(Id::Automount, Ok("0".into()));
        assert_eq!(
            state.reboot_prompt,
            Some("settings.storage_reboot_question")
        );
    }
}
