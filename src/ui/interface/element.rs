//! What the scenarios do to elements by id: disable, hide, and read a row of a list.

use super::Interface;
use crate::ui::layout::{DISABLED, Dim, HIDDEN, Kind, LOCKED, NEVER_SHOWN, NOT_HIT, Pos, SELECTED};

impl Interface {
    /// Adds a button `id` with the look of the button `template`, `step` pixels below it, in its
    /// layout, with the words `text` and no tooltip; the caller resolves the tree again. `false`
    /// if there is no such template, or the id is taken.
    pub(crate) fn add_button_below(
        &mut self,
        template: i32,
        id: i32,
        text: &[u8],
        step: i32,
    ) -> bool {
        let Some(t) = self
            .tree
            .find(template)
            .filter(|_| self.tree.find(id).is_none())
        else {
            return false;
        };
        let Some(parent) = self.tree.elements[t].parent else {
            return false;
        };
        let new = self.tree.add_copy(t, id, parent, t);
        let e = &mut self.tree.elements[new];
        (e.x, e.y) = (Pos::Num(0), Pos::Num(step));
        (e.help_id, e.helps, e.text) = (Vec::new(), Vec::new(), Some(text.to_vec()));
        (e.action, e.target) = (0, 0);
        self.dirty = true;
        true
    }

    pub(crate) fn group_children(&mut self, parent: usize, id: i32) {
        let tree = &mut self.tree;
        let children = std::mem::take(&mut tree.elements[parent].children);
        let group = tree.add_copy(parent, id, parent, parent);
        for &child in &children {
            tree.elements[child].parent = Some(group);
        }
        let group = &mut tree.elements[group];
        (group.x, group.y) = (Pos::Left, Pos::Top);
        (group.dx, group.dy) = (Dim::Whole, Dim::Whole);
        group.children = children;
    }

    pub(crate) fn label_button(&mut self, button: usize, label: usize) {
        let Kind::Button(button) = &mut self.tree.elements[button].kind else {
            return;
        };
        button.label = Some(label);
        let e = &mut self.tree.elements[label];
        e.state |= NOT_HIT;
        let text = e.text.as_deref().unwrap_or_default();
        let (lines, _) = self.painter.text_lines(e, &self.strings, text);
        let height = self.painter.line_height(e, &self.strings) * lines as i32;
        if let Some(placed) = e.placed {
            e.y_border = ((placed.dy - height) / 2).max(0);
        }
    }

    /// Widens the button `id` (one added by [`Interface::add_button_below`], resolved) to hold its
    /// text on one line, about its middle: the others are not moved. Whether it
    /// changed; the caller resolves the tree again.
    pub(crate) fn widen_to_text(&mut self, id: i32) -> bool {
        let Interface {
            tree,
            painter,
            strings,
            ..
        } = self;
        let Some(i) = tree.find(id) else { return false };
        let e = &mut tree.elements[i];
        let (Some(text), Some(placed)) = (e.text.clone(), e.placed) else {
            return false;
        };
        let need = painter.text_width(e, &*strings, &text) + 2 * e.x_border + 4;
        let more = need - placed.dx;
        if more <= 0 {
            return false;
        }
        // A negative number counts from the far edge of the button above, which has the width
        // the copy had: that puts the new button's middle under the old middle.
        (e.dx, e.x) = (Dim::Num(need), Pos::Num(-(placed.dx + need) / 2));
        self.dirty = true;
        true
    }

    /// The width of `text` in the font of the element `e`.
    #[cfg(test)]
    pub(crate) fn text_width(&mut self, e: &crate::ui::layout::Element, text: &[u8]) -> i32 {
        let Interface {
            painter, strings, ..
        } = self;
        painter.text_width(e, &*strings, text)
    }

    /// The ordinary disable (`off`) or enable of the element `id`; whether it changed. Enabling a
    /// locked element does nothing. `false` for an element that does not exist.
    pub(crate) fn disable(&mut self, id: i32, off: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let was = self.tree.elements[i].state;
        self.flag(i, DISABLED, off);
        self.tree.elements[i].state != was
    }

    /// The scenario disable: locks and disables the element `id` unless it is locked, taking a
    /// selected radio member off its set; whether it changed. `false` for an element that does not
    /// exist.
    pub(crate) fn lock(&mut self, id: i32) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let state = self.tree.elements[i].state;
        if state & LOCKED != 0 {
            return false;
        }
        if state & SELECTED != 0 && !self.radio_members(i).is_empty() {
            self.radio_deselect_all(i);
        }
        self.flag(i, DISABLED | LOCKED, true);
        true
    }

    /// Whether the scenario holds the element `id` locked (see [`Interface::lock`]).
    pub(crate) fn locked(&self, id: i32) -> bool {
        (self.tree.find(id)).is_some_and(|i| self.tree.elements[i].state & LOCKED != 0)
    }

    /// Clears the lock and the disabled bit of the element `id`; with `only_locked` an element
    /// that is not locked is left as it is. Whether it changed.
    pub(crate) fn unlock(&mut self, id: i32, only_locked: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let was = self.tree.elements[i].state;
        if only_locked && was & LOCKED == 0 {
            return false;
        }
        self.flag(i, DISABLED | LOCKED, false);
        self.tree.elements[i].state != was
    }

    /// Hides (`hide`) or shows the element `id` on its own, a layout with what it holds; whether
    /// it changed. `false` for an element that does not exist.
    pub(crate) fn conceal(&mut self, id: i32, hide: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        if (self.tree.elements[i].state & HIDDEN != 0) == hide {
            return false;
        }
        match (&self.tree.elements[i].kind, hide) {
            (Kind::Layout, true) => self.hide_element(i),
            (Kind::Layout, false) => {
                self.show(id);
            }
            _ => self.flag(i, HIDDEN, hide),
        }
        true
    }

    /// Shows (`on`) or hides the element `id` by the program, as an element kept out of its layout
    /// by the never-shown flag: that flag goes with the hidden one, so the layout's own shows leave
    /// it alone and a hidden one is never hit. `false` for an element that does not exist.
    pub(crate) fn reveal(&mut self, id: i32, on: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        self.flag(i, HIDDEN | NEVER_SHOWN, !on);
        true
    }

    /// The text of row `row` of the list box `id`.
    pub(crate) fn row_text(&self, id: i32, row: usize) -> Option<&[u8]> {
        match &self.tree.elements[self.tree.find(id)?].kind {
            Kind::ListBox(list) => list.rows.rows.get(row).map(|r| r.text.as_slice()),
            _ => None,
        }
    }
}
