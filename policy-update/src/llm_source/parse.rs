//! Strict parser of raw model output into a STEPS44 body.
//!
//! The output may hold prose lines around exactly one **directive line**.
//! A directive line is a line whose text, with ASCII spaces and tabs trimmed
//! from both ends, starts with `TABLE:` or `EDIT:` (case-sensitive):
//!
//! * `TABLE: v0,v1,...,v43`: the whole body, base first, then 43 steps.
//! * `EDIT: i=v,i=v,...`: a constrained edit of the parent table ("change
//!   these cells, keep the rest", spec §7 output 3). Indices are `0..=43`,
//!   no index twice, 1 to 44 pairs.
//!
//! Values are decimal: an optional `-`, then 1 to 19 ASCII digits. A `+`,
//! an empty field, any other character, or a value outside `i64` is an
//! error, never a panic. An edit index is ASCII digits only (no sign); any
//! digit string above 43, however long, is out of range. ASCII spaces and
//! tabs around fields are allowed.
//!
//! Rejected before any line is read: input over [`MAX_OUTPUT_BYTES`], any
//! NUL byte, and invalid UTF-8. Then: more than [`MAX_LINES`] lines, any line
//! over [`MAX_LINE_BYTES`], no directive line, or more than one (two
//! directives are ambiguous, whichever forms they take). Lines end at `\n`,
//! and a final `\n` does not start another line; one trailing `\r` is
//! dropped from each line.
//!
//! The parser checks syntax only. Values that break the checker's rules
//! are left to `repair` (and admission re-checks).

use crate::steps44::{Steps44, STEPS44_LEN};

/// Largest raw output accepted, in bytes.
pub const MAX_OUTPUT_BYTES: usize = 16 * 1024;
/// Largest number of lines accepted.
pub const MAX_LINES: usize = 256;
/// Largest line accepted, in bytes. With single spaces, a full table of
/// `i64::MIN` values is 930 bytes and a 44-cell edit of them is 1,051.
pub const MAX_LINE_BYTES: usize = 1152;
/// Most digits in one number (`i64::MAX` has 19).
const MAX_DIGITS: usize = 19;

const TABLE_PREFIX: &str = "TABLE:";
const EDIT_PREFIX: &str = "EDIT:";

/// One edited cell. The parser only yields indices `0..=43`; a hand-built
/// edit with a larger index is ignored by [`ParsedOutput::apply`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellEdit {
    /// Body index, `0..=43` (0 is the base).
    pub index: usize,
    /// New value.
    pub value: i64,
}

/// A parsed directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedOutput {
    /// A whole table.
    Table(Box<Steps44>),
    /// Cell edits to apply to the parent.
    Edit(Vec<CellEdit>),
}

impl ParsedOutput {
    /// The table this output describes, given the parent it edits. Edits
    /// with an index outside `0..=43` (possible only in a hand-built value)
    /// are skipped.
    #[must_use]
    pub fn apply(&self, parent: &Steps44) -> Steps44 {
        match self {
            ParsedOutput::Table(t) => **t,
            ParsedOutput::Edit(edits) => {
                let mut body = parent.to_body();
                for e in edits {
                    if let Some(cell) = body.get_mut(e.index) {
                        *cell = e.value;
                    }
                }
                Steps44::from_body(&body).unwrap_or(*parent)
            }
        }
    }
}

/// Why raw output was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// More than [`MAX_OUTPUT_BYTES`].
    TooLong {
        /// Bytes received.
        len: usize,
    },
    /// A NUL byte.
    Nul,
    /// Not UTF-8.
    NotUtf8,
    /// More than [`MAX_LINES`] lines.
    TooManyLines,
    /// A line over [`MAX_LINE_BYTES`].
    LineTooLong {
        /// Zero-based line number.
        line: usize,
    },
    /// No directive line.
    NoDirective,
    /// More than one directive line.
    Ambiguous,
    /// A `TABLE:` line without exactly 44 numbers.
    WrongCount {
        /// Fields found (counting stops at 45).
        got: usize,
    },
    /// A field that is not a decimal number.
    BadNumber {
        /// Zero-based field index.
        field: usize,
    },
    /// A number outside `i64`.
    Overflow {
        /// Zero-based field index.
        field: usize,
    },
    /// An `EDIT:` pair not of the form `index=value`, or an empty edit.
    BadEdit {
        /// Zero-based pair index.
        field: usize,
    },
    /// An edit index above 43.
    IndexOutOfRange {
        /// Zero-based pair index.
        field: usize,
    },
    /// An edit index given twice.
    DuplicateIndex {
        /// The index.
        index: usize,
    },
    /// More than 44 edits.
    TooManyEdits,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::TooLong { len } => write!(f, "output of {len} bytes exceeds the cap"),
            ParseError::Nul => f.write_str("output contains NUL"),
            ParseError::NotUtf8 => f.write_str("output is not UTF-8"),
            ParseError::TooManyLines => f.write_str("too many lines"),
            ParseError::LineTooLong { line } => write!(f, "line {line} too long"),
            ParseError::NoDirective => f.write_str("no TABLE or EDIT line"),
            ParseError::Ambiguous => f.write_str("more than one TABLE or EDIT line"),
            ParseError::WrongCount { got } => write!(f, "expected 44 numbers, got {got}"),
            ParseError::BadNumber { field } => write!(f, "field {field} is not a number"),
            ParseError::Overflow { field } => write!(f, "field {field} overflows i64"),
            ParseError::BadEdit { field } => write!(f, "edit {field} malformed"),
            ParseError::IndexOutOfRange { field } => write!(f, "edit {field} index out of range"),
            ParseError::DuplicateIndex { index } => write!(f, "index {index} edited twice"),
            ParseError::TooManyEdits => f.write_str("more than 44 edits"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Parse raw model output (see the module docs).
///
/// # Errors
/// The first [`ParseError`] found.
pub fn parse_output(raw: &[u8]) -> Result<ParsedOutput, ParseError> {
    if raw.len() > MAX_OUTPUT_BYTES {
        return Err(ParseError::TooLong { len: raw.len() });
    }
    if raw.contains(&0) {
        return Err(ParseError::Nul);
    }
    let text = std::str::from_utf8(raw).map_err(|_| ParseError::NotUtf8)?;
    let directive = find_directive(text)?;
    if let Some(rest) = directive.strip_prefix(TABLE_PREFIX) {
        parse_table(rest).map(|t| ParsedOutput::Table(Box::new(t)))
    } else if let Some(rest) = directive.strip_prefix(EDIT_PREFIX) {
        parse_edit(rest).map(ParsedOutput::Edit)
    } else {
        Err(ParseError::NoDirective)
    }
}

/// The single trimmed directive line.
fn find_directive(text: &str) -> Result<&str, ParseError> {
    let mut found = None;
    let text = text.strip_suffix('\n').unwrap_or(text);
    for (n, line) in text.split('\n').enumerate() {
        if n >= MAX_LINES {
            return Err(ParseError::TooManyLines);
        }
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.len() > MAX_LINE_BYTES {
            return Err(ParseError::LineTooLong { line: n });
        }
        let t = trim_field(line);
        if t.starts_with(TABLE_PREFIX) || t.starts_with(EDIT_PREFIX) {
            if found.is_some() {
                return Err(ParseError::Ambiguous);
            }
            found = Some(t);
        }
    }
    found.ok_or(ParseError::NoDirective)
}

fn parse_table(rest: &str) -> Result<Steps44, ParseError> {
    let mut body = Vec::with_capacity(STEPS44_LEN);
    for (field, tok) in rest.split(',').enumerate() {
        if field >= STEPS44_LEN {
            return Err(ParseError::WrongCount {
                got: STEPS44_LEN + 1,
            });
        }
        body.push(parse_i64(trim_field(tok), field)?);
    }
    Steps44::from_body(&body).ok_or(ParseError::WrongCount { got: body.len() })
}

fn parse_edit(rest: &str) -> Result<Vec<CellEdit>, ParseError> {
    let mut edits: Vec<CellEdit> = Vec::new();
    for (field, pair) in rest.split(',').enumerate() {
        if field >= STEPS44_LEN {
            return Err(ParseError::TooManyEdits);
        }
        let (i, v) = pair.split_once('=').ok_or(ParseError::BadEdit { field })?;
        let index = parse_index(trim_field(i), field)?;
        let value = parse_i64(trim_field(v), field)?;
        if edits.iter().any(|e| e.index == index) {
            return Err(ParseError::DuplicateIndex { index });
        }
        edits.push(CellEdit { index, value });
    }
    Ok(edits)
}

/// Edit index: ASCII digits only, below 44. Saturating, so any length of
/// digits is out of range rather than malformed.
fn parse_index(tok: &str, field: usize) -> Result<usize, ParseError> {
    if tok.is_empty() || !tok.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::BadEdit { field });
    }
    let n = tok.bytes().fold(0usize, |acc, b| {
        acc.saturating_mul(10).saturating_add(usize::from(b - b'0'))
    });
    if n < STEPS44_LEN {
        Ok(n)
    } else {
        Err(ParseError::IndexOutOfRange { field })
    }
}

fn trim_field(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t')
}

/// Decimal `i64`: optional `-`, then 1 to 19 ASCII digits, checked
/// arithmetic throughout.
fn parse_i64(tok: &str, field: usize) -> Result<i64, ParseError> {
    let (neg, digits) = match tok.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, tok),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::BadNumber { field });
    }
    if digits.len() > MAX_DIGITS {
        return Err(ParseError::Overflow { field });
    }
    // Accumulate negatively so i64::MIN parses.
    let mut acc: i64 = 0;
    for b in digits.bytes() {
        let d = i64::from(b - b'0');
        acc = acc
            .checked_mul(10)
            .and_then(|a| a.checked_sub(d))
            .ok_or(ParseError::Overflow { field })?;
    }
    if neg {
        Ok(acc)
    } else {
        acc.checked_neg().ok_or(ParseError::Overflow { field })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256;
    use crate::prf::Prf;

    fn boxed(body: &[i64]) -> ParsedOutput {
        ParsedOutput::Table(Box::new(Steps44::from_body(body).unwrap()))
    }

    fn table_line(body: &[i64]) -> String {
        let v: Vec<String> = body.iter().map(i64::to_string).collect();
        format!("TABLE: {}", v.join(","))
    }

    /// The fixed rule with base 0, so every body starts `0,`.
    fn rule_body() -> Vec<i64> {
        Steps44::fixed_rule().canonical().to_body()
    }

    #[test]
    fn table_with_prose_parses() {
        let body = rule_body();
        let text = format!(
            "Here is my proposal.\nI kept the rule.\n  {}  \r\nThanks!",
            table_line(&body)
        );
        let got = parse_output(text.as_bytes()).unwrap();
        assert_eq!(got, boxed(&body));
    }

    #[test]
    fn spaces_and_extremes_parse() {
        let mut body = vec![0i64; STEPS44_LEN];
        body[0] = i64::MIN;
        body[1] = i64::MAX;
        body[2] = -0;
        let v: Vec<String> = body.iter().map(i64::to_string).collect();
        let text = format!("TABLE:{}", v.join(" ,\t"));
        let got = parse_output(text.as_bytes()).unwrap();
        assert_eq!(got, boxed(&body));
    }

    #[test]
    fn edit_applies_to_parent() {
        let parent = Steps44::fixed_rule();
        let got = parse_output(b"ok\nEDIT: 1=-300, 43=4 ,0=9\n").unwrap();
        let ParsedOutput::Edit(edits) = &got else {
            panic!("not an edit")
        };
        assert_eq!(edits.len(), 3);
        let mut want = parent.to_body();
        want[1] = -300;
        want[43] = 4;
        want[0] = 9;
        assert_eq!(got.apply(&parent).to_body(), want);
        // A table ignores the parent.
        let t = boxed(&[0; 44]);
        assert_eq!(t.apply(&parent).to_body(), vec![0; 44]);
    }

    #[test]
    fn full_edit_of_44_cells_is_accepted() {
        let pairs: Vec<String> = (0..STEPS44_LEN).map(|i| format!("{i}=0")).collect();
        let text = format!("EDIT: {}", pairs.join(","));
        let got = parse_output(text.as_bytes()).unwrap();
        assert_eq!(got.apply(&Steps44::fixed_rule()).to_body(), vec![0; 44]);
    }

    #[test]
    fn limits_fit_the_largest_valid_lines() {
        // A full edit of i64::MIN values, the longest single-spaced line.
        let pairs: Vec<String> = (0..STEPS44_LEN)
            .map(|i| format!("{i}={}", i64::MIN))
            .collect();
        let edit = format!("EDIT: {}", pairs.join(","));
        assert_eq!(edit.len(), 1_051);
        assert!(parse_output(edit.as_bytes()).is_ok());
        // MAX_LINES lines, each ending in `\n`.
        let mut text = table_line(&rule_body());
        text.push_str(&"\n".repeat(MAX_LINES));
        assert!(parse_output(text.as_bytes()).is_ok());
        // Leading zeros in an index are fine.
        let got = parse_output(b"EDIT: 007=1").unwrap();
        assert_eq!(
            got,
            ParsedOutput::Edit(vec![CellEdit { index: 7, value: 1 }])
        );
    }

    #[test]
    fn negative_cases() {
        let ok = table_line(&rule_body());
        let mut c43 = rule_body();
        c43.pop();
        let mut c45 = rule_body();
        c45.push(0);
        let plus = ok.replacen("TABLE: 0", "TABLE: +0", 1);
        let over = ok.replacen("TABLE: 0", "TABLE: 9223372036854775808", 1);
        let under = ok.replacen("TABLE: 0", "TABLE: -9223372036854775809", 1);
        let huge = ok.replacen("TABLE: 0", "TABLE: 99999999999999999999999", 1);
        let empty_field = ok.replacen("TABLE: 0,", "TABLE: 0,,", 1);
        let hex = ok.replacen("TABLE: 0", "TABLE: 0x10", 1);
        let float = ok.replacen("TABLE: 0", "TABLE: 1.5", 1);
        let unicode_digit = ok.replacen("TABLE: 0", "TABLE: \u{0661}", 1);
        let full_width_minus = ok.replacen("TABLE: 0", "TABLE: \u{2212}1", 1);
        let long_line = format!("{ok}{}", " ".repeat(MAX_LINE_BYTES));
        let many_lines = format!("{ok}{}", "\n".repeat(MAX_LINES + 1));
        let too_long = "x".repeat(MAX_OUTPUT_BYTES + 1);
        let pairs: Vec<String> = (0..=STEPS44_LEN).map(|i| format!("{}=0", i % 44)).collect();
        let edit45 = format!("EDIT: {}", pairs.join(","));
        let cases: Vec<(Vec<u8>, ParseError)> = vec![
            (b"".to_vec(), ParseError::NoDirective),
            (b"just prose\nno table".to_vec(), ParseError::NoDirective),
            (b"table: 1,2".to_vec(), ParseError::NoDirective),
            (b"Here: TABLE: 1".to_vec(), ParseError::NoDirective),
            (format!("{ok}\n{ok}").into_bytes(), ParseError::Ambiguous),
            (
                format!("{ok}\nEDIT: 1=0").into_bytes(),
                ParseError::Ambiguous,
            ),
            (b"EDIT: 1=0\nEDIT: 2=0".to_vec(), ParseError::Ambiguous),
            (
                table_line(&c43).into_bytes(),
                ParseError::WrongCount { got: 43 },
            ),
            (
                table_line(&c45).into_bytes(),
                ParseError::WrongCount { got: 45 },
            ),
            (b"TABLE:".to_vec(), ParseError::BadNumber { field: 0 }),
            (plus.into_bytes(), ParseError::BadNumber { field: 0 }),
            (over.into_bytes(), ParseError::Overflow { field: 0 }),
            (under.into_bytes(), ParseError::Overflow { field: 0 }),
            (huge.into_bytes(), ParseError::Overflow { field: 0 }),
            (empty_field.into_bytes(), ParseError::BadNumber { field: 1 }),
            (hex.into_bytes(), ParseError::BadNumber { field: 0 }),
            (float.into_bytes(), ParseError::BadNumber { field: 0 }),
            (
                unicode_digit.into_bytes(),
                ParseError::BadNumber { field: 0 },
            ),
            (
                full_width_minus.into_bytes(),
                ParseError::BadNumber { field: 0 },
            ),
            (b"TABLE: -".to_vec(), ParseError::BadNumber { field: 0 }),
            (b"TABLE: --1".to_vec(), ParseError::BadNumber { field: 0 }),
            (long_line.into_bytes(), ParseError::LineTooLong { line: 0 }),
            (many_lines.into_bytes(), ParseError::TooManyLines),
            (
                too_long.into_bytes(),
                ParseError::TooLong {
                    len: MAX_OUTPUT_BYTES + 1,
                },
            ),
            (format!("{ok}\0").into_bytes(), ParseError::Nul),
            (vec![b'T', 0xFF, 0xFE], ParseError::NotUtf8),
            (b"EDIT:".to_vec(), ParseError::BadEdit { field: 0 }),
            (b"EDIT: 1".to_vec(), ParseError::BadEdit { field: 0 }),
            (b"EDIT: x=1".to_vec(), ParseError::BadEdit { field: 0 }),
            (b"EDIT: +1=1".to_vec(), ParseError::BadEdit { field: 0 }),
            (
                b"EDIT: 44=1".to_vec(),
                ParseError::IndexOutOfRange { field: 0 },
            ),
            (b"EDIT: -1=1".to_vec(), ParseError::BadEdit { field: 0 }),
            (b"EDIT: -0=1".to_vec(), ParseError::BadEdit { field: 0 }),
            (
                b"EDIT: 99999999999999999999999=1".to_vec(),
                ParseError::IndexOutOfRange { field: 0 },
            ),
            (b"\x0cEDIT: 1=1".to_vec(), ParseError::NoDirective),
            (
                b"EDIT: 1=1,1=2".to_vec(),
                ParseError::DuplicateIndex { index: 1 },
            ),
            (b"EDIT: 1=1=2".to_vec(), ParseError::BadNumber { field: 0 }),
            (b"EDIT: 1=1,".to_vec(), ParseError::BadEdit { field: 1 }),
            (
                b"EDIT: 3=99999999999999999999".to_vec(),
                ParseError::Overflow { field: 0 },
            ),
            (edit45.into_bytes(), ParseError::TooManyEdits),
        ];
        for (input, want) in cases {
            assert_eq!(
                parse_output(&input),
                Err(want),
                "{:?}",
                String::from_utf8_lossy(&input)
            );
        }
    }

    /// Seeded random bytes and mutations of valid outputs: never a panic
    /// (the only claim; the results are not checked).
    #[test]
    fn fuzz_no_panic() {
        let mut prf = Prf::new(sha256(b"llm-parse-fuzz"));
        let alphabet = b"TABLEDIT:=,-+0123456789 \n\r\t\0x\xff";
        let valid = table_line(&rule_body()).into_bytes();
        for _ in 0..3_000 {
            let len = prf.below(1_200) as usize;
            let junk: Vec<u8> = (0..len)
                .map(|_| {
                    if prf.below(2) == 0 {
                        prf.next_u64() as u8
                    } else {
                        alphabet[prf.below(alphabet.len() as u64) as usize]
                    }
                })
                .collect();
            let _ = parse_output(&junk);
            let mut m = valid.clone();
            for _ in 0..1 + prf.below(4) {
                let i = prf.below(m.len() as u64) as usize;
                match prf.below(3) {
                    0 => m[i] = alphabet[prf.below(alphabet.len() as u64) as usize],
                    1 => m.insert(i, prf.next_u64() as u8),
                    _ => {
                        m.remove(i);
                    }
                }
            }
            let _ = parse_output(&m);
        }
    }
}
