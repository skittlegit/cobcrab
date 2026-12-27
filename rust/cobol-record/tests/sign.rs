//! What reading a signed DISPLAY item as a number leaves of its last byte:
//! `sign.txt` has it for each of the 256 a byte can be, from cobc 3.2 under
//! `-std=ibm -fsign=EBCDIC` with a PIC S9(10)V99 (X12, X13). `read`: IF X <= 0,
//! IF X < 0 and COMPUTE P = P - X; `cut`: the same with a first byte of X'00'
//! or X'FF'; `moved`: MOVE X to a COMP-3 item, whatever the first byte.

use cobol_decimal::{Pic, SignStyle, Usage};
use cobol_record::Stored;

fn item(first: u8, last: u8) -> Stored {
    let mut pic = Pic::new(10, 2, true, Usage::Display);
    pic.sign_style = SignStyle::Ebcdic;
    let mut bytes = b"000000000100".to_vec();
    (bytes[0], bytes[11]) = (first, last);
    Stored { bytes, pic }
}

#[test]
fn a_signed_item_is_left_as_cobc_leaves_it() {
    let mut checked = 0;
    for line in include_str!("sign.txt").lines() {
        let (what, hex) = line.split_once(' ').unwrap();
        for last in 0..=255u8 {
            let at = 2 * usize::from(last);
            let want = u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
            let firsts: &[u8] = match what {
                "read" => b"0 A",
                "cut" => b"\x00\xFF",
                _ => b"0 A\x00\xFF",
            };
            for &first in firsts {
                let mut left = item(first, last);
                match what {
                    "moved" => left.moved(),
                    _ => left.read(),
                }
                assert_eq!(left, item(first, want), "{what} {first:02X} {last:02X}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 256 * 10);
}

#[test]
fn an_unsigned_item_is_left_alone() {
    let mut one = item(b'0', b'z');
    one.pic.signed = false;
    let mut left = one.clone();
    left.read();
    left.moved();
    assert_eq!(left, one);
}
