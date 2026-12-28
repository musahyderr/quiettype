//! A copy of everything on the Mac's pasteboard (the clipboard), so a dictation can borrow it
//! and give it back exactly: every item you copied (several files are several items), in
//! every form it was offered (plain text, formatted text, a picture, a file's address…).

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString};

/// The type clipboard managers (Maccy, Paste, Alfred…) read as "don't keep this in history":
/// the put-back copy is already there once. <https://nspasteboard.org>
const TRANSIENT: &str = "org.nspasteboard.TransientType";

pub struct Snapshot {
    /// Each item: its forms, as (type, bytes).
    items: Vec<Vec<(String, Vec<u8>)>>,
}

impl Snapshot {
    /// The most it keeps. A huge copy is skipped past this.
    const MAX_BYTES: usize = 64 * 1024 * 1024;

    pub fn take() -> anyhow::Result<Self> {
        Ok(autoreleasepool(|_| {
            let mut items = Vec::new();
            let mut total = 0usize;
            // SAFETY: the general pasteboard may be read from any thread; every object read
            // here is retained while it is used.
            unsafe {
                let board = NSPasteboard::generalPasteboard();
                let Some(list) = board.pasteboardItems() else { return Self { items } };
                for item in list.iter() {
                    let mut forms = Vec::new();
                    for kind in item.types().iter() {
                        let Some(data) = item.dataForType(&kind) else { continue };
                        let bytes = data.to_vec();
                        if total + bytes.len() > Self::MAX_BYTES {
                            continue;
                        }
                        total += bytes.len();
                        forms.push((kind.to_string(), bytes));
                    }
                    items.push(forms);
                }
            }
            Self { items }
        }))
    }

    /// Puts it all back. An empty snapshot leaves the pasteboard empty, as it was.
    pub fn restore(&self) -> anyhow::Result<()> {
        autoreleasepool(|_| {
            // SAFETY: as in `take`; new items are made, filled, and handed to the pasteboard.
            unsafe {
                let board = NSPasteboard::generalPasteboard();
                board.clearContents();
                if self.items.is_empty() {
                    return Ok(());
                }
                let mut objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = Vec::new();
                for (n, forms) in self.items.iter().enumerate() {
                    let item = NSPasteboardItem::new();
                    for (kind, bytes) in forms {
                        item.setData_forType(&NSData::with_bytes(bytes), &NSString::from_str(kind));
                    }
                    if n == 0 {
                        item.setData_forType(&NSData::new(), &NSString::from_str(TRANSIENT));
                    }
                    objects.push(ProtocolObject::from_retained(item));
                }
                if !board.writeObjects(&NSArray::from_retained_slice(&objects)) {
                    anyhow::bail!("the pasteboard refused your copied items");
                }
            }
            Ok(())
        })
    }
}
