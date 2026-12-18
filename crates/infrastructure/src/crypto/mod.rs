//! Envelope encryption (BE §8.6): KEK membungkus DEK per tenant; DEK mengenkripsi field.
//!
//! Format (disetujui di rencana F0-09):
//! - DEK terbungkus (`tenants.dek_wrapped`): `nonce(12) ‖ ciphertext(32) ‖ tag(16)`, AES-256-GCM
//!   dengan KEK versi `dek_kek_version`, AAD = `tenant_id(16) ‖ "dek"`.
//! - Field terenkripsi: `version(1) ‖ nonce(12) ‖ ciphertext ‖ tag(16)`, AES-256-GCM dengan DEK,
//!   AAD ditentukan pemanggil (misalnya [`card_password_aad`]).
//!
//! Nonce acak per enkripsi. Kunci tidak pernah muncul di `Debug`, log, atau pesan galat.

use std::collections::BTreeMap;
use std::fmt;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, Generate, Key, KeyInit, Nonce, Payload};
use application::ports::platform::{PlatformPortError, TenantKeys, WrappedDek as PortDek};
use domain::tenant::TenantId;
use shared::config::KekConfig;
use uuid::Uuid;

const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const KEY_LEN: usize = 32;
/// Panjang `tenants.dek_wrapped`.
pub const WRAPPED_DEK_LEN: usize = NONCE_LEN + KEY_LEN + TAG_LEN;
/// `dek_kek_version` untuk DEK tiruan di seed dan tes (Q-023).
pub const PLACEHOLDER_KEK_VERSION: i32 = 0;
/// Byte pertama field terenkripsi: versi format.
const FIELD_FORMAT_V1: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    #[error("DEK tenant masih tiruan (dek_kek_version = 0)")]
    PlaceholderDek,
    #[error("KEK versi {0} tidak tersedia")]
    UnknownKekVersion(i32),
    /// Sengaja tanpa detail: kunci salah, AAD salah, data rusak, dan format salah tidak dibedakan.
    #[error("data terenkripsi tidak dapat dibuka")]
    DecryptFailed,
    #[error("sumber acak sistem operasi gagal")]
    Rng,
    #[error("enkripsi AES-GCM gagal")]
    EncryptFailed,
}

/// DEK tenant yang sudah dibuka. Jangan disimpan di Dragonfly atau ditulis ke log (BE §8.6).
#[derive(Clone, PartialEq, Eq)]
pub struct Dek([u8; KEY_LEN]);

impl fmt::Debug for Dek {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Dek([disembunyikan])")
    }
}

/// Nilai kolom `tenants.dek_wrapped` dan `tenants.dek_kek_version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedDek {
    pub bytes: Vec<u8>,
    pub kek_version: i32,
}

/// KEK aktif dan versi lama, dari [`KekConfig`].
#[derive(Clone)]
pub struct KeyRing {
    current_version: u32,
    keys: BTreeMap<u32, Aes256Gcm>,
}

impl fmt::Debug for KeyRing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyRing")
            .field("current_version", &self.current_version)
            .field("versions", &self.keys.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl KeyRing {
    pub fn from_config(config: &KekConfig) -> Self {
        let mut keys: BTreeMap<u32, Aes256Gcm> = config
            .previous
            .iter()
            .map(|(version, key)| (*version, cipher(key.expose())))
            .collect();
        keys.insert(config.current_version, cipher(config.current.expose()));
        Self {
            current_version: config.current_version,
            keys,
        }
    }

    /// Versi KEK aktif, untuk `dek_kek_version`.
    pub fn current_version(&self) -> i32 {
        i32::try_from(self.current_version).unwrap_or(i32::MAX)
    }

    /// DEK baru untuk tenant baru, langsung dibungkus KEK aktif.
    pub fn generate_dek(&self, tenant_id: Uuid) -> Result<(Dek, WrappedDek), CryptoError> {
        let key = Key::<Aes256Gcm>::try_generate().map_err(|_| CryptoError::Rng)?;
        let dek = Dek(key.into());
        let wrapped = self.wrap_dek(tenant_id, &dek)?;
        Ok((dek, wrapped))
    }

    /// Membungkus DEK dengan KEK aktif.
    pub fn wrap_dek(&self, tenant_id: Uuid, dek: &Dek) -> Result<WrappedDek, CryptoError> {
        let kek = self.cipher(self.current_version())?;
        Ok(WrappedDek {
            bytes: seal(kek, &dek_aad(tenant_id), &dek.0)?,
            kek_version: self.current_version(),
        })
    }

    pub fn unwrap_dek(&self, tenant_id: Uuid, wrapped: &WrappedDek) -> Result<Dek, CryptoError> {
        let kek = self.cipher(wrapped.kek_version)?;
        if wrapped.bytes.len() != WRAPPED_DEK_LEN {
            return Err(CryptoError::DecryptFailed);
        }
        let plain = open(kek, &dek_aad(tenant_id), &wrapped.bytes)?;
        <[u8; KEY_LEN]>::try_from(plain.as_slice())
            .map(Dek)
            .map_err(|_| CryptoError::DecryptFailed)
    }

    /// Rotasi KEK: DEK yang sama dibungkus ulang dengan KEK aktif; data tidak perlu
    /// dienkripsi ulang. Dipakai job `rewrap_deks` (BE §12).
    pub fn rewrap_dek(
        &self,
        tenant_id: Uuid,
        wrapped: &WrappedDek,
    ) -> Result<WrappedDek, CryptoError> {
        let dek = self.unwrap_dek(tenant_id, wrapped)?;
        self.wrap_dek(tenant_id, &dek)
    }

    fn cipher(&self, version: i32) -> Result<&Aes256Gcm, CryptoError> {
        if version == PLACEHOLDER_KEK_VERSION {
            return Err(CryptoError::PlaceholderDek);
        }
        u32::try_from(version)
            .ok()
            .and_then(|v| self.keys.get(&v))
            .ok_or(CryptoError::UnknownKekVersion(version))
    }
}

impl TenantKeys for KeyRing {
    fn new_dek(&self, tenant: TenantId) -> Result<PortDek, PlatformPortError> {
        let (_, wrapped) = self
            .generate_dek(tenant.as_uuid())
            .map_err(PlatformPortError::new)?;
        Ok(PortDek {
            bytes: wrapped.bytes,
            kek_version: wrapped.kek_version,
        })
    }
}

impl Dek {
    /// `version(1) ‖ nonce(12) ‖ ciphertext ‖ tag(16)`.
    pub fn encrypt_field(&self, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let sealed = seal(&cipher(&self.0), aad, plaintext)?;
        let mut out = Vec::with_capacity(1 + sealed.len());
        out.push(FIELD_FORMAT_V1);
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    pub fn decrypt_field(&self, aad: &[u8], data: &[u8]) -> Result<Vec<u8>, CryptoError> {
        match data.split_first() {
            Some((&FIELD_FORMAT_V1, sealed)) => open(&cipher(&self.0), aad, sealed),
            _ => Err(CryptoError::DecryptFailed),
        }
    }
}

/// AAD `students.card_password_enc` (BE §8.6): `tenant_id(16) ‖ student_id(16) ‖ "card_password"`.
pub fn card_password_aad(tenant_id: Uuid, student_id: Uuid) -> Vec<u8> {
    let mut aad = Vec::with_capacity(16 + 16 + 13);
    aad.extend_from_slice(tenant_id.as_bytes());
    aad.extend_from_slice(student_id.as_bytes());
    aad.extend_from_slice(b"card_password");
    aad
}

fn dek_aad(tenant_id: Uuid) -> Vec<u8> {
    let mut aad = Vec::with_capacity(16 + 3);
    aad.extend_from_slice(tenant_id.as_bytes());
    aad.extend_from_slice(b"dek");
    aad
}

fn cipher(key: &[u8; KEY_LEN]) -> Aes256Gcm {
    Aes256Gcm::new(&Key::<Aes256Gcm>::from(*key))
}

/// `nonce(12) ‖ ciphertext ‖ tag(16)`.
fn seal(cipher: &Aes256Gcm, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let nonce = Nonce::<Aes256Gcm>::try_generate().map_err(|_| CryptoError::Rng)?;
    let ciphertext = cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| CryptoError::EncryptFailed)?;
    let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn open(cipher: &Aes256Gcm, aad: &[u8], data: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if data.len() < NONCE_LEN + TAG_LEN {
        return Err(CryptoError::DecryptFailed);
    }
    let (nonce, ciphertext) = data.split_at(NONCE_LEN);
    let nonce = Nonce::<Aes256Gcm>::try_from(nonce).map_err(|_| CryptoError::DecryptFailed)?;
    cipher
        .decrypt(
            &nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| CryptoError::DecryptFailed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::config::Secret;

    fn kek(fill: u8) -> Secret<[u8; 32]> {
        Secret::new([fill; 32])
    }

    fn ring(current: u32, previous: &[u32]) -> KeyRing {
        KeyRing::from_config(&KekConfig {
            current_version: current,
            current: kek(current as u8),
            previous: previous.iter().map(|v| (*v, kek(*v as u8))).collect(),
        })
    }

    #[test]
    fn dek_bolak_balik_dan_terikat_tenant() {
        let ring = ring(1, &[]);
        let tenant = Uuid::now_v7();
        let (dek, wrapped) = ring.generate_dek(tenant).expect("dek");
        assert_eq!(wrapped.bytes.len(), WRAPPED_DEK_LEN);
        assert_eq!(wrapped.kek_version, 1);
        assert_eq!(ring.unwrap_dek(tenant, &wrapped), Ok(dek));
        // DEK terbungkus tenant A tidak bisa dipakai sebagai DEK tenant B.
        assert_eq!(
            ring.unwrap_dek(Uuid::now_v7(), &wrapped),
            Err(CryptoError::DecryptFailed)
        );
    }

    #[test]
    fn versi_tiruan_dan_tak_dikenal() {
        let ring = ring(1, &[]);
        let tenant = Uuid::now_v7();
        let placeholder = WrappedDek {
            bytes: vec![0; WRAPPED_DEK_LEN],
            kek_version: PLACEHOLDER_KEK_VERSION,
        };
        assert_eq!(
            ring.unwrap_dek(tenant, &placeholder),
            Err(CryptoError::PlaceholderDek)
        );
        let (_, mut wrapped) = ring.generate_dek(tenant).expect("dek");
        wrapped.kek_version = 7;
        assert_eq!(
            ring.unwrap_dek(tenant, &wrapped),
            Err(CryptoError::UnknownKekVersion(7))
        );
        wrapped.kek_version = -1;
        assert_eq!(
            ring.unwrap_dek(tenant, &wrapped),
            Err(CryptoError::UnknownKekVersion(-1))
        );
    }

    #[test]
    fn field_bolak_balik_dan_nonce_acak() {
        let (dek, _) = ring(1, &[]).generate_dek(Uuid::now_v7()).expect("dek");
        let aad = card_password_aad(Uuid::now_v7(), Uuid::now_v7());
        let a = dek.encrypt_field(&aad, b"Kartu-123").expect("enkripsi");
        let b = dek.encrypt_field(&aad, b"Kartu-123").expect("enkripsi");
        assert_eq!(a.len(), 1 + NONCE_LEN + 9 + TAG_LEN);
        assert_eq!(a[0], FIELD_FORMAT_V1);
        assert_ne!(a, b, "nonce harus acak per enkripsi");
        assert_eq!(
            dek.decrypt_field(&aad, &a).as_deref(),
            Ok(&b"Kartu-123"[..])
        );
    }

    #[test]
    fn ciphertext_tidak_bisa_dipindah_ke_baris_atau_tenant_lain() {
        let ring = ring(1, &[]);
        let (tenant_a, tenant_b) = (Uuid::now_v7(), Uuid::now_v7());
        let (dek_a, _) = ring.generate_dek(tenant_a).expect("dek a");
        let (dek_b, _) = ring.generate_dek(tenant_b).expect("dek b");
        let student = Uuid::now_v7();
        let data = dek_a
            .encrypt_field(&card_password_aad(tenant_a, student), b"rahasia")
            .expect("enkripsi");

        // Baris lain di tenant yang sama.
        let other_student = card_password_aad(tenant_a, Uuid::now_v7());
        assert_eq!(
            dek_a.decrypt_field(&other_student, &data),
            Err(CryptoError::DecryptFailed)
        );
        // Disalin ke tenant lain dengan student_id yang sama: DEK dan AAD berbeda.
        let moved = card_password_aad(tenant_b, student);
        assert_eq!(
            dek_b.decrypt_field(&moved, &data),
            Err(CryptoError::DecryptFailed)
        );
        // AAD dipalsukan agar cocok pun tetap gagal karena DEK berbeda.
        let forged = card_password_aad(tenant_a, student);
        assert_eq!(
            dek_b.decrypt_field(&forged, &data),
            Err(CryptoError::DecryptFailed)
        );
    }

    #[test]
    fn data_rusak_ditolak() {
        let (dek, _) = ring(1, &[]).generate_dek(Uuid::now_v7()).expect("dek");
        let aad = b"aad";
        let data = dek.encrypt_field(aad, b"rahasia").expect("enkripsi");
        for i in 0..data.len() {
            let mut tampered = data.clone();
            tampered[i] ^= 0x01;
            assert_eq!(
                dek.decrypt_field(aad, &tampered),
                Err(CryptoError::DecryptFailed),
                "byte {i}"
            );
        }
        assert_eq!(
            dek.decrypt_field(aad, &data[..20]),
            Err(CryptoError::DecryptFailed)
        );
        assert_eq!(dek.decrypt_field(aad, &[]), Err(CryptoError::DecryptFailed));
    }

    #[test]
    fn rotasi_kek() {
        let tenant = Uuid::now_v7();
        let v1 = ring(1, &[]);
        let (dek, wrapped_v1) = v1.generate_dek(tenant).expect("dek");
        let aad = card_password_aad(tenant, Uuid::now_v7());
        let data = dek
            .encrypt_field(&aad, b"sebelum-rotasi")
            .expect("enkripsi");

        // KEK v2 aktif, v1 masih tersedia sebagai versi lama.
        let v2 = ring(2, &[1]);
        assert_eq!(v2.unwrap_dek(tenant, &wrapped_v1).as_ref(), Ok(&dek));
        let wrapped_v2 = v2.rewrap_dek(tenant, &wrapped_v1).expect("rewrap");
        assert_eq!(wrapped_v2.kek_version, 2);
        assert_ne!(wrapped_v2.bytes, wrapped_v1.bytes);

        // Setelah semua DEK dibungkus ulang, v1 boleh dibuang.
        let v2_only = ring(2, &[]);
        assert_eq!(
            v2_only.unwrap_dek(tenant, &wrapped_v1),
            Err(CryptoError::UnknownKekVersion(1))
        );
        let reopened = v2_only.unwrap_dek(tenant, &wrapped_v2).expect("buka");
        assert_eq!(reopened, dek, "DEK tetap sama");
        assert_eq!(
            reopened.decrypt_field(&aad, &data).as_deref(),
            Ok(&b"sebelum-rotasi"[..]),
            "data lama tidak perlu dienkripsi ulang"
        );
    }

    #[test]
    fn debug_tidak_memuat_kunci() {
        let ring = ring(3, &[1, 2]);
        assert_eq!(
            format!("{ring:?}"),
            "KeyRing { current_version: 3, versions: [1, 2, 3] }"
        );
        let (dek, _) = ring.generate_dek(Uuid::now_v7()).expect("dek");
        assert_eq!(format!("{dek:?}"), "Dek([disembunyikan])");
    }
}
