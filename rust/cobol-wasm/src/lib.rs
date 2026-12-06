//! X5: `cobol-decimal` compiled to WebAssembly for the demo page
//! (`python -m cobcrab.web`).
//!
//! The interface is one text request per call, tab-separated, so a page
//! needs no bindings generator:
//!
//! - `store \t sign \t pic \t value`: the bytes of `pic` with `VALUE value`;
//! - `move \t sign \t from-pic \t value \t to-pic \t initial`: `MOVE` of the
//!   first to the second, which held `initial`;
//! - `edit \t sign \t from-pic \t value \t edited-pic`: `MOVE` into a
//!   numeric-edited item.
//!
//! `sign` is `ascii` or `ebcdic` (cobc's `-fsign=`). The answer is `ok \t
//! hex \t text` (the bytes, and DISPLAY's form or the edited text), or
//! `error \t why`. `cobcrab`'s tests replay the GnuCOBOL goldens through the
//! compiled module.

use cobol_decimal::{Edited, Field, Pic, SignStyle};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn pic(text: &str, sign: SignStyle) -> Result<Pic, String> {
    Ok(Pic::parse(text)?.with_sign_style(sign))
}

fn value(pic: Pic, literal: &str) -> Result<Field, String> {
    Field::with_value(pic, literal).map_err(|e| format!("{literal}: {e}"))
}

/// Answer one request.
pub fn handle(request: &str) -> String {
    match answer(request) {
        Ok((bytes, text)) => format!("ok\t{}\t{text}", hex(&bytes)),
        Err(why) => format!("error\t{why}"),
    }
}

fn answer(request: &str) -> Result<(Vec<u8>, String), String> {
    let parts: Vec<&str> = request.split('\t').collect();
    let sign = match parts.get(1).copied() {
        Some("ascii") => SignStyle::Ascii,
        Some("ebcdic") => SignStyle::Ebcdic,
        _ => return Err("the sign style is ascii or ebcdic".into()),
    };
    match parts.as_slice() {
        ["store", _, p, v] => {
            let field = value(pic(p, sign)?, v)?;
            Ok((field.to_bytes(), field.display()))
        }
        ["move", _, from, v, to, initial] => {
            let source = value(pic(from, sign)?, v)?;
            let mut target = value(pic(to, sign)?, initial)?;
            target.move_from(&source);
            Ok((target.to_bytes(), target.display()))
        }
        ["edit", _, from, v, edited] => {
            let source = value(pic(from, sign)?, v)?;
            let edited = Edited::parse(edited)?;
            let bytes = source.edited(&edited);
            let text = bytes.iter().map(|&b| b as char).collect();
            Ok((bytes, text))
        }
        _ => Err("store, move or edit, with their fields".into()),
    }
}

/// Room for a request of `len` bytes, for the page to fill.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len);
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

/// Give back a buffer from [`alloc`] or an answer from [`call`].
///
/// # Safety
///
/// `ptr` and `len` must come from one of those calls, and be given back
/// once.
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len));
}

/// Answer the request in `ptr[..len]` (UTF-8). The answer's address is in
/// the high 32 bits of the result and its length in the low 32.
///
/// # Safety
///
/// `ptr[..len]` must be memory the caller owns, as [`alloc`] gives it.
#[no_mangle]
pub unsafe extern "C" fn call(ptr: *const u8, len: usize) -> u64 {
    let request = std::slice::from_raw_parts(ptr, len);
    let answer = match std::str::from_utf8(request) {
        Ok(text) => handle(text),
        Err(_) => "error\tthe request is not UTF-8".to_string(),
    };
    let mut bytes = answer.into_bytes();
    bytes.shrink_to_fit();
    let (out, out_len) = (bytes.as_mut_ptr(), bytes.len());
    std::mem::forget(bytes);
    ((out as u64) << 32) | out_len as u64
}

#[cfg(test)]
mod tests {
    use super::handle;

    #[test]
    fn answers_store_move_and_edit() {
        assert_eq!(
            handle("store\tascii\tS9(5)V99 COMP-3\t-123.45"),
            "ok\t0012345D\t-0012345"
        );
        // -fsign=EBCDIC: the sign is overpunched on the last digit ('J').
        assert_eq!(
            handle("move\tebcdic\tS9(3)V99\t-1.5\tS9(2)\t0"),
            "ok\t304A\t01-"
        );
        assert_eq!(
            handle("edit\tascii\tS9(5)V99\t-1234.5\t$$,$$9.99CR"),
            "ok\t24312C3233342E35304352\t$1,234.50CR"
        );
        assert!(handle("store\tascii\tX(3)\t1").starts_with("error\t"));
        assert!(handle("nonsense").starts_with("error\t"));
    }
}
