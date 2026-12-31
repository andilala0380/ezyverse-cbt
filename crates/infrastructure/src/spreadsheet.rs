//! Pembaca berkas import `.xlsx` dengan `calamine` (BE §3; Q-115), dan penulis berkas ekspor
//! dengan `rust_xlsxwriter` (Q-176).
//!
//! Sel dibaca satu per satu (`worksheet_cells_reader`), bukan sebagai rentang padat, sehingga
//! dimensi sheet yang dipalsukan tidak memesan memori besar. Hanya sel kolom yang dikenali
//! [`Header`] yang disalin, isinya dibatasi [`domain::sheet_import::MAX_CELL_CHARS`], dan
//! pembacaan berhenti begitu baris data melewati batas. Sebelum dibaca, rasio dekompresi arsipnya
//! diperiksa dari direktori pusat (Q-121), sehingga zip bomb ditolak tanpa didekompresi. Pembacaan
//! berjalan di thread blocking karena CPU-berat.

use std::io::Cursor;

use application::ports::sheets::{
    SheetCell, SheetError, SheetReader, SheetTable, SheetWriteError, SheetWriter,
};
use calamine::{DataRef, Reader, Xlsx};
use domain::archive::ratio_exceeded;
use domain::sheet_import::{Cell, Header, RawRow, SheetColumn};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook, XlsxError};
use time::PrimitiveDateTime;
use zip::ZipArchive;

use crate::archive::entry_infos;

fn unreadable(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> SheetError {
    SheetError::Unreadable(error.into())
}

/// Isi sel sebagai [`Cell`]. Angka ditulis tanpa `.0` (`12345`, bukan `12345.0`); tanggal dan sel
/// galat Excel tidak sah untuk kolom mana pun.
fn cell(value: &DataRef<'_>) -> Cell {
    match value {
        DataRef::String(text) | DataRef::DateTimeIso(text) | DataRef::DurationIso(text) => {
            Cell::from_text(text)
        }
        DataRef::SharedString(text) => Cell::from_text(text),
        DataRef::Int(number) => Cell::from_text(&number.to_string()),
        DataRef::Float(number) => Cell::from_text(&number.to_string()),
        DataRef::Bool(true) => Cell::from_text("TRUE"),
        DataRef::Bool(false) => Cell::from_text("FALSE"),
        DataRef::DateTime(_) | DataRef::Error(_) => Cell::Unreadable,
        DataRef::Empty => Cell::Empty,
    }
}

/// Baris data sheet pertama: baris 1 header, baris yang semua selnya kosong dilewati. Baris yang
/// hanya berisi kolom tak dikenal tetap dihitung (dan ditolak `required` oleh pemeriksa baris).
pub fn read_rows<C: SheetColumn>(
    bytes: Vec<u8>,
    max_rows: usize,
) -> Result<Vec<RawRow<C>>, SheetError> {
    let entries = ZipArchive::new(Cursor::new(bytes.as_slice()))
        .and_then(|archive| entry_infos(&archive))
        .map_err(unreadable)?;
    if ratio_exceeded(&entries, bytes.len() as u64) {
        return Err(SheetError::CompressionRatio);
    }
    let mut book = Xlsx::new(Cursor::new(bytes)).map_err(unreadable)?;
    let first = book
        .sheet_names()
        .into_iter()
        .next()
        .ok_or_else(|| unreadable("berkas tanpa sheet"))?;
    let mut cells = book.worksheet_cells_reader(&first).map_err(unreadable)?;
    let mut header_cells: Vec<Option<String>> = Vec::new();
    let mut header: Option<Header<C>> = None;
    let mut rows: Vec<RawRow<C>> = Vec::new();
    while let Some(found) = cells.next_cell().map_err(unreadable)? {
        let value = cell(found.get_value());
        if value == Cell::Empty {
            continue;
        }
        let (row, column) = found.get_position();
        let column = usize::try_from(column).map_err(unreadable)?;
        if row == 0 {
            if let Cell::Text(text) = value {
                if header_cells.len() <= column {
                    header_cells.resize(column + 1, None);
                }
                header_cells[column] = Some(text);
            }
            continue;
        }
        // Baris disimpan berurutan di XML (ECMA-376), jadi header sudah lengkap di sini.
        let header = header
            .get_or_insert_with(|| Header::from_cells(header_cells.iter().map(Option::as_deref)));
        let number = row.saturating_add(1);
        if rows.last().map(|last| last.number) != Some(number) {
            if rows.len() >= max_rows {
                return Err(SheetError::TooManyRows);
            }
            rows.push(RawRow::new(number));
        }
        if let (Some(target), Some(last)) = (header.column(column), rows.last_mut()) {
            last.set(target, value);
        }
    }
    Ok(rows)
}

/// [`SheetReader`] dengan `calamine`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CalamineSheets;

impl<C: SheetColumn> SheetReader<C> for CalamineSheets {
    async fn read(&self, bytes: Vec<u8>, max_rows: usize) -> Result<Vec<RawRow<C>>, SheetError> {
        tokio::task::spawn_blocking(move || read_rows(bytes, max_rows))
            .await
            .map_err(|error| SheetError::Failed(Box::new(error)))?
    }
}

/// Berkas `.xlsx` berisi satu [`SheetTable`].
pub fn write_table(table: &SheetTable) -> Result<Vec<u8>, XlsxError> {
    let bold = Format::new().set_bold();
    let date = Format::new().set_num_format("dd/mm/yyyy hh:mm:ss");
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name(table.name)?;
    let mut row = 0;
    for line in &table.heading {
        sheet.write_string_with_format(row, 0, line, &bold)?;
        row += 1;
    }
    row += 1;
    for (column, (title, width)) in (0..).zip(table.columns) {
        sheet.set_column_width(column, f64::from(*width))?;
        sheet.write_string_with_format(row, column, *title, &bold)?;
    }
    sheet.set_freeze_panes(row + 1, 0)?;
    for cells in &table.rows {
        row += 1;
        for (column, cell) in (0..).zip(cells) {
            match cell {
                SheetCell::Empty => {}
                SheetCell::Text(text) => {
                    sheet.write_string(row, column, text)?;
                }
                SheetCell::Number(number) => {
                    sheet.write_number(row, column, *number)?;
                }
                SheetCell::DateTime(at) => {
                    sheet.write_datetime_with_format(row, column, excel_date(*at)?, &date)?;
                }
            }
        }
    }
    book.save_to_buffer()
}

fn excel_date(at: PrimitiveDateTime) -> Result<ExcelDateTime, XlsxError> {
    ExcelDateTime::from_ymd(
        u16::try_from(at.year()).unwrap_or_default(),
        at.month().into(),
        at.day(),
    )?
    .and_hms(at.hour().into(), at.minute(), at.second())
}

/// [`SheetWriter`] dengan `rust_xlsxwriter`.
#[derive(Debug, Clone, Copy, Default)]
pub struct XlsxWriterSheets;

impl SheetWriter for XlsxWriterSheets {
    async fn write(&self, table: SheetTable) -> Result<Vec<u8>, SheetWriteError> {
        tokio::task::spawn_blocking(move || write_table(&table))
            .await
            .map_err(|error| SheetWriteError(Box::new(error)))?
            .map_err(|error| SheetWriteError(Box::new(error)))
    }
}

#[cfg(test)]
mod tests {
    use domain::student_import::Column;

    use super::*;

    /// Berkas `.xlsx` sintetis; `None` = sel kosong.
    fn xlsx(rows: &[&[Option<&str>]]) -> Vec<u8> {
        let mut book = Workbook::new();
        let sheet = book.add_worksheet();
        for (r, row) in rows.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                if let Some(value) = value {
                    let (r, c) = (u32::try_from(r).unwrap(), u16::try_from(c).unwrap());
                    match value.strip_prefix('#') {
                        Some(number) => sheet.write_number(r, c, number.parse::<f64>().unwrap()),
                        None => sheet.write_string(r, c, *value),
                    }
                    .unwrap();
                }
            }
        }
        book.add_worksheet()
            .write_string(0, 0, "sheet kedua")
            .unwrap();
        book.save_to_buffer().unwrap()
    }

    #[test]
    fn tabel_ekspor_terbaca_kembali_dan_rumus_tetap_teks() {
        let at = PrimitiveDateTime::new(
            time::Date::from_calendar_date(2026, time::Month::December, 31).unwrap(),
            time::Time::from_hms(8, 15, 2).unwrap(),
        );
        let bytes = write_table(&SheetTable {
            name: "Laporan",
            heading: vec!["JUDUL".to_owned(), "Dicetak".to_owned()],
            columns: &[("No", 6), ("Waktu", 20), ("Nama", 30), ("Status", 30)],
            rows: vec![vec![
                SheetCell::Number(1),
                SheetCell::DateTime(at),
                SheetCell::Text("=1+1".to_owned()),
                SheetCell::Empty,
            ]],
        })
        .unwrap();
        let mut book = Xlsx::new(Cursor::new(bytes)).unwrap();
        assert_eq!(book.sheet_names(), ["Laporan"]);
        assert!(book.worksheet_formula("Laporan").unwrap().is_empty());
        let range = book.worksheet_range("Laporan").unwrap();
        let cell = |row, column| range.get_value((row, column)).cloned();
        let text = |text: &str| Some(calamine::Data::String(text.to_owned()));
        assert_eq!((cell(0, 0), cell(1, 0)), (text("JUDUL"), text("Dicetak")));
        assert_eq!((cell(3, 0), cell(3, 3)), (text("No"), text("Status")));
        assert_eq!(cell(4, 0), Some(calamine::Data::Float(1.0)));
        assert_eq!(cell(4, 2), text("=1+1"));
        // Hari ke-46387 kalender Excel adalah 31 Des 2026.
        let Some(calamine::Data::DateTime(when)) = cell(4, 1) else {
            panic!("bukan tanggal: {:?}", cell(4, 1));
        };
        let seconds = f64::from(8 * 3600 + 15 * 60 + 2);
        assert!((when.as_f64() - (46_387.0 + seconds / 86_400.0)).abs() < 1e-6);
    }

    fn text(row: &RawRow<Column>, column: Column) -> Option<&str> {
        match row.get(column) {
            Cell::Text(text) => Some(text),
            _ => None,
        }
    }

    #[test]
    fn kolom_dari_header_dan_baris_kosong_dilewati() {
        let bytes = xlsx(&[
            &[
                Some("Catatan"),
                Some("NAMA"),
                Some("username"),
                Some("Kelas"),
                Some("NISN"),
            ],
            &[
                Some("x"),
                Some("Ani"),
                Some("ani"),
                Some("X-IPA-1"),
                Some("#12345"),
            ],
            &[],
            &[None, Some("Budi"), Some("budi"), Some("X IPA 1"), None],
            &[Some("hanya kolom asing")],
        ]);
        let rows = read_rows(bytes, 10).expect("terbaca");
        assert_eq!(rows.iter().map(|r| r.number).collect::<Vec<_>>(), [2, 4, 5]);
        assert_eq!(text(&rows[0], Column::Nama), Some("Ani"));
        assert_eq!(text(&rows[0], Column::Username), Some("ani"));
        assert_eq!(text(&rows[0], Column::Nisn), Some("12345"));
        assert_eq!(rows[1].get(Column::Nisn), &Cell::Empty);
        assert_eq!(text(&rows[1], Column::Kelas), Some("X IPA 1"));
        assert_eq!(rows[2].get(Column::Username), &Cell::Empty);
    }

    #[test]
    fn baris_melewati_batas_ditolak() {
        let bytes = xlsx(&[
            &[Some("username")],
            &[Some("a")],
            &[Some("b")],
            &[Some("c")],
        ]);
        assert_eq!(read_rows::<Column>(bytes.clone(), 3).expect("pas").len(), 3);
        assert!(matches!(
            read_rows::<Column>(bytes, 2),
            Err(SheetError::TooManyRows)
        ));
    }

    #[test]
    fn bukan_xlsx_tidak_terbaca() {
        assert!(matches!(
            read_rows::<Column>(b"PK\x03\x04bukan zip utuh".to_vec(), 10),
            Err(SheetError::Unreadable(_))
        ));
    }

    #[test]
    fn zip_bomb_ditolak_sebelum_dibaca() {
        use std::io::Write;

        use zip::write::SimpleFileOptions;
        use zip::{CompressionMethod, ZipWriter};

        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer
            .start_file("xl/worksheets/sheet1.xml", options)
            .unwrap();
        writer.write_all(&vec![b' '; 4 * 1024 * 1024]).unwrap();
        let bomb = writer.finish().unwrap().into_inner();
        assert!(matches!(
            read_rows::<Column>(bomb, 10),
            Err(SheetError::CompressionRatio)
        ));
    }

    #[test]
    fn hanya_header_tanpa_baris() {
        let rows =
            read_rows::<Column>(xlsx(&[&[Some("username"), Some("nama")]]), 10).expect("terbaca");
        assert!(rows.is_empty());
    }
}
