use super::*;
use crate::ui::layout::{Dim, HIDDEN, Justify, Pos, TOGGLE};
use crate::vfs::Vfs;

const FILE_PAGE: i32 = 900;
const FILE_TITLE: i32 = 1541;
const TITLE: &[u8] = b"Experiments";
const CHECK_WIDTH: i32 = 26;
const CONTROLS: [i32; 5] = [
    EXPERIMENTS_TITLE,
    TAP_TO_BUILD,
    TAP_TO_BUILD_LABEL,
    TAP_TO_BUILD_HELP,
    EXPERIMENTS_BACK,
];

#[derive(Default, PartialEq)]
enum FilePage {
    #[default]
    Files,
    Experiments,
}

#[derive(Default)]
pub(super) struct Experiments {
    page: FilePage,
    tap_to_build: bool,
    edited: bool,
}

pub struct ExperimentControl<'a> {
    pub id: i32,
    pub identifier: &'static str,
    pub area: (i32, i32, i32, i32),
    pub label: &'a str,
    pub toggle: Option<(bool, &'a str)>,
}

impl App<'_> {
    pub fn experiment_controls(&self) -> impl Iterator<Item = ExperimentControl<'_>> {
        let controls = [
            (EXPERIMENTS_BUTTON, "rz.experiments.open"),
            (TAP_TO_BUILD, "rz.experiments.fences"),
            (EXPERIMENTS_BACK, "rz.experiments.back"),
        ];
        let active = self.options.experiments.is_some() && self.game_options_visible();
        controls.into_iter().filter_map(move |(id, identifier)| {
            let ui = self.ui.as_ref().filter(|_| active)?;
            let button = ui.pressable_button(id)?;
            let text = |index: usize| str::from_utf8(ui.tree.elements[index].text.as_deref()?).ok();
            let mut area = ui.tree.rect(button);
            let (label, toggle) = if id == TAP_TO_BUILD {
                let label = ui.tree.find(TAP_TO_BUILD_LABEL)?;
                let (x, _, width, _) = ui.tree.rect(label);
                area.2 = x + width - area.0;
                let help = text(ui.tree.find(TAP_TO_BUILD_HELP)?)?;
                (text(label)?, Some((ui.is_down(id), help)))
            } else {
                (text(button)?, None)
            };
            Some(ExperimentControl {
                id,
                identifier,
                area,
                label,
                toggle,
            })
        })
    }

    pub fn experiment_press(&self, id: i32) -> Option<Command> {
        self.experiment_controls()
            .any(|control| control.id == id)
            .then_some(Command::Press(id))
    }

    pub fn tap_to_build(&self) -> Option<bool> {
        self.options.experiments.as_ref().map(|e| e.tap_to_build)
    }

    pub(in crate::app) fn set_tap_to_build(&mut self, enabled: bool) {
        let experiments = self.options.experiments.get_or_insert_default();
        experiments.tap_to_build = enabled;
        experiments.edited = false;
        if let Some(ui) = &mut self.ui {
            ui.set_down(TAP_TO_BUILD, enabled);
        }
    }

    pub fn take_tap_to_build_request(&mut self) -> Option<bool> {
        let e = self.options.experiments.as_mut()?;
        std::mem::take(&mut e.edited).then_some(e.tap_to_build)
    }

    fn experiments_open(&self) -> bool {
        self.options
            .experiments
            .as_ref()
            .is_some_and(|e| e.page == FilePage::Experiments)
    }

    pub(in crate::app) fn experiment_ticked(&mut self) {
        if !self.experiments_open() {
            return;
        }
        let active = self.game_options_visible();
        let (Some(ui), Some(e)) = (&mut self.ui, &mut self.options.experiments) else {
            return;
        };
        let selected = ui.take_selected_of(&[TAP_TO_BUILD]);
        let deselected = ui.take_deselected_of(&[TAP_TO_BUILD]);
        if selected.is_empty() && deselected.is_empty() {
            return;
        }
        if active && ui.shown(TAP_TO_BUILD) {
            e.tap_to_build = ui.is_down(TAP_TO_BUILD);
            e.edited = true;
        } else {
            ui.set_down(TAP_TO_BUILD, e.tap_to_build);
        }
    }

    pub(in crate::app) fn file_pressed(&mut self, id: i32) {
        if !self.game_options_visible() {
            return;
        }
        if id == EXPERIMENTS_BUTTON {
            self.show_file_page(FilePage::Experiments);
        } else if self.experiments_open() {
            self.show_file_page(FilePage::Files);
        }
    }

    fn show_file_page(&mut self, page: FilePage) {
        let (Some(ui), Some(e)) = (&mut self.ui, &mut self.options.experiments) else {
            return;
        };
        let open = page == FilePage::Experiments;
        e.page = page;
        ui.set_hidden(FILE_MENU, open);
        for id in CONTROLS {
            ui.reveal(id, open);
        }
    }

    pub(super) fn experiments_pass(&mut self) {
        let Some(enabled) = self.tap_to_build() else {
            return;
        };
        let open = self.experiments_open();
        let Some(ui) = &mut self.ui else { return };
        if open && !ui.shown(FILE_PAGE) {
            self.show_file_page(FilePage::Files);
        } else if self.game.is_some()
            && ui.tree.find(EXPERIMENTS_BUTTON).is_none()
            && let Some((check, label)) = add_controls(ui, self.renderer.vfs())
        {
            ui.set_down(TAP_TO_BUILD, enabled);
            ui.resize(self.frame.width as i32, self.frame.height as i32);
            ui.label_button(check, label);
            self.show_file_page(FilePage::Files);
        }
    }
}

fn add_controls(ui: &mut Interface, vfs: &Vfs) -> Option<(usize, usize)> {
    let page = ui.tree.find(FILE_PAGE)?;
    let load = ui.tree.find(LOAD_BUTTON)?;
    let title = ui.tree.find(FILE_TITLE)?;
    let (_, _, width, height) = ui.tree.rect(load);
    if !ui.add_button_below(LOAD_BUTTON, EXPERIMENTS_BUTTON, TITLE, -height - FILE_STEP) {
        return None;
    }
    ui.group_children(page, FILE_MENU);
    let tree = &mut ui.tree;
    let entry = tree.find(EXPERIMENTS_BUTTON)?;
    tree.elements[entry].state &= HIDDEN;

    let heading = tree.add_copy(title, EXPERIMENTS_TITLE, page, title);
    let heading = &mut tree.elements[heading];
    (heading.x, heading.y) = (Pos::Left, Pos::Top);
    heading.text = Some(TITLE.to_vec());

    let back = tree.add_copy(entry, EXPERIMENTS_BACK, page, load);
    tree.elements[back].y = Pos::Num(4 * FILE_STEP);
    tree.elements[back].text = Some(b"Back".to_vec());

    let check = tree.add_copy(entry, TAP_TO_BUILD, page, load);
    let label = tree.add_copy(title, TAP_TO_BUILD_LABEL, page, check);
    let help = tree.add_copy(title, TAP_TO_BUILD_HELP, page, check);
    let picture = tree.picture(vfs, "ui/sharedui/checkbx/checkbx");
    let checkbox = &mut tree.elements[check];
    checkbox.state = TOGGLE;
    checkbox.transparent = false;
    checkbox.look.animation = vec![picture];
    checkbox.text = Some(Vec::new());
    checkbox.y = Pos::Num(-height - 4 * FILE_STEP);
    (checkbox.dx, checkbox.dy) = (Dim::Num(CHECK_WIDTH), Dim::Num(48));

    let text = &mut tree.elements[label];
    text.text = Some(b"Tap to Build Exhibit Fences".to_vec());
    text.look.justify = Justify::Left;
    text.look.fore_color = [255, 228, 173];
    (text.x, text.y) = (Pos::Num(CHECK_WIDTH), Pos::Top);
    (text.dx, text.dy) = (Dim::Num(width - CHECK_WIDTH), Dim::Whole);

    let text = &mut tree.elements[help];
    text.text = Some(b"Tap each corner. Check the price before you build.".to_vec());
    text.look.justify = Justify::Left;
    text.look.font = Some((3452, 3453));
    text.look.fore_color = [255; 3];
    (text.x, text.y) = (Pos::Num(4), Pos::Num(2 * FILE_STEP));
    (text.dx, text.dy) = (Dim::Num(width - 8), Dim::Num(4 * FILE_STEP));
    Some((check, label))
}
