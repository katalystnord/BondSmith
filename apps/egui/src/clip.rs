//! The clipboard of the computer, with pictures and structures as well as text.
//!
//! One copy is offered in all its formats at once, and the program that it is pasted into takes the
//! one that it knows best: an SVG or PDF in Office and Inkscape, a picture in a chat, CDX in another
//! chemistry program, and the drawing itself in BondSmith.

use chem_clipboard::{
    ClipboardPlatform, ClipboardReadResult, ClipboardWritePayload, CopyProfile, SmartPasteContent,
    SmartPastePriority,
};

/// Formats with their names.
pub type Formats = Vec<(String, Vec<u8>)>;

/// Where copies go.
#[derive(Default)]
pub enum Clip {
    /// Only in this program, for tests.
    #[default]
    Own,
    /// As [`Self::Own`], with something in it.
    Holding(Formats),
    #[cfg(target_os = "linux")]
    System(Box<clipboard_rs::ClipboardContext>),
    #[cfg(not(target_os = "linux"))]
    System,
}

impl std::fmt::Debug for Clip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Clip")
    }
}

impl Clip {
    /// The clipboard that is shared with other programs.
    #[must_use]
    pub fn system() -> Self {
        #[cfg(target_os = "linux")]
        return clipboard_rs::ClipboardContext::new().map_or(Self::Own, |c| Self::System(Box::new(c)));
        #[cfg(not(target_os = "linux"))]
        Self::System
    }

    /// Replace what is on the clipboard.
    ///
    /// # Errors
    /// The clipboard cannot be reached.
    pub fn put(&mut self, copy: ClipboardWritePayload, profile: CopyProfile) -> Result<(), String> {
        let offers = |copy: &ClipboardWritePayload| -> Formats {
            let order = copy.linux_mime_order(profile).into_iter();
            order.filter_map(|m| Some((m.to_owned(), copy.bytes_for_linux_mime(m)?.to_vec()))).collect()
        };
        match self {
            Self::Own | Self::Holding(_) => {
                *self = Self::Holding(offers(&copy));
                Ok(())
            }
            #[cfg(target_os = "linux")]
            Self::System(c) => {
                use clipboard_rs::{Clipboard, ClipboardContent};
                let all = offers(&copy).into_iter().map(|(m, bytes)| ClipboardContent::Other(m, bytes));
                c.set(all.collect()).map_err(|e| format!("The clipboard could not be reached: {e}"))
            }
            #[cfg(not(target_os = "linux"))]
            Self::System => chem_clipboard::copy_vector(copy, profile).map_err(|e| e.to_string()),
        }
    }

    /// What to paste: of all that is offered, the format that keeps most of a structure.
    #[must_use]
    pub fn get(&self) -> ClipboardReadResult {
        let found = match self {
            Self::Own => return ClipboardReadResult::Empty,
            Self::Holding(all) => best(|m| all.iter().find(|f| f.0 == m).map(|f| f.1.clone())),
            #[cfg(target_os = "linux")]
            Self::System(c) => {
                use clipboard_rs::Clipboard;
                let there = c.available_formats().unwrap_or_default();
                best(|m| there.iter().any(|t| t == m).then(|| c.get_buffer(m).ok()).flatten())
            }
            #[cfg(not(target_os = "linux"))]
            Self::System => chem_clipboard::read_smart_paste_content().unwrap_or_default(),
        };
        // CDX as the drawing that it holds.
        if found.priority == SmartPastePriority::Cdx
            && let Some(scene) = found.cdx_bytes.as_deref().and_then(|b| chem_model::cdx::import_cdx(b).ok())
            && let Ok(json) = chem_model::package::to_canonical_json_string(&scene)
        {
            return ClipboardReadResult::SceneJson(json.into_bytes());
        }
        found.into_legacy_read_result()
    }

    /// A picture that is on the clipboard, as PNG.
    #[must_use]
    pub fn picture(&self) -> Option<Vec<u8>> {
        let found = match self {
            Self::Own => None,
            Self::Holding(all) => all.iter().find(|f| f.0 == "image/png").map(|f| f.1.clone()),
            #[cfg(target_os = "linux")]
            Self::System(c) => {
                use clipboard_rs::Clipboard;
                c.get_buffer("image/png").ok()
            }
            #[cfg(not(target_os = "linux"))]
            Self::System => None,
        };
        found.filter(|f| !f.is_empty())
    }
}

fn best(fetch: impl FnMut(&str) -> Option<Vec<u8>>) -> SmartPasteContent {
    chem_clipboard::resolve_smart_paste_with(ClipboardPlatform::Linux, fetch)
}
