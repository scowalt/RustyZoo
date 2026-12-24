//! The drawing helpers of the launcher: its fonts, the bevelled panels, buttons and boxes.
//!
//! Places are in launcher pixels, `W` across. A picture wider than `W` (a high density window)
//! is the same drawing scaled: each launcher pixel fills its share of the picture and the text is
//! drawn with its fonts scaled alike, so it stays sharp.

use std::ops::Deref;

use rustyzoo::Framebuffer;
use rustyzoo::text::{Font, Justify, Rect, Style, draw, to_cp1252};

use super::{FIELD, INK, LEAF, Rgb, SAND, W, WOOD};

/// The fonts of the launcher, always smoothed (they are not the original's interface), Liberation Sans at pixel sizes 21, 16, 13, 12 and 11.
pub(crate) struct Fonts {
    pub(crate) title: Face,
    pub(crate) play: Face,
    pub(crate) bold: Face,
    pub(crate) body: Face,
    pub(crate) note: Face,
}

impl Fonts {
    pub(crate) fn new() -> Fonts {
        let face = |name, size| Face {
            font: Font::request(name, size).smoothed(),
            drawn: None,
        };
        Fonts {
            title: face("Arial Bold", "16"),
            play: face("Arial Bold", "12"),
            bold: face("Arial Bold", "10"),
            body: face("Arial", "9"),
            note: face("Arial", "8"),
        }
    }
}

/// One font of the launcher: the font its layout measures with, and the same face at the scale
/// of the last picture drawn.
pub(crate) struct Face {
    font: Font,
    drawn: Option<Font>,
}

impl Deref for Face {
    type Target = Font;

    fn deref(&self) -> &Font {
        &self.font
    }
}

impl Face {
    /// The font that draws into `fb`: the layout font scaled as `fb` is.
    pub(crate) fn at(&mut self, fb: &Framebuffer) -> &mut Font {
        let ppem = (self.font.ppem() * fb.width + W as u32 / 2) / W as u32;
        if ppem == self.font.ppem() {
            return &mut self.font;
        }
        if self.drawn.as_ref().is_none_or(|font| font.ppem() != ppem) {
            self.drawn = Some(self.font.resized(ppem));
        }
        self.drawn.as_mut().unwrap_or(&mut self.font)
    }
}

/// The launcher coordinate `v` in the pixels of `fb`.
pub(crate) fn px(fb: &Framebuffer, v: i32) -> i32 {
    (i64::from(v) * i64::from(fb.width)).div_euclid(i64::from(W)) as i32
}

/// The size of the picture of a window `pixels` wide that shows a drawing `h` launcher pixels
/// high: the window's width, from 1 to 8 times `W`, and the height in proportion.
pub(crate) fn picture_size(pixels: u32, h: i32) -> (u32, u32) {
    let w = pixels.clamp(W as u32, W as u32 * 8);
    (w, (h.max(1) as u32 * w).div_ceil(W as u32))
}

/// `text` cut at the start to `width` pixels of `font`, with "..." in front when cut.
pub(crate) fn fit(font: &Font, text: &str, width: i32) -> Vec<u8> {
    let bytes = to_cp1252(text);
    if font.width(&bytes) <= width {
        return bytes;
    }
    (1..bytes.len())
        .map(|cut| [b"...".as_slice(), &bytes[cut..]].concat())
        .find(|short| font.width(short) <= width)
        .unwrap_or_default()
}

/// A box with its `label`, ticked or not, in the rectangle `[l, t, r, b]`.
pub(crate) fn checkbox(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    [l, t, _, b]: [i32; 4],
    (label, on, ink): (&[u8], bool, Rgb),
) {
    let top = (t + b) / 2 - 6;
    bevel(fb, [l, top, l + 12, top + 12], [FIELD, SAND[2], SAND[1]], 1);
    if on {
        line(fb, (l + 3, top + 6), (l + 5, top + 9), INK);
        line(fb, (l + 5, top + 9), (l + 9, top + 3), INK);
        line(fb, (l + 4, top + 6), (l + 6, top + 9), INK);
        line(fb, (l + 6, top + 9), (l + 10, top + 3), INK);
    }
    let label_at = (&mut fonts.body, l + 20, W, top + 6);
    write(fb, label_at, label, ink, Justify::Left);
}

/// Paints the launcher pixel `(x, y)`: its share of the picture.
pub(crate) fn set(fb: &mut Framebuffer, x: i32, y: i32, [r, g, b]: Rgb) {
    if !(0..W).contains(&x) || y < 0 {
        return;
    }
    let width = fb.width as usize;
    for py in px(fb, y)..px(fb, y + 1) {
        for px in px(fb, x)..px(fb, x + 1) {
            let at = (py as usize * width + px as usize) * 4;
            if let Some(pixel) = fb.pixels.get_mut(at..at + 4) {
                pixel.copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
}

pub(crate) fn line(fb: &mut Framebuffer, (x0, y0): (i32, i32), (x1, y1): (i32, i32), colour: Rgb) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=steps {
        let at = |a: i32, b: i32| a + ((b - a) * i * 2 + steps) / (steps * 2);
        set(fb, at(x0, x1), at(y0, y1), colour);
    }
}

/// A filled rectangle with `width` pixels of light top and left edges and dark bottom and right
/// ones; `[face, light, dark]`.
pub(crate) fn bevel(
    fb: &mut Framebuffer,
    [l, t, r, b]: [i32; 4],
    [face, light, dark]: [Rgb; 3],
    width: i32,
) {
    for y in t..=b {
        for x in l..=r {
            set(fb, x, y, face);
        }
    }
    for i in 0..width {
        line(fb, (l + i, t + i), (r - i, t + i), light);
        line(fb, (l + i, t + i), (l + i, b - i), light);
        line(fb, (l + i, b - i), (r - i, b - i), dark);
        line(fb, (r - i, t + i), (r - i, b - i), dark);
    }
}

/// How a button is drawn: at rest, lit under the pointer, or pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Look {
    #[default]
    Rest,
    Hover,
    Pressed,
}

/// `c` moved toward `to` by `num` out of 16.
fn mix(c: Rgb, to: u8, num: i32) -> Rgb {
    blend(c, [to; 3], num)
}

/// `c` moved toward the colour `to` by `num` out of 16.
pub(super) fn blend(c: Rgb, to: Rgb, num: i32) -> Rgb {
    let step = |i: usize| i32::from(c[i]) + (i32::from(to[i]) - i32::from(c[i])) * num / 16;
    [0, 1, 2].map(|i| step(i) as u8)
}

/// The colours `[face, light, dark]` of a button in `look`, and how far its text moves: lit is
/// a lighter face, pressed a darker one with the bevel turned inward and the text one pixel
/// down and right.
pub(crate) fn looks([face, light, dark]: [Rgb; 3], look: Look) -> ([Rgb; 3], i32) {
    match look {
        Look::Rest => ([face, light, dark], 0),
        Look::Hover => ([mix(face, 255, 3), light, dark], 0),
        Look::Pressed => ([mix(face, 0, 3), dark, light], 1),
    }
}

pub(crate) fn button(
    fb: &mut Framebuffer,
    font: &mut Face,
    [l, t, r, b]: [i32; 4],
    text: &[u8],
    colours: [Rgb; 3],
    ink: Rgb,
    look: Look,
) {
    let [l0, t0, r0, b0] = [l - 1, t - 1, r + 1, b + 1];
    for (from, to) in [
        ((l0, t0), (r0, t0)),
        ((l0, b0), (r0, b0)),
        ((l0, t0), (l0, b0)),
        ((r0, t0), (r0, b0)),
    ] {
        line(fb, from, to, WOOD[2]);
    }
    let (colours, shift) = looks(colours, look);
    bevel(fb, [l, t, r, b], colours, 2);
    write(
        fb,
        (font, l + shift, r + 1 + shift, (t + b) / 2 + shift),
        text,
        ink,
        Justify::Center,
    );
}

/// A disc of diameter `d` in the square at `(x, y)`, its edge in `edge`.
pub(crate) fn disc(fb: &mut Framebuffer, x: i32, y: i32, d: i32, fill: Rgb, edge: Rgb) {
    let r2 = d * d; // radius squared, in halves of a pixel squared times 4
    for py in 0..d {
        for px in 0..d {
            let (dx, dy) = (2 * px + 1 - d, 2 * py + 1 - d);
            let dist = dx * dx + dy * dy;
            if dist <= r2 {
                let rim = dist > (d - 2) * (d - 2);
                set(fb, x + px, y + py, if rim { edge } else { fill });
            }
        }
    }
}

pub(super) fn radio(fb: &mut Framebuffer, x: i32, y: i32, on: bool) {
    disc(fb, x, y, 13, FIELD, SAND[2]);
    // The upper half of the rim is darker, as if sunk.
    for py in 0..6 {
        for px in 0..13 {
            let (dx, dy) = (2 * px - 12, 2 * py - 12);
            let dist = dx * dx + dy * dy;
            if dist <= 169 && dist > 121 {
                set(fb, x + px, y + py, WOOD[2]);
            }
        }
    }
    if on {
        disc(fb, x + 3, y + 3, 7, LEAF[2], LEAF[2]);
    }
}

/// The application icon with its top left corner at `(x, y)`, its transparent pixels left out.
pub(crate) fn icon(fb: &mut Framebuffer, x: i32, y: i32) {
    let Ok((side, rgba)) = crate::window::icon_pixels() else {
        return;
    };
    for (n, p) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let (px, py) = ((n as u32 % side) as i32, (n as u32 / side) as i32);
        if p[3] >= 128 {
            set(fb, x + px, y + py, [p[0], p[1], p[2]]);
        }
    }
}

/// One line of `text` with `face`, between `left` and `right`, centred on the row `mid`.
pub(crate) fn write(
    fb: &mut Framebuffer,
    (face, left, right, mid): (&mut Face, i32, i32, i32),
    text: &[u8],
    color: Rgb,
    justify: Justify,
) {
    let font = face.at(fb);
    let top = px(fb, mid) - font.line_height() / 2;
    let rect = Rect {
        left: px(fb, left),
        top,
        right: px(fb, right),
        bottom: top + font.line_height(),
    };
    let style = Style {
        color,
        justify,
        shadow: false,
    };
    draw(fb, font, rect, text, &style);
}
