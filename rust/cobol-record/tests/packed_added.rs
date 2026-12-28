//! What cobc 3.2 leaves in a COMP-3 item an ADD adds to, whatever the bytes of
//! the two items are: a line of `packed_added.txt` has a PIC S9(9)V99 COMP-3 A,
//! another D, and A after `ADD D TO A`. Of the pairs measured those are left
//! out where libcob reads past its own table.

use cobol_record::runtime::packed_added;

fn bytes(hex: &str) -> Vec<u8> {
    let pairs = (0..hex.len()).step_by(2);
    pairs
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn an_add_leaves_what_cobc_leaves() {
    let mut checked = 0;
    for line in include_str!("packed_added.txt").lines() {
        let items: Vec<_> = line.split(' ').map(bytes).collect();
        assert_eq!(packed_added(&items[0], &items[1]), items[2], "{line}");
        checked += 1;
    }
    assert_eq!(checked, 4000);
}
