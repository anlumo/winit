use std::ffi::c_uchar;
use std::slice;
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{msg_send, msg_send_id, sel, ClassType};
use objc2_app_kit::{NSBitmapImageRep, NSCursor, NSDeviceRGBColorSpace, NSImage};
use objc2_foundation::{
    ns_string, NSData, NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSPoint, NSSize,
    NSString,
};

use crate::cursor::{CursorImage, OnlyCursorImageSource};
use crate::window::CursorIcon;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CustomCursor(pub(crate) Retained<NSCursor>);

// SAFETY: NSCursor is immutable and thread-safe
// TODO(madsmtm): Put this logic in objc2-app-kit itself
unsafe impl Send for CustomCursor {}
unsafe impl Sync for CustomCursor {}

impl CustomCursor {
    pub(crate) fn new(cursor: OnlyCursorImageSource) -> CustomCursor {
        Self(cursor_from_image(&cursor.0))
    }
}

pub(crate) fn cursor_from_image(cursor: &CursorImage) -> Retained<NSCursor> {
    let width = cursor.width;
    let height = cursor.height;

    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut::<*mut c_uchar>(),
            width as isize,
            height as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            width as isize * 4,
            32,
        ).unwrap()
    };
    let bitmap_data = unsafe { slice::from_raw_parts_mut(bitmap.bitmapData(), cursor.rgba.len()) };
    bitmap_data.copy_from_slice(&cursor.rgba);

    let image = unsafe {
        NSImage::initWithSize(NSImage::alloc(), NSSize::new(width.into(), height.into()))
    };
    unsafe { image.addRepresentation(&bitmap) };

    let hotspot = NSPoint::new(cursor.hotspot_x as f64, cursor.hotspot_y as f64);

    NSCursor::initWithImage_hotSpot(NSCursor::alloc(), &image, hotspot)
}

pub(crate) fn default_cursor() -> Retained<NSCursor> {
    NSCursor::arrowCursor()
}

/// A cursor that AppKit has had only since macOS 15, by the selector of its public class property.
fn cursor_since_macos_15(sel: Sel) -> Option<Retained<NSCursor>> {
    let cls = NSCursor::class();
    // SAFETY: The selectors passed here are those of properties returning a `NSCursor`.
    unsafe {
        let known: bool = msg_send![cls, respondsToSelector: sel];
        known.then(|| msg_send_id![cls, performSelector: sel])
    }
}

/// `NSCursorFrameResizePosition`; a corner is two edges.
mod frame {
    pub const TOP: usize = 1 << 0;
    pub const LEFT: usize = 1 << 1;
    pub const BOTTOM: usize = 1 << 2;
    pub const RIGHT: usize = 1 << 3;
}

/// The cursor for resizing a window by one of its corners: AppKit's own since macOS 15, and
/// `artwork` before that, when it had none that is public.
///
/// `both_ways` is whether it has two arrows. (`false` is an arrow pointing outwards.)
fn corner_cursor(position: usize, both_ways: bool, artwork: &NSString) -> Retained<NSCursor> {
    const OUTWARD: usize = 1 << 1;
    const ALL: usize = 1 << 0 | OUTWARD;

    let cls = NSCursor::class();
    let sel = sel!(frameResizeCursorFromPosition:inDirections:);
    let directions = if both_ways { ALL } else { OUTWARD };
    // SAFETY: The method takes two `NSUInteger` enums, and returns a non-null cursor.
    unsafe {
        if msg_send![cls, respondsToSelector: sel] {
            return msg_send_id![
                cls,
                frameResizeCursorFromPosition: position,
                inDirections: directions,
            ];
        }
    }
    system_artwork(artwork)
}

/// A cursor that AppKit does not offer, from the pictures that come with macOS, or the arrow.
///
/// They fit the style of the native cursors, and will seem completely standard to macOS users.
///
/// Note that loading `busybutclickable` with this code won't animate the frames; instead you'll
/// just get them all in a column.
fn system_artwork(name: &NSString) -> Retained<NSCursor> {
    // These are files and not an API, so a macOS without them has to be survived.
    unsafe { load_system_artwork(name) }.unwrap_or_else(|| {
        tracing::warn!("macOS has no picture for the cursor `{name}`");
        default_cursor()
    })
}

unsafe fn load_system_artwork(name: &NSString) -> Option<Retained<NSCursor>> {
    // https://stackoverflow.com/a/21786835/5435443
    let root = ns_string!(
        "/System/Library/Frameworks/ApplicationServices.framework/Versions/A/Frameworks/\
         HIServices.framework/Versions/A/Resources/cursors"
    );
    let cursor_path = root.stringByAppendingPathComponent(name);

    let pdf_path = cursor_path.stringByAppendingPathComponent(ns_string!("cursor.pdf"));
    let image = unsafe { NSImage::initWithContentsOfFile(NSImage::alloc(), &pdf_path) }?;

    // TODO: Handle PLists better
    let info_path = cursor_path.stringByAppendingPathComponent(ns_string!("info.plist"));
    let info: Option<Retained<NSDictionary<NSObject, NSObject>>> = unsafe {
        msg_send_id![
            <NSDictionary<NSObject, NSObject>>::class(),
            dictionaryWithContentsOfFile: &*info_path,
        ]
    };
    let info = info?;
    let mut x = 0.0;
    if let Some(n) = info.get(&*ns_string!("hotx")) {
        if n.is_kind_of::<NSNumber>() {
            let ptr: *const NSObject = n;
            let ptr: *const NSNumber = ptr.cast();
            x = unsafe { &*ptr }.as_cgfloat()
        }
    }
    let mut y = 0.0;
    if let Some(n) = info.get(&*ns_string!("hoty")) {
        if n.is_kind_of::<NSNumber>() {
            let ptr: *const NSObject = n;
            let ptr: *const NSNumber = ptr.cast();
            y = unsafe { &*ptr }.as_cgfloat()
        }
    }

    let hotspot = NSPoint::new(x, y);
    Some(NSCursor::initWithImage_hotSpot(NSCursor::alloc(), &image, hotspot))
}

pub(crate) fn invisible_cursor() -> Retained<NSCursor> {
    // 16x16 GIF data for invisible cursor
    // You can reproduce this via ImageMagick.
    // $ convert -size 16x16 xc:none cursor.gif
    static CURSOR_BYTES: &[u8] = &[
        0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x10, 0x00, 0x10, 0x00, 0xf0, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00,
        0x00, 0x00, 0x10, 0x00, 0x10, 0x00, 0x00, 0x02, 0x0e, 0x84, 0x8f, 0xa9, 0xcb, 0xed, 0x0f,
        0xa3, 0x9c, 0xb4, 0xda, 0x8b, 0xb3, 0x3e, 0x05, 0x00, 0x3b,
    ];

    fn new_invisible() -> Retained<NSCursor> {
        // TODO: Consider using `dataWithBytesNoCopy:`
        let data = NSData::with_bytes(CURSOR_BYTES);
        let image = NSImage::initWithData(NSImage::alloc(), &data).unwrap();
        let hotspot = NSPoint::new(0.0, 0.0);
        NSCursor::initWithImage_hotSpot(NSCursor::alloc(), &image, hotspot)
    }

    // Cache this for efficiency
    static CURSOR: OnceLock<CustomCursor> = OnceLock::new();
    CURSOR.get_or_init(|| CustomCursor(new_invisible())).0.clone()
}

pub(crate) fn cursor_from_icon(icon: CursorIcon) -> Retained<NSCursor> {
    match icon {
        CursorIcon::Default => default_cursor(),
        CursorIcon::Pointer => NSCursor::pointingHandCursor(),
        CursorIcon::Grab => NSCursor::openHandCursor(),
        CursorIcon::Grabbing => NSCursor::closedHandCursor(),
        CursorIcon::Text => NSCursor::IBeamCursor(),
        CursorIcon::VerticalText => NSCursor::IBeamCursorForVerticalLayout(),
        CursorIcon::Copy => NSCursor::dragCopyCursor(),
        CursorIcon::Alias => NSCursor::dragLinkCursor(),
        CursorIcon::NotAllowed | CursorIcon::NoDrop => NSCursor::operationNotAllowedCursor(),
        CursorIcon::ContextMenu => NSCursor::contextualMenuCursor(),
        CursorIcon::Crosshair => NSCursor::crosshairCursor(),
        CursorIcon::EResize => NSCursor::resizeRightCursor(),
        CursorIcon::NResize => NSCursor::resizeUpCursor(),
        CursorIcon::WResize => NSCursor::resizeLeftCursor(),
        CursorIcon::SResize => NSCursor::resizeDownCursor(),
        CursorIcon::EwResize => NSCursor::resizeLeftRightCursor(),
        CursorIcon::NsResize => NSCursor::resizeUpDownCursor(),
        CursorIcon::ColResize => cursor_since_macos_15(sel!(columnResizeCursor))
            .unwrap_or_else(NSCursor::resizeLeftRightCursor),
        CursorIcon::RowResize => cursor_since_macos_15(sel!(rowResizeCursor))
            .unwrap_or_else(NSCursor::resizeUpDownCursor),
        CursorIcon::NeResize => {
            corner_cursor(frame::TOP | frame::RIGHT, false, ns_string!("resizenortheast"))
        },
        CursorIcon::NwResize => {
            corner_cursor(frame::TOP | frame::LEFT, false, ns_string!("resizenorthwest"))
        },
        CursorIcon::SeResize => {
            corner_cursor(frame::BOTTOM | frame::RIGHT, false, ns_string!("resizesoutheast"))
        },
        CursorIcon::SwResize => {
            corner_cursor(frame::BOTTOM | frame::LEFT, false, ns_string!("resizesouthwest"))
        },
        CursorIcon::NeswResize => {
            corner_cursor(frame::TOP | frame::RIGHT, true, ns_string!("resizenortheastsouthwest"))
        },
        CursorIcon::NwseResize => {
            corner_cursor(frame::TOP | frame::LEFT, true, ns_string!("resizenorthwestsoutheast"))
        },
        CursorIcon::ZoomIn => cursor_since_macos_15(sel!(zoomInCursor))
            .unwrap_or_else(|| system_artwork(ns_string!("zoomin"))),
        CursorIcon::ZoomOut => cursor_since_macos_15(sel!(zoomOutCursor))
            .unwrap_or_else(|| system_artwork(ns_string!("zoomout"))),
        CursorIcon::Help => system_artwork(ns_string!("help")),
        CursorIcon::Move | CursorIcon::AllScroll => system_artwork(ns_string!("move")),
        CursorIcon::Cell => system_artwork(ns_string!("cell")),
        // `Wait` and `Progress` are among the rest: AppKit has no public cursor for either, and
        // shows the beach ball by itself when the application does not answer.
        _ => default_cursor(),
    }
}
