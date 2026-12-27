//! What cobc 3.2 reads in a COMP-3 item whose bytes are no number: in
//! `packed.txt`, `COMPUTE W = 999999999 - X` for a PIC S9(9) COMP-3 X of
//! 01 23 45 67 8C with one byte (the number a line begins with) each of the
//! 256 it can be, and an unsigned W of nine digits.

use cobol_record::runtime::packed_operand;

#[test]
fn a_packed_item_is_read_as_cobc_reads_it() {
    let mut checked = 0;
    for line in include_str!("packed.txt").lines() {
        let mut values = line.split(' ').map(|v| v.parse::<i64>().unwrap());
        let at = values.next().unwrap() as usize;
        for (byte, want) in (0..=255u8).zip(values) {
            let mut x = [0x01, 0x23, 0x45, 0x67, 0x8C];
            x[at] = byte;
            let w = (999_999_999 - packed_operand(&x)).abs() % 1_000_000_000;
            assert_eq!(w, want, "byte {at} {byte:02X}");
            checked += 1;
        }
    }
    assert_eq!(checked, 768);
}
