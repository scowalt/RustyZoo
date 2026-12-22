//! The window and its renderer: the game size, the factor of the display scale, the lines that
//! tell how they came out.

use rustyzoo::config::Config;
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{Canvas, FRect, ScaleMode, Texture};
use sdl3::surface::Surface;
use sdl3::video::{Window, WindowFlags, WindowPos};

use super::size::{UiScale, clamp, game_size, ini_size, on_small_screen, plan};
use super::{display, fullscreen};
use crate::CliError;

/// An open window.
pub struct Screen {
    /// The enlarged picture that is smoothed to the window, kept while its size stays. It is
    /// declared before the canvas so that it is dropped first.
    big: Option<Texture<'static>>,
    pub canvas: Canvas<Window>,
    /// The game size, not the window's.
    pub size: (u32, u32),
    /// The interface scale, when the game follows the output (the enhanced profile): the picture
    /// is the game times the factor of this scale, not the largest that fits.
    pub ui: Option<UiScale>,
    /// The game is full screen (the camera's rules apply). It follows the last switch that the
    /// window accepted, and what the window reports on its own.
    pub fullscreen: bool,
    /// The window waits for a fit to the game size.
    fit: Fit,
    /// The picture cannot be smoothed: it was warned once, and the nearest copy is used from then on.
    no_smooth: bool,
    /// The display the settings hold for the next start.
    display: display::Saved,
    /// The area of the output the picture had at the last [`Screen::area_moved`].
    seen_area: Area,
    /// Whether the renderer accepted VSync (`SDL_SetRenderVSync(1)`).
    pub vsync: bool,
}

/// When the window is fitted to the game size: at once in a window, and when a full screen is
/// left if the game was resized in it.
#[derive(Default)]
struct Fit {
    waiting: bool,
}

impl Fit {
    /// The game was resized: whether to fit the window now.
    fn resized(&mut self, fullscreen: bool) -> bool {
        self.waiting |= fullscreen;
        !fullscreen
    }

    /// Whether the window is due a fit: it was waiting and is not in full screen any more.
    fn due(&mut self, fullscreen: bool) -> bool {
        !fullscreen && std::mem::take(&mut self.waiting)
    }
}

impl Screen {
    /// Copies the game picture to the window, centred on black, as large as it can be at its
    /// aspect ratio (see [`fullscreen::fit`]). It is enlarged by the whole factor with the nearest
    /// pixel, then smoothed to the rectangle if that is not a whole factor ("sharp bilinear");
    /// at the size the window opens with, it fills the window.
    pub fn copy(&mut self, texture: &Texture) -> Result<(), CliError> {
        let out = self.canvas.output_size()?;
        let (x, y, w, h) = self.rect(out);
        let inner = self.area(out).size();
        // At the interface scale a fractional factor is enlarged to the next whole one first.
        let k = match self.scale(inner) {
            Some(s) => (s.ceil() as u32).max(1),
            None => fullscreen::whole(inner, self.size),
        };
        self.canvas.set_draw_color(Color::RGB(0, 0, 0));
        self.canvas.clear();
        let to = FRect::new(x, y, w, h);
        let exact = (w, h) == ((self.size.0 * k) as f32, (self.size.1 * k) as f32);
        if k > 0 && !exact && !self.no_smooth {
            match self.smooth(texture, k, to) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    self.no_smooth = true;
                    self.big = None;
                    rustyzoo::logln!("rustyzoo: cannot smooth the picture: {e}");
                }
            }
        }
        Ok(self.canvas.copy(texture, None, to)?)
    }

    /// The interface scale on an output of `out` pixels, when the picture is placed by it.
    fn scale(&self, out: (u32, u32)) -> Option<f32> {
        let s = self.ui_scale(out)?.factor(out);
        fullscreen::scaled(out, self.size, s).map(|_| s)
    }

    /// The interface scale for an area of `area` pixels: the setting, but the largest one on a phone
    /// (iOS), where the screen is under 600 points high ([`on_small_screen`]).
    pub fn ui_scale(&self, area: (u32, u32)) -> Option<UiScale> {
        self.ui
            .map(|ui| ui_scale_of(ui, self.canvas.window(), area))
    }

    /// The size of a pixel of the game on the screen, in points of the window (to a hundredth):
    /// the interface scale or the whole factor, or what the fit gives in a full screen, over the
    /// pixel density. The cursor of the system is sized in points. 1 if the output is unknown.
    pub fn draw_scale(&self) -> f32 {
        let Ok(out) = self.canvas.output_size() else {
            return 1.0;
        };
        let w = self.rect(out).2 / self.size.0.max(1) as f32;
        (in_points(w, self.canvas.window().pixel_density()) * 100.0).round() / 100.0
    }

    /// Where the picture goes on an output of `out` pixels: in the safe area of the window.
    fn rect(&self, out: (u32, u32)) -> (f32, f32, f32, f32) {
        let area = self.area(out);
        let inner = area.size();
        let (x, y, w, h) = match self.scale(inner) {
            Some(s) => fullscreen::scaled(inner, self.size, s),
            None => None,
        }
        .unwrap_or_else(|| fullscreen::fit(inner, self.size));
        (x + area.0 as f32, y + area.1 as f32, w, h)
    }

    /// The part of an output of `out` pixels that the picture may use (see [`area_of`]).
    pub fn area(&self, out: (u32, u32)) -> Area {
        area_of(self.canvas.window(), out)
    }

    /// Whether the safe area is not what it was at the last call (the device was turned over, a
    /// foldable was folded or opened).
    pub fn area_moved(&mut self) -> bool {
        let Ok(out) = self.canvas.output_size() else {
            return false;
        };
        let now = self.area(out);
        moved(&mut self.seen_area, now)
    }

    /// Enlarges the game picture `k` times with the nearest pixel into the kept texture (made
    /// again when its size changes), and copies that to `to` with a linear filter.
    fn smooth(&mut self, texture: &Texture, k: u32, to: FRect) -> Result<(), String> {
        let want = (self.size.0 * k, self.size.1 * k);
        if self.big.as_ref().map(|b| (b.width(), b.height())) != Some(want) {
            self.big = None;
            let creator = self.canvas.texture_creator();
            let mut big = creator
                .create_texture_target(PixelFormat::RGBA32, want.0, want.1)
                .map_err(|e| e.to_string())?;
            big.set_scale_mode(ScaleMode::Linear);
            // SAFETY: the lifetime only ties a texture to its creator, which is a handle to this
            // canvas's renderer; the texture is a field of `Screen` declared before the canvas, so
            // it is destroyed while the renderer lives, and it is never handed out.
            self.big = Some(unsafe { std::mem::transmute::<Texture<'_>, Texture<'static>>(big) });
        }
        let big = self.big.as_mut().ok_or("no texture")?;
        let mut copied = Ok(());
        self.canvas
            .with_texture_canvas(big, |c| copied = c.copy(texture, None, None))
            .map_err(|e| e.to_string())?;
        copied.map_err(|e| e.to_string())?;
        self.canvas.copy(big, None, to).map_err(|e| e.to_string())
    }

    /// Asks the window to go to full screen or back; whether it was done. If it cannot, it
    /// stays as it is.
    pub fn request(&mut self, on: bool) -> bool {
        if on {
            // The switch is plain desktop full screen (no mode is ever set): the window's own
            // output, at its size; the log tells which one the window is on.
            let window = self.canvas.window();
            if let Some((name, mode)) = window
                .get_display()
                .ok()
                .and_then(|d| Some((d.get_name().ok()?, d.get_mode().ok()?)))
            {
                rustyzoo::logln!("rustyzoo: full screen on {name} {}x{}", mode.w, mode.h);
            }
        }
        let done = self.canvas.window_mut().set_fullscreen(on);
        if let Err(e) = &done {
            rustyzoo::logln!(
                "rustyzoo: cannot switch to {}: {e}",
                if on { "full screen" } else { "a window" }
            );
        }
        if done.is_ok() {
            self.grab(on);
        }
        done.is_ok()
    }

    /// Keeps the pointer in the window in full screen, so that it stops at the edge of the display
    /// (edge scrolling) instead of going on to a second display; it is let go in a window. A
    /// refusal only warns.
    pub fn grab(&mut self, on: bool) {
        if !self.canvas.window_mut().set_mouse_grab(on) && on {
            rustyzoo::logln!("rustyzoo: warning: the pointer cannot be kept in the window");
        }
    }

    /// Starts in full screen when the ini file says so (always on iOS, where the window is the whole
    /// screen); whether it did.
    pub fn start(&mut self, ini: &Config) -> bool {
        // An iOS window is the whole screen as it is. A full screen request would size it by the
        // display mode, which holds the screen as it was at the start (portrait on a phone).
        self.fullscreen =
            cfg!(target_os = "ios") || (super::size::ini_fullscreen(ini) && self.request(true));
        self.fullscreen
    }

    /// Gives the game another size (16.9 point 2): the window takes the new size times the factor
    /// of the display and is centred on the display the window is on. In full screen the picture is scaled
    /// to the display, so only the size changes, and the window is fitted when it is left
    /// ([`Screen::refit`]). Whether it was done; a failure warns and changes nothing.
    pub fn resize(&mut self, video: &sdl3::VideoSubsystem, size: (u32, u32)) -> bool {
        if size == self.size {
            return false;
        }
        if self.fit.resized(self.fullscreen)
            && let Err(e) = self.fit_window(video, size)
        {
            rustyzoo::logln!("rustyzoo: cannot resize to {}x{}: {e}", size.0, size.1);
            return false;
        }
        self.size = size;
        true
    }

    /// Fits the window to the game size once the window is back from a full screen in which the
    /// game was resized. A failure warns.
    pub fn refit(&mut self, video: &sdl3::VideoSubsystem) {
        if self.fit.due(self.fullscreen)
            && let Err(e) = self.fit_window(video, self.size)
        {
            rustyzoo::logln!("rustyzoo: cannot fit the window: {e}");
        }
    }

    fn fit_window(
        &mut self,
        video: &sdl3::VideoSubsystem,
        size: (u32, u32),
    ) -> Result<(), Box<dyn std::error::Error>> {
        let window = self.canvas.window_mut();
        let usable = on_display(window.get_display(), || video.get_primary_display())?
            .get_usable_bounds()?;
        let (_, want) = plan(
            size,
            window.display_scale(),
            window.pixel_density(),
            (usable.width(), usable.height()),
        );
        window.set_size(want.0, want.1)?;
        window.set_position(WindowPos::Centered, WindowPos::Centered);
        window.sync();
        Ok(())
    }

    /// Keeps the display the window is on in the settings, when it is not the one they hold: the
    /// next start opens there.
    pub fn remember_display(&mut self) {
        let Ok(on) = self.canvas.window().get_display() else {
            return;
        };
        let now = display::Saved {
            id: Some(on.to_ll().0),
            name: on.get_name().ok(),
        };
        if self.display != now {
            self.display = now;
            display::remember(&on);
        }
    }

    /// The rectangle `game` (pixels of the game) in points of the window, for the system's
    /// on-screen keyboard; `None` when it is not in the window or the output is unknown.
    pub fn window_area(&self, game: (i32, i32, i32, i32)) -> Option<(i32, i32, i32, i32)> {
        let out = self.canvas.output_size().ok()?;
        fullscreen::window_rect(
            game,
            self.canvas.window().size(),
            out,
            self.rect(out),
            self.size,
        )
    }

    /// The pixel of the game under the cursor at `at`, in points of the window.
    pub fn pointer(&self, at: (f32, f32)) -> Result<(i32, i32), CliError> {
        let out = self.canvas.output_size()?;
        Ok(fullscreen::pointer(
            at,
            self.canvas.window().size(),
            out,
            self.rect(out),
            self.size,
        ))
    }

    /// Game pixels per window point along each axis, for 1:1 touch panning.
    pub fn pan_scale(&self) -> Result<(f32, f32), CliError> {
        let out = self.canvas.output_size()?;
        Ok(fullscreen::pan_scale(
            self.canvas.window().size(),
            out,
            self.rect(out),
            self.size,
        ))
    }
}

/// A part of the output: left, top, width and height in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area(pub u32, pub u32, pub u32, pub u32);

impl Area {
    pub fn size(self) -> (u32, u32) {
        (self.2, self.3)
    }
}

/// Notes `now` as the area last seen; whether it differs from the one before.
fn moved(seen: &mut Area, now: Area) -> bool {
    std::mem::replace(seen, now) != now
}

/// `ui` for the window `window` and the `area` of its output: on a phone, [`on_small_screen`].
fn ui_scale_of(ui: UiScale, window: &Window, area: (u32, u32)) -> UiScale {
    if cfg!(target_os = "ios") {
        on_small_screen(ui, area, window.pixel_density())
    } else {
        ui
    }
}

/// The part of the output of `window` (`out` pixels) that the game uses: the safe area of the
/// window on iOS, where a notch, rounded corners and the home bar hide a part of the screen, and
/// the whole output elsewhere.
pub(crate) fn area_of(window: &Window, out: (u32, u32)) -> Area {
    let whole = Area(0, 0, out.0, out.1);
    if !cfg!(target_os = "ios") {
        return whole;
    }
    let safe = window
        .safe_area()
        .map(|r| (r.x(), r.y(), r.width() as i32, r.height() as i32));
    let area = match safe {
        Ok(safe) => {
            let (x, y, w, h) = fullscreen::safe_pixels(safe, window.size(), out);
            Area(x, y, w, h)
        }
        Err(_) => whole,
    };
    debug_area(window, out, safe.ok(), area);
    area
}

/// Whether `RUSTYZOO_DEBUG` is set.
fn debug() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RUSTYZOO_DEBUG").is_some())
}

/// Asks for the picture again when the system makes the app active ([`watch`]), as the focus does on
/// a computer (see [`moves_picture`](super::events::moves_picture)), and with `RUSTYZOO_DEBUG` set
/// writes when it becomes active or inactive.
pub(crate) fn watch_app() {
    watch(|what| {
        if debug() {
            eprintln!("rustyzoo: debug: {} ms app {what}", sdl3::timer::ticks());
        }
    });
}

/// Gives `tell` what the system says of the app (iOS only), until SDL ends, and queues an exposure
/// when the app becomes active, which also wakes a loop that waits. SDL never queues the events of
/// the app: only a watch hears them, inside SDL's own work, where nothing is drawn. A second call
/// with the same `tell` changes nothing.
fn watch(tell: fn(&str)) {
    use sdl3::sys::events as sys;
    unsafe extern "C" fn heard(tell: *mut std::ffi::c_void, event: *mut sys::SDL_Event) -> bool {
        // SAFETY: SDL passes the function given below, and an event that lives for the call.
        let (tell, kind) = unsafe {
            let tell = std::mem::transmute::<*mut std::ffi::c_void, fn(&str)>(tell);
            (tell, sys::SDL_EventType((*event).r#type))
        };
        match kind {
            sys::SDL_EVENT_WILL_ENTER_BACKGROUND => tell("inactive"),
            sys::SDL_EVENT_DID_ENTER_BACKGROUND => tell("in the background"),
            sys::SDL_EVENT_WILL_ENTER_FOREGROUND => tell("leaves the background"),
            sys::SDL_EVENT_DID_ENTER_FOREGROUND => {
                tell("active");
                let mut exposed = sys::SDL_Event {
                    window: sys::SDL_WindowEvent {
                        r#type: sys::SDL_EVENT_WINDOW_EXPOSED,
                        ..Default::default()
                    },
                };
                // SAFETY: SDL copies the event. A full queue only loses this exposure.
                unsafe { sys::SDL_PushEvent(&mut exposed) };
            }
            _ => {}
        }
        true
    }
    let tell = tell as *mut std::ffi::c_void;
    // SAFETY: the callback is a function of the program, and so is what it is given.
    unsafe {
        sys::SDL_RemoveEventWatch(Some(heard), tell);
        sys::SDL_AddEventWatch(Some(heard), tell);
    }
}

/// With `RUSTYZOO_DEBUG` set, writes what the area was made from each time it changes.
fn debug_area(window: &Window, out: (u32, u32), safe: Option<(i32, i32, i32, i32)>, area: Area) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    if !debug() {
        return;
    }
    let line = area_line(window, out, safe, area);
    if let Ok(mut last) = LAST.lock()
        && *last != line
    {
        eprintln!("rustyzoo: debug: {} ms {line}", sdl3::timer::ticks());
        *last = line;
    }
}

/// What the area was made from, and the state of the window: on iOS only the game's is
/// `BORDERLESS`, and SDL drops the pictures of one that is `HIDDEN` or `MINIMIZED`.
fn area_line(
    window: &Window,
    out: (u32, u32),
    safe: Option<(i32, i32, i32, i32)>,
    area: Area,
) -> String {
    let told = WindowFlags::BORDERLESS
        | WindowFlags::HIDDEN
        | WindowFlags::MINIMIZED
        | WindowFlags::INPUT_FOCUS;
    format!(
        "window {:?} pixels {:?} output {out:?} safe {safe:?} density {} scale {} area {area:?} {:?}",
        window.size(),
        window.size_in_pixels(),
        window.pixel_density(),
        window.display_scale(),
        WindowFlags::from(window.window_flags()) & told,
    )
}

/// The display the window is on, or the one from `primary` when it does not say (no window yet on
/// the display, or a platform that does not tell): the window is sized for the screen it is on.
fn on_display<T, E>(window: Result<T, E>, primary: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    window.or_else(|_| primary())
}

/// A factor in output pixels as a factor in points of a window of pixel density `density`; a
/// density that is not a positive number counts as 1.
fn in_points(factor: f32, density: f32) -> f32 {
    let density = if density.is_finite() && density > 0.0 {
        density
    } else {
        1.0
    };
    factor / density
}

/// The desktop of the display the window is on: width, height and bits per pixel (ui layout 16.3).
pub fn desktop(screen: &Screen, video: &sdl3::VideoSubsystem) -> Option<rustyzoo::app::Display> {
    let display = on_display(screen.canvas.window().get_display(), || {
        video.get_primary_display()
    });
    let mode = display.ok()?.get_mode().ok()?;
    Some((mode.w, mode.h, i32::from(mode.format.bits_per_pixel())))
}

/// Opens the window for the game size `size` (the ini file's, cut to the display, when `None`).
/// When the game follows the window (the enhanced profile, `ui` is its interface scale), the window
/// has that size in pixels whatever the display scale: the game takes the size of the output
/// divided by the scale, not the other way round.
pub fn open(
    video: &sdl3::VideoSubsystem,
    ini: &Config,
    size: Option<(u32, u32)>,
    ui: Option<UiScale>,
) -> Result<Screen, CliError> {
    watch_app();
    let saved = display::Saved::from_ini(ini);
    let (display, usable) = display::pick(video, &saved)?;
    // The scale of the display, before there is a window: its content scale and pixel density.
    let density = display.get_mode().map_or(1.0, |m| m.pixel_density);
    let scale = display.get_content_scale().unwrap_or(1.0) * density;
    let follows = ui.is_some();
    let scale = if follows { 1.0 } else { scale };
    // `--size` is not cut, but the factor still gives way when the window does not fit.
    let size = size.unwrap_or_else(|| {
        let pixels = |n: u32| (n as f32 * density) as u32;
        clamp(ini_size(ini), (pixels(usable.0), pixels(usable.1)))
    });
    let (k, want) = plan(size, scale, density, usable);
    let mut builder = video.window("RustyZoo", want.0, want.1);
    // Centred on that display where a window can be placed (not on Wayland, where the
    // compositor chooses).
    display::place(&mut builder, Some(&display));
    // On iOS a borderless window hides the status bar and defers the edge gestures, as a full
    // screen one does, without the display mode request that left a portrait size on a phone.
    if cfg!(target_os = "ios") {
        builder.borderless();
    }
    let mut window = builder
        .high_pixel_density()
        // The maximise button, which goes to full screen, needs a resizable window.
        .resizable()
        .build()?;
    set_icon(&mut window);
    let canvas = sdl3::render::create_renderer(window, None)?;
    // Sync presents to the display refresh so smooth camera panning never tears or outruns vsync.
    // SAFETY: `canvas.raw()` is the live SDL_Renderer owned by `canvas`.
    let vsync = unsafe { sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), 1) };
    // The game keeps its size; the window may come out another size. Read once the renderer is
    // there: on a phone the window only turns to landscape when it has one.
    let window = canvas.window();
    let points = window.size();
    let pixels = window.size_in_pixels();
    let (scale, density) = (window.display_scale(), window.pixel_density());
    let output = canvas.output_size()?;
    // The game follows the window from the start: its size is in the log header.
    let seen_area = area_of(canvas.window(), output);
    let ui_now = ui.map(|ui| ui_scale_of(ui, canvas.window(), seen_area.size()));
    let size = ui_now.map_or(size, |ui| game_size(seen_area.size(), ui));
    println!("game {}x{} factor {k}", size.0, size.1);
    println!(
        "window {}x{} pixels {}x{} output {}x{}",
        points.0, points.1, pixels.0, pixels.1, output.0, output.1
    );
    println!("display scale {scale} pixel density {density}");
    if output != pixels {
        let mismatch = format!("the output is {output:?} but the window has {pixels:?} pixels");
        // A phone is still turning to landscape when the window opens, and a foldable changes
        // size: the two agree again at the next event, and the area is the whole output until then.
        if !cfg!(target_os = "ios") {
            return Err(mismatch.into());
        }
        rustyzoo::logln!("rustyzoo: warning: {mismatch}");
    }
    // At a fractional scale the window may have an odd pixel more, left as a border.
    if !follows && fullscreen::whole(pixels, size) != k {
        rustyzoo::logln!("rustyzoo: the window has {pixels:?} pixels, not the game size times {k}");
    }
    Ok(Screen {
        big: None,
        canvas,
        size,
        ui,
        fullscreen: false,
        fit: Fit::default(),
        no_smooth: false,
        seen_area,
        display: saved,
        vsync,
    })
}

/// The application icon, the native 32 pixel drawing (packaging/icon).
const ICON: &[u8] = include_bytes!("../../packaging/icon/png/rustyzoo-32.png");

/// The 32 by 32 RGBA pixels of the icon.
pub(crate) fn icon_pixels() -> Result<(u32, Vec<u8>), png::DecodingError> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(ICON)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut pixels)?;
    pixels.truncate(info.buffer_size());
    Ok((info.width, pixels))
}

/// Gives the window the application icon; a failure only prints a warning. The web page has its
/// own icon (`web/index.html`): SDL's, a blob link made at each call, is revoked before the browser
/// has read it and the request fails.
pub(crate) fn set_icon(window: &mut Window) {
    if cfg!(target_os = "emscripten") {
        return;
    }
    let made = icon_pixels()
        .map_err(|e| e.to_string())
        .and_then(|(side, mut rgba)| {
            let surface = Surface::from_data(&mut rgba, side, side, side * 4, PixelFormat::RGBA32)
                .map_err(|e| e.to_string())?;
            window.set_icon(surface);
            Ok(())
        });
    if let Err(e) = made {
        rustyzoo::logln!("rustyzoo: warning: window icon: {e}");
    }
}

#[cfg(test)]
pub mod tests {
    /// A screen on the dummy driver, never a real display.
    #[cfg(not(target_os = "macos"))] // SDL video needs the main thread there
    pub fn dummy() -> (
        std::sync::MutexGuard<'static, ()>,
        sdl3::Sdl,
        sdl3::VideoSubsystem,
    ) {
        // One SDL at a time: the tests run in parallel threads.
        let guard = crate::window::pad::tests::SDL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        assert!(sdl3::hint::set_with_priority(
            "SDL_VIDEO_DRIVER",
            "dummy",
            &sdl3::hint::Hint::Override
        ));
        let sdl = sdl3::init().unwrap();
        let video = sdl.video().unwrap();
        (guard, sdl, video)
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_pointer_is_kept_in_the_window_in_full_screen_only() {
        let (_guard, _sdl, video) = dummy();
        let mut screen = super::open(&video, &Config::default(), Some((640, 480)), None)
            .ok()
            .unwrap();
        assert!(!screen.canvas.window().mouse_grab());
        assert!(screen.request(true));
        assert!(screen.canvas.window().mouse_grab());
        assert!(screen.request(false));
        assert!(!screen.canvas.window().mouse_grab());
        // A switch the window manager made is followed by the same call.
        screen.grab(true);
        assert!(screen.canvas.window().mouse_grab());
        screen.grab(false);
        assert!(!screen.canvas.window().mouse_grab());
    }

    /// The launcher and the game have the same size on iOS: the line tells their windows apart.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_debug_line_tells_the_window_of_the_game_and_whether_it_is_shown() {
        let (_guard, _sdl, video) = dummy();
        let line = |window: &Window| area_line(window, (640, 480), None, Area(0, 0, 640, 480));
        let launcher = video.window("a", 640, 480).build().unwrap();
        let mut game = video.window("b", 640, 480).borderless().build().unwrap();
        assert_ne!(line(&launcher), line(&game));
        assert!(line(&game).contains("BORDERLESS") && !line(&launcher).contains("BORDERLESS"));
        assert!(!line(&game).contains("HIDDEN"), "{}", line(&game));
        game.hide();
        assert!(line(&game).contains("HIDDEN"), "{}", line(&game));
    }

    /// SDL queues none of these events: they reach the watch alone, once each.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_app_made_active_or_inactive_is_told_once_though_it_is_never_queued() {
        use sdl3::sys::system as sys;
        static TOLD: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let (_guard, sdl, _video) = dummy();
        let mut pump = sdl.event_pump().unwrap();
        for _ in 0..2 {
            watch(|what| TOLD.lock().unwrap().push(what.into()));
        }
        // SAFETY: the calls take nothing, and SDL's video is up.
        unsafe {
            sys::SDL_OnApplicationWillEnterBackground();
            sys::SDL_OnApplicationDidEnterForeground();
        }
        assert_eq!(*TOLD.lock().unwrap(), ["inactive", "active"]);
        let queued = |e| matches!(e, sdl3::event::Event::AppDidEnterForeground { .. });
        assert!(!pump.poll_iter().any(queued));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_start_in_full_screen_keeps_the_pointer_in_the_window() {
        let (_guard, _sdl, video) = dummy();
        for (value, full) in [
            ("1", true),
            ("0", false),
            ("-1", true),
            ("999999999999", true),
            ("x", false),
        ] {
            let ini = Config::parse(format!("[user]\nfullscreen={value}\n").as_bytes()).unwrap();
            let mut screen = super::open(&video, &ini, Some((640, 480)), None)
                .ok()
                .unwrap();
            assert_eq!(screen.start(&ini), full, "{value}");
            assert_eq!(screen.fullscreen, full, "{value}");
            assert_eq!(screen.canvas.window().mouse_grab(), full, "{value}");
        }
        // Missing: a window.
        let ini = Config::default();
        let mut screen = super::open(&video, &ini, Some((640, 480)), None)
            .ok()
            .unwrap();
        assert!(!screen.start(&ini) && !screen.canvas.window().mouse_grab());
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_window_opens_on_the_saved_display_else_the_primary_one() {
        let (_guard, _sdl, video) = dummy();
        let primary = video.get_primary_display().unwrap().to_ll().0;
        for (saved, shown) in [
            (primary.to_string(), primary),
            ("987654".into(), primary),
            ("0".into(), primary),
            ("-4".into(), primary),
            ("x".into(), primary),
        ] {
            let ini = Config::parse(format!("[user]\ndisplay={saved}\n").as_bytes()).unwrap();
            let screen = super::open(&video, &ini, Some((640, 480)), None)
                .ok()
                .unwrap();
            let on = screen.canvas.window().get_display().unwrap().to_ll().0;
            assert_eq!(on, shown, "{saved}");
        }
    }

    #[test]
    fn the_cursor_factor_is_in_points_of_the_window() {
        for (factor, density, want) in [
            (2.0, 1.0, 2.0),
            (2.0, 2.0, 1.0),
            (2.75, 2.0, 1.375),
            (1.75, 1.0, 1.75),
            (2.0, 0.0, 2.0),
            (2.0, -1.0, 2.0),
            (2.0, f32::NAN, 2.0),
            (2.0, f32::INFINITY, 2.0),
        ] {
            assert_eq!(
                super::in_points(factor, density),
                want,
                "{factor} {density}"
            );
        }
    }

    use super::*;

    /// A turn or a fold changes the area once: the frame is drawn again once, not at each call.
    #[test]
    fn a_change_of_area_is_told_once() {
        let a = Area(0, 0, 2034, 1398);
        let b = Area(186, 0, 2250, 1143);
        let mut seen = a;
        assert!(!moved(&mut seen, a), "nothing moved");
        assert!(moved(&mut seen, b), "unfolded");
        assert!(!moved(&mut seen, b), "told once");
        assert!(moved(&mut seen, a), "folded again");
        assert_eq!(seen, a);
        // An area of no size is a change like another, and never a panic.
        assert!(moved(&mut seen, Area(0, 0, 0, 0)));
    }

    /// The window's display wins; the primary one stands in when the window has none.
    #[test]
    fn the_window_is_sized_for_the_display_it_is_on() {
        assert_eq!(on_display(Ok::<_, &str>(2), || Ok(1)), Ok(2));
        assert_eq!(on_display(Err("none"), || Ok(1)), Ok(1));
        assert_eq!(
            on_display(Err::<i32, _>("none"), || Err("no primary")),
            Err("no primary")
        );
    }

    /// The embedded icon is a 32 by 32 picture with a clear corner and a drawn centre.
    #[test]
    fn the_icon_decodes_to_32_square_rgba() {
        let (side, pixels) = icon_pixels().unwrap();
        assert_eq!((side, pixels.len()), (32, 32 * 32 * 4));
        assert_eq!(pixels[3], 0, "corner is transparent");
        assert_eq!(pixels[(16 * 32 + 16) * 4 + 3], 255, "centre is drawn");
    }

    /// A game resized in full screen sizes the window for the way back (16.9 point 2): nothing
    /// at the resize, one fit when the window is back, none after.
    #[test]
    fn a_resize_in_full_screen_fits_the_window_when_it_is_left() {
        let mut fit = Fit::default();
        assert!(!fit.resized(true), "no window to size in full screen");
        assert!(!fit.due(true), "still full screen");
        assert!(fit.due(false), "back in a window");
        assert!(!fit.due(false), "once");
        assert!(
            fit.resized(false) && !fit.due(false),
            "in a window: at once"
        );
    }
}
