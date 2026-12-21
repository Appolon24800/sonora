//! Installed Android fonts for the text that Sonora's own fonts cannot draw. GPUI on Android draws
//! only with the fonts it is given, which are a short list of system files from gpui-mobile and
//! the bundled faces.

use std::borrow::Cow;
use std::collections::HashSet;
use std::ffi::CStr;
use std::fs::File;
use std::path::{Path, PathBuf};

use gpui::{App, MissingGlyph};
use ndk::font::FontMatcher;

/// The family Android draws its own text in. Its fallback list covers every script the system has
/// a font for.
const FAMILY: &CStr = c"sans-serif";

/// The installed fonts given to the text system so far, and the matcher that picks them.
#[derive(Default)]
struct SystemFonts {
    /// Made at the first blank grapheme, so a launch that needs no system font does no font work.
    matcher: Option<FontMatcher>,
    added: HashSet<PathBuf>,
    /// The graphemes looked up already, so one no installed font draws is not looked up again on
    /// every frame that shows it.
    tried: HashSet<String>,
}

/// Gives the text system the installed font Android would draw a grapheme with, the first time
/// that grapheme comes out blank, and redraws. Takes GPUI's only missing-glyph callback.
pub fn fall_back_to_system_fonts(cx: &mut App) {
    let mut fonts = SystemFonts::default();
    cx.on_missing_glyphs(move |missing, cx| fonts.cover(missing, cx))
        .detach();
}

impl SystemFonts {
    /// Adds a font for each grapheme in `missing` that an installed font draws, then redraws every
    /// window so its text is shaped again.
    fn cover(&mut self, missing: &[MissingGlyph], cx: &mut App) {
        let found: Vec<_> = missing
            .iter()
            .filter_map(|glyph| self.font_for(glyph.grapheme()))
            .map(Cow::Borrowed)
            .collect();
        if found.is_empty() {
            return;
        }
        match cx.text_system().add_fonts(found) {
            Ok(()) => cx.refresh_windows(),
            Err(error) => log::warn!("fonts: cannot add a system font: {error:#}"),
        }
    }

    /// The file of the installed font Android picks for `grapheme`, or `None` when that font was
    /// added already or has no glyph for it. Android answers with its default font when no
    /// installed font has one.
    fn font_for(&mut self, grapheme: &str) -> Option<&'static [u8]> {
        if !self.tried.insert(grapheme.to_owned()) {
            return None;
        }
        let first = grapheme.chars().next()?;
        let text: Vec<u16> = grapheme.encode_utf16().collect();
        let font = self
            .matcher
            .get_or_insert_with(FontMatcher::new)
            .match_font(FAMILY, &text, None);
        let path = font.path();
        if self.added.contains(path) {
            return None;
        }
        let index = u32::try_from(font.collection_index()).ok()?;
        let file = map(path)?;
        let draws = ttf_parser::Face::parse(&file, index)
            .is_ok_and(|face| face.glyph_index(first).is_some());
        if !draws {
            return None;
        }
        log::info!("fonts: drawing with {}", path.display());
        self.added.insert(path.to_owned());
        // The text system keeps every font it is given, so the mapping stays for the process.
        let file: &'static [u8] = Box::leak(Box::new(file));
        Some(file)
    }
}

/// Maps a font file read-only, logging why when it cannot.
fn map(path: &Path) -> Option<memmap2::Mmap> {
    // SAFETY: Android never rewrites an installed font in place. System fonts sit on read-only
    // partitions, and an updated font arrives as a new file.
    let mapped = File::open(path).and_then(|file| unsafe { memmap2::Mmap::map(&file) });
    mapped
        .inspect_err(|error| log::warn!("fonts: cannot map {}: {error}", path.display()))
        .ok()
}
