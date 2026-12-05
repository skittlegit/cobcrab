//! The record type generated from `tests/data/SAMPLE.cpy`, on hand-made data.

#[rustfmt::skip]
mod sample;

use cobol_record::cobol_decimal::{Field, Pic, Usage};
use cobol_record::{RecordError, Spec};
use sample::{SampleRecord, LAYOUT};

/// An item record: type 'I', stamp, sequence 7 (COMP), quantity -12
/// (COMP-3), price 1234.50 (COMP-3), total -1234.56 (overpunched DISPLAY),
/// three tags with weights (COMP), filler.
fn item_record() -> Vec<u8> {
    let mut r = Vec::new();
    r.extend_from_slice(b"I");
    r.extend_from_slice(b"2026-12-05");
    r.extend_from_slice(&[0, 0, 0, 7]);
    r.extend_from_slice(&[0x00, 0x01, 0x2D]);
    r.extend_from_slice(&[0x00, 0x01, 0x23, 0x45, 0x0C]);
    r.extend_from_slice(b"0000012345O");
    for (tag, weight) in [(b"AAAA", 15u16), (b"BBBB", 2), (b"CCCC", 99)] {
        r.extend_from_slice(tag);
        r.extend_from_slice(&weight.to_be_bytes());
    }
    r.extend_from_slice(b"   ");
    r.extend_from_slice(b"TRAILER ");
    assert_eq!(r.len(), SampleRecord::LEN);
    r
}

#[test]
fn getters_read_every_usage() {
    let record = SampleRecord::from_bytes(&item_record()).unwrap();
    assert_eq!(record.rec_type(), b"I");
    assert_eq!(record.rec_year().unwrap().to_string(), "2026");
    assert_eq!(record.rec_month().unwrap().to_string(), "12");
    assert_eq!(record.rec_seq().unwrap().to_string(), "7");
    assert_eq!(record.item_qty().unwrap().to_string(), "-12");
    assert_eq!(record.item_price().unwrap().to_string(), "1234.50");
    assert_eq!(record.item_total().unwrap().to_string(), "-1234.56");
    assert_eq!(record.item_tag(2), b"BBBB");
    assert_eq!(record.item_weight(1).unwrap().to_string(), "1.5");
    assert_eq!(record.item_weight(3).unwrap().to_string(), "9.9");
    assert_eq!(record.as_bytes(), item_record().as_slice());
}

#[test]
fn setters_move_and_keep_other_bytes() {
    let mut record = SampleRecord::from_bytes(&item_record()).unwrap();
    let amount = Field::with_value(Pic::new(5, 3, true, Usage::Display), "-7.125").unwrap();
    record.set_item_price(&amount);
    record.set_item_total(&amount);
    record.set_item_tag(3, b"Z");
    assert_eq!(record.item_price().unwrap().to_string(), "-7.12");
    assert_eq!(record.item_total().unwrap().to_string(), "-7.12");
    assert_eq!(record.item_tag(3), b"Z   ");
    let mut expected = item_record();
    expected[18..23].copy_from_slice(&[0x00, 0x00, 0x00, 0x71, 0x2D]);
    expected[23..34].copy_from_slice(b"0000000071K");
    expected[46..50].copy_from_slice(b"Z   ");
    assert_eq!(record.as_bytes(), expected.as_slice());
}

#[test]
fn wrong_length_and_bad_numeric_bytes_are_errors() {
    assert!(matches!(
        SampleRecord::from_bytes(b"short"),
        Err(RecordError::Length {
            expected: 63,
            got: 5
        })
    ));
    let mut bytes = item_record();
    bytes[23] = b' ';
    let record = SampleRecord::from_bytes(&bytes).unwrap();
    assert!(
        matches!(record.item_total(), Err(RecordError::Field(name, _)) if name == "ITEM-TOTAL")
    );
}

#[test]
fn layout_selects_views_and_converts_ebcdic() {
    let image = item_record();
    let live: Vec<&str> = LAYOUT
        .live_elementary(&image)
        .map(|s: &Spec| s.name)
        .collect();
    assert!(live.contains(&"ITEM-QTY") && !live.contains(&"REC-BODY"));
    let ebcdic = LAYOUT.to_ebcdic(&image).unwrap();
    // Text converts ('I' is C9 in cp037); packed and binary bytes do not.
    assert_eq!(ebcdic[0], 0xC9);
    assert_eq!(&ebcdic[11..23], &image[11..23]);
    assert_eq!(LAYOUT.from_ebcdic(&ebcdic).unwrap(), image);
    // In a note record the body is text, so the same byte 0x2D ('-')
    // converts to cp037 0x60 instead of staying a packed sign.
    let mut note = image.clone();
    note[0] = b'N';
    let ebcdic = LAYOUT.to_ebcdic(&note).unwrap();
    assert_eq!(image[17], 0x2D);
    assert_eq!(ebcdic[17], 0x60);
}
