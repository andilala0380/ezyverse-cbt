//! Linimasa Laporan Pelanggaran (PRD AUD-01; Q-175 opsi a).

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ViolationReportError {
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

text_enum!(ViolationReportError;
    /// Jenis kejadian di linimasa. *Buka Blokir* dan *Buka Kembali* menjadi penanda di baris
    /// pelanggarannya, bukan jenis sendiri.
    TimelineKind, "kind", {
        Violation => "violation",
        FocusIndicator => "focus_indicator",
        Warning => "warning",
        ForceSubmit => "force_submit",
        TimeExtension => "time_extension",
        DeviceRequest => "device_request",
    }
);

impl TimelineKind {
    pub const ALL: &'static [Self] = &[
        Self::Violation,
        Self::FocusIndicator,
        Self::Warning,
        Self::ForceSubmit,
        Self::TimeExtension,
        Self::DeviceRequest,
    ];
}
