# GPUI needs an element-level long-press listener

**From:** F0. **For:** A9 (`crates/gpui/**`), then whoever next changes `crates/ui/src/touch.rs`.

`ui::touch::Secondary::on_secondary` handles right-click only. GPUI recognizes long presses, but
`LongPressEvent` can be heard only through `Window::on_mouse_event` during paint, and
`InteractiveElement` offers no listener for it.

A synthetic right-click from a root listener does not work: mouse listeners are taken out during
dispatch, so a nested dispatch reaches none of them, and a `MouseDown` flips the input modality to
mouse, which turns `touch_first` off.

**Needed:** `Interactivity::on_long_press` and `InteractiveElement::on_long_press`, registered
against the element's hitbox like `on_pinch`. The listener must be able to call
`window.prevent_default()` before the tooltip's bubble listener runs, so a menu wins over a tooltip
on elements that have both.

**Then:** add the long-press arm to `on_secondary`. Its signature does not change.
