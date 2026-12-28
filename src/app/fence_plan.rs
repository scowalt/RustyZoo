use super::*;
use crate::text::{Font, Justify, Rect, Style, draw};
use std::collections::HashSet;

mod icons;

type Corner = (i32, i32);

#[derive(Clone, Copy, PartialEq)]
enum Facing {
    Inward,
    Outward,
}

pub(super) fn exhibit(ty: &crate::entity::EntityType) -> bool {
    ty.class == "fences"
        && ty
            .config
            .as_ref()
            .is_some_and(|c| c.section("HabitatFence").is_some())
}

struct Stretch {
    start: usize,
    end: usize,
    ty: usize,
}

pub(super) struct Plan {
    posts: Vec<Corner>,
    stretches: Vec<Stretch>,
    crossed: bool,
    facing: Facing,
    font: Font,
}

impl Plan {
    pub(super) fn new(bar: Toolbar) -> Self {
        Self {
            posts: vec![],
            stretches: vec![],
            crossed: false,
            facing: Facing::Inward,
            font: Font::new(true, bar.px(22) as u32, true).smoothed(),
        }
    }

    fn corners(&self) -> impl Iterator<Item = Corner> + '_ {
        self.posts.iter().copied().enumerate().filter_map(|(i, p)| {
            if i == 0 {
                return Some(p);
            }
            if i + 1 == self.posts.len() {
                return (!self.closed()).then_some(p);
            }
            let (x, y) = self.posts[i - 1];
            let (a, b) = self.posts[i + 1];
            (x != a && y != b).then_some(p)
        })
    }

    fn closed(&self) -> bool {
        self.posts.len() >= 5 && self.posts.first() == self.posts.last()
    }

    fn undo(&mut self) {
        self.crossed = false;
        if let Some(stretch) = self.stretches.pop() {
            self.posts.truncate(stretch.start + 1);
        } else {
            self.posts.clear();
        }
    }

    fn tap(&mut self, (x, y): Corner, close: bool, style: usize) {
        if self.closed() {
            return;
        }
        self.crossed = false;
        let Some(&(a, b)) = self.posts.last() else {
            self.posts.push((x, y));
            return;
        };
        let (sx, sy) = self.posts[0];
        let (mut tx, mut ty) = if a.abs_diff(x) > b.abs_diff(y) {
            (x, b)
        } else {
            (a, y)
        };
        let mut ends = Vec::new();
        if close && self.posts.len() >= 3 {
            if a != sx && b != sy {
                ends.push(if self.posts[self.posts.len() - 2].0 == a {
                    (sx, b)
                } else {
                    (a, sy)
                });
            }
            (tx, ty) = (sx, sy);
        }
        if (tx, ty) == (a, b) {
            return;
        }
        ends.push((tx, ty));
        let mut visited: HashSet<_> = self.posts.iter().copied().collect();
        let n = self.posts.len();
        let (mut i, mut j) = (a, b);
        for (ex, ey) in ends {
            while (i, j) != (ex, ey) {
                i += (ex - i).signum();
                j += (ey - j).signum();
                if !visited.insert((i, j))
                    && !((i, j) == (sx, sy) && (i, j) == (tx, ty) && self.posts.len() >= 4)
                {
                    self.posts.truncate(n);
                    self.crossed = true;
                    return;
                }
                self.posts.push((i, j));
            }
        }
        self.stretches.push(Stretch {
            start: n - 1,
            end: self.posts.len() - 1,
            ty: style,
        });
    }

    fn area(&self) -> i64 {
        self.posts
            .windows(2)
            .map(|p| i64::from(p[0].0) * i64::from(p[1].1 - p[0].1))
            .sum()
    }

    pub(super) fn preview(
        &self,
        mut at: impl FnMut(usize, (i64, i64)) -> Option<Pending>,
    ) -> Vec<Pending> {
        let reverse = (self.closed() && self.area() < 0) != (self.facing == Facing::Outward);
        self.stretches
            .iter()
            .flat_map(|stretch| {
                self.posts[stretch.start..=stretch.end]
                    .windows(2)
                    .map(move |p| (stretch.ty, p))
            })
            .filter_map(|(ty, p)| {
                let ((x, y), (a, b)) = if reverse { (p[1], p[0]) } else { (p[0], p[1]) };
                let (dx, dy) = (a - x, b - y);
                let x = 64 * x + 32 * dx - i32::from(dy > 0);
                let y = 64 * y + 32 * dy - i32::from(dx < 0);
                at(ty, (x.into(), y.into()))
            })
            .collect()
    }

    fn valid(&self, run: &[Pending]) -> bool {
        !run.is_empty()
            && self.posts.len() == run.len() + 1
            && !run.iter().any(|p| p.verdict == place::Verdict::Invalid)
    }

    fn hint(&self, run: &[Pending]) -> String {
        if self.crossed {
            return "Walls can't cross".into();
        }
        if self.posts.is_empty() {
            return "Tap first corner".into();
        }
        if self.stretches.is_empty() {
            return "Tap next corner".into();
        }
        if !self.valid(run) {
            return "Fence blocked".into();
        }
        match run.len() {
            1 => "1 panel".into(),
            n => format!("{n} panels"),
        }
    }
}

fn wall_tiles(run: &[Pending], closed: bool) -> impl Iterator<Item = Corner> {
    fn middle(wall: &[Pending], rest: &[Pending]) -> Corner {
        let len = wall.len() + rest.len();
        let index = match wall[0].facing {
            0 | 4 => (len - 1) / 2,
            _ => len / 2,
        };
        wall.iter().chain(rest).nth(index).unwrap().tile
    }

    let mut walls = run.chunk_by(|a, b| a.facing == b.facing);
    let wrap = match run {
        [first, .., last] if closed && first.facing == last.facing => walls.next_back(),
        _ => None,
    };
    let joined = wrap.map(|last| middle(last, walls.next().unwrap_or_default()));
    joined
        .into_iter()
        .chain(walls.map(|wall| middle(wall, &[])))
}

fn screen(camera: &Camera, zoo: &Zoo, (x, y): Corner, (lx, ly): Corner) -> Corner {
    let z = zoo
        .tile(x as u32, y as u32)
        .map_or(0, |t| crate::render::order::ground_height(t, lx, ly));
    let (px, py) = camera.placed((64 * x + lx, 64 * y + ly, z));
    let (cx, cy) = camera.centre();
    (
        (px - cx) as i32 + camera.size.0 / 2,
        (py - cy) as i32 + camera.size.1 / 2,
    )
}

#[derive(Clone, Copy)]
enum Action {
    Flip(Facing),
    Undo,
    Reset,
    Build,
}

#[derive(Clone, Copy)]
pub(super) enum Toolbar {
    Full,
    Compact,
}

impl Toolbar {
    fn scale(self) -> f32 {
        match self {
            Self::Full => 1.0,
            Self::Compact => 0.6,
        }
    }

    fn px(self, value: i32) -> i32 {
        (value as f32 * self.scale()).round() as i32
    }

    fn bounds(self, width: i32) -> Rect {
        Rect {
            left: width - self.px(608),
            right: width,
            top: 0,
            bottom: self.px(96),
        }
    }

    pub(super) fn contains(self, width: i32, (x, y): Corner) -> bool {
        let bar = self.bounds(width);
        (bar.left..bar.right).contains(&x) && (bar.top..bar.bottom).contains(&y)
    }

    fn buttons(self, width: i32, facing: Facing) -> [(Action, Rect); 4] {
        let button = |offset| Rect {
            left: width - self.px(offset + 40),
            right: width - self.px(offset - 40),
            top: self.px(10),
            bottom: self.px(90),
        };
        [
            (Action::Flip(facing), button(296)),
            (Action::Undo, button(216)),
            (Action::Reset, button(136)),
            (Action::Build, button(48)),
        ]
    }
}

impl App<'_> {
    pub fn use_compact_fence_toolbar(&mut self) {
        self.fence_bar = Toolbar::Compact;
    }

    pub(super) fn fence_tap(&mut self) {
        playing!(self, game, ui);
        let Some(plan) = &mut game.placing.fence_plan else {
            return;
        };
        let at = ui.pointer();
        let zoo = &game.world.zoo;
        if game.camera.tile_under(zoo, at).is_none() {
            return;
        }
        let (x, y, _) = game.camera.pick(zoo, at);
        let round = |v: i64| ((v + 32).div_euclid(64)) as i32;
        let corner = (round(x), round(y));
        let close = plan.stretches.len() >= 2
            && plan.posts.first().is_some_and(|&start| {
                let (a, b) = screen(&game.camera, zoo, start, (0, 0));
                corner == start || ((a - at.0) as f32).hypot((b - at.1) as f32) < 36.0
            });
        let Some(ty) = game.build.tool() else { return };
        plan.tap(corner, close, ty);
        self.aim_pending(false);
    }

    pub(super) fn fence_button(&mut self) -> bool {
        if self.modal() {
            return false;
        }
        let (Some(game), Some(ui)) = (&mut self.game, &self.ui) else {
            return false;
        };
        let Some(plan) = &mut game.placing.fence_plan else {
            return false;
        };
        let (x, y) = ui.pointer();
        let width = self.frame.width as i32;
        let Some((action, _)) = self
            .fence_bar
            .buttons(width, plan.facing)
            .into_iter()
            .find(|(_, r)| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y))
        else {
            return self.fence_bar.contains(width, (x, y));
        };
        match action {
            Action::Flip(facing) if !plan.stretches.is_empty() => {
                plan.facing = match facing {
                    Facing::Inward => Facing::Outward,
                    Facing::Outward => Facing::Inward,
                };
            }
            Action::Flip(_) => return true,
            Action::Undo => plan.undo(),
            Action::Reset => {
                *plan = Plan::new(self.fence_bar);
            }
            Action::Build => {
                self.aim_pending(false);
                let Some(game) = &mut self.game else {
                    return true;
                };
                let Some(plan) = game.placing.fence_plan.as_ref() else {
                    return true;
                };
                if !plan.valid(&game.placing.run) {
                    return true;
                }
                let continuation = plan
                    .posts
                    .last()
                    .copied()
                    .filter(|_| !plan.closed())
                    .map(|post| (post, plan.facing));
                game.world.begin();
                game.placing.fence_plan = None;
                let run = std::mem::take(&mut game.placing.run);
                self.buy(run, false);
                if let Some((post, facing)) = continuation
                    && let Some(game) = &mut self.game
                    && game.world.waiting().is_empty()
                    && let Some(plan) = &mut game.placing.fence_plan
                {
                    plan.posts.push(post);
                    plan.facing = facing;
                }
                return true;
            }
        }
        self.aim_pending(false);
        true
    }

    pub(super) fn fence_toolbar(&self) -> Option<Rect> {
        self.game.as_ref()?.placing.fence_plan.as_ref()?;
        (!self.modal()).then(|| self.fence_bar.bounds(self.frame.width as i32))
    }

    pub(super) fn paint_fence_plan(&mut self, bar: Rect) {
        playing!(self, game, ui);
        let Some(plan) = &mut game.placing.fence_plan else {
            return;
        };
        let frame = &mut self.frame;
        let width = frame.width as i32;
        let run = &game.placing.run;
        let closed = plan.closed();
        for (index, post) in plan.corners().enumerate() {
            let at = screen(&game.camera, &game.world.zoo, post, (0, 0));
            icons::post(frame, at, index == 0);
        }
        for tile in wall_tiles(run, closed) {
            icons::outline(frame, &game.camera, &game.world.zoo, tile);
        }
        let show_price = plan.valid(run);
        let size = self.fence_bar;
        let actions = size.buttons(width, plan.facing);
        let [(_, flip), _, (_, reset), (_, build)] = actions;
        let status = Rect {
            left: bar.left + size.px(24),
            right: flip.left - size.px(10),
            ..flip
        };
        icons::capsule(frame, status, false, size);
        icons::capsule(
            frame,
            Rect {
                right: reset.right,
                ..flip
            },
            false,
            size,
        );
        icons::capsule(frame, build, show_price, size);
        let top = Rect {
            bottom: if show_price {
                size.px(60)
            } else {
                status.bottom
            },
            ..status
        };
        if closed && show_price {
            let counts = [plan.area().abs().to_string(), run.len().to_string()];
            let widths = counts.each_ref().map(|s| plan.font.width(s.as_bytes()));
            let mut left = status.left + (status.width() - widths[0] - widths[1] - size.px(88)) / 2;
            for (i, count) in counts.iter().enumerate() {
                icons::count(frame, (left + size.px(14), size.px(35)), i == 0, size);
                left += size.px(36);
                let right = left + widths[i];
                paint_label(
                    frame,
                    &mut plan.font,
                    Rect { left, right, ..top },
                    count,
                    [255; 3],
                );
                left = right + size.px(16);
            }
        } else {
            let hint = plan.hint(run);
            paint_label(frame, &mut plan.font, top, &hint, [255; 3]);
        }
        if show_price {
            let price =
                Symbol::new(ui.string(SYMBOL)).text(place::run_amount(run).saturating_neg());
            paint_label(
                frame,
                &mut plan.font,
                Rect {
                    top: size.px(40),
                    ..status
                },
                &price,
                [255, 214, 94],
            );
        }
        for (action, r) in actions {
            let active = match action {
                Action::Flip(_) => !plan.stretches.is_empty(),
                Action::Build => show_price,
                _ => !plan.posts.is_empty(),
            };
            let center = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            icons::button(frame, center, action, active, size);
        }
    }
}

fn paint_label(frame: &mut Framebuffer, font: &mut Font, r: Rect, text: &str, color: [u8; 3]) {
    let rect = r.centred_line(font);
    draw(
        frame,
        font,
        rect,
        &to_cp1252(text),
        &Style {
            color,
            justify: Justify::Center,
            shadow: false,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closing_tap_shows_both_new_turns_and_undo_removes_them_together() {
        let mut plan = Plan::new(Toolbar::Full);
        plan.tap((10, 10), false, 0);
        plan.tap((11, 16), false, 0);
        plan.tap((14, 16), false, 1);
        plan.tap((10, 10), true, 2);
        assert_eq!(
            plan.corners().collect::<Vec<_>>(),
            [(10, 10), (10, 16), (14, 16), (14, 10)]
        );
        assert_eq!(plan.area().abs(), 24);
        let mut styles = Vec::new();
        plan.preview(|ty, _| {
            styles.push(ty);
            None
        });
        assert_eq!(styles, [vec![0; 6], vec![1; 4], vec![2; 10]].concat());
        plan.undo();
        assert!(!plan.closed());
        assert_eq!(plan.stretches.len(), 2);
        assert_eq!(
            plan.corners().collect::<Vec<_>>(),
            [(10, 10), (10, 16), (14, 16)]
        );
    }

    #[test]
    fn crossing_a_wall_leaves_the_previous_turn_in_place() {
        let mut plan = Plan::new(Toolbar::Full);
        for at in [(1, 1), (7, 1), (7, 5), (4, 5), (4, 0)] {
            plan.tap(at, false, 0);
        }
        assert!(plan.crossed);
        assert_eq!(plan.posts.last(), Some(&(4, 5)));
        plan.undo();
        assert_eq!(plan.posts.last(), Some(&(7, 5)));
    }
}
