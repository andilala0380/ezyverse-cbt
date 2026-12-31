//! Tenant (sekolah) dan nilai-nilai yang menyertainya (PRD 4, BE §5.5).

id_type!(
    /// ID tenant; batas isolasi data (BE §6.1).
    TenantId
);
id_type!(
    /// ID paket (PRD 4.5).
    PlanId
);
id_type!(
    /// ID organisasi (yayasan/dinas) di atas tenant (PRD 4.1).
    OrganizationId
);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TenantError {
    #[error("NPSN harus 8 karakter angka atau huruf besar")]
    InvalidNpsn,
    #[error("slug harus label subdomain: huruf kecil, angka, dan tanda hubung, maks. 63 karakter")]
    InvalidSlug,
    #[error("nilai {field} tidak dikenal: {value}")]
    UnknownValue { field: &'static str, value: String },
}

/// NPSN: kunci pemetaan antar-produk, unik dan wajib (BE §5.7). Format 8 karakter `[0-9A-Z]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Npsn(String);

impl Npsn {
    pub fn parse(value: &str) -> Result<Self, TenantError> {
        let ok = value.len() == 8
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase());
        ok.then(|| Self(value.to_owned()))
            .ok_or(TenantError::InvalidNpsn)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Slug tenant: label subdomain `{slug}.goschool.id` (PRD 4.3).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TenantSlug(String);

impl TenantSlug {
    pub fn parse(value: &str) -> Result<Self, TenantError> {
        let bytes = value.as_bytes();
        let allowed = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-';
        let ok = (1..=63).contains(&bytes.len())
            && bytes.iter().all(allowed)
            && bytes.first() != Some(&b'-')
            && bytes.last() != Some(&b'-');
        ok.then(|| Self(value.to_owned()))
            .ok_or(TenantError::InvalidSlug)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

text_enum!(TenantError;
    /// Siklus hidup tenant (PRD 4.4, PLT-01).
    TenantStatus, "status", {
        Trial => "trial",
        Active => "active",
        Suspended => "suspended",
        Terminated => "terminated",
    }
);

impl TenantStatus {
    /// Transisi status yang sah (PRD 4.4, Q-104): `trial → active | suspended | terminated`,
    /// `active → suspended | terminated`, `suspended → active | terminated`; `terminated` final.
    /// Status yang sama bukan transisi.
    pub const fn can_transition_to(self, next: Self) -> bool {
        use TenantStatus::{Active, Suspended, Terminated, Trial};
        matches!(
            (self, next),
            (Trial, Active | Suspended | Terminated)
                | (Active, Suspended | Terminated)
                | (Suspended, Active | Terminated)
        )
    }
}

text_enum!(TenantError;
    /// Jenjang sekolah (PRD 4.6).
    EducationLevel, "education_level", {
        Sd => "sd",
        Smp => "smp",
        Sma => "sma",
        Smk => "smk",
    }
);

text_enum!(TenantError;
    /// Zona waktu tenant: WIB, WITA, WIT (PRD 4.4), disimpan sebagai nama IANA.
    TenantTimezone, "timezone", {
        Wib => "Asia/Jakarta",
        Wita => "Asia/Makassar",
        Wit => "Asia/Jayapura",
    }
);

impl TenantTimezone {
    /// Selisih jam dinding dari UTC. Ketiga zona Indonesia tidak mengenal pergantian jam.
    pub fn utc_offset(&self) -> time::Duration {
        time::Duration::hours(match self {
            Self::Wib => 7,
            Self::Wita => 8,
            Self::Wit => 9,
        })
    }
}

impl EducationLevel {
    /// Tingkat kelas bawaan jenjang ini, dipakai bila `tenant_settings.grade_levels` kosong (PRD 4.6).
    pub fn default_grade_levels(&self) -> std::ops::RangeInclusive<u8> {
        match self {
            Self::Sd => 1..=6,
            Self::Smp => 7..=9,
            Self::Sma | Self::Smk => 10..=12,
        }
    }

    /// Tingkat kelas sah tenant: `tenant_settings.grade_levels` bila diisi, selain itu bawaan
    /// jenjang (PRD 4.6, MST-04). Urut naik tanpa duplikat.
    pub fn grade_levels(&self, configured: Option<&[u8]>) -> Vec<u8> {
        let mut levels = match configured {
            Some(levels) => levels.to_vec(),
            None => self.default_grade_levels().collect(),
        };
        levels.sort_unstable();
        levels.dedup();
        levels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npsn_valid_dan_tidak_valid() {
        assert!(Npsn::parse("20231234").is_ok());
        assert!(Npsn::parse("P9999999").is_ok());
        for bad in [
            "",
            "2023123",
            "202312345",
            "p9999999",
            "2023 234",
            "2023-234",
        ] {
            assert_eq!(Npsn::parse(bad), Err(TenantError::InvalidNpsn), "{bad:?}");
        }
    }

    #[test]
    fn slug_valid_dan_tidak_valid() {
        assert!(TenantSlug::parse("smapgri-cibinong").is_ok());
        assert!(TenantSlug::parse("a").is_ok());
        assert!(TenantSlug::parse(&"a".repeat(63)).is_ok());
        for bad in [
            "",
            "-awal",
            "akhir-",
            "Huruf",
            "titik.nya",
            "garis_bawah",
            &"a".repeat(64),
        ] {
            assert_eq!(
                TenantSlug::parse(bad),
                Err(TenantError::InvalidSlug),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn transisi_status_tenant() {
        use TenantStatus::{Active, Suspended, Terminated, Trial};
        let all = [Trial, Active, Suspended, Terminated];
        let allowed = [
            (Trial, Active),
            (Trial, Suspended),
            (Trial, Terminated),
            (Active, Suspended),
            (Active, Terminated),
            (Suspended, Active),
            (Suspended, Terminated),
        ];
        for from in all {
            for to in all {
                assert_eq!(
                    from.can_transition_to(to),
                    allowed.contains(&(from, to)),
                    "{from:?} → {to:?}"
                );
            }
        }
    }

    #[test]
    fn enum_teks_bolak_balik() {
        for s in [
            TenantStatus::Trial,
            TenantStatus::Active,
            TenantStatus::Suspended,
            TenantStatus::Terminated,
        ] {
            assert_eq!(TenantStatus::parse(s.as_str()), Ok(s));
        }
        assert_eq!(
            TenantTimezone::parse("Asia/Makassar"),
            Ok(TenantTimezone::Wita)
        );
        assert!(EducationLevel::parse("SMA").is_err());
        assert_eq!(EducationLevel::Smp.default_grade_levels(), 7..=9);
        assert_eq!(EducationLevel::Sd.grade_levels(None), [1, 2, 3, 4, 5, 6]);
        assert_eq!(EducationLevel::Smk.grade_levels(None), [10, 11, 12]);
        assert_eq!(
            EducationLevel::Sma.grade_levels(Some(&[12, 10, 10])),
            [10, 12]
        );
    }
}
