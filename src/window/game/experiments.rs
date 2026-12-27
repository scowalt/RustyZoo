use super::{App, Command, State};

unsafe extern "C" {
    fn rz_experiments_available(ipad: *mut bool) -> bool;
    fn rz_experiments_enabled() -> bool;
    fn rz_experiments_save(enabled: bool);
}

pub(super) struct Experiments {
    ipad: bool,
}

impl Experiments {
    pub(super) fn new() -> Option<Self> {
        let mut ipad = false;
        unsafe { rz_experiments_available(&mut ipad) }.then_some(Self { ipad })
    }

    pub(super) fn refresh(&self, app: &App, state: &mut State, commands: &mut Vec<Command>) {
        let current = app.tap_to_build();
        if current.is_none() || state.exposed {
            let enabled = unsafe { rz_experiments_enabled() };
            if current != Some(enabled) {
                commands.push(Command::Experiments(enabled));
                state.tap_to_build(self.ipad, enabled, commands);
            }
        }
    }

    pub(super) fn save(&self, app: &mut App, state: &mut State, commands: &mut Vec<Command>) {
        if let Some(enabled) = app.take_tap_to_build_request() {
            unsafe { rz_experiments_save(enabled) };
            state.tap_to_build(self.ipad, enabled, commands);
        }
    }
}
