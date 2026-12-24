//! The picture of a pass: the map staged again after an edit, and the window painted when its
//! look changed. Under a lens the map is drawn at normal zoom, more of it than the window shows,
//! and resampled: the next steps of a pinch then draw only what comes into view.

use super::*;
use crate::camera::{Lens, ONE};
use crate::render::resample::resample;

/// What the camera and the grid looked like when a frame was painted: the frame changes with
/// nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Look {
    pub(super) scroll: (i32, i32),
    pub(super) zoom: i32,
    pub(super) rotation: u8,
    pub(super) grid: bool,
    pub(super) lens: Option<Lens>,
}

impl Look {
    pub(super) fn of(camera: &Camera, grid: bool) -> Look {
        Look {
            scroll: camera.scroll,
            zoom: camera.zoom,
            rotation: camera.rotation,
            grid,
            lens: camera.lens,
        }
    }
}

/// What the frame shows of the map, and the view point of the top left pixel of the drawing it
/// was made from: the window's scroll, but under a lens the corner of [`App::map`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Painted {
    pub(super) look: Look,
    at: (i32, i32),
    /// The map was staged from another side since. A lens mends what it keeps only where the next
    /// staging differs from the last one, so it keeps nothing of this, even if the view turned
    /// back.
    pub(super) turned: bool,
}

impl App<'_> {
    /// Paints the window of the view if it differs from the last frame: the camera moved or the
    /// interface changed.
    pub(super) fn paint(&mut self) -> bool {
        let look = self.look();
        let moved = self.painted.map(|p| p.look) != look;
        let stale = std::mem::take(&mut self.stale);
        let log_moved = std::mem::take(&mut self.scroll_from).is_some_and(|was| Some(was) != look);
        if !moved && stale.is_none() && !self.ui.as_ref().is_some_and(Interface::dirty) {
            return log_moved;
        }
        if moved || stale.is_some() {
            self.draw_map(moved, stale);
        }
        let lensed = self.painted.filter(|p| p.look.lens.is_some());
        let camera = self.game.as_ref().map(|g| &g.camera);
        if let Some(ui) = &mut self.ui {
            let map = &self.map;
            ui.paint(&mut self.frame, &mut |frame, rect| match (camera, lensed) {
                (Some(camera), Some(held)) => through_lens(frame, rect, camera, map, held.at),
                (Some(_), None) => copy_rect(frame, map, rect),
                (None, _) => {}
            });
            // The cost of the pending object or of the brush, next to the pointer (placing 4.5,
            // terrain editing 7.3).
            if let Some(amount) = self.game.as_ref().and_then(Game::cost) {
                let text = place::cost_text(ui.string(SYMBOL), amount);
                ui.pointer_text(&mut self.frame, &to_cp1252(&text), COST_OFFSET);
            }
            if self.timers.speed.developer() {
                ui.corner_text(&mut self.frame, b"developer mode");
            }
        } else if let (Some(camera), Some(held)) = (camera, lensed) {
            let window = (0, 0, self.frame.width as i32, self.frame.height as i32);
            through_lens(&mut self.frame, window, camera, &self.map, held.at);
        }
        true
    }

    /// Draws the map as the camera looks at it now, the one place that draws it, keeping what the
    /// picture painted last holds of it: the zoom of the camera applies here.
    fn draw_map(&mut self, moved: bool, stale: Option<Vec<[i32; 4]>>) {
        let Some(look) = self.look() else { return };
        if look.lens.is_some() {
            return self.draw_under_lens(look, stale);
        }
        // A drawing made under a lens is neither scrolled from nor mended.
        let kept = (self.painted.map(|p| p.look)).filter(|old| old.lens.is_none());
        match self.ui {
            Some(_)
                if (self.map.width, self.map.height) != (self.frame.width, self.frame.height) =>
            {
                self.map = Framebuffer::new(self.frame.width, self.frame.height);
            }
            Some(_) => {}
            None => self.map = Framebuffer::new(0, 0),
        }
        let target = match self.ui {
            Some(_) => &mut self.map,
            None => &mut self.frame,
        };
        let Some(game) = &self.game else { return };
        let Look {
            scroll: (x, y),
            zoom,
            grid,
            ..
        } = look;
        let old_scroll = kept
            .filter(|old| {
                moved
                    && stale.is_none()
                    && (old.zoom, old.rotation, old.grid) == (zoom, look.rotation, grid)
                    && old.scroll != (x, y)
            })
            .map(|old| old.scroll);
        match (moved, old_scroll) {
            (true, Some(old)) => {
                game.staged.scroll(target, old, (x, y), zoom, grid);
            }
            (true, None) => game.staged.draw(target, x, y, zoom, grid),
            (false, _) => {
                let rects = stale.unwrap_or_default();
                game.staged.redraw(target, x, y, zoom, grid, &rects);
            }
        }
        self.painted = Some(Painted {
            look,
            at: (x, y),
            turned: false,
        });
    }

    /// Makes `map` hold what the lens of `look` shows: the drawing kept is mended and covers what
    /// came into view, else the part needed is drawn.
    fn draw_under_lens(&mut self, look: Look, stale: Option<Vec<[i32; 4]>>) {
        let held = self.held_for(look);
        let Some(game) = &self.game else { return };
        let at = match held {
            Some(at) => {
                if let Some(rects) = stale {
                    game.staged
                        .redraw(&mut self.map, at.0, at.1, 0, look.grid, &rects);
                }
                at
            }
            None => {
                self.map = Framebuffer::new(0, 0);
                (0, 0)
            }
        };
        let need = game.camera.need();
        let at = game.staged.cover(&mut self.map, at, need, look.grid);
        self.painted = Some(Painted {
            look,
            at,
            turned: false,
        });
    }

    /// Where the drawing kept in `map` starts, when a lens showing `look` can go on from it: a
    /// drawing at normal zoom from the same side with the same grid.
    fn held_for(&self, look: Look) -> Option<(i32, i32)> {
        let painted = self.painted?;
        let good = self.map.width > 0
            && !painted.turned
            && painted.look.zoom == 0
            && (painted.look.rotation, painted.look.grid) == (look.rotation, look.grid);
        good.then_some(painted.at)
    }

    /// With the view as the last draw left it, cuts the drawing kept for a lens to the box the
    /// window reads. Whether a change in it is then painted, and logged, depends on the view and
    /// the world alone, not on what the repaints between two draws covered.
    fn cut_at_rest(&mut self) {
        let Some(game) = &self.game else { return };
        let look = Look::of(&game.camera, game.grid);
        let at_rest = self.scroll_from.is_none_or(|was| was == look);
        let Some(painted) = &mut self.painted else {
            return;
        };
        if look.lens.is_none() || painted.look != look || !at_rest {
            return;
        }
        let [left, top, right, bottom] = game.camera.need();
        let size = ((right - left) as u32, (bottom - top) as u32);
        if (self.map.width, self.map.height) == size {
            return;
        }
        let from = (left - painted.at.0, top - painted.at.1);
        self.map = cut(&self.map, (from.0 as usize, from.1 as usize), size);
        painted.at = (left, top);
    }

    /// The size of the drawing of the map that the next paint mends and the view point of its top
    /// left pixel: under a lens whatever the camera did since it was drawn, else the window as it
    /// was painted. `None` when the next paint draws the map anew.
    fn mended(&self) -> Option<((u32, u32), (i32, i32))> {
        let look = self.look()?;
        if look.lens.is_some() {
            let at = self.held_for(look)?;
            return Some(((self.map.width, self.map.height), at));
        }
        let window = (self.frame.width, self.frame.height);
        (self.painted?.look == look).then_some((window, look.scroll))
    }

    /// Repaints the camera's new scroll position, or a pinch's new scale, immediately between draw
    /// ticks so touch panning, pinching and coasting present at display refresh rate without
    /// advancing timers, animations, staging, or log lines.
    pub fn repaint_scroll(&mut self) -> Option<&Framebuffer> {
        let old = self.painted?.look;
        let now = self.look()?;
        // A change from one level to another waits for the draw timer; a pinch does not.
        let level_change = now.zoom != old.zoom && now.lens.is_none() && old.lens.is_none();
        if self.fired.draw
            || (now.rotation, now.grid) != (old.rotation, old.grid)
            || level_change
            || now == old
        {
            return None;
        }
        let saved = self.scroll_from.or(Some(old));
        let drew = self.paint();
        if drew {
            self.scroll_from = saved;
        }
        drew.then_some(&self.frame)
    }

    /// Stages the map again when an edit changed the world since the last draw: the picture is
    /// the final state at once. A map that cannot be staged keeps the old picture.
    pub(super) fn restage(&mut self) {
        let dirty = match &mut self.game {
            Some(game) => game.world.take_dirty(),
            None => return,
        };
        // An edit may change what the place under the pointer is worth.
        if dirty {
            self.aim(false);
        }
        playing!(self, game);
        game.camera
            .follow_terrain(&game.world.zoo, game.world.heights);
        // The pending object and the terrain highlights are transient items: the picture is made
        // again when they changed.
        let mut want = match game.placing.run.is_empty() {
            true => game
                .placing
                .pending
                .as_ref()
                .map_or_else(Extra::default, |p| p.extra(&game.placing.tints)),
            false => place::extra_of(&game.placing.run, &game.placing.tints),
        };
        // A pending or carried egg or crate is drawn as one (unit placing 9.1).
        let carried = (game.carry.as_ref()).and_then(|c| Some(&game.world.units.get(c.id)?.part));
        let part = carried.or(game.placing.made.as_ref().map(|m| &m.part));
        let anim = match part {
            Some(crate::unit::Part::Animal(a)) if a.egg => Some("egg_idle"),
            Some(crate::unit::Part::Animal(a)) if a.crated => Some("box_idle"),
            _ => None,
        };
        want.ghosts.iter_mut().for_each(|g| g.anim = anim);
        want.marks.clone_from(&game.marks);
        want.hide = game.view.hide;
        want.shown = game.shown();
        want.hidden.extend(game.carry.as_ref().map(|c| c.id));
        want.hidden.extend_from_slice(game.world.hidden_sparkles());
        want.selected = game.selected;
        let animal = game
            .selected
            .and_then(|id| match &game.world.units.get(id)?.part {
                crate::unit::Part::Animal(a) => Some((a.egg, a.crated)),
                _ => None,
            });
        want.form = match animal {
            Some((true, _)) => Form::Egg,
            Some((_, true)) => Form::Crate,
            _ => Form::Plain,
        };
        want.faces.clone_from(&game.world.units.reactions);
        want.filters = game.world.filter_looks();
        want.connectors = game.world.connector_ids();
        want.platform = game.world.platform_ids();
        // Drawing a building takes out the top user it finds in another task (9.5.1 point 4.3):
        // the buildings in the view, whose frame this is.
        let drawn = crate::building::drawn::drawn_users(
            &game.world,
            self.renderer.catalogue(),
            game.view.hide,
        );
        // What the window shows, not what was drawn for it: a take-out changes the game.
        let (width, height) = game.camera.seen();
        let size = (width.max(0) as u32, height.max(0) as u32);
        let (scroll, zoom) = (game.camera.scroll, game.camera.zoom);
        for &(building, unit) in &drawn.leave {
            if game.staged.in_view(building, size, scroll, zoom) {
                crate::building::top::take_out(&mut game.world, building, unit);
            }
        }
        (want.pad, want.bare) = (drawn.pad, drawn.bare);
        want.idle = Frames(self.sim.idle_frames());
        want.looks = self.sim.idle_looks();
        want.marks.extend(game.selection);
        game.dozer_extra(&mut want);
        want.marks.extend(game.assign_marks());
        self.cut_at_rest();
        let mended = self.mended();
        playing!(self, game);
        let window = ((self.frame.width, self.frame.height), game.camera.scroll);
        let (size, at) = mended.unwrap_or(window);
        if !dirty && want == game.extra {
            // Only the frames of the idle animations moved: no new staging.
            let rects = game.staged.reframe(&want.idle, size, at, game.camera.zoom);
            match (mended.is_some(), rects) {
                (true, Some(rects)) if !rects.is_empty() => {
                    self.stale.get_or_insert_default().extend(rects)
                }
                (true, None) => (self.painted, self.stale) = (None, None),
                (false, Some(rects)) if rects.is_empty() => {}
                (false, _) => (self.painted, self.stale) = (None, None),
                _ => {}
            }
            game.extra = want;
            return;
        }
        match self
            .renderer
            .stage_with(&game.world.zoo, game.camera.rotation, false, &want)
        {
            Ok(staged) => {
                let old = std::mem::replace(&mut game.staged, staged);
                // The map drawn for the old staging is mended where the new one differs.
                let changes = mended.and_then(|_| {
                    game.staged
                        .changes(&old, size, at, game.camera.zoom, game.grid)
                });
                match changes {
                    Some(rects) => self.stale.get_or_insert_default().extend(rects),
                    None => (self.painted, self.stale) = (None, None),
                }
                if dirty {
                    self.lines.world.push("stage".to_string());
                }
            }
            Err(why) => self.lines.world.push(format!("stage failed: {why}")),
        }
        game.extra = want;
    }

    /// The camera as it looks now; `None` without a game.
    pub(super) fn look(&self) -> Option<Look> {
        self.game.as_ref().map(|g| Look::of(&g.camera, g.grid))
    }
}

/// Fills the rectangle of `to`, a picture of the window, with what the camera's lens shows there,
/// from `held`, a drawing at normal zoom whose top left pixel is the view point `at`.
pub(super) fn through_lens(
    to: &mut Framebuffer,
    rect: (i32, i32, i32, i32),
    camera: &Camera,
    held: &Framebuffer,
    at: (i32, i32),
) {
    let (x, y) = camera.corner();
    let corner = (x - i64::from(at.0) * ONE, y - i64::from(at.1) * ONE);
    resample(to, rect, held, corner, camera.step());
}

/// The part of `from` of this size whose top left pixel is at (`left`, `top`), inside it.
fn cut(
    from: &Framebuffer,
    (left, top): (usize, usize),
    (width, height): (u32, u32),
) -> Framebuffer {
    let mut part = Framebuffer::new(width, height);
    let row = width as usize * 4;
    for (y, line) in part.pixels.chunks_exact_mut(row).enumerate() {
        let start = ((top + y) * from.width as usize + left) * 4;
        line.copy_from_slice(&from.pixels[start..start + row]);
    }
    part
}

/// Copies the rectangle (left, top, width, height) of `from` to the same place of `to`, clipped.
fn copy_rect(to: &mut Framebuffer, from: &Framebuffer, (x, y, w, h): (i32, i32, i32, i32)) {
    let left = x.max(0) as usize;
    let right =
        (i64::from(x) + i64::from(w)).clamp(0, i64::from(to.width.min(from.width))) as usize;
    for row in
        y.max(0)..(i64::from(y) + i64::from(h)).min(i64::from(to.height.min(from.height))) as i32
    {
        let range = (row as usize * to.width as usize + left) * 4
            ..(row as usize * to.width as usize + right) * 4;
        if range.start < range.end {
            to.pixels[range.clone()].copy_from_slice(&from.pixels[range]);
        }
    }
}

/// FNV-1a over the pixels of a frame.
pub fn frame_hash(frame: &Framebuffer) -> u64 {
    frame.pixels.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The FNV-1a hashes of up to four frames at once, each as [`frame_hash`] gives it: the four sums
/// are independent, so the processor works on them side by side, about four times as fast as one
/// after the other. Frames of different sizes are hashed one by one.
pub fn frame_hashes(frames: &[&Framebuffer]) -> Vec<u64> {
    let size = frames.first().map_or(0, |f| f.pixels.len());
    if frames.len() > 4 || frames.iter().any(|f| f.pixels.len() != size) {
        return frames.iter().map(|f| frame_hash(f)).collect();
    }
    // Missing lanes repeat the first frame.
    let lane = |k: usize| {
        frames
            .get(k)
            .or(frames.first())
            .map_or(&[][..], |f| &f.pixels)
    };
    let data = [lane(0), lane(1), lane(2), lane(3)];
    let mut hash = [0xcbf2_9ce4_8422_2325u64; 4];
    for i in 0..size {
        for (h, d) in hash.iter_mut().zip(data) {
            *h = (*h ^ u64::from(d[i])).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash[..frames.len()].to_vec()
}

impl Game {
    /// The animation and frame each unit holds, for the picture.
    pub(super) fn shown(&self) -> Vec<Shown> {
        (self.world.units.iter())
            .filter(|u| !u.animation.name.is_empty())
            .map(|u| Shown {
                id: u.id,
                animation: u.animation.name.clone(),
                frame: u.animation.shown(),
            })
            .chain(self.world.units.gate_frames().map(|(id, frame)| Shown {
                id,
                animation: "idle".into(),
                frame,
            }))
            .chain(self.world.portal_frames().map(|(id, frame)| Shown {
                id,
                animation: "portal".into(),
                frame,
            }))
            .collect()
    }

    /// The centre of the map view in view space, where the sounds are heard from (sound 5).
    pub(super) fn listener(&self) -> (i64, i64) {
        self.camera.centre()
    }

    /// The rotor loops of the helicopters that play, as the sound object holds them (staff 7.11.2):
    /// the voice is one per helicopter, and the sound is not placed again.
    pub(super) fn rotor_sounds(&self) -> Vec<UnitSound> {
        let rotors = self.world.units.iter().filter_map(|u| {
            let crate::unit::Part::Staff(s) = &u.part else {
                return None;
            };
            let r = s.heli.rotor.as_ref().filter(|r| r.playing)?;
            Some(UnitSound {
                id: u.id,
                file: r.file.clone()?,
                voice: format!("rotor {}", u.id),
                base: r.heard.0,
                at: (0, 0),
                distance: r.heard.1,
                pan: r.pan,
            })
        });
        rotors.collect()
    }

    /// Where the sounds are heard from, for the units' sound rules.
    pub(super) fn hearing(&self) -> crate::staff::rotor::Hearing {
        crate::staff::rotor::Hearing {
            listener: self.listener(),
            rotation: self.camera.rotation,
            zoom: self.camera.zoom,
            scale: self.camera.lens.map(|l| l.scale),
            global: self.global,
            fixes: self.world.fixes,
        }
    }

    /// A world point in the view space of the camera.
    pub(super) fn view_of(&self, at: (i32, i32, i32)) -> (i64, i64) {
        self.camera.placed(at)
    }

    /// Places sounds (entity, file, voice, base term) at their entity's position in the view
    /// space of the camera, heard from the centre of the map view (sound 5). A sound whose entity
    /// is gone is dropped.
    pub(super) fn placed(
        &self,
        sounds: impl Iterator<Item = (u32, String, String, i32)>,
    ) -> Vec<UnitSound> {
        let listener = self.listener();
        let world = &self.world;
        sounds
            .filter_map(|(id, file, voice, base)| {
                let c = world.zoo.entities[world.find(id)?].common.as_ref()?;
                let at = self.view_of((c.x, c.y, c.z));
                let (distance, pan) = positional(at, listener);
                Some(UnitSound {
                    id,
                    file,
                    voice,
                    base,
                    at,
                    distance,
                    pan,
                })
            })
            .collect()
    }
}
