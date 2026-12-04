//! CSV as password managers write it (RFC 4180): fields split by commas, a field in double
//! quotes may hold commas, line breaks and `""` for a quote; lines end in CRLF or LF; a UTF-8
//! byte-order mark may lead. Parsed with limits, because the file is anyone's: a record of more
//! than [`MAX_COLUMNS`] fields or a field longer than [`MAX_FIELD`] stops the parse, and so does
//! an unclosed quote (which would swallow the rest of the file into one field).
//!
//! Nothing here ever says what a field held: an error names a line number, never its text.

use zeroize::Zeroize as _;

/// The most fields a record may have. Every manager's export has fewer than 20.
pub const MAX_COLUMNS: usize = 64;
/// The longest field, in bytes: notes can be long, a password or an address never is.
pub const MAX_FIELD: usize = 64 * 1024;
/// The most records read.
pub const MAX_RECORDS: usize = 100_000;

/// The records of a CSV file, the header first. Every field is wiped when this is dropped.
#[derive(Default)]
pub struct Records(pub Vec<Vec<String>>);

impl Drop for Records {
    fn drop(&mut self) {
        for record in &mut self.0 {
            for field in record.iter_mut() {
                field.zeroize();
            }
        }
    }
}

impl std::fmt::Debug for Records {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Records({} records)", self.0.len())
    }
}

/// Why a file isn't CSV this reads, by line (1-based). Never what the line held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsvError {
    NotText,
    UnclosedQuote {
        line: usize,
    },
    TooManyColumns {
        line: usize,
    },
    FieldTooLong {
        line: usize,
    },
    TooManyRecords,
    /// A quote in the middle of a field that wasn't quoted from its start, or text after a
    /// closing quote: not CSV, or a file cut short.
    StrayQuote {
        line: usize,
    },
}

impl std::fmt::Display for CsvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CsvError::NotText => write!(f, "the file isn't UTF-8 text"),
            CsvError::UnclosedQuote { line } => {
                write!(f, "a quoted field that starts on line {line} never ends")
            }
            CsvError::TooManyColumns { line } => {
                write!(f, "line {line} has more than {MAX_COLUMNS} fields")
            }
            CsvError::FieldTooLong { line } => write!(f, "a field on line {line} is too long"),
            CsvError::TooManyRecords => write!(f, "the file has more than {MAX_RECORDS} lines"),
            CsvError::StrayQuote { line } => write!(f, "line {line} has a misplaced quote"),
        }
    }
}

/// Parse `bytes` as CSV. Blank lines are skipped.
pub fn parse(bytes: &[u8]) -> Result<Records, CsvError> {
    let text = std::str::from_utf8(bytes).map_err(|_| CsvError::NotText)?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut records = Records::default();
    let mut record: Vec<String> = vec![];
    let mut field = String::new();
    // Where we are: at a field's start, in a plain field, in a quoted one, or just past a quote
    // inside a quoted one (a second quote makes it a literal one; anything else closes it).
    #[derive(PartialEq)]
    enum At {
        Start,
        Plain,
        Quoted,
        QuoteInQuoted,
    }
    let mut at = At::Start;
    let mut line = 1usize;
    let mut quote_line = 1usize;
    // A record always has at least one field: "a" is one, "" (a blank line) is skipped.
    let mut any = false;

    fn push(field: &mut String, c: char, line: usize) -> Result<(), CsvError> {
        if field.len() + c.len_utf8() > MAX_FIELD {
            return Err(CsvError::FieldTooLong { line });
        }
        field.push(c);
        Ok(())
    }
    let end_field = |record: &mut Vec<String>, field: &mut String, line: usize| {
        if record.len() >= MAX_COLUMNS {
            return Err(CsvError::TooManyColumns { line });
        }
        record.push(std::mem::take(field));
        Ok(())
    };

    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match at {
            At::Quoted => match c {
                '"' => at = At::QuoteInQuoted,
                '\n' => {
                    line += 1;
                    push(&mut field, c, line)?;
                }
                _ => push(&mut field, c, line)?,
            },
            At::QuoteInQuoted if c == '"' => {
                push(&mut field, '"', line)?;
                at = At::Quoted;
            }
            _ => {
                // Start, Plain, or just after a closing quote.
                let closed = at == At::QuoteInQuoted;
                match c {
                    ',' => {
                        end_field(&mut record, &mut field, line)?;
                        at = At::Start;
                        any = true;
                    }
                    '\r' if chars.peek() == Some(&'\n') => {}
                    '\n' | '\r' => {
                        if any || !field.is_empty() || closed || !record.is_empty() {
                            end_field(&mut record, &mut field, line)?;
                            if records.0.len() >= MAX_RECORDS {
                                return Err(CsvError::TooManyRecords);
                            }
                            records.0.push(std::mem::take(&mut record));
                        }
                        any = false;
                        at = At::Start;
                        line += 1;
                    }
                    '"' if at == At::Start => {
                        at = At::Quoted;
                        quote_line = line;
                        any = true;
                    }
                    '"' => return Err(CsvError::StrayQuote { line }),
                    _ if closed => return Err(CsvError::StrayQuote { line }),
                    _ => {
                        push(&mut field, c, line)?;
                        at = At::Plain;
                        any = true;
                    }
                }
            }
        }
    }
    match at {
        At::Quoted => return Err(CsvError::UnclosedQuote { line: quote_line }),
        _ if any || !field.is_empty() || !record.is_empty() => {
            end_field(&mut record, &mut field, line)?;
            if records.0.len() >= MAX_RECORDS {
                return Err(CsvError::TooManyRecords);
            }
            records.0.push(record);
        }
        _ => {}
    }
    Ok(records)
}

/// Write `records` as CSV: every field quoted, quotes doubled, lines ending in LF. A field that
/// starts with `=`, `+`, `-` or `@` is written as it is: Trek's export is for password managers
/// to read back, which take text as text.
pub fn write(records: &[Vec<&str>]) -> zeroize::Zeroizing<String> {
    let mut out = zeroize::Zeroizing::new(String::new());
    for record in records {
        for (i, field) in record.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('"');
            for c in field.chars() {
                if c == '"' {
                    out.push('"');
                }
                out.push(c);
            }
            out.push('"');
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<Vec<String>> {
        parse(text.as_bytes()).unwrap().0.clone()
    }

    #[test]
    fn plain_quoted_and_multiline_fields() {
        assert_eq!(
            rows("a,b,c\r\n1,\"two, too\",\"say \"\"hi\"\"\"\n"),
            vec![vec!["a", "b", "c"], vec!["1", "two, too", "say \"hi\""]]
        );
        assert_eq!(
            rows("x,\"line1\nline2\"\n"),
            vec![vec!["x", "line1\nline2"]]
        );
        // Empty fields, a trailing one, a last line with no break, a BOM, blank lines.
        assert_eq!(
            rows("\u{FEFF}a,,c,\n\n1,2,3,4"),
            vec![vec!["a", "", "c", ""], vec!["1", "2", "3", "4"]]
        );
        assert_eq!(rows("\"\"\n"), vec![vec![""]]);
        assert_eq!(rows(""), Vec::<Vec<String>>::new());
    }

    #[test]
    fn broken_files_stop_with_the_line_and_never_the_text() {
        let e = parse(b"a,b\n1,\"secret-ish never closed\n2,3").unwrap_err();
        assert_eq!(e, CsvError::UnclosedQuote { line: 2 });
        assert!(!e.to_string().contains("secret"));
        assert_eq!(
            parse(b"a,b\n1,x\"y\n").unwrap_err(),
            CsvError::StrayQuote { line: 2 }
        );
        assert_eq!(
            parse(b"\"a\"b\n").unwrap_err(),
            CsvError::StrayQuote { line: 1 }
        );
        assert_eq!(parse(&[0xff, 0xfe, 0x00]).unwrap_err(), CsvError::NotText);
        let wide = vec!["x"; MAX_COLUMNS + 1].join(",");
        assert_eq!(
            parse(wide.as_bytes()).unwrap_err(),
            CsvError::TooManyColumns { line: 1 }
        );
        let long = format!("a\n{}\n", "y".repeat(MAX_FIELD + 1));
        assert_eq!(
            parse(long.as_bytes()).unwrap_err(),
            CsvError::FieldTooLong { line: 2 }
        );
        let many = "a\n".repeat(MAX_RECORDS + 1);
        assert_eq!(
            parse(many.as_bytes()).unwrap_err(),
            CsvError::TooManyRecords
        );
    }

    #[test]
    fn what_trek_writes_reads_back() {
        let tricky = [
            "plain",
            "comma, inside",
            "quote \" inside",
            "line\nbreak",
            "",
        ];
        let text = write(&[tricky.to_vec(), vec!["a", "b", "c", "d", "e"]]);
        assert_eq!(
            rows(&text),
            vec![
                tricky.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                ["a", "b", "c", "d", "e"].map(String::from).to_vec()
            ]
        );
    }

    /// Fuzz-style: random bytes, and random mixes of CSV's own characters, never panic or run
    /// past the limits; whatever parses writes back to the same records.
    #[test]
    fn random_input_never_panics() {
        let mut seed = 0x9e3779b97f4a7c15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let alphabet = [b'a', b',', b'"', b'\n', b'\r', b' ', 0xc3, 0xa9, b'x'];
        for round in 0..4000 {
            let len = (next() % 200) as usize;
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    if round % 2 == 0 {
                        alphabet[(next() % alphabet.len() as u64) as usize]
                    } else {
                        next() as u8
                    }
                })
                .collect();
            if let Ok(records) = parse(&bytes) {
                for r in &records.0 {
                    assert!(r.len() <= MAX_COLUMNS);
                }
                let borrowed: Vec<Vec<&str>> = records
                    .0
                    .iter()
                    .map(|r| r.iter().map(String::as_str).collect())
                    .collect();
                let again = parse(write(&borrowed).as_bytes()).unwrap();
                // A record of one empty field writes as `""`, which reads back the same.
                assert_eq!(again.0, records.0);
            }
        }
    }
}
