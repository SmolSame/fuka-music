//! The window of the mini player, which stays over every other one.
//!
//! Windows and X11 keep a pop-up window on top. Wayland lets no ordinary window do that, so there
//! it goes on the overlay layer, where a bar or a notification lives. A compositor without that
//! protocol, such as GNOME's, gets a small ordinary window, which the listener can pin from its
//! own menu.

use gpui::{
    App, AppContext as _, Bounds, Global, Pixels, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px,
};
use views::{MINI_SIZE, MiniPlayer};

/// How far the player keeps from the edges of the screen.
const MARGIN: Pixels = px(16.);

/// The corner of the screen the player stands in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Corner {
    #[default]
    BottomRight,
    BottomLeft,
    TopLeft,
    TopRight,
}

impl Corner {
    fn next(self) -> Self {
        match self {
            Self::BottomRight => Self::BottomLeft,
            Self::BottomLeft => Self::TopLeft,
            Self::TopLeft => Self::TopRight,
            Self::TopRight => Self::BottomRight,
        }
    }

    fn left(self) -> bool {
        matches!(self, Self::BottomLeft | Self::TopLeft)
    }

    fn top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }

    /// Where the player stands on a screen whose free area is `screen`.
    fn bounds(self, screen: Bounds<Pixels>) -> Bounds<Pixels> {
        let x = match self.left() {
            true => screen.left() + MARGIN,
            false => screen.right() - MINI_SIZE.width - MARGIN,
        };
        let y = match self.top() {
            true => screen.top() + MARGIN,
            false => screen.bottom() - MINI_SIZE.height - MARGIN,
        };
        Bounds::new(point(x, y), MINI_SIZE)
    }
}

/// The mini player's window, while it is open, and the corner it was last put in.
#[derive(Default)]
struct Mini {
    window: Option<WindowHandle<MiniPlayer>>,
    corner: Corner,
}

impl Global for Mini {}

/// Opens the mini player, or closes it when it is open.
pub fn toggle(cx: &mut App) {
    match shown(cx) {
        Some(window) => dismiss(window, cx),
        None => open(cx),
    }
}

fn shown(cx: &App) -> Option<WindowHandle<MiniPlayer>> {
    let window = cx.try_global::<Mini>()?.window?;
    cx.windows()
        .iter()
        .any(|open| open.window_id() == window.window_id())
        .then_some(window)
}

fn close(cx: &mut App) {
    if let Some(window) = shown(cx) {
        dismiss(window, cx);
    }
}

fn dismiss(window: WindowHandle<MiniPlayer>, cx: &mut App) {
    // a press on the window's own button is still inside its update
    cx.defer(move |cx| {
        window
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    });
}

/// Moves the player to the next corner. No platform moves such a window, so it opens again there.
fn turn(cx: &mut App) {
    let mini = cx.default_global::<Mini>();
    mini.corner = mini.corner.next();
    let before = shown(cx);
    open(cx);
    if let Some(before) = before {
        dismiss(before, cx);
    }
}

fn open(cx: &mut App) {
    let corner = cx.default_global::<Mini>().corner;
    let kinds = kinds(corner, cx);
    cx.spawn(async move |cx| {
        for kind in kinds {
            let opening = cx.update(|cx| {
                let options = options(kind, corner, cx);
                cx.open_window(options, view)
            });
            match opening.await {
                Ok(window) => {
                    cx.update(|cx| cx.default_global::<Mini>().window = Some(window));
                    return;
                }
                Err(error) => log::info!("mini: cannot open that kind of window: {error:#}"),
            }
        }
        log::warn!("mini: the mini player cannot open here");
    })
    .detach();
}

fn view(window: &mut gpui::Window, cx: &mut App) -> gpui::Entity<MiniPlayer> {
    use ui::ActiveTheme as _;
    window.set_rem_size(cx.theme().font_size);
    cx.new(|cx| {
        #[cfg(windows)]
        {
            // the corners follow the theme, and a screen of another scale
            shape(window, cx);
            cx.observe_global_in::<ui::Theme>(window, |_, window, cx| shape(window, cx))
                .detach();
            cx.observe_window_bounds(window, |_, window, cx| shape(window, cx))
                .detach();
        }
        MiniPlayer::new(crate::show_window, turn, close, window, cx)
    })
}

/// Cuts the window to the round shape the player draws. Windows shades the whole rectangle of a
/// see-through window and casts its shadow around it, which shows past the round corners.
#[cfg(windows)]
fn shape(window: &gpui::Window, cx: &App) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use ui::ActiveTheme as _;
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, CreateRoundRectRgn, DeleteObject, SetWindowRgn,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;

    let Ok(RawWindowHandle::Win32(handle)) =
        HasWindowHandle::window_handle(window).map(|handle| handle.as_raw())
    else {
        return;
    };
    let handle = handle.hwnd.get() as *mut std::ffi::c_void;
    let scale = window.scale_factor();
    let device = |length: Pixels| (f32::from(length) * scale).round() as i32;
    let round = device(views::mini_radius(cx.theme()) * 2.);
    for (attribute, value) in [
        (DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED),
        (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND),
    ] {
        // SAFETY: the handle is the live window's, and the value is the four bytes it is said to be.
        unsafe {
            DwmSetWindowAttribute(
                handle,
                attribute as u32,
                &value as *const _ as *const std::ffi::c_void,
                size_of_val(&value) as u32,
            );
        }
    }
    // A region counts from the corner of the whole window, and the player starts inside the
    // invisible border Windows keeps around it.
    let mut frame = RECT::default();
    let mut inner = POINT::default();
    // SAFETY: the handle is the live window's, and both are filled in before the calls return.
    unsafe {
        GetWindowRect(handle, &mut frame);
        ClientToScreen(handle, &mut inner);
    }
    let (left, top) = (inner.x - frame.left, inner.y - frame.top);
    // SAFETY: the region is fresh, and the window owns it once it takes it.
    unsafe {
        // a region leaves out its last row and column
        let region = CreateRoundRectRgn(
            left,
            top,
            left + device(MINI_SIZE.width) + 1,
            top + device(MINI_SIZE.height) + 1,
            round,
            round,
        );
        if SetWindowRgn(handle, region, 1) == 0 {
            log::warn!("mini: cannot round the window's corners");
            DeleteObject(region);
        }
    }
}

/// The kinds of window to try, the one that stays on top first.
#[cfg(target_os = "linux")]
fn kinds(corner: Corner, cx: &App) -> Vec<WindowKind> {
    use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};

    if cx.compositor_name() != "Wayland" {
        return vec![WindowKind::PopUp, WindowKind::Normal];
    }
    let side = match corner.left() {
        true => Anchor::LEFT,
        false => Anchor::RIGHT,
    };
    let edge = match corner.top() {
        true => Anchor::TOP,
        false => Anchor::BOTTOM,
    };
    vec![
        WindowKind::LayerShell(LayerShellOptions {
            namespace: "fuka-mini".to_owned(),
            layer: Layer::Overlay,
            anchor: side | edge,
            margin: Some((MARGIN, MARGIN, MARGIN, MARGIN)),
            // it never takes the keyboard from what the listener is doing
            keyboard_interactivity: KeyboardInteractivity::None,
            ..LayerShellOptions::default()
        }),
        WindowKind::Normal,
    ]
}

#[cfg(not(target_os = "linux"))]
fn kinds(_: Corner, _: &App) -> Vec<WindowKind> {
    vec![WindowKind::PopUp]
}

fn options(kind: WindowKind, corner: Corner, cx: &mut App) -> WindowOptions {
    // the screen the app is on, or the main one while the app is in the tray
    let display = crate::main_window(cx)
        .and_then(|window| window.update(cx, |_, window, cx| window.display(cx)).ok())
        .flatten()
        .or_else(|| cx.primary_display());
    let bounds = match &display {
        Some(display) => corner.bounds(display.visible_bounds()),
        None => Bounds::new(point(MARGIN, MARGIN), MINI_SIZE),
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: display.map(|display| display.id()),
        // its corners are round, so what is behind them shows
        window_background: WindowBackgroundAppearance::Transparent,
        titlebar: None,
        focus: false,
        kind,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        app_id: Some(crate::assets::app_id().into()),
        window_min_size: Some(MINI_SIZE),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn it_keeps_inside_the_screen_in_every_corner() {
        let screen = Bounds::new(point(px(100.), px(40.)), size(px(1920.), px(1040.)));
        let mut corner = Corner::default();
        for _ in 0..4 {
            let bounds = corner.bounds(screen);
            assert!(screen.contains(&bounds.origin));
            assert!(bounds.right() <= screen.right() && bounds.bottom() <= screen.bottom());
            corner = corner.next();
        }
        assert_eq!(corner, Corner::default());
    }
}
