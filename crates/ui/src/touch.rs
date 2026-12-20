//! Touch affordances shared by every interactive element.

use std::sync::OnceLock;

use gpui::prelude::*;
use gpui::{
    App, DispatchPhase, HitboxBehavior, LongPressEvent, MouseButton, Pixels, Point, Size,
    TouchPhase, Window, canvas, px, size,
};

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

/// Adds a long-press listener over an element without changing its layout or tap handling.
/// Claiming the started event keeps GPUI from synthesizing a tap after the menu opens.
pub fn secondary_overlay(
    handler: impl Fn(&Point<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble
                    || event.phase != TouchPhase::Started
                    || window.default_prevented()
                    || !hitbox.is_hovered_at(event.start_position, window)
                {
                    return;
                }

                window.prevent_default();
                cx.stop_propagation();
                handler(&event.start_position, window, cx);
            });
        },
    )
    .absolute()
    .inset_0()
}

/// An element with a pointer secondary action. Long-press listeners use `secondary_overlay`.
pub trait Secondary: InteractiveElement + Sized {
    /// Opens the secondary action from a right-click.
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
