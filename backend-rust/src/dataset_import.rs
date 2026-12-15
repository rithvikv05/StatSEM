//! Dataset file import: CSV/TXT, Excel (`.xlsx`, `.xlsm`, `.xls`, `.xlsb`)
//! and SPSS (`.sav`, `.zsav`).
//!
//! Files come from users and colleagues, so every reader treats its input as
//! untrusted: sizes and counts are bounded before allocation, all reads are
//! bounds-checked (malformed input returns an error, never a panic), and the
//! output is plain columns plus rows of numbers, strings or `null`.
//!
//! Missing data follows the source format: empty cells, Excel error cells and
//! SPSS system-missing values become `null`, and SPSS user-defined missing
//! values (discrete values and ranges) are applied, as SPSS itself does.
use serde_json::{json, Value};
use std::{fs, path::Path};

const MAX_FILE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_CELLS: usize = 20_000_000;
/// Legacy `.xls` sheets are read whole by the spreadsheet library; bound the grid.
const MAX_XLS_CELLS: usize = 8_000_000;
const MAX_COLUMNS: usize = 20_000;
const MAX_CELL_CHARS: usize = 32_767; // Excel's own cell limit

pub struct Imported {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    pub sheets: Vec<String>,
    pub warnings: Vec<String>,
}

/// Reads a dataset file, choosing the reader by extension.
pub fn read(path: &Path, sheet: Option<&str>) -> Result<Imported, String> {
    let meta = fs::metadata(path).map_err(|_| "The data file was not found".to_string())?;
    if !meta.is_file() {
        return Err("Choose a data file".into());
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err("The data file is larger than 1 GB and cannot be imported".into());
    }
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    read_bytes(&extension, &fs::read(path).map_err(|e| e.to_string())?, sheet)
}

/// Parses file contents by extension. Also the entry point for fuzz testing.
pub fn read_bytes(extension: &str, bytes: &[u8], sheet: Option<&str>) -> Result<Imported, String> {
    let imported = match extension {
        "csv" | "txt" | "tsv" => read_delimited(bytes),
        // The spreadsheet library can panic on malformed workbooks (found by fuzzing);
        // contain that and report a damaged file instead.
        "xlsx" | "xlsm" | "xls" | "xlsb" => std::panic::catch_unwind(|| read_spreadsheet(extension, bytes, sheet))
            .unwrap_or_else(|_| Err("The spreadsheet is damaged or uses an unsupported feature".into())),
        "sav" | "zsav" => read_spss(bytes),
        _ => Err("Unsupported file type. Use CSV, TXT, Excel (.xlsx, .xls) or SPSS (.sav).".into()),
    }?;
    finish(imported)
}

/// Shared checks: a header, unique non-empty column names, rectangular rows.
fn finish(mut data: Imported) -> Result<Imported, String> {
    if data.columns.is_empty() {
        return Err("The file has no columns".into());
    }
    if data.columns.len() > MAX_COLUMNS {
        return Err(format!("The file has more than {MAX_COLUMNS} columns"));
    }
    let mut seen = std::collections::HashSet::new();
    let mut renamed = false;
    for (index, column) in data.columns.iter_mut().enumerate() {
        let trimmed = column.trim();
        let base = if trimmed.is_empty() { format!("Column {}", index + 1) } else { trimmed.to_owned() };
        let mut name = base.clone();
        let mut n = 2;
        while !seen.insert(name.to_lowercase()) {
            name = format!("{base} ({n})");
            n += 1;
        }
        renamed |= name != *column;
        *column = name;
    }
    if renamed {
        data.warnings.push("Empty or repeated column names were renamed.".into());
    }
    let width = data.columns.len();
    for row in &mut data.rows {
        row.resize(width, Value::Null);
    }
    data.rows.retain(|row| row.iter().any(|v| !v.is_null()));
    if data.rows.is_empty() {
        return Err("The file has no data rows".into());
    }
    Ok(data)
}

fn guard_cells(rows: usize, columns: usize) -> Result<(), String> {
    if rows.saturating_mul(columns.max(1)) > MAX_CELLS {
        return Err("The dataset is too large to import (more than 20 million cells)".into());
    }
    Ok(())
}

fn text_value(raw: &str) -> Value {
    let text = raw.trim();
    if text.is_empty() {
        return Value::Null;
    }
    if let Some(number) = parse_number(text) {
        return json!(number);
    }
    json!(text.chars().take(MAX_CELL_CHARS).collect::<String>())
}

fn parse_number(text: &str) -> Option<f64> {
    // Reject forms Rust accepts but researchers would not mean as numbers.
    let lower = text.to_ascii_lowercase();
    if lower.contains("inf") || lower.contains("nan") || text.starts_with('+') && text.len() == 1 {
        return None;
    }
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

// ---------------------------------------------------------------------------
// CSV / TXT
// ---------------------------------------------------------------------------

fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        let encoding = if bytes[0] == 0xFF { encoding_rs::UTF_16LE } else { encoding_rs::UTF_16BE };
        return encoding.decode(&bytes[2..]).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        // Spreadsheet programs on Windows usually save CSV as Windows-1252.
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// Picks the delimiter that splits the first lines into the most consistent columns.
fn sniff_delimiter(text: &str) -> u8 {
    let sample: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(20).collect();
    let mut best = (b',', 0usize);
    for candidate in [b',', b';', b'\t', b'|'] {
        let counts: Vec<usize> = sample
            .iter()
            .map(|line| {
                let mut quoted = false;
                line.bytes().filter(|&b| { if b == b'"' { quoted = !quoted; } !quoted && b == candidate }).count()
            })
            .collect();
        let Some(&first) = counts.first() else { continue };
        if first == 0 {
            continue;
        }
        let consistent = counts.iter().filter(|&&c| c == first).count();
        let score = consistent * 1000 + first;
        if score > best.1 {
            best = (candidate, score);
        }
    }
    best.0
}

fn read_delimited(bytes: &[u8]) -> Result<Imported, String> {
    let text = decode_text(bytes);
    let delimiter = sniff_delimiter(&text);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut records = reader.records();
    let header = loop {
        match records.next() {
            Some(record) => {
                let record = record.map_err(|e| format!("Could not read the file: {e}"))?;
                if record.iter().any(|f| !f.trim().is_empty()) {
                    break record;
                }
            }
            None => return Err("The file is empty".into()),
        }
    };
    let columns: Vec<String> = header.iter().map(|h| h.trim().to_owned()).collect();
    if columns.len() > MAX_COLUMNS {
        return Err(format!("The file has more than {MAX_COLUMNS} columns"));
    }
    let mut raw_rows: Vec<Vec<String>> = Vec::new();
    for record in records {
        let record = record.map_err(|e| format!("Could not read the file: {e}"))?;
        raw_rows.push(record.iter().map(str::to_owned).collect());
        guard_cells(raw_rows.len(), columns.len())?;
    }
    let mut warnings = Vec::new();
    // Semicolon files from European locales write decimals with a comma ("2,5").
    // Convert a column only when every non-empty value has that form.
    let mut comma_decimal = vec![false; columns.len()];
    if delimiter == b';' {
        for (index, flag) in comma_decimal.iter_mut().enumerate() {
            let mut values = raw_rows.iter().filter_map(|r| r.get(index)).map(|v| v.trim()).filter(|v| !v.is_empty()).peekable();
            *flag = values.peek().is_some()
                && values.all(|v| v.contains(',') && parse_number(&v.replacen(',', ".", 1)).is_some() && !v.contains('.'));
        }
        if comma_decimal.iter().any(|&f| f) {
            warnings.push("Decimal commas were read as decimal points.".into());
        }
    }
    let rows = raw_rows
        .into_iter()
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(i, cell)| {
                    if comma_decimal.get(i).copied().unwrap_or(false) {
                        text_value(&cell.replacen(',', ".", 1))
                    } else {
                        text_value(cell)
                    }
                })
                .collect()
        })
        .collect();
    Ok(Imported { columns, rows, sheets: Vec::new(), warnings })
}

// ---------------------------------------------------------------------------
// Excel and OpenDocument spreadsheets
// ---------------------------------------------------------------------------

/// Excel serial dates count days from 1899-12-30 (this epoch absorbs Excel's
/// fictitious 29 February 1900 for every date after it).
fn excel_date(serial: f64, with_time: bool) -> Value {
    let Some(epoch) = chrono::NaiveDate::from_ymd_opt(1899, 12, 30).and_then(|d| d.and_hms_opt(0, 0, 0)) else {
        return json!(serial);
    };
    let millis = (serial * 86_400_000.0).round();
    if !millis.is_finite() || millis.abs() > 4.0e14 {
        return json!(serial);
    }
    let moment = epoch + chrono::Duration::milliseconds(millis as i64);
    if with_time && moment.time() != chrono::NaiveTime::MIN {
        json!(moment.format("%Y-%m-%dT%H:%M:%S").to_string())
    } else {
        json!(moment.date().format("%Y-%m-%d").to_string())
    }
}

/// Cells collected sparsely, then laid out once their bounds are known to fit.
struct Grid {
    cells: Vec<(u32, u32, Value)>,
    min: (u32, u32),
    max: (u32, u32),
}

impl Grid {
    fn new() -> Self {
        Self { cells: Vec::new(), min: (u32::MAX, u32::MAX), max: (0, 0) }
    }
    fn push(&mut self, row: u32, col: u32, value: Value) -> Result<(), String> {
        if value.is_null() {
            return Ok(());
        }
        if self.cells.len() >= MAX_CELLS {
            return Err("The dataset is too large to import (more than 20 million cells)".into());
        }
        self.min = (self.min.0.min(row), self.min.1.min(col));
        self.max = (self.max.0.max(row), self.max.1.max(col));
        self.cells.push((row, col, value));
        Ok(())
    }
    /// Header from the first non-empty row; data rows below it.
    fn into_table(self, sheet: &str) -> Result<(Vec<String>, Vec<Vec<Value>>), String> {
        if self.cells.is_empty() {
            return Err(format!("Sheet \"{sheet}\" is empty"));
        }
        let height = (self.max.0 - self.min.0) as usize + 1;
        let width = (self.max.1 - self.min.1) as usize + 1;
        if width > MAX_COLUMNS {
            return Err(format!("The sheet has more than {MAX_COLUMNS} columns"));
        }
        guard_cells(height, width)?;
        let mut rows = vec![Vec::new(); height];
        for (row, col, value) in self.cells {
            let line = &mut rows[(row - self.min.0) as usize];
            if line.is_empty() {
                line.resize(width, Value::Null);
            }
            line[(col - self.min.1) as usize] = value;
        }
        let mut rows = rows.into_iter();
        let header = rows.next().unwrap_or_default();
        let columns = header
            .into_iter()
            .map(|v| match v {
                Value::String(s) => s,
                Value::Number(n) => n.to_string(),
                Value::Null => String::new(),
                other => other.to_string(),
            })
            .collect();
        Ok((columns, rows.collect()))
    }
}

fn cell_value(cell: &calamine::DataRef) -> Value {
    use calamine::DataRef;
    match cell {
        DataRef::Empty | DataRef::Error(_) => Value::Null,
        DataRef::Int(v) => json!(*v as f64),
        DataRef::Float(v) if v.is_finite() => json!(v),
        DataRef::Float(_) => Value::Null,
        DataRef::Bool(v) => json!(if *v { 1.0 } else { 0.0 }),
        DataRef::String(s) => text_value(s),
        DataRef::SharedString(s) => text_value(s),
        DataRef::DateTime(d) if d.is_datetime() => excel_date(d.as_f64(), true),
        DataRef::DateTime(d) => json!(d.as_f64()),
        DataRef::DateTimeIso(s) | DataRef::DurationIso(s) => json!(s),
    }
}

fn data_value(cell: &calamine::Data) -> Value {
    use calamine::Data;
    match cell {
        Data::Empty | Data::Error(_) => Value::Null,
        Data::Int(v) => json!(*v as f64),
        Data::Float(v) if v.is_finite() => json!(v),
        Data::Float(_) => Value::Null,
        Data::Bool(v) => json!(if *v { 1.0 } else { 0.0 }),
        Data::String(s) => text_value(s),
        Data::DateTime(d) if d.is_datetime() => excel_date(d.as_f64(), true),
        Data::DateTime(d) => json!(d.as_f64()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => json!(s),
    }
}

fn pick_sheet(sheets: &[String], wanted: Option<&str>) -> Result<String, String> {
    match wanted {
        Some(name) => sheets.iter().find(|s| s.as_str() == name).cloned().ok_or_else(|| "That sheet is not in the workbook".to_string()),
        None => sheets.first().cloned().ok_or_else(|| "The workbook has no sheets".to_string()),
    }
}

/// `.xlsx`/`.xlsb` cells are streamed, so a sheet with far-apart cells never
/// allocates the empty grid between them; `.xls` is pre-scanned for its extent.
fn read_spreadsheet(extension: &str, bytes: &[u8], sheet: Option<&str>) -> Result<Imported, String> {
    use calamine::Reader;
    let open_error = |e: &dyn std::fmt::Display| format!("Could not open the spreadsheet: {e}");
    let source = std::io::Cursor::new(bytes);
    let (sheets, name, grid) = match extension {
        "xlsx" | "xlsm" => {
            let mut book = calamine::Xlsx::new(source).map_err(|e| open_error(&e))?;
            let sheets = book.sheet_names().to_vec();
            let name = pick_sheet(&sheets, sheet)?;
            let mut grid = Grid::new();
            let mut cells = book.worksheet_cells_reader(&name).map_err(|e| open_error(&e))?;
            while let Some(cell) = cells.next_cell().map_err(|e| open_error(&e))? {
                let (row, col) = cell.get_position();
                grid.push(row, col, cell_value(cell.get_value()))?;
            }
            drop(cells);
            (sheets, name, grid)
        }
        "xlsb" => {
            let mut book = calamine::Xlsb::new(source).map_err(|e| open_error(&e))?;
            let sheets = book.sheet_names().to_vec();
            let name = pick_sheet(&sheets, sheet)?;
            let mut grid = Grid::new();
            let mut cells = book.worksheet_cells_reader(&name).map_err(|e| open_error(&e))?;
            while let Some(cell) = cells.next_cell().map_err(|e| open_error(&e))? {
                let (row, col) = cell.get_position();
                grid.push(row, col, cell_value(cell.get_value()))?;
            }
            drop(cells);
            (sheets, name, grid)
        }
        _ => {
            check_xls_extent(bytes)?;
            let mut book = calamine::Xls::new(source).map_err(|e| open_error(&e))?;
            let sheets = book.sheet_names().to_vec();
            let name = pick_sheet(&sheets, sheet)?;
            let range = book.worksheet_range(&name).map_err(|e| format!("Could not read sheet \"{name}\": {e}"))?;
            let mut grid = Grid::new();
            let (top, left) = range.start().unwrap_or((0, 0));
            for (r, row) in range.rows().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    let value = data_value(cell);
                    grid.push(top + r as u32, left + c as u32, value)?;
                }
            }
            (sheets, name, grid)
        }
    };
    let (columns, rows) = grid.into_table(&name)?;
    let mut warnings = Vec::new();
    if sheets.len() > 1 && sheet.is_none() {
        warnings.push(format!("The workbook has {} sheets; the first sheet, \"{name}\", was imported.", sheets.len()));
    }
    Ok(Imported { columns, rows, sheets, warnings })
}

/// Reads the cell coordinates in a legacy `.xls` workbook stream and rejects
/// sheets whose extent would make the spreadsheet library allocate a huge grid
/// (a few kilobytes can otherwise claim billions of cells).
fn check_xls_extent(bytes: &[u8]) -> Result<(), String> {
    use std::io::Read;
    let damaged = || "The spreadsheet is damaged or uses an unsupported feature".to_string();
    let mut file = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).map_err(|_| damaged())?;
    let stream_name = ["/Workbook", "/Book"].into_iter().find(|n| file.is_stream(n)).ok_or_else(damaged)?;
    let mut stream = Vec::new();
    file.open_stream(stream_name).map_err(|_| damaged())?
        .take(MAX_FILE_BYTES).read_to_end(&mut stream).map_err(|_| damaged())?;
    let mut at = 0;
    let (mut min, mut max, mut any) = ((u32::MAX, u32::MAX), (0u32, 0u32), false);
    let check = |min: (u32, u32), max: (u32, u32), any: bool| -> Result<(), String> {
        if any && (max.0 - min.0 + 1) as usize * (max.1 - min.1 + 1) as usize > MAX_XLS_CELLS {
            return Err("This .xls sheet is too large or damaged. Save it as .xlsx or CSV and import that instead.".into());
        }
        Ok(())
    };
    while at + 4 <= stream.len() {
        let kind = u16::from_le_bytes([stream[at], stream[at + 1]]);
        let len = u16::from_le_bytes([stream[at + 2], stream[at + 3]]) as usize;
        let body = stream.get(at + 4..at + 4 + len).ok_or_else(damaged)?;
        at += 4 + len;
        let u16_at = |i: usize| body.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32);
        match kind {
            0x0809 => { check(min, max, any)?; min = (u32::MAX, u32::MAX); max = (0, 0); any = false; } // BOF: new sheet
            0x0203 | 0x027E | 0x00FD | 0x0204 | 0x0205 | 0x0201 | 0x0006 | 0x00D6 | 0x00BD | 0x00BE => {
                let (Some(row), Some(first)) = (u16_at(0), u16_at(2)) else { continue };
                let last = if matches!(kind, 0x00BD | 0x00BE) { u16_at(len.saturating_sub(2)).unwrap_or(first) } else { first };
                // .xls (BIFF5/BIFF8) sheets have at most 256 columns; anything wider is
                // corrupt and would make the reader allocate a huge empty grid.
                if first > 255 || last > 255 { return Err(damaged()); }
                for col in [first, last] {
                    min = (min.0.min(row), min.1.min(col));
                    max = (max.0.max(row), max.1.max(col));
                }
                any = true;
            }
            _ => {}
        }
    }
    check(min, max, any)
}

// ---------------------------------------------------------------------------
// SPSS system files (.sav, bytecode-compressed .sav and zlib .zsav)
//
// Implemented from the documented system-file format (GNU PSPP manual,
// "System File Format"). Validated against files written by ReadStat.
// ---------------------------------------------------------------------------

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
    big_endian: bool,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len())
            .ok_or("The SPSS file is truncated or damaged")?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }
    fn i32(&mut self) -> Result<i32, String> {
        let b: [u8; 4] = self.take(4)?.try_into().unwrap();
        Ok(if self.big_endian { i32::from_be_bytes(b) } else { i32::from_le_bytes(b) })
    }
    fn i64(&mut self) -> Result<i64, String> {
        let b: [u8; 8] = self.take(8)?.try_into().unwrap();
        Ok(if self.big_endian { i64::from_be_bytes(b) } else { i64::from_le_bytes(b) })
    }
    fn f64_from(&self, b: &[u8]) -> f64 {
        let b: [u8; 8] = b.try_into().unwrap();
        if self.big_endian { f64::from_be_bytes(b) } else { f64::from_le_bytes(b) }
    }
    fn f64(&mut self) -> Result<f64, String> {
        let b = self.take(8)?;
        Ok(self.f64_from(b))
    }
    /// A length or count read from the file, bounded before it is used.
    fn count(&mut self, max: usize) -> Result<usize, String> {
        let value = self.i32()?;
        usize::try_from(value).ok().filter(|&v| v <= max).ok_or_else(|| "The SPSS file is damaged".to_string())
    }
}

enum Missing {
    None,
    Values(Vec<f64>),
    Range(f64, f64, Option<f64>),
    Strings(Vec<Vec<u8>>),
}

struct SpssVariable {
    short_name: String,
    width: usize, // 0 = numeric
    format_type: u8,
    missing: Missing,
    /// Index of this variable's first 8-byte element within a case.
    element: usize,
}

fn read_spss(bytes: &[u8]) -> Result<Imported, String> {
    let magic = bytes.get(..4).ok_or("This is not an SPSS data file")?;
    if magic != b"$FL2" && magic != b"$FL3" {
        return Err("This is not an SPSS data file".into());
    }
    let layout_le = bytes.get(64..68).map(|b| i32::from_le_bytes(b.try_into().unwrap())).unwrap_or(0);
    let mut cur = Cursor { bytes, at: 0, big_endian: !matches!(layout_le, 2 | 3) };
    cur.take(64)?; // magic + product name
    let layout = cur.i32()?;
    if !matches!(layout, 2 | 3) {
        return Err("This SPSS file uses an unsupported layout".into());
    }
    let _nominal_case_size = cur.i32()?;
    let compression = cur.i32()?;
    let _weight_index = cur.i32()?;
    let declared_cases = cur.i32()?;
    let bias = cur.f64()?;
    cur.take(9 + 8 + 64 + 3)?;
    if !matches!(compression, 0..=2) {
        return Err("This SPSS file uses an unsupported compression".into());
    }

    let mut variables: Vec<SpssVariable> = Vec::new();
    let mut elements = 0usize;
    let mut long_names = String::new();
    let mut very_long = String::new();
    let mut code_page: Option<i32> = None;
    let mut encoding_name: Option<String> = None;
    let mut sysmis = -f64::MAX;
    loop {
        match cur.i32()? {
            2 => {
                let kind = cur.i32()?;
                let has_label = cur.i32()?;
                let n_missing = cur.i32()?;
                let print = cur.i32()?;
                let _write = cur.i32()?;
                let name = cur.take(8)?;
                if has_label == 1 {
                    let len = cur.count(1 << 20)?;
                    cur.take(len.div_ceil(4) * 4)?;
                }
                let n_values = match n_missing { 0..=3 => n_missing as usize, -2 => 2, -3 => 3, _ => return Err("The SPSS file is damaged".into()) };
                let raw: Vec<&[u8]> = (0..n_values).map(|_| cur.take(8)).collect::<Result<_, _>>()?;
                elements += 1;
                if elements > MAX_COLUMNS * 40 {
                    return Err("The SPSS file has too many variables".into());
                }
                if kind == -1 {
                    continue; // continuation of the previous string variable
                }
                let width = usize::try_from(kind).ok().filter(|&w| w <= 255).ok_or("The SPSS file is damaged")?;
                let missing = if width > 0 {
                    if n_values > 0 { Missing::Strings(raw.iter().map(|b| b.to_vec()).collect()) } else { Missing::None }
                } else {
                    let values: Vec<f64> = raw.iter().map(|b| cur.f64_from(b)).collect();
                    match n_missing {
                        0 => Missing::None,
                        1..=3 => Missing::Values(values),
                        -2 => Missing::Range(values[0], values[1], None),
                        _ => Missing::Range(values[0], values[1], Some(values[2])),
                    }
                };
                variables.push(SpssVariable {
                    short_name: String::from_utf8_lossy(name).trim_end().to_owned(),
                    width,
                    format_type: ((print >> 16) & 0xff) as u8,
                    missing,
                    element: elements - 1,
                });
            }
            3 => {
                let count = cur.count(1 << 24)?;
                for _ in 0..count {
                    cur.take(8)?;
                    let len = *cur.take(1)?.first().unwrap() as usize;
                    cur.take((len + 1).div_ceil(8) * 8 - 1)?;
                }
                if cur.i32()? != 4 {
                    return Err("The SPSS file is damaged".into());
                }
                let n = cur.count(1 << 24)?;
                cur.take(n * 4)?;
            }
            6 => {
                let lines = cur.count(1 << 20)?;
                cur.take(lines * 80)?;
            }
            7 => {
                let subtype = cur.i32()?;
                let size = cur.count(1 << 16)?;
                let count = cur.count(1 << 28)?;
                let data = cur.take(size.checked_mul(count).filter(|&n| n <= 256 << 20).ok_or("The SPSS file is damaged")?)?;
                match subtype {
                    3 if data.len() >= 32 => {
                        let mut c = Cursor { bytes: data, at: 28, big_endian: cur.big_endian };
                        code_page = Some(c.i32()?);
                    }
                    4 if data.len() >= 8 => sysmis = cur.f64_from(&data[..8]),
                    13 => long_names = String::from_utf8_lossy(data).into_owned(),
                    14 => very_long = String::from_utf8_lossy(data).into_owned(),
                    20 => encoding_name = Some(String::from_utf8_lossy(data).trim().to_owned()),
                    _ => {}
                }
            }
            999 => {
                cur.i32()?;
                break;
            }
            _ => return Err("The SPSS file is damaged or uses an unsupported feature".into()),
        }
    }
    if variables.is_empty() {
        return Err("The SPSS file has no variables".into());
    }
    let encoding = encoding_name
        .as_deref()
        .and_then(|label| encoding_rs::Encoding::for_label(label.as_bytes()))
        .or_else(|| match code_page {
            Some(65001) => Some(encoding_rs::UTF_8),
            Some(cp) => encoding_rs::Encoding::for_label(format!("windows-{cp}").as_bytes()),
            None => None,
        })
        .unwrap_or(encoding_rs::WINDOWS_1252);
    let decode = |b: &[u8]| -> String { encoding.decode_without_bom_handling(b).0.trim_end_matches([' ', '\0']).to_owned() };

    // Very long strings (> 255 bytes) are stored as consecutive 255-byte segment
    // variables; the record maps the first segment's short name to the full width.
    let mut segments_of = std::collections::HashMap::new();
    for entry in very_long.split(['\0', '\t']).filter(|e| !e.is_empty()) {
        if let Some((name, width)) = entry.split_once('=') {
            if let Ok(width) = width.trim().parse::<usize>() {
                segments_of.insert(decode(name.as_bytes()).to_uppercase(), width);
            }
        }
    }
    let renamed: std::collections::HashMap<String, String> = long_names
        .split('\t')
        .filter_map(|pair| pair.split_once('='))
        .map(|(short, long)| (short.trim().to_uppercase(), decode(long.as_bytes())))
        .collect();

    // Logical columns: (name, first variable index, total width, segment count).
    struct Column { name: String, var: usize, width: usize, segments: usize }
    let mut columns = Vec::new();
    let mut index = 0;
    while index < variables.len() {
        let var = &variables[index];
        let key = var.short_name.to_uppercase();
        let (width, segments) = match segments_of.get(&key) {
            Some(&w) if w > 255 => (w, w.div_ceil(252)),
            _ => (var.width, 1),
        };
        if index + segments > variables.len() {
            return Err("The SPSS file is damaged".into());
        }
        let name = renamed.get(&key).cloned().unwrap_or_else(|| decode(var.short_name.as_bytes()));
        columns.push(Column { name, var: index, width, segments });
        index += segments;
    }

    // Case data as a stream of 8-byte elements (decompressed if needed).
    let data_start = cur.at;
    let raw_elements: Vec<u8>;
    let stream: &[u8] = match compression {
        0 => &bytes[data_start..],
        1 => { raw_elements = decompress_bytecode(&bytes[data_start..], bias, sysmis, cur.big_endian)?; &raw_elements }
        _ => {
            let inflated = inflate_zsav(&mut cur)?;
            raw_elements = decompress_bytecode(&inflated, bias, sysmis, cur.big_endian)?;
            &raw_elements
        }
    };
    let case_bytes = elements * 8;
    let n_cases = stream.len() / case_bytes;
    if declared_cases >= 0 && (declared_cases as usize) < n_cases {
        // Trust the header when it is smaller (ignore trailing padding).
    }
    let n_cases = if declared_cases >= 0 { n_cases.min(declared_cases as usize) } else { n_cases };
    guard_cells(n_cases, columns.len())?;

    let mut warnings = Vec::new();
    let mut rows = Vec::with_capacity(n_cases);
    for case in stream.chunks_exact(case_bytes).take(n_cases) {
        let mut row = Vec::with_capacity(columns.len());
        for column in &columns {
            let var = &variables[column.var];
            let start = var.element * 8;
            if column.width == 0 {
                let value = cur.f64_from(&case[start..start + 8]);
                let missing = !value.is_finite()
                    || value == sysmis
                    || match &var.missing {
                        Missing::Values(list) => list.contains(&value),
                        Missing::Range(lo, hi, extra) => (*lo..=*hi).contains(&value) || extra.is_some_and(|e| e == value),
                        _ => false,
                    };
                row.push(if missing { Value::Null } else { spss_number(value, var.format_type) });
            } else {
                let mut text = Vec::with_capacity(column.width);
                for segment in 0..column.segments {
                    let seg_var = &variables[column.var + segment];
                    // Segments are counted in 252-byte chunks but each full segment carries 255 bytes.
                    let used = if column.segments == 1 { column.width } else if segment + 1 < column.segments { 255 } else { column.width.saturating_sub(segment * 255) };
                    let from = seg_var.element * 8;
                    let to = (from + used).min(case.len());
                    text.extend_from_slice(&case[from..to]);
                }
                let is_missing = match &var.missing {
                    Missing::Strings(list) => list.iter().any(|m| {
                        let m: &[u8] = m.as_slice();
                        let trimmed = |b: &[u8]| b.iter().rposition(|&c| c != b' ').map_or(0, |p| p + 1);
                        m[..trimmed(m)] == text[..trimmed(&text)]
                    }),
                    _ => false,
                };
                let decoded = decode(&text);
                row.push(if is_missing || decoded.trim().is_empty() { Value::Null } else { json!(decoded.chars().take(MAX_CELL_CHARS).collect::<String>()) });
            }
        }
        rows.push(row);
    }
    if declared_cases > 0 && (declared_cases as usize) > rows.len() {
        warnings.push(format!("The file declares {declared_cases} cases but only {} could be read.", rows.len()));
    }
    Ok(Imported { columns: columns.into_iter().map(|c| c.name).collect(), rows, sheets: Vec::new(), warnings })
}

/// SPSS dates are seconds since 14 October 1582; date formats become ISO text.
fn spss_number(value: f64, format_type: u8) -> Value {
    const DATE_FORMATS: [u8; 7] = [20, 23, 24, 28, 29, 30, 38];
    let is_datetime = format_type == 22 || format_type == 41;
    if !(DATE_FORMATS.contains(&format_type) || is_datetime) {
        return json!(value);
    }
    let Some(epoch) = chrono::NaiveDate::from_ymd_opt(1582, 10, 14).and_then(|d| d.and_hms_opt(0, 0, 0)) else {
        return json!(value);
    };
    if value.abs() > 1.0e13 {
        return json!(value);
    }
    let moment = epoch + chrono::Duration::milliseconds((value * 1000.0).round() as i64);
    if is_datetime {
        json!(moment.format("%Y-%m-%dT%H:%M:%S").to_string())
    } else {
        json!(moment.date().format("%Y-%m-%d").to_string())
    }
}

/// Expands SPSS bytecode compression into raw 8-byte elements.
fn decompress_bytecode(input: &[u8], bias: f64, sysmis: f64, big_endian: bool) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len().saturating_mul(3).min(512 << 20));
    let mut at = 0;
    let to_bytes = |v: f64| if big_endian { v.to_be_bytes() } else { v.to_le_bytes() };
    'blocks: while at + 8 <= input.len() {
        let commands: [u8; 8] = input[at..at + 8].try_into().unwrap();
        at += 8;
        for code in commands {
            match code {
                0 => {}
                1..=251 => out.extend_from_slice(&to_bytes(code as f64 - bias)),
                252 => break 'blocks,
                253 => {
                    let raw = input.get(at..at + 8).ok_or("The SPSS file is truncated")?;
                    out.extend_from_slice(raw);
                    at += 8;
                }
                254 => out.extend_from_slice(b"        "),
                255 => out.extend_from_slice(&to_bytes(sysmis)),
            }
            if out.len() > (MAX_CELLS * 8) {
                return Err("The SPSS file is too large to import".into());
            }
        }
    }
    Ok(out)
}

/// Inflates the zlib blocks of a `.zsav` file as listed in its trailer.
fn inflate_zsav(cur: &mut Cursor) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let header_at = cur.at;
    let zheader = cur.i64()?;
    let ztrailer = cur.i64()?;
    let ztrailer_len = cur.i64()?;
    if zheader != header_at as i64 || ztrailer <= zheader || ztrailer_len < 24 {
        return Err("The compressed SPSS file is damaged".into());
    }
    let mut trailer = Cursor { bytes: cur.bytes, at: usize::try_from(ztrailer).map_err(|_| "The compressed SPSS file is damaged")?, big_endian: cur.big_endian };
    let _bias = trailer.i64()?;
    let _zero = trailer.i64()?;
    let _block_size = trailer.i32()?;
    let blocks = trailer.count(1 << 20)?;
    let mut out = Vec::new();
    for _ in 0..blocks {
        let _uncompressed_ofs = trailer.i64()?;
        let compressed_ofs = usize::try_from(trailer.i64()?).map_err(|_| "The compressed SPSS file is damaged")?;
        let uncompressed = trailer.count(1 << 30)?;
        let compressed = trailer.count(1 << 30)?;
        let chunk = compressed_ofs.checked_add(compressed).and_then(|end| cur.bytes.get(compressed_ofs..end))
            .ok_or("The compressed SPSS file is damaged")?;
        let before = out.len();
        flate2::read::ZlibDecoder::new(chunk)
            .take(uncompressed as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|_| "The compressed SPSS file is damaged")?;
        if out.len() - before != uncompressed || out.len() > MAX_CELLS * 8 {
            return Err("The compressed SPSS file is damaged".into());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import").join(name)
    }

    #[test]
    fn spss_files_match_readstat_with_user_missing_values_applied() {
        let expected: Value = serde_json::from_slice(&fs::read(fixture("spss_expected.json")).unwrap()).unwrap();
        for name in ["plain.sav", "bytecode.sav", "zlib.zsav"] {
            let data = read(&fixture(name), None).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(json!(data.columns), expected["columns"], "{name} columns");
            assert_eq!(json!(data.rows), expected["rows"], "{name} rows");
        }
    }

    #[test]
    fn spss_very_long_strings_span_several_segments() {
        let expected: Value = serde_json::from_slice(&fs::read(fixture("long_strings_expected.json")).unwrap()).unwrap();
        let data = read(&fixture("long_strings.sav"), None).unwrap();
        assert_eq!(json!(data.rows), expected);
    }

    #[test]
    fn excel_files_read_numbers_text_and_blanks() {
        for name in ["basic.xlsx", "basic.xls"] {
            let data = read(&fixture(name), None).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(data.columns, ["Item A", "Item B", "Group"], "{name}");
            assert_eq!(json!(data.rows), json!([[1.0, 0.5, "x"], [2.0, 1.5, "y"], [null, 2.5, "x"], [4.0, 3.5, null]]), "{name}");
        }
    }

    #[test]
    fn csv_handles_bom_semicolons_decimal_commas_and_quotes() {
        let semi = read(&fixture("semicolon_decimal_comma.csv"), None).unwrap();
        assert_eq!(semi.columns, ["Item A", "Item B", "Group"]);
        assert_eq!(json!(semi.rows), json!([[1.0, 0.5, "x"], [2.0, 1.5, "y"], [null, 2.5, "x"], [4.0, 3.5, null]]));
        let quoted = read(&fixture("quoted.csv"), None).unwrap();
        assert_eq!(json!(quoted.rows), json!([[1.0, 0.5, "x, quoted"], [2.0, 1.5, "say \"hi\""], [null, 2.5, "x"], [4.0, 3.5, null]]));
    }

    #[test]
    fn csv_edge_cases() {
        let dir = std::env::temp_dir().join(format!("statsem-import-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| { let p = dir.join(name); fs::write(&p, bytes).unwrap(); p };
        // Windows-1252 text, duplicate/blank headers, ragged rows, words that look numeric.
        let data = read(&write("w.csv", b"a,a,,b\n1,2,3\n\xe9t\xe9,nan,inf,4,extra\n"), None).unwrap();
        assert_eq!(data.columns, ["a", "a (2)", "Column 3", "b"]);
        assert_eq!(json!(data.rows), json!([[1.0, 2.0, 3.0, null], ["été", "nan", "inf", 4.0]]));
        assert!(read(&write("e.csv", b""), None).is_err());
        assert!(read(&write("h.csv", b"only,header\n"), None).is_err());
        assert!(read(&write("x.json", b"{}"), None).is_err());
        let tab = read(&write("t.txt", b"x\ty\n1\t2\n"), None).unwrap();
        assert_eq!(tab.columns, ["x", "y"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_spss_and_excel_files_fail_cleanly() {
        let original = fs::read(fixture("bytecode.sav")).unwrap();
        // Every truncation point must produce an error or a valid result, never a panic.
        for cut in (0..original.len()).step_by(7) {
            let _ = read_spss(&original[..cut]);
        }
        // Corrupt bytes throughout the dictionary.
        for at in (64..original.len().min(2000)).step_by(13) {
            let mut bad = original.clone();
            bad[at] ^= 0xA5;
            let _ = read_spss(&bad);
        }
        let dir = std::env::temp_dir().join(format!("statsem-import-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        // Workbooks that crashed / exhausted memory in the spreadsheet library during fuzzing.
        let crash = fs::read(fixture("calamine_panic.xls")).unwrap();
        assert!(read_bytes("xls", &crash, None).is_err());
        let bomb = fs::read(fixture("calamine_oom.xls")).unwrap();
        assert!(read_bytes("xls", &bomb, None).is_err());
        let fake = dir.join("fake.xlsx");
        fs::write(&fake, b"PK\x03\x04 not really a workbook").unwrap();
        assert!(read(&fake, None).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
