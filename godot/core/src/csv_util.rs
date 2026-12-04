use std::fs::File;
use std::io::{self, BufRead, Read};
use std::path::Path;

/// Open a CSV. Runtime DB2 catalogs require a selected receipt and matching bytes.
pub fn open_csv(path: &Path) -> io::Result<File> {
    crate::db2_source::open_routed_csv(path)
}

/// Open a root-level Retail CSV with its explicit alias receipt.
pub fn open_retail_alias(path: &Path) -> io::Result<File> {
    crate::db2_source::open_retail_alias(path)
}

/// Read a CSV as UTF-8 with the same receipt checks as a streaming reader.
pub fn read_csv_text(path: impl AsRef<Path>) -> io::Result<String> {
    read_utf8(open_csv(path.as_ref())?)
}

pub fn read_retail_alias_text(path: &Path) -> io::Result<String> {
    read_utf8(open_retail_alias(path)?)
}

fn read_utf8(mut reader: File) -> io::Result<String> {
    let mut text = String::new();
    reader.read_to_string(&mut text)?;
    Ok(text)
}

pub fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                fields.push(current);
                current = String::new();
            }
            _ => current.push(ch),
        }
    }
    fields.push(current);
    fields
}

/// The records of CSV `text`, a quoted field may span lines (`Map.csv` descriptions).
pub fn parse_csv_records(text: &str) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record = String::new();
    for line in text.lines() {
        if !record.is_empty() {
            record.push('\n');
        }
        record.push_str(line);
        if record.matches('"').count() % 2 == 0 {
            records.push(parse_csv_line(&record));
            record.clear();
        }
    }
    if !record.is_empty() {
        records.push(parse_csv_line(&record));
    }
    records
}

/// CSV records paired with their starting physical line, including quoted newlines.
pub fn parse_csv_records_with_lines(text: &str) -> Vec<(usize, Vec<String>)> {
    let mut line = 1;
    parse_csv_records(text)
        .into_iter()
        .map(|fields| {
            let start = line;
            line += 1 + fields
                .iter()
                .map(|field| field.matches('\n').count())
                .sum::<usize>();
            (start, fields)
        })
        .collect()
}

pub fn parse_csv_line_trimmed(line: &str) -> Vec<String> {
    parse_csv_line(line)
        .into_iter()
        .map(|field| field.trim().to_string())
        .collect()
}

pub fn header_index(headers: &[String], column: &str, path: &Path) -> Result<usize, String> {
    headers
        .iter()
        .position(|header| header == column)
        .ok_or_else(|| format!("{} missing {column} column", path.display()))
}

/// A DB2 record addressed by its exported column names.
pub struct Db2Row<'a> {
    path: &'a Path,
    line: usize,
    headers: &'a [String],
    fields: &'a [String],
}

impl Db2Row<'_> {
    pub fn field(&self, column: &str) -> Result<&str, String> {
        let index = header_index(self.headers, column, self.path)?;
        self.fields.get(index).map(String::as_str).ok_or_else(|| {
            format!(
                "{}:{}: missing {column} value",
                self.path.display(),
                self.line
            )
        })
    }

    pub fn parse<T: std::str::FromStr>(&self, column: &str) -> Result<T, String>
    where
        T::Err: std::fmt::Display,
    {
        let field = self.field(column)?;
        field.parse().map_err(|error| {
            format!(
                "{}:{}: {column}={field:?}: {error}",
                self.path.display(),
                self.line
            )
        })
    }
}

/// Parse a resolved column without replacing missing or invalid cells with zero.
pub fn parse_field<T: std::str::FromStr>(fields: &[String], index: usize) -> Result<T, String>
where
    T::Err: std::fmt::Display,
{
    let value = fields
        .get(index)
        .ok_or_else(|| format!("missing column {index}"))?;
    value
        .parse()
        .map_err(|error| format!("column {index}={value:?}: {error}"))
}

/// Read every exported record, retaining physical line numbers for diagnostics.
pub fn read_db2_rows(
    path: &Path,
    consume: impl FnMut(&Db2Row<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let text = read_csv_text(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    parse_db2_rows(path, &text, consume)
}

pub(crate) fn read_retail_alias_rows(
    path: &Path,
    consume: impl FnMut(&Db2Row<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let text = read_retail_alias_text(path)
        .map_err(|error| format!("read {}: {error}", path.display()))?;
    parse_db2_rows(path, &text, consume)
}

fn parse_db2_rows(
    path: &Path,
    text: &str,
    mut consume: impl FnMut(&Db2Row<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let mut records = parse_csv_records(text).into_iter();
    let headers = records
        .next()
        .ok_or_else(|| format!("{}:1: missing header", path.display()))?;
    let mut line = 2;
    for fields in records {
        consume(&Db2Row {
            path,
            line,
            headers: &headers,
            fields: &fields,
        })?;
        line += 1 + fields
            .iter()
            .map(|field| field.matches('\n').count())
            .sum::<usize>();
    }
    Ok(())
}

pub fn skip_csv_header<R: BufRead>(reader: &mut R, path: &Path) -> Result<(), String> {
    let mut header = String::new();
    reader
        .read_line(&mut header)
        .map_err(|err| format!("read {} header: {err}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_csv_line_handles_quoted_commas() {
        let fields = parse_csv_line(r#""Hello, World",42,"test""#);
        assert_eq!(fields, vec!["Hello, World", "42", "test"]);
    }

    #[test]
    fn parse_csv_line_handles_escaped_quotes() {
        let fields = parse_csv_line(r#""a ""quoted"" value",x"#);
        assert_eq!(fields, vec![r#"a "quoted" value"#, "x"]);
    }

    #[test]
    fn parse_csv_records_keeps_quoted_newlines_in_one_record() {
        let records = parse_csv_records("ID,Name\n1,\"two\nlines\"\n2,x\n");
        assert_eq!(
            records,
            vec![vec!["ID", "Name"], vec!["1", "two\nlines"], vec!["2", "x"]]
        );
    }

    #[test]
    fn parse_csv_line_trimmed_trims_unquoted_whitespace() {
        let fields = parse_csv_line_trimmed(" a , \" b \" ,c ");
        assert_eq!(fields, vec!["a", "b", "c"]);
    }
    #[test]
    fn numeric_rows_reads_local_pet_species_with_multiline_description_fields() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/db2/active/BattlePetSpecies.csv");
        let mut icons = std::collections::BTreeMap::new();
        let result = read_numeric_rows(&path, ["ID", "IconFileDataID"], |[id, icon]| {
            icons.insert(id, icon);
        });
        assert!(result.is_ok(), "local pet CSV failed: {result:?}");
        let export = std::fs::read_to_string(&path).unwrap();
        let records = parse_csv_records(&export);
        let expected_count = records
            .iter()
            .skip(1)
            .filter(|row| *row != &[String::new()])
            .count();
        assert!(records.iter().flatten().any(|field| field.contains('\n')));
        assert_eq!(
            icons.len(),
            expected_count,
            "every installed species must survive numeric projection"
        );
        assert_eq!(icons[&39], 656559);
        assert!(icons.contains_key(&1530));
    }
}

/// Call `row` with the integer values of `columns` for each record of the CSV export at
/// `path`; other columns may hold quoted text.
pub fn read_numeric_rows<const N: usize>(
    path: &Path,
    columns: [&str; N],
    mut row: impl FnMut([i64; N]),
) -> Result<(), String> {
    let text = read_csv_text(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    let mut records = parse_csv_records_with_lines(&text).into_iter();
    let (_, headers) = records
        .next()
        .ok_or_else(|| format!("{}:1: missing header", path.display()))?;
    for column in columns {
        header_index(&headers, column, path)?;
    }
    for (line, fields) in records {
        let record = Db2Row {
            path,
            line,
            headers: &headers,
            fields: &fields,
        };
        let mut values = [0; N];
        for (value, column) in values.iter_mut().zip(columns) {
            *value = record.parse(column)?;
        }
        row(values);
    }
    Ok(())
}
