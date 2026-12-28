//! What cobc 3.2 makes of a COMP-3 item whose bytes are no number in a MOVE to
//! a numeric-edited one: in `edited.txt`, for a PIC S9(10)V99 COMP-3 of
//! -1234567890.12 (V, to -zzzzzzz9.99) and a PIC S9(9)V99 of -123456789.12 (O,
//! to -zzzz9.99), the edited item in hex with one byte (the number after the
//! letter) each of the 256 it can be.

use cobol_record::cobol_decimal::{move_edited, Edited, Pic, SignStyle, Usage};
use cobol_record::Stored;

#[test]
fn a_packed_item_is_edited_as_cobc_edits_it() {
    let mut checked = 0;
    for line in include_str!("edited.txt").lines() {
        let mut words = line.split(' ');
        let (packed, whole, picture): (&[u8], _, _) = match words.next().unwrap() {
            "V" => (b"\x01\x23\x45\x67\x89\x01\x2D", 10, "-zzzzzzz9.99"),
            _ => (b"\x12\x34\x56\x78\x91\x2D", 9, "-zzzz9.99"),
        };
        let picture = Edited::parse(picture).unwrap();
        let pic = Pic::new(whole, 2, true, Usage::Comp3).with_sign_style(SignStyle::Ebcdic);
        let at: usize = words.next().unwrap().parse().unwrap();
        for (byte, want) in (0..=255u8).zip(words) {
            let mut packed = packed.to_vec();
            packed[at] = byte;
            let mut stored = Stored::unpacked(&packed, pic);
            let got = move_edited(&mut stored.bytes, stored.pic, &picture);
            let got: String = got.iter().map(|b| format!("{b:02X}")).collect();
            assert_eq!(got, want, "{whole} digits, byte {at} {byte:02X}");
            checked += 1;
        }
    }
    assert_eq!(checked, 5 * 256);
}
