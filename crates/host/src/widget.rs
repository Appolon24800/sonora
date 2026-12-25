use std::time::Instant;

/// A home screen widget that was tapped to open the player, on a launcher that fades it into the
/// app's window while the window grows out of it.
#[derive(Clone, Copy, Debug)]
pub struct TappedWidget {
    /// When the tap reached the app.
    pub at: Instant,
    /// How wide the widget is, as a share of the screen.
    pub width: f32,
    /// How high the widget is, over its width.
    pub shape: f32,
}
