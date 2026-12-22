use super::*;

impl<'a> ComparatorService<'a> {
    /// Exports the RBAC-filtered Comparator matrix to an `.xlsx` workbook via `rust_xlsxwriter`.
    pub fn export_xlsx(matrix: &ComparatorMatrixResponse) -> Result<Vec<u8>, ComparatorError> {
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        let header_fmt = Format::new().set_bold();

        sheet
            .write_string_with_format(0, 0, "NIK", &header_fmt)
            .map_err(|e| ComparatorError::Export(e.to_string()))?;
        sheet
            .write_string_with_format(0, 1, "Nama", &header_fmt)
            .map_err(|e| ComparatorError::Export(e.to_string()))?;
        for (i, date) in matrix.dates.iter().enumerate() {
            sheet
                .write_string_with_format(0, (i + 2) as u16, date.to_string(), &header_fmt)
                .map_err(|e| ComparatorError::Export(e.to_string()))?;
        }

        for (row_idx, member) in matrix.rows.iter().enumerate() {
            let r = (row_idx + 1) as u32;
            sheet
                .write_string(r, 0, &member.nik)
                .map_err(|e| ComparatorError::Export(e.to_string()))?;
            sheet
                .write_string(r, 1, &member.full_name)
                .map_err(|e| ComparatorError::Export(e.to_string()))?;
            for (c_idx, cell) in member.cells.iter().enumerate() {
                sheet
                    .write_string(r, (c_idx + 2) as u16, cell.status.label())
                    .map_err(|e| ComparatorError::Export(e.to_string()))?;
            }
        }

        let buffer = workbook
            .save_to_buffer()
            .map_err(|e| ComparatorError::Export(e.to_string()))?;
        Ok(buffer)
    }

    /// Exports the RBAC-filtered Comparator matrix to a valid PDF 1.4 document.
    pub fn export_pdf(matrix: &ComparatorMatrixResponse) -> Result<Vec<u8>, ComparatorError> {
        fn escape_pdf_text(s: &str) -> String {
            s.replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)")
        }

        let mut lines = Vec::new();
        lines.push("Daylog Comparator Matrix Report".to_string());
        let date_header = matrix
            .dates
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" | ");
        lines.push(format!("Tanggal: {date_header}"));
        lines.push(String::new());
        for member in &matrix.rows {
            let statuses = member
                .cells
                .iter()
                .map(|c| c.status.label())
                .collect::<Vec<_>>()
                .join(" | ");
            lines.push(format!(
                "{} - {} : {}",
                member.nik, member.full_name, statuses
            ));
        }

        let mut content = String::from("BT\n/F1 10 Tf\n40 760 Td\n14 TL\n");
        for line in lines {
            content.push_str(&format!("({}) Tj\nT*\n", escape_pdf_text(&line)));
        }
        content.push_str("ET\n");

        let obj1 = "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string();
        let obj2 = "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_string();
        let obj3 = "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n".to_string();
        let obj4 = format!(
            "4 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            content.len(),
            content
        );
        let obj5 =
            "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_string();

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::new();
        for obj in [&obj1, &obj2, &obj3, &obj4, &obj5] {
            offsets.push(pdf.len());
            pdf.extend_from_slice(obj.as_bytes());
        }
        let xref_offset = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n", offsets.len() + 1).as_bytes());
        pdf.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
                5 + 1,
                xref_offset
            )
            .as_bytes(),
        );

        Ok(pdf)
    }
}
