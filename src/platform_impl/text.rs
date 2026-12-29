//! Text encoding helpers shared by platform backends.

/// Convert a UTF-16 code unit offset into the corresponding UTF-8 byte offset within `s`.
///
/// IMEs are not required to send well-formed offsets, so this is defensive: an offset that
/// would split a surrogate pair is snapped down to the start of that character, and an
/// out-of-bounds offset is clamped to the end of the string (e.g. native Pinyin sends
/// out-of-bounds indices, see <https://github.com/alacritty/alacritty/issues/8791>).
///
/// The mapping is monotone non-decreasing, so applying it to the location and end of a
/// range (where `location <= end`) can never produce an inverted byte range.
#[cfg(any(macos_platform, windows_platform, test))]
pub(crate) fn utf16_to_utf8_offset(s: &str, utf16_offset: usize) -> usize {
    let mut utf16_pos = 0;
    for (utf8_pos, ch) in s.char_indices() {
        if utf16_pos >= utf16_offset {
            return utf8_pos;
        }
        utf16_pos += ch.len_utf16();
        // The target offset lands strictly inside this character's UTF-16 representation,
        // i.e. it splits a surrogate pair: snap down to the character boundary.
        if utf16_pos > utf16_offset {
            return utf8_pos;
        }
    }
    s.len()
}

/// A text of the system's in UTF-16, which can have half of a surrogate pair in it.
///
/// For such a text `UTF8String` is null, and `NSString::to_string()` makes a slice of that.
#[cfg(any(macos_platform, ios_platform))]
pub(crate) fn utf16(string: &objc2_foundation::NSString) -> Vec<u16> {
    use std::ffi::c_void;

    #[repr(C)]
    struct CFRange {
        location: isize,
        length: isize,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringGetLength(string: *const c_void) -> isize;
        fn CFStringGetCharacters(string: *const c_void, range: CFRange, buffer: *mut u16);
    }

    // By CoreFoundation, because `getCharacters:range:` has another type encoding in AppKit's
    // strings of a Swift class, and objc2 panics on that.
    let string: *const c_void = (string as *const objc2_foundation::NSString).cast();
    // SAFETY: `NSString` and `CFString` are toll-free bridged.
    let length = unsafe { CFStringGetLength(string) };
    let mut units = vec![0; length as usize];
    // SAFETY: As above, and there is room for `length` units.
    unsafe {
        CFStringGetCharacters(string, CFRange { location: 0, length }, units.as_mut_ptr());
    }
    units
}

/// A text of the system's, with U+FFFD for each half of a surrogate pair.
#[cfg(any(macos_platform, ios_platform))]
pub(crate) fn lossy(string: &objc2_foundation::NSString) -> String {
    String::from_utf16_lossy(&utf16(string))
}

/// Typed text, of which a character can come in two halves, one after the other.
#[cfg(any(macos_platform, test))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Typed {
    /// The half that waited had no other half in this text.
    pub lost: bool,
    pub text: String,
    /// A first half at the end, which is not in `text`.
    pub waits: Option<u16>,
}

/// Puts typed text behind the first half that waits from the text before it.
#[cfg(any(macos_platform, test))]
pub(crate) fn join(waiting: Option<u16>, mut units: Vec<u16>) -> Typed {
    let completes = matches!(units.first(), Some(0xdc00..=0xdfff));
    if let Some(first) = waiting.filter(|_| completes) {
        units.insert(0, first);
    }
    let waits = units.last().copied().filter(|last| matches!(last, 0xd800..=0xdbff));
    if waits.is_some() {
        units.pop();
    }
    Typed { lost: waiting.is_some() && !completes, text: String::from_utf16_lossy(&units), waits }
}

#[cfg(test)]
mod tests {
    use super::{join, utf16_to_utf8_offset, Typed};

    const HIGH: u16 = 0xd83d;
    const LOW: u16 = 0xde00;

    #[test]
    fn halves_are_joined_and_a_lone_one_is_replaced() {
        for (waiting, units, lost, text, waits) in [
            (None, vec![0x61], false, "a", None),
            (None, vec![], false, "", None),
            (None, vec![HIGH, LOW], false, "\u{1F600}", None),
            (None, vec![HIGH], false, "", Some(HIGH)),
            (None, vec![0x61, HIGH], false, "a", Some(HIGH)),
            (None, vec![HIGH, 0x61], false, "\u{FFFD}a", None),
            (None, vec![LOW], false, "\u{FFFD}", None),
            (Some(HIGH), vec![LOW], false, "\u{1F600}", None),
            (Some(HIGH), vec![LOW, 0x61], false, "\u{1F600}a", None),
            (Some(HIGH), vec![LOW, HIGH], false, "\u{1F600}", Some(HIGH)),
            (Some(HIGH), vec![0x61], true, "a", None),
            (Some(HIGH), vec![HIGH], true, "", Some(HIGH)),
            (Some(HIGH), vec![], true, "", None),
        ] {
            let expected = Typed { lost, text: text.into(), waits };
            assert_eq!(join(waiting, units.clone()), expected, "{waiting:x?} {units:x?}");
        }
    }

    #[test]
    #[cfg(macos_platform)]
    fn half_a_character_from_the_system_is_replaced() {
        use objc2::rc::Retained;
        use objc2::{msg_send_id, ClassType};
        use objc2_foundation::NSString;

        for units in
            [&[0x61, HIGH, 0x62][..], &[HIGH], &[LOW], &[LOW, HIGH], &[HIGH, LOW, 0, 0xe9], &[]]
        {
            // SAFETY: `NSString` copies that many units.
            let string: Retained<NSString> = unsafe {
                msg_send_id![
                    NSString::class(),
                    stringWithCharacters: units.as_ptr(),
                    length: units.len()
                ]
            };
            assert_eq!(super::utf16(&string), units);
            assert_eq!(super::lossy(&string), String::from_utf16_lossy(units));
        }
        let text = "Grüße \u{1F600}";
        assert_eq!(super::lossy(&NSString::from_str(text)), text);
    }

    /// Apply the UTF-16 -> UTF-8 conversion to both ends of a `selectedRange {loc, len}`,
    /// mirroring what `set_marked_text` does for the emitted `Ime::Preedit` cursor range.
    fn convert(s: &str, loc: usize, len: usize) -> (usize, usize) {
        (utf16_to_utf8_offset(s, loc), utf16_to_utf8_offset(s, loc + len))
    }

    #[test]
    fn mid_surrogate_offset_snaps_down() {
        // "😀a": 😀 is one char = 2 UTF-16 units = 4 UTF-8 bytes; offset 1 is mid-pair.
        assert_eq!(utf16_to_utf8_offset("\u{1F600}a", 1), 0);
        // Offset 2 is the boundary just after the pair.
        assert_eq!(utf16_to_utf8_offset("\u{1F600}a", 2), 4);
    }

    #[test]
    fn no_longer_inverted() {
        // "a😀b" with selectedRange {1,1}: previously emitted (1, 0) -- lower > upper, a
        // slice-panic vector. The boundary-snapping conversion keeps lower <= upper.
        assert_eq!(convert("a\u{1F600}b", 1, 1), (1, 1));
    }

    #[test]
    fn prefix_preserved_on_mid_pair_collapse() {
        // "a😀b" with selectedRange {2,0}: previously collapsed to (0, 0), discarding the
        // valid "a" prefix; now snaps to the char boundary after "a".
        assert_eq!(convert("a\u{1F600}b", 2, 0), (1, 1));
    }

    #[test]
    fn out_of_bounds_clamps_to_len() {
        // Subsumes the #4494 `.min(len)` clamp: an out-of-bounds offset maps to the string
        // length instead of triggering an NSRangeException.
        assert_eq!(convert("\u{1F600}a", 99, 0), (5, 5));
    }

    #[test]
    fn well_formed_inputs_are_identity() {
        // The common case (well-formed boundary indices) must be byte-for-byte unchanged.
        assert_eq!(convert("a\u{1F600}b", 3, 0), (5, 5));
        assert_eq!(convert("a\u{1F600}b", 4, 0), (6, 6));
        // BMP multi-byte (Japanese): each char is 1 UTF-16 unit and 3 UTF-8 bytes.
        assert_eq!(convert("\u{3053}\u{3093}", 1, 1), (3, 6));
    }

    #[test]
    fn monotone_non_decreasing() {
        // Sweep every UTF-16 offset (including out-of-bounds) over a string mixing BMP and
        // non-BMP characters and assert the conversion never goes backwards, which is what
        // guarantees `lower <= upper` for any `NSRange`.
        let s = "a\u{1F600}b\u{3053}\u{1F4A9}c";
        let mut prev = 0;
        for off in 0..=20 {
            let cur = utf16_to_utf8_offset(s, off);
            assert!(cur >= prev, "non-monotone at offset {off}: {cur} < {prev}");
            assert!(cur <= s.len(), "offset {off} mapped past end: {cur} > {}", s.len());
            prev = cur;
        }
    }

    #[test]
    fn cursor_offsets_use_utf16_units() {
        for (text, units, expected) in [
            // A valid cursor after the emoji must not advance past the following character.
            ("a😀b", 3, 5),
            ("😀😀", 2, 4),
            // Empty, ASCII and BMP text retain their existing offsets.
            ("", 0, 0),
            ("", 1, 0),
            ("ab", 0, 0),
            ("ab", 1, 1),
            ("ab", 2, 2),
            ("ab", 3, 2),
            ("あい", 1, 3),
            ("あい", 2, 6),
            ("éあ", 1, 2),
            ("éあ", 2, 5),
            // A position inside a surrogate pair rounds down to that character's start.
            ("😀😀", 1, 0),
            ("😀😀", 3, 4),
            ("a😀b", 2, 1),
            // End-of-string and oversized positions clamp to the UTF-8 length.
            ("a😀b", 4, 6),
            ("a😀b", 5, 6),
            ("😀😀", 4, 8),
            ("😀😀", usize::MAX, 8),
        ] {
            let byte = utf16_to_utf8_offset(text, units);
            assert_eq!(byte, expected, "{text:?}, UTF-16 offset {units}");
            assert!(text.is_char_boundary(byte));
        }
    }

    #[test]
    fn cursor_offsets_match_decoded_utf16_prefixes() {
        for text in ["", "ab", "あい", "éあ", "😀😀", "a😀b", "👨‍👩‍👧🇯🇵", "e\u{301}", "مرحبا"]
        {
            let encoded: Vec<u16> = text.encode_utf16().collect();
            let mut previous = 0;
            for units in 0..=encoded.len() + 3 {
                // An independent oracle: truncate the UTF-16 representation, drop any
                // trailing high surrogate, then decode the complete prefix back to UTF-8.
                let mut prefix = encoded[..units.min(encoded.len())].to_vec();
                if matches!(prefix.last(), Some(0xd800..=0xdbff)) {
                    prefix.pop();
                }
                let expected = String::from_utf16(&prefix).unwrap().len();
                let byte = utf16_to_utf8_offset(text, units);
                assert_eq!(byte, expected, "{text:?}, UTF-16 offset {units}");
                assert!(text.is_char_boundary(byte));
                assert!(byte >= previous);
                previous = byte;
            }
        }
    }
}
