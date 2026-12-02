//! Touch affordances shared by every interactive element.

use std::sync::OnceLock;

use gpui::prelude::*;
use gpui::{App, MouseButton, Pixels, Point, Size, Window, px, size};

/// Whether controls should keep their touch sizes regardless of the last input device.
pub fn touch_layout() -> bool {
    cfg!(target_os = "android") || phone_size().is_some()
}

/// Whether touch affordances apply, from the last input or desktop phone mode.
pub fn touch_first(window: &Window) -> bool {
    phone_size().is_some() || window.last_input_was_touch()
}

/// The window size `SONORA_PHONE=390x844` asks for. Debug builds only, and read once.
pub fn phone_size() -> Option<Size<Pixels>> {
    static PHONE: OnceLock<Option<Size<Pixels>>> = OnceLock::new();
    *PHONE.get_or_init(|| match cfg!(debug_assertions) {
        true => std::env::var("SONORA_PHONE")
            .ok()
            .and_then(|value| parse_phone(&value)),
        false => None,
    })
}

/// An element with a secondary action, the one a context menu hangs from.
pub trait Secondary: InteractiveElement + Sized {
    /// Right-click on a pointer and long-press on touch, opening the same menu. Only right-click
    /// is wired so far, since GPUI has no element-level long-press listener yet.
    fn on_secondary(
        self,
        handler: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_mouse_down(MouseButton::Right, move |event, window, cx| {
            handler(event.position, window, cx);
        })
    }
}

impl<E: InteractiveElement> Secondary for E {}

/// Reads `<width>x<height>` in logical pixels, refusing anything that is not a positive size.
fn parse_phone(value: &str) -> Option<Size<Pixels>> {
    let (width, height) = value.trim().split_once('x')?;
    let (width, height) = (width.parse::<f32>().ok()?, height.parse::<f32>().ok()?);
    (width.is_finite() && height.is_finite() && width > 0. && height > 0.)
        .then(|| size(px(width), px(height)))
}
