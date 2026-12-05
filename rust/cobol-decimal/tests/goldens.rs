//! Replay every case recorded from GnuCOBOL 3.2.0 (`cobol2rust.goldens`) and
//! require the same display form, storage bytes and size-error outcome.

use cobol_decimal::{compute, Expr, Field, Pic, Store, Usage};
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
    fn pic(&self) -> Pic {
        let usage = match self.usage.as_str() {
            "display" => Usage::Display,
            "comp-3" => Usage::Comp3,
            "comp" => Usage::Comp,
            other => panic!("unknown usage {other}"),
        };
        Pic::new(self.int_digits, self.scale, self.signed, usage)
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

#[test]
fn every_golden_case_matches_gnucobol() {
    let text = include_str!("goldens.jsonl");
    let mut checked = 0;
    let mut failures = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let case: Golden = serde_json::from_str(line).expect("golden line parses");
        let fields: Vec<Field> = case
            .operands
            .iter()
            .map(|o| Field::with_value(o.pic.pic(), &o.value).expect("operand fits"))
            .collect();
        let mut target = Field::with_value(case.target.pic(), &case.initial).expect("initial fits");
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
    assert!(checked >= 4000, "only {checked} golden cases found");
    assert!(
        failures.is_empty(),
        "{} of {} cases differ from GnuCOBOL; first ones:\n{}",
        failures.len(),
        checked,
        failures
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
