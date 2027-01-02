//! Entitas, value object, aturan bisnis murni, katalog izin. Tanpa I/O (BE §2.1, §6.1).

/// ID entitas berbasis UUID.
macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(::uuid::Uuid);

        impl $name {
            pub const fn from_uuid(id: ::uuid::Uuid) -> Self {
                Self(id)
            }

            pub const fn as_uuid(&self) -> ::uuid::Uuid {
                self.0
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

/// Enum yang disimpan sebagai teks di database. Nilai tak dikenal menjadi
/// `$error::UnknownValue { field, value }`.
macro_rules! text_enum {
    ($error:ident; $(#[$doc:meta])* $name:ident, $field:literal, { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const fn as_str(&self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            pub fn parse(value: &str) -> Result<Self, $error> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err($error::UnknownValue { field: $field, value: value.to_owned() }),
                }
            }
        }
    };
}

pub mod answer;
pub mod anticheat;
pub mod archive;
pub mod audit;
pub mod authz;
pub mod device;
pub mod exam;
pub mod exam_time;
pub mod identity;
pub mod master;
pub mod media;
pub mod notification;
pub mod participant;
pub mod photo_import;
pub mod platform;
pub mod question_bank;
pub mod question_import;
pub mod school_profile;
pub mod scoring;
pub mod sheet_import;
pub mod staff;
pub mod staff_import;
pub mod student;
pub mod student_import;
pub mod tenant;
pub mod violation_report;
pub mod warning;
