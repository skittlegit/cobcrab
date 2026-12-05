//! Replay every case recorded from GnuCOBOL 3.2.0 (`cobcrab.goldens`) and
//! require the same display form, storage bytes and size-error outcome
//! (for a raw-move case: the target's and the source's bytes).

use cobol_decimal::{compute, move_display, Expr, Field, Pic, SignStyle, Store, Usage};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct JsonPic {
    int_digits: u32,
    scale: u32,
    signed: bool,
    usage: String,
}

impl JsonPic {
    fn pic(&self, sign: SignStyle) -> Pic {
        let usage = match self.usage.as_str() {
            "display" => Usage::Display,
            "comp-3" => Usage::Comp3,
            "comp" => Usage::Comp,
            other => panic!("unknown usage {other}"),
        };
        Pic::new(self.int_digits, self.scale, self.signed, usage).with_sign_style(sign)
    }
}

#[derive(Deserialize)]
struct Operand {
    pic: JsonPic,
    value: String,
}

#[derive(Deserialize)]
struct Expected {
    display: String,
    hex: String,
    size_error: bool,
    #[serde(default)]
    source_hex: String,
}

#[derive(Deserialize)]
struct Golden {
    case_id: String,
    kind: String,
    operands: Vec<Operand>,
    expr: Value,
    target: JsonPic,
    initial: String,
    rounded: bool,
    on_size_error: bool,
    #[serde(default)]
    sign: String,
    expect: Expected,
}

fn expr<'a>(json: &Value, fields: &'a [Field]) -> Expr<'a> {
    let parts = json.as_array().expect("expression is a list");
    let op = parts[0].as_str().expect("operator");
    if op == "v" {
        return Expr::field(&fields[parts[1].as_u64().expect("index") as usize]);
    }
    let left = expr(&parts[1], fields);
    let right = expr(&parts[2], fields);
    match op {
        "+" => left.add(right),
        "-" => left.sub(right),
        "*" => left.mul(right),
        "/" => left.div(right),
        other => panic!("unknown operator {other}"),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect()
}

/// Replay one JSONL file of golden cases; return (cases checked, failures).
fn replay(text: &str) -> (usize, Vec<String>) {
    let mut checked = 0;
    let mut failures = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let case: Golden = serde_json::from_str(line).expect("golden line parses");
        let sign = match case.sign.as_str() {
            "" | "ascii" => SignStyle::Ascii,
            "ebcdic" => SignStyle::Ebcdic,
            other => panic!("unknown sign style {other}"),
        };
        if case.kind == "raw-move" {
            let mut source = unhex(&case.operands[0].value);
            let from = case.operands[0].pic.pic(sign);
            let target = move_display(&mut source, from, case.target.pic(sign));
            let got = (hex(&target), hex(&source));
            let want = (case.expect.hex.clone(), case.expect.source_hex.clone());
            if got != want {
                failures.push(format!("{}: want {:?}, got {:?}", case.case_id, want, got));
            }
            checked += 1;
            continue;
        }
        let fields: Vec<Field> = case
            .operands
            .iter()
            .map(|o| Field::with_value(o.pic.pic(sign), &o.value).expect("operand fits"))
            .collect();
        let mut target =
            Field::with_value(case.target.pic(sign), &case.initial).expect("initial fits");
        let size_error = if case.kind == "move" {
            target.move_from(&fields[0]);
            false
        } else {
            let mode = Store {
                rounded: case.rounded,
                on_size_error: case.on_size_error,
            };
            compute(&mut target, &expr(&case.expr, &fields), mode).is_err()
        };
        let got = (target.display(), hex(&target.to_bytes()), size_error);
        let want = (
            case.expect.display.clone(),
            case.expect.hex.clone(),
            case.expect.size_error,
        );
        if got != want {
            failures.push(format!("{}: want {:?}, got {:?}", case.case_id, want, got));
        }
        checked += 1;
    }
    (checked, failures)
}

fn assert_all_match(name: &str, text: &str, minimum: usize) {
    let (checked, failures) = replay(text);
    assert!(
        checked >= minimum,
        "{name}: only {checked} golden cases found"
    );
    assert!(
        failures.is_empty(),
        "{name}: {} of {} cases differ from GnuCOBOL; first ones:
{}",
        failures.len(),
        checked,
        failures.iter().take(20).cloned().collect::<Vec<_>>().join(
            "
"
        )
    );
}

#[test]
fn every_golden_case_matches_gnucobol() {
    assert_all_match("goldens.jsonl", include_str!("goldens.jsonl"), 4000);
}

#[test]
fn every_ebcdic_sign_golden_case_matches_gnucobol() {
    assert_all_match(
        "goldens-ebcdic.jsonl",
        include_str!("goldens-ebcdic.jsonl"),
        4000,
    );
}

/// Replay a held-out file: `GOLDENS=path cargo test -- --ignored held_out`.
#[test]
#[ignore = "needs GOLDENS=<path to a recorded jsonl file>"]
fn held_out_goldens_match_gnucobol() {
    let path = std::env::var("GOLDENS").expect("set GOLDENS to a jsonl file");
    let text = std::fs::read_to_string(&path).expect("GOLDENS file is readable");
    assert_all_match(&path, &text, 1);
}
