//! The app-preferences record and the enums and font settings it holds
//! (`specifications/core/GSS-global-settings-storage.md` GSS-FR-04,
//! GSS-FR-19, GSS-FR-21, GSS-FR-24, GSS-FR-25, GSS-FR-29, GSS-FR-32,
//! GSS-FR-33, GSS-FR-34).
//!
//! One part of `global_settings.rs`, which re-exports every item here, so a
//! caller names them through that module as before.

use serde::{Deserialize, Deserializer, Serialize};

/// App theme preference (GSS-FR-04). `system` is the default when unset; the
/// app-wide application of the value and the behaviour of `system` are owned
/// at the overview level (`OVW-overview.md` OVW-FR-09 / OVW-FR-10) — this
/// module only persists the chosen value.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    #[default]
    System,
}

/// The interpretation the universal search bar applies to a query (GSS-FR-21).
///
/// User-global rather than project-scoped because it describes how the user
/// searches rather than anything about a project. This module persists the value
/// and does not interpret it: the modes themselves are defined by
/// `SCC-search.md` SCC-FR-05 and SCC-FR-UYZW, and their wire vocabulary is the
/// one `search::SearchMode` decodes. A user who never chose a mode searches in
/// `semantic` (GSS-FR-21, `SCH-search.md` SCH-FR-13).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchQueryMode {
    #[default]
    Semantic,
    LiteralInsensitive,
    SmartCase,
    Regex,
}

/// GSS-FR-OPBH: where a project that the author opens from the project switcher
/// opens. `Ask` shows the open project dialog (`PJT-project-tabs.md`
/// PJT-FR-GASB); the other two run that choice with no dialog (PJT-FR-RMBR).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OpenProjectBehaviour {
    #[default]
    Ask,
    ThisTab,
    NewTab,
}

/// GSS-FR-OPBH: a stored value that is not one of the three reads as `Ask`, so
/// one bad field never makes the whole record unreadable.
fn open_project_behaviour_lenient<'de, D>(deserializer: D) -> Result<OpenProjectBehaviour, D::Error>
where
    D: serde::Deserializer<'de>,
{
    // Any value is read whole, so a value of another type leaves the rest of
    // the record readable.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Text(text) if text == "this_tab" => OpenProjectBehaviour::ThisTab,
        Stored::Text(text) if text == "new_tab" => OpenProjectBehaviour::NewTab,
        Stored::Text(_) | Stored::Other(_) => OpenProjectBehaviour::Ask,
    })
}

/// GSS-FR-TLHZ: the landscape threshold of a DOCX export, in percent, and the
/// whole percents it may be.
pub const DOCX_LANDSCAPE_THRESHOLD_DEFAULT: u32 = 75;
pub const DOCX_LANDSCAPE_THRESHOLD_RANGE: std::ops::RangeInclusive<u32> = 10..=100;

/// GSS-FR-UYXH: the page width of the document page at 100% zoom, in whole
/// pixels, and the widths it may be.
pub const EDITOR_PAGE_WIDTH_DEFAULT: u32 = 820;
pub const EDITOR_PAGE_WIDTH_RANGE: std::ops::RangeInclusive<u32> = 560..=1800;

/// GSS-FR-MGNV: the whole millimetres a DOCX page margin may be, and the
/// default of the top and of the other sides.
pub const DOCX_MARGIN_MM_RANGE: std::ops::RangeInclusive<u32> = 5..=60;
const DOCX_MARGIN_TOP_DEFAULT: u32 = 35;
const DOCX_MARGIN_SIDE_DEFAULT: u32 = 30;

/// A stored whole number in `range`, or `default` for a value that is not a
/// whole number or is out of `range`, so one bad field never makes the whole
/// record unreadable.
fn lenient_whole<'de, D: Deserializer<'de>>(
    deserializer: D,
    range: std::ops::RangeInclusive<u32>,
    default: u32,
) -> Result<u32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Whole(i64),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Whole(n) => u32::try_from(n).ok().filter(|n| range.contains(n)).unwrap_or(default),
        Stored::Other(_) => default,
    })
}

fn docx_landscape_threshold_default() -> u32 {
    DOCX_LANDSCAPE_THRESHOLD_DEFAULT
}

/// GSS-FR-TLHZ: a threshold out of 10 to 100 reads as 75.
fn lenient_docx_threshold<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    lenient_whole(deserializer, DOCX_LANDSCAPE_THRESHOLD_RANGE, DOCX_LANDSCAPE_THRESHOLD_DEFAULT)
}

fn editor_page_width_default() -> u32 {
    EDITOR_PAGE_WIDTH_DEFAULT
}

/// GSS-FR-UYXH: a page width out of 560 to 1800 reads as 820.
fn lenient_editor_page_width<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    lenient_whole(deserializer, EDITOR_PAGE_WIDTH_RANGE, EDITOR_PAGE_WIDTH_DEFAULT)
}

fn docx_margin_top_default() -> u32 {
    DOCX_MARGIN_TOP_DEFAULT
}

fn docx_margin_side_default() -> u32 {
    DOCX_MARGIN_SIDE_DEFAULT
}

/// GSS-FR-MGNV: a top margin out of 5 to 60 mm reads as 35 mm.
fn lenient_margin_top<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    lenient_whole(deserializer, DOCX_MARGIN_MM_RANGE, DOCX_MARGIN_TOP_DEFAULT)
}

/// GSS-FR-MGNV: another margin out of 5 to 60 mm reads as 30 mm.
fn lenient_margin_side<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    lenient_whole(deserializer, DOCX_MARGIN_MM_RANGE, DOCX_MARGIN_SIDE_DEFAULT)
}

/// GSS-FR-MGNV: the margins of a DOCX page, in whole millimetres. A side that
/// is unset or out of range is its default.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct DocxMarginsMm {
    #[serde(default = "docx_margin_top_default", deserialize_with = "lenient_margin_top")]
    pub top: u32,
    #[serde(default = "docx_margin_side_default", deserialize_with = "lenient_margin_side")]
    pub bottom: u32,
    #[serde(default = "docx_margin_side_default", deserialize_with = "lenient_margin_side")]
    pub left: u32,
    #[serde(default = "docx_margin_side_default", deserialize_with = "lenient_margin_side")]
    pub right: u32,
}

impl Default for DocxMarginsMm {
    fn default() -> Self {
        DocxMarginsMm {
            top: DOCX_MARGIN_TOP_DEFAULT,
            bottom: DOCX_MARGIN_SIDE_DEFAULT,
            left: DOCX_MARGIN_SIDE_DEFAULT,
            right: DOCX_MARGIN_SIDE_DEFAULT,
        }
    }
}

/// How a Diff tab lays a comparison out (GSS-FR-24).
///
/// User-global rather than project-scoped or per-tab because it describes how
/// the author reads a diff rather than anything about a project or a file. This
/// module persists the value and does not interpret it: what each mode renders
/// is owned by `../ui/DFV-diff-viewer.md`.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiffVisualizationMode {
    #[default]
    Unified,
    SideBySide,
    Final,
}

/// Whether a Diff tab renders a file's source text or, for Markdown, its
/// formatted document (GSS-FR-24).
///
/// A stored `rich` is persisted unchanged even while the open file cannot be
/// rendered rich: the disablement a non-Markdown file causes is display-only
/// (`../ui/DFV-diff-viewer.md` DFV-FR-18).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiffRenderingMode {
    #[default]
    Source,
    Rich,
}

/// GSS-FR-RHYJ: how Push-to-Talk acts.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VoiceHotkeyBehaviour {
    #[default]
    Hold,
    Toggle,
}

/// GSS-FR-KOAB: how readily a VAD session hears speech.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VoiceVadSensitivity {
    Low,
    #[default]
    Medium,
    High,
}

/// GSS-FR-WYHC: how the author gives speech in voice mode.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VoiceInputMode {
    #[default]
    Ptt,
    Vad,
}

/// GSS-FR-FRBK: the colours of every terminal with no override of its own
/// (`TRM-terminals.md` TRM-FR-IUMC). `app` follows the app theme.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TerminalThemePreference {
    #[default]
    App,
    Paper,
    Sand,
    Mist,
    Night,
    Ember,
}

/// GSS-FR-WYHC: how an agent reply comes back in voice mode.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VoiceResponseMode {
    Text,
    #[default]
    Voice,
}

/// GSS-FR-WYHC: a missing or unknown value reads as the default, and the other
/// fields of the file stay.
fn lenient_or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored<T> {
        Known(T),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Stored::<T>::deserialize(deserializer)? {
        Stored::Known(value) => value,
        Stored::Other(_) => T::default(),
    })
}

/// GSS-FR-DNAW: the longest spoken language, in characters.
pub const VOICE_SPOKEN_LANGUAGE_LIMIT: usize = 40;

/// GSS-FR-DNAW: a value that is not a string, or that is longer than the
/// limit, reads as no spoken language.
fn lenient_spoken_language<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Text(text) if text.chars().count() <= VOICE_SPOKEN_LANGUAGE_LIMIT => text,
        _ => String::new(),
    })
}

/// GSS-FR-EKHX: the longest device id or label, in characters.
pub const VOICE_DEVICE_TEXT_LIMIT: usize = 512;

/// GSS-FR-EKHX: a microphone or a speaker that the author chose. The id is the
/// id of the WebView, and the label finds the device again when its id changes.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct VoiceDevice {
    pub id: String,
    pub label: String,
}

/// GSS-FR-EKHX: a value of another shape, or with a text over the limit, reads
/// as the system default. The other fields of the file stay.
fn lenient_voice_device<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<VoiceDevice>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Device(VoiceDevice),
        Other(serde::de::IgnoredAny),
    }
    let fits = |s: &str| s.chars().count() <= VOICE_DEVICE_TEXT_LIMIT;
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Device(device) if fits(&device.id) && fits(&device.label) => Some(device),
        _ => None,
    })
}

/// GSS-FR-THBY: a value that is not a bool reads as on.
fn lenient_echo_cancellation<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Flag(bool),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Flag(on) => on,
        Stored::Other(_) => true,
    })
}

/// GSS-FR-KOAB: the silence that ends an utterance, where nothing is stored.
pub const VOICE_VAD_SILENCE_MS_DEFAULT: u32 = 1500;

/// GSS-FR-KOAB: a stored value of another type reads as nothing stored. A failed
/// field would make the whole file unreadable, and the store then repairs every
/// setting to its default. The range is the reader's concern
/// (`VOP-voice-ai-providers.md` VOP-FR-DSNZ).
fn lenient_vad_silence<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Whole(i64),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Whole(ms) => u32::try_from(ms).unwrap_or(VOICE_VAD_SILENCE_MS_DEFAULT),
        Stored::Other(_) => VOICE_VAD_SILENCE_MS_DEFAULT,
    })
}

/// GSS-FR-KKYO: the editor zoom level, in percent, where nothing is stored.
pub const EDITOR_ZOOM_PERCENT_DEFAULT: u32 = 100;

/// GSS-FR-KKYO: a stored value that is not a whole number reads as nothing
/// stored, and the other fields stay. The range is the reader's concern
/// (`EZM-editor-zoom.md` EZM-FR-HYQD).
fn lenient_editor_zoom<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Whole(i64),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Whole(percent) => u32::try_from(percent).unwrap_or(EDITOR_ZOOM_PERCENT_DEFAULT),
        Stored::Other(_) => EDITOR_ZOOM_PERCENT_DEFAULT,
    })
}

/// GSS-FR-KOAB: as `lenient_vad_silence`, for the sensitivity.
fn lenient_vad_sensitivity<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<VoiceVadSensitivity, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Known(VoiceVadSensitivity),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Known(level) => level,
        Stored::Other(_) => VoiceVadSensitivity::default(),
    })
}

/// Which of the Changes panel's three footer actions is selected (GSS-FR-25).
///
/// Stored whatever the repository can do at this moment: the selection
/// describes the author's habit, and its availability is decided by the panel
/// (`../ui/CHG-changes.md` CHG-FR-35).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChangesCommitAction {
    #[default]
    Commit,
    CommitAndPush,
    Push,
}

/// One typographic role's font setting (GSS-FR-29).
///
/// Each of the three fields is independently unset until chosen, and `None`
/// means "the application's built-in default for this role" rather than any
/// value this module could name. That is what lets a user set a family without
/// also committing to a size.
///
/// This module persists and interprets nothing here: it never checks that
/// `family` is installed on this machine (resolving an absent family is
/// `GLS-global-settings.md` GLS-FR-22's job, and `FNT-font-enumeration.md`
/// FNT-FR-09 never validates one either), and it never bounds `size_px` or
/// `line_height` (bounding is GLS-FR-19's). A family since uninstalled reads
/// back exactly as stored.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct FontRole {
    /// Family name as chosen from the list `crate::fonts` reports. `None` means
    /// the built-in default face for the role.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// `None` means the built-in default size for the role.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_px: Option<f64>,
    /// A multiplier of the role's font size, not a length. `None` means the
    /// built-in default for the role.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
}

/// The three typographic roles' font settings (GSS-FR-29).
///
/// One per role of `../ui/OVW-overview.md` OVW-FR-13. User-global rather than
/// project-scoped because they describe how the author wants to read rather
/// than anything about a project.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct FontSettings {
    /// Panels, tabs, chrome, modals, the status bar, comment and note bodies —
    /// everything the other two roles do not name.
    pub ui: FontRole,
    /// The prose of a rendered Markdown document: the Editor's WYSIWYG surface
    /// and a Diff tab's Rich rendering.
    pub rich: FontRole,
    /// Literal source text and code: the Editor's raw-text surface, code and
    /// frontmatter inside a rendered document, and a Diff tab's Source
    /// rendering with its line-number gutter.
    pub source: FontRole,
}

/// App preferences persisted in user-global config (GSS-FR-04).
///
/// Six facts share this one record, edited from five different places, which is
/// why GSS-FR-20 makes `save_app_preferences` a **whole-record** write: the
/// caller supplies every field, changed or not. The Appearance section
/// (`GLS-global-settings.md` GLS-FR-14) edits `theme` and `fonts` and carries
/// the rest through untouched; the shell, the search input, a Diff tab, and the
/// Changes panel each do the same for the fields they do not own.
// Not `Eq`: `FontRole` carries a size and a line height as floats, and a font
// size is a measurement rather than a token — a value the user typed, not one
// of a fixed set. `PartialEq` is all this record is ever compared with. They are
// `f64` rather than `f32` because that is what a JSON number decodes to on both
// sides of the bridge, so a value round-trips through the wire bit-identical
// rather than picking up a widening artifact.
/// GSS-FR-32 / GSS-FR-33: `Default` is written out rather than derived, because
/// two fields' defaults are not their type's. `notifications_enabled` and
/// `selection_follows_tab` both default to `true` where `bool::default()` is
/// `false`, and a derived impl would make "no record stored yet" mean
/// notifications off and the panel not following — the opposite of what the
/// contract says in both cases, and invisible until someone wondered why a fresh
/// install never notified.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AppPreferences {
    pub theme: Theme,
    /// GSS-FR-19: the main window's OS full-screen state, `false` when unset.
    ///
    /// User-global rather than a field of the per-project layout slot
    /// (GSS-FR-17): it describes how the user wants the main window presented,
    /// whichever project is opened. Written by the shell whenever the window
    /// enters or leaves full-screen and read when the main window mounts
    /// (`SNV-shell-navigation.md` SNV-FR-38 / SNV-FR-39). This module persists
    /// the flag and never interprets it — nothing here consults it when serving
    /// the Project picker, which is never full-screen
    /// (`PPK-project-picker.md` PPK-FR-14).
    pub main_window_fullscreen: bool,
    /// GSS-FR-21: the search bar's active query mode, `literal_insensitive`
    /// when unset. The search input reads it on mount and writes it whenever the
    /// user changes the active toggle (`../ui/SCH-search.md` SCH-FR-13).
    pub search_query_mode: SearchQueryMode,
    /// GSS-FR-24: how a Diff tab lays a comparison out, `unified` when unset. A
    /// Diff tab reads it when it mounts and writes it whenever the user
    /// activates a different toggle (`../ui/DFV-diff-viewer.md` DFV-FR-23).
    pub diff_visualization_mode: DiffVisualizationMode,
    /// GSS-FR-24: whether a Diff tab renders source or rich, `source` when
    /// unset.
    pub diff_rendering_mode: DiffRenderingMode,
    /// GSS-FR-25: the action the Changes panel's footer control performs,
    /// `commit` when unset. User-global rather than project-scoped because it
    /// describes the author's committing habit rather than anything about a
    /// project; the panel reads it on mount and writes it whenever the author
    /// picks a different action (`../ui/CHG-changes.md` CHG-FR-34). Persisted
    /// and not interpreted: which actions are available at a given moment is
    /// that panel's decision, so a stored `push` survives unchanged even while
    /// nothing is pushable.
    pub changes_commit_action: ChangesCommitAction,
    /// GSS-FR-32: whether the application posts OS notifications at all, `true`
    /// when unset. User-global rather than project-scoped because it describes
    /// how the author wants to be interrupted rather than anything about a
    /// project; the Notifications section reads it on mount and writes it
    /// whenever the switch changes (`../ui/GLS-global-settings.md` GLS-FR-25).
    ///
    /// Persisted and not interpreted: whether any given raise becomes a posted
    /// notification is `../ui/NTF-notifications.md` NTF-FR-08's decision. The
    /// operating system's own permission is deliberately **not** stored here —
    /// it is read from the platform each time it is needed
    /// (`NTD-notification-delivery.md` NTD-FR-02), so a store copied to another
    /// machine carries no stale claim about what that machine allows.
    ///
    /// `#[serde(default = ...)]` rather than the struct's blanket `default`,
    /// because `bool`'s default is `false` and this field's is `true`: a record
    /// written before the field existed must read back as notifications on, not
    /// silently off.
    #[serde(default = "notifications_enabled_default")]
    pub notifications_enabled: bool,
    /// GSS-FR-RHYJ: the Push-to-Talk hotkey. It defaults through a named
    /// function, because a record from an earlier build has no such field.
    #[serde(default = "voice_hotkey_default")]
    pub voice_hotkey: String,
    /// GSS-FR-RHYJ: how the Push-to-Talk hotkey and button act.
    #[serde(default)]
    pub voice_hotkey_behaviour: VoiceHotkeyBehaviour,
    /// GSS-FR-33: whether a change of the main viewport's active tab moves the
    /// vertical panel's selection to the item that tab is a view onto, `true`
    /// when unset. User-global rather than project-scoped because it describes
    /// how the author navigates rather than anything about a project; the
    /// Navigation section reads it on mount and writes it whenever the switch
    /// changes (`../ui/GLS-global-settings.md` GLS-FR-28), and the shell reads
    /// it at every qualifying tab activation
    /// (`../ui/SNV-shell-navigation.md` SNV-FR-64).
    ///
    /// Persisted and not interpreted: which panel a given tab selects in, and
    /// what happens when its target cannot be resolved, are SNV-FR-66's and
    /// SNV-FR-67's decisions rather than this module's.
    ///
    /// `#[serde(default = ...)]` rather than the struct's blanket `default`, for
    /// the same reason `notifications_enabled` carries one: `bool`'s default is
    /// `false` and this field's is `true`, so a record written before the field
    /// existed must read back as the behaviour ON. The requirement is explicit
    /// that the default holds for an existing record as much as for a fresh
    /// machine — this attribute is the whole of what makes that true.
    #[serde(default = "selection_follows_tab_default")]
    pub selection_follows_tab: bool,
    /// GSS-FR-OPBH: where a project opened from the project switcher opens,
    /// `ask` when unset or unknown. The open project dialog writes it, and the
    /// Navigation section reads and writes it. This module does not interpret it.
    #[serde(deserialize_with = "open_project_behaviour_lenient")]
    pub open_project_behaviour: OpenProjectBehaviour,
    /// GSS-FR-EJVZ: the environment or the compute provider of the last project
    /// move, or an empty text.
    pub last_move_destination: String,
    /// GSS-FR-JTZE: whether a DOCX export puts a wide diagram on a landscape
    /// page (`../core/DXP-document-export.md` DXP-FR-LQWZ). It is `false`
    /// when unset, also in a record written before the field existed, through
    /// the struct's blanket `default`. The Documents section reads and writes
    /// it (`../ui/GLS-global-settings.md` GLS-FR-KWVN).
    pub docx_landscape_diagrams: bool,
    /// GSS-FR-TLHZ: the landscape threshold of a DOCX export, a whole percent
    /// from 10 to 100, 75 when unset or out of range.
    #[serde(
        default = "docx_landscape_threshold_default",
        deserialize_with = "lenient_docx_threshold"
    )]
    pub docx_landscape_threshold_percent: u32,
    /// GSS-FR-MGNV: the margins of a DOCX page, in whole millimetres.
    #[serde(default, deserialize_with = "lenient_or_default")]
    pub docx_margins_mm: DocxMarginsMm,
    /// GSS-FR-34: the width of the Runs panel's graduation history rail as a
    /// fraction of that panel's usable content width, `0.20` when unset.
    ///
    /// User-global rather than a field of the per-project layout slot
    /// (GSS-FR-17), and the two are separate facts: the layout slot holds the
    /// shape of one project's shell, while this describes how wide the author
    /// wants a run history beside a run wherever they read one. The graduation
    /// section reads it when it mounts and writes it when a drag completes or a
    /// keyboard adjustment is made (`../ui/GRH-graduation-history.md` GRH-FR-MCHQ).
    ///
    /// Persisted and not interpreted: the fraction's bounds, what it is
    /// measured against, and the steps a key press moves it by are GRH-FR-MCHQ's,
    /// so a stored value outside those bounds is returned exactly as stored for
    /// that surface to clamp.
    ///
    /// `#[serde(default = ...)]` rather than the struct's blanket `default`,
    /// for the reason `notifications_enabled` carries one: `f64`'s default is
    /// `0.0` and this field's is `0.20`, so a record written before the field
    /// existed must read back as the default width rather than as a rail of no
    /// width at all.
    #[serde(default = "graduation_rail_width_default")]
    pub graduation_rail_width_fraction: f64,
    /// GSS-FR-MSPQ: the width of the Git panel's files column as a fraction of
    /// the width of its large view, `0.30` when unset.
    ///
    /// User-global, and persisted without interpretation: its bounds and its
    /// use are `../ui/GIT-git.md` GIT-FR-FATV's. The serde default is the
    /// field's own, so a record written before the field existed reads back as
    /// the default width rather than as a column of no width.
    #[serde(default = "git_files_width_default")]
    pub git_files_width_fraction: f64,
    /// GSS-FR-TNXL: the width of the HLD outline pane of the Editor tab in
    /// whole pixels, `264` when unset.
    ///
    /// User-global, and persisted without interpretation: its bounds and its
    /// use are `../ui/HLE-hld-editor.md` HLE-FR-VWTB's. The serde default is
    /// the field's own, so a record written before the field existed reads
    /// back as the default width rather than as a pane of no width.
    #[serde(default = "hld_outline_width_default")]
    pub hld_outline_width_px: u32,
    /// GSS-FR-KKYO: the editor zoom level in percent, 100 when unset. The
    /// frontend reads and writes it (`EZM-editor-zoom.md` EZM-FR-VPYL). This
    /// module does not limit the range.
    #[serde(default = "editor_zoom_default", deserialize_with = "lenient_editor_zoom")]
    pub editor_zoom_percent: u32,
    /// GSS-FR-UYXH: the page width of the document page at 100% zoom, in
    /// whole pixels from 560 to 1800, 820 when unset or out of range
    /// (`EPW-editor-page-width.md` EPW-FR-QGUZ).
    #[serde(default = "editor_page_width_default", deserialize_with = "lenient_editor_page_width")]
    pub editor_page_width_px: u32,
    /// GSS-FR-FRBK: the Terminal theme, `app` when unset or unknown.
    #[serde(default, deserialize_with = "lenient_or_default")]
    pub terminal_theme: TerminalThemePreference,
    /// GSS-FR-KOAB: the silence that ends a VAD utterance, in milliseconds.
    #[serde(default = "voice_vad_silence_default", deserialize_with = "lenient_vad_silence")]
    pub voice_vad_silence_ms: u32,
    /// GSS-FR-KOAB: how readily a VAD session hears speech.
    #[serde(default, deserialize_with = "lenient_vad_sensitivity")]
    pub voice_vad_sensitivity: VoiceVadSensitivity,
    /// GSS-FR-WYHC: Push-to-Talk or VAD, `ptt` when unset.
    #[serde(default, deserialize_with = "lenient_or_default")]
    pub voice_input_mode: VoiceInputMode,
    /// GSS-FR-WYHC: Text or Voice, `voice` when unset. A reader takes it from
    /// [`AppPreferences::as_read`] (GSS-FR-IGHP).
    #[serde(default, deserialize_with = "lenient_or_default")]
    pub voice_response_mode: VoiceResponseMode,
    /// GSS-FR-IGHP: whether the author used the response mode toggle.
    #[serde(default, deserialize_with = "lenient_or_default")]
    pub voice_response_chosen: bool,
    /// GSS-FR-DNAW: the language the author speaks, `""` for no translation.
    #[serde(default, deserialize_with = "lenient_spoken_language")]
    pub voice_spoken_language: String,
    /// GSS-FR-THBY: whether capture asks for echo cancellation, on when unset.
    #[serde(
        default = "voice_echo_cancellation_default",
        deserialize_with = "lenient_echo_cancellation"
    )]
    pub voice_echo_cancellation: bool,
    /// GSS-FR-EKHX: the chosen microphone, `None` for the system default.
    ///
    /// A device is a TOML sub-table, so this field and the next stand after
    /// every scalar field.
    #[serde(
        default,
        deserialize_with = "lenient_voice_device",
        skip_serializing_if = "Option::is_none"
    )]
    pub voice_input_device: Option<VoiceDevice>,
    /// GSS-FR-EKHX: the chosen speaker, `None` for the system default.
    #[serde(
        default,
        deserialize_with = "lenient_voice_device",
        skip_serializing_if = "Option::is_none"
    )]
    pub voice_output_device: Option<VoiceDevice>,
    /// GSS-FR-29: the three typographic roles' font settings, every field
    /// independently unset until chosen. The Appearance section reads them on
    /// mount and writes them whenever the user changes a control
    /// (`../ui/GLS-global-settings.md` GLS-FR-17 / GLS-FR-20).
    ///
    /// Declared **last** deliberately, with the two devices before it: these are
    /// the record's sub-tables, and TOML requires a table's scalar values to be
    /// emitted before its sub-tables. Serde serialises fields in declaration
    /// order, so a scalar declared after them would fail to serialise at all.
    pub fonts: FontSettings,
}

impl AppPreferences {
    /// GSS-FR-IGHP: the record as a reader gets it. An older build wrote the
    /// response mode `text` for each author who saved any preference, so `text`
    /// counts only where the author chose it.
    pub(super) fn as_read(&self) -> Self {
        let mut read = self.clone();
        if !read.voice_response_chosen {
            read.voice_response_mode = VoiceResponseMode::Voice;
        }
        read
    }
}

/// GSS-FR-32: notifications are on until the author turns them off.
fn notifications_enabled_default() -> bool {
    true
}

fn voice_hotkey_default() -> String {
    "Ctrl+Shift+Space".to_string()
}

fn voice_echo_cancellation_default() -> bool {
    true
}

fn editor_zoom_default() -> u32 {
    EDITOR_ZOOM_PERCENT_DEFAULT
}

fn voice_vad_silence_default() -> u32 {
    VOICE_VAD_SILENCE_MS_DEFAULT
}

/// GSS-FR-33: the panel follows the active tab until the author turns it off.
fn selection_follows_tab_default() -> bool {
    true
}

/// GSS-FR-34: a rail the author has never sized takes a fifth of the panel.
fn graduation_rail_width_default() -> f64 {
    0.20
}

/// GSS-FR-MSPQ: a files column the author has never sized takes 30 % of the
/// Git panel's large view.
fn git_files_width_default() -> f64 {
    0.30
}

/// GSS-FR-TNXL: an outline the author has never resized is 264 pixels wide.
fn hld_outline_width_default() -> u32 {
    264
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            main_window_fullscreen: false,
            search_query_mode: SearchQueryMode::default(),
            diff_visualization_mode: DiffVisualizationMode::default(),
            diff_rendering_mode: DiffRenderingMode::default(),
            changes_commit_action: ChangesCommitAction::default(),
            notifications_enabled: notifications_enabled_default(),
            voice_hotkey: voice_hotkey_default(),
            voice_hotkey_behaviour: VoiceHotkeyBehaviour::default(),
            selection_follows_tab: selection_follows_tab_default(),
            open_project_behaviour: OpenProjectBehaviour::default(),
            last_move_destination: String::new(),
            docx_landscape_diagrams: false,
            docx_landscape_threshold_percent: DOCX_LANDSCAPE_THRESHOLD_DEFAULT,
            docx_margins_mm: DocxMarginsMm::default(),
            graduation_rail_width_fraction: graduation_rail_width_default(),
            git_files_width_fraction: git_files_width_default(),
            hld_outline_width_px: hld_outline_width_default(),
            editor_zoom_percent: editor_zoom_default(),
            editor_page_width_px: EDITOR_PAGE_WIDTH_DEFAULT,
            terminal_theme: TerminalThemePreference::default(),
            voice_vad_silence_ms: voice_vad_silence_default(),
            voice_vad_sensitivity: VoiceVadSensitivity::default(),
            voice_input_mode: VoiceInputMode::default(),
            voice_response_mode: VoiceResponseMode::default(),
            voice_response_chosen: false,
            voice_spoken_language: String::new(),
            voice_echo_cancellation: voice_echo_cancellation_default(),
            voice_input_device: None,
            voice_output_device: None,
            fonts: FontSettings::default(),
        }
    }
}
