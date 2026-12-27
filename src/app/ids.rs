//! The ids and names of the game screen's layouts, buttons, strings and pictures that the app
//! code refers to.

/// The string that starts the default name of a guest.
pub(super) const GUEST_NAME: i32 = 9507;
/// The layout of the question boxes with a message, the main panel and the options panel, and the
/// buttons of the options panel that leave the game.
pub(super) const QUESTION: i32 = 45000;
/// The picture a question shows on its icon, and the exclamation picture of a research completion
/// (research 5.4.1).
pub(super) const QUESTION_PICTURE: &str = "ui/sharedui/question/question";
pub(super) const EXCLAIM_PICTURE: &str = "ui/sharedui/exclaim/exclaim";
pub(super) const MAIN_PANEL: i32 = 2;
/// The cash on the status bar, and its bars of animal happiness, guest happiness and zoo rating.
pub(super) const STATUS_MONEY: i32 = 1016;
pub(super) const STATUS_ANIMALS: i32 = 1011;
pub(super) const STATUS_GUESTS: i32 = 1013;
pub(super) const STATUS_ZOO: i32 = 1015;
/// The date on the status bar (its tooltip is the string of the same number), and the strings of
/// the patterns of the date and of the weekday in the tooltip.
pub(super) const STATUS_DATE: i32 = 1030;
pub(super) const DATE_PATTERN: i32 = 22012;
pub(super) const DAY_PATTERN: i32 = 22013;
pub(super) const OPTIONS_PANEL: i32 = 5;
pub(super) const MAIN_MENU_BUTTON: i32 = 1503;
pub(super) const EXIT_BUTTON: i32 = 1504;
/// The button of the enhanced profile under Exit Game that opens the bug report form (no layout
/// has it: the id is far above the ones of the layouts and of the region copies).
pub(super) const REPORT_BUTTON: i32 = 1_500_000_001;
/// The button of the enhanced profile under Exit of the main menu that opens the newest autosave
/// after a run that ended badly.
pub(super) const RESUME_BUTTON: i32 = 1_500_000_002;
/// The "RustyZoo settings" entries, under Exit of the main menu and under Exit Game.
pub(super) const SETTINGS_MENU_BUTTON: i32 = 1_500_000_003;
pub(super) const SETTINGS_GAME_BUTTON: i32 = 1_500_000_004;
pub(super) const EXPERIMENTS_BUTTON: i32 = 1_500_000_005;
pub(super) const EXPERIMENTS_BACK: i32 = 1_500_000_006;
pub(super) const TAP_TO_BUILD: i32 = 1_500_000_007;
pub(super) const TAP_TO_BUILD_LABEL: i32 = 1_500_000_008;
pub(super) const TAP_TO_BUILD_HELP: i32 = 1_500_000_009;
pub(super) const EXPERIMENTS_TITLE: i32 = 1_500_000_010;
pub(super) const FILE_MENU: i32 = 1_500_000_011;
/// The questions: save before starting a new zoo, before exiting.
pub(super) const ASK_LEAVE: i32 = 153;
pub(super) const ASK_EXIT: i32 = 151;
pub(super) const ASK_LOAD: i32 = 152;
/// The Load Game and Save Game buttons of the options panel.
pub(super) const LOAD_BUTTON: i32 = 1501;
pub(super) const SAVE_BUTTON: i32 = 1502;
