//! Touch affordances shared by every interactive element.

use std::sync::OnceLock;

use gpui::prelude::*;
use gpui::{
    App, DispatchPhase, HitboxBehavior, LongPressEvent, MouseButton, MouseDownEvent, Pixels, Size,
    TouchPhase, Window, canvas, px, size,
};

use crate::theme::ActiveTheme as _;

/// The least size of an icon button on a phone on its side.
const SIDEWAYS: Size<Pixels> = size(px(36.), px(32.));

/// Whether controls should keep their touch sizes regardless of the last input device.
pub fn touch_layout() -> bool {
    cfg!(target_os = "android") || phone_size().is_some()
}

/// Whether the window takes the phone's own arrangement: a drawer, a mini player and no title bar.
/// A touch window on its side with room for it takes the desktop's instead, and there
/// [`touch_layout`] still says that a finger drives it.
pub fn phone_layout(window: &Window) -> bool {
    if !touch_layout() {
        return false;
    }
    let viewport = window.viewport_size();
    let edges = window.insets().effective();
    let room = viewport.width - edges.left - edges.right;
    viewport.width <= viewport.height || room < crate::ROOMY
}

/// The least size of an icon button that draws no box, for a finger. In the desktop's arrangement
/// it only widens, since those rows are as low as the desktop's.
pub fn icon_size(window: &Window, cx: &App) -> Option<Size<Pixels>> {
    let target = cx.theme().metrics.touch_target;
    touch_layout().then(|| match phone_layout(window) {
        true => size(target, target),
        false => SIDEWAYS,
    })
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
/// Claiming the started event keeps GPUI from synthesizing a tap after the menu opens. The handler
/// gets the event a right click at the finger would bring, so one handler serves both.
pub fn secondary_overlay(
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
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
                let press = MouseDownEvent {
                    button: MouseButton::Right,
                    position: event.start_position,
                    click_count: 1,
                    ..MouseDownEvent::default()
                };
                handler(&press, window, cx);
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Reads `<width>x<height>` in logical pixels, refusing anything that is not a positive size.
fn parse_phone(value: &str) -> Option<Size<Pixels>> {
    let (width, height) = value.trim().split_once('x')?;
    let (width, height) = (width.parse::<f32>().ok()?, height.parse::<f32>().ok()?);
    (width.is_finite() && height.is_finite() && width > 0. && height > 0.)
        .then(|| size(px(width), px(height)))
}
