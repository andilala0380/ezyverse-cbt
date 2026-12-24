//! Soal enam tipe dalam paket (PRD QB-03, QB-07, QB-12; Q-126 opsi a).
//!
//! - **Lihat:** mengikuti aturan lihat paket (Q-125); paket yang tidak terlihat dijawab
//!   `not_found`.
//! - **Buat:** `questions:create` pada tenant, lalu `questions:update` pada paket induk agar ABAC-02
//!   hanya meloloskan pemilik dan cabang kurikulum (`questions:create` bukan
//!   `owned_content_writes`).
//! - **Ubah, hapus:** `questions:update` / `questions:delete` pada paket induk (ABAC-02; hapus juga
//!   ABAC-04 saat impersonasi). Penerima berbagi hanya melihat.
//! - **Galat:** galat field dijawab `validation_failed`, lalu soal berkunci opsi tanpa kunci
//!   `missing_answer_key`, lalu isi kembar `duplicate_options`; keduanya membawa `details.numbers`.
//! - **Wacana:** `passage_id` opsional harus wacana paket yang sama yang belum dihapus (Q-127).
//! - **Urutan:** `sort_order` ditetapkan adapter saat soal dibuat dan tidak pernah berubah; menyunting
//!   mempertahankan ID opsi, pernyataan, dan pasangan yang dikirim kembali.
//! - **Saringan (QB-11, Q-135):** `type` dan `missing_key`; nomor soal tetap nomor di paket dan
//!   `summary` menghitung seluruh soal paket tanpa saringan.
//! - **Kunci paket (QB-12, Q-135):** buat, ubah, dan hapus soal pada paket yang sudah dikerjakan
//!   peserta ditolak `package_locked`, setelah izin, `not_found`, dan validasi body.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::net::IpAddr;

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::identity::UserId;
use domain::media::MediaAssetId;
use domain::question_bank::{
    OptionDraft, PairDraft, PassageId, QuestionDraft, QuestionId, QuestionPackageId,
    QuestionPartId, QuestionType, QuestionWeight, StatementDraft, ValidQuestion, media_refs,
    validate_question,
};
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use serde_json::json;
use shared::error::{AppError, FieldError, ValidationCode};
use shared::pagination::{Page, decode_cursor, page_limit};
use uuid::Uuid;

use super::package_locked;
use super::packages::ManagePackages;
use crate::master::Fields;
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Authorizer, Principal, Resource};
use crate::ports::question_packages::QuestionPackageStore;
use crate::ports::questions::{
    NewQuestion, Question, QuestionBody, QuestionDeleted, QuestionOption, QuestionPair,
    QuestionPortError, QuestionQuery, QuestionSaved, QuestionStatement, QuestionStore,
    QuestionSummary,
};

impl From<QuestionPortError> for AppError {
    fn from(err: QuestionPortError) -> Self {
        AppError::internal(err)
    }
}

/// Nama entitas di galat `not_found`.
const ENTITY: &str = "question";

/// `resource_type` entri audit.
const RESOURCE_TYPE: &str = "question";

/// Saringan `GET /admin/question-packages/{id}/questions`, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListQuestionsInput {
    pub cursor: Option<String>,
    pub limit: Option<u32>,
    /// Salah satu dari enam tipe soal.
    pub kind: Option<String>,
    /// `true` atau `false`.
    pub missing_key: Option<String>,
}

/// Satu halaman soal beserta jumlah soal paket tanpa saringan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionList {
    pub page: Page<Question>,
    pub summary: QuestionSummary,
}

/// Satu opsi di body; `id` = opsi lama yang dipertahankan saat menyunting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionInput {
    pub id: Option<String>,
    pub content: String,
    pub is_correct: bool,
}

/// Satu pernyataan di body; `is_true` wajib (Q-126).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatementInput {
    pub id: Option<String>,
    pub content: String,
    pub is_true: Option<bool>,
}

/// Satu pasangan di body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairInput {
    pub id: Option<String>,
    pub left_content: String,
    pub right_content: String,
}

/// Body `POST` dan `PUT`; field yang tidak dikirim berupa string kosong, `None`, atau daftar
/// kosong. Pada `PUT`, `kind` boleh tidak dikirim tetapi bila dikirim harus sama dengan tipe soal.
/// Juga isi berkas import soal yang disimpan untuk job (Q-136).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QuestionInput {
    pub kind: Option<String>,
    /// Wacana paket yang sama; `None` atau kosong = tanpa wacana.
    pub passage_id: Option<String>,
    pub content: String,
    pub explanation: Option<String>,
    /// Bawaan 1 bila tidak dikirim.
    pub weight: Option<f64>,
    pub options: Vec<OptionInput>,
    pub statements: Vec<StatementInput>,
    pub pairs: Vec<PairInput>,
}

/// Kunci cursor daftar soal: `sort_order`, yang unik per paket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct QuestionCursor {
    sort_order: i32,
}

fn audit(
    who: &Principal,
    action: AuditAction,
    package: QuestionPackageId,
    id: QuestionId,
) -> AuditEntry {
    audit_entry(who.user, who.client_ip, action, package, id)
}

/// Entri audit soal `id` di `package` oleh `user` dari `ip`.
pub(crate) fn audit_entry(
    user: UserId,
    ip: IpAddr,
    action: AuditAction,
    package: QuestionPackageId,
    id: QuestionId,
) -> AuditEntry {
    let mut entry = AuditEntry::new(Actor::User(user), action, Some(ip));
    entry.resource_type = Some(RESOURCE_TYPE.to_owned());
    entry.resource_id = Some(id.to_string());
    entry
        .details
        .insert("package_id".to_owned(), json!(package.to_string()));
    entry
}

/// ID turunan dari teks; yang tidak sah dicatat pada `field`.
fn part_id(fields: &mut Fields, field: &str, text: Option<&str>) -> Option<QuestionPartId> {
    let text = text?.trim();
    let id = Uuid::parse_str(text).ok().map(QuestionPartId::from_uuid);
    if id.is_none() {
        fields.push(field, "invalid");
    }
    id
}

/// Body yang sudah dibaca, sebelum validasi isi.
struct Parsed {
    kind: Option<QuestionType>,
    /// `Some(None)` = tanpa wacana; `None` = tidak sah.
    passage: Option<Option<PassageId>>,
    weight: Option<QuestionWeight>,
    draft: QuestionDraft,
}

/// Membaca body: tipe, bobot, ID turunan, dan `is_true`. `existing` = soal yang disunting; ID
/// turunan hanya sah bila milik soal itu dengan jenis yang sama, dan tidak boleh ganda. Saat
/// membuat soal, ID turunan tidak boleh dikirim.
fn parse(fields: &mut Fields, input: QuestionInput, existing: Option<&Question>) -> Parsed {
    let kind = match (input.kind.as_deref().map(str::trim), existing) {
        (None | Some(""), Some(question)) => Some(question.kind),
        (None | Some(""), None) => {
            fields.push("type", "required");
            None
        }
        (Some(text), existing) => {
            let kind = QuestionType::parse(text)
                .ok()
                .filter(|kind| existing.is_none_or(|question| question.kind == *kind));
            if kind.is_none() {
                fields.push("type", "invalid");
            }
            kind
        }
    };
    let passage = match input.passage_id.as_deref().map(str::trim) {
        None | Some("") => Some(None),
        Some(text) => {
            let id = Uuid::parse_str(text).ok().map(PassageId::from_uuid);
            if id.is_none() {
                fields.push("passage_id", "invalid");
            }
            id.map(Some)
        }
    };
    let weight = match input.weight {
        None => Some(QuestionWeight::DEFAULT),
        Some(value) => {
            let weight = QuestionWeight::from_decimal(value).ok();
            if weight.is_none() {
                fields.push("weight", "invalid");
            }
            weight
        }
    };

    let (options, statements, pairs): (HashSet<_>, HashSet<_>, HashSet<_>) = match existing {
        Some(question) => (
            question.body.options.iter().map(|o| o.id).collect(),
            question.body.statements.iter().map(|s| s.id).collect(),
            question.body.pairs.iter().map(|p| p.id).collect(),
        ),
        None => Default::default(),
    };
    let mut seen = HashSet::new();
    let mut known = |fields: &mut Fields,
                     field: String,
                     text: Option<String>,
                     owned: &HashSet<QuestionPartId>|
     -> Option<QuestionPartId> {
        let id = part_id(fields, &field, text.as_deref())?;
        if owned.contains(&id) && seen.insert(id) {
            Some(id)
        } else {
            fields.push(&field, "invalid");
            None
        }
    };

    let mut draft = QuestionDraft {
        content: input.content,
        explanation: input.explanation,
        ..QuestionDraft::default()
    };
    for (at, option) in input.options.into_iter().enumerate() {
        let id = known(fields, format!("options[{at}].id"), option.id, &options);
        draft.options.push(OptionDraft {
            id,
            content: option.content,
            is_correct: option.is_correct,
        });
    }
    for (at, statement) in input.statements.into_iter().enumerate() {
        let id = known(
            fields,
            format!("statements[{at}].id"),
            statement.id,
            &statements,
        );
        if statement.is_true.is_none() {
            fields.push(&format!("statements[{at}].is_true"), "required");
        }
        draft.statements.push(StatementDraft {
            id,
            content: statement.content,
            is_true: statement.is_true.unwrap_or(false),
        });
    }
    for (at, pair) in input.pairs.into_iter().enumerate() {
        let id = known(fields, format!("pairs[{at}].id"), pair.id, &pairs);
        draft.pairs.push(PairDraft {
            id,
            left_content: pair.left_content,
            right_content: pair.right_content,
        });
    }
    Parsed {
        kind,
        passage,
        weight,
        draft,
    }
}

/// Teks isi soal beserta nama field-nya, untuk menunjuk rujukan media yang tidak ada.
fn texts(draft: &QuestionDraft) -> Vec<(String, &str)> {
    let mut texts = vec![("content".to_owned(), draft.content.as_str())];
    if let Some(explanation) = draft.explanation.as_deref() {
        texts.push(("explanation".to_owned(), explanation));
    }
    for (at, option) in draft.options.iter().enumerate() {
        texts.push((format!("options[{at}].content"), option.content.as_str()));
    }
    for (at, statement) in draft.statements.iter().enumerate() {
        texts.push((
            format!("statements[{at}].content"),
            statement.content.as_str(),
        ));
    }
    for (at, pair) in draft.pairs.iter().enumerate() {
        texts.push((
            format!("pairs[{at}].left_content"),
            pair.left_content.as_str(),
        ));
        texts.push((
            format!("pairs[{at}].right_content"),
            pair.right_content.as_str(),
        ));
    }
    texts
}

/// Semua media yang dirujuk isi soal.
fn draft_media(draft: &QuestionDraft) -> BTreeSet<MediaAssetId> {
    texts(draft)
        .iter()
        .flat_map(|(_, text)| media_refs(text))
        .collect()
}

/// Bagian dari `refs` yang bukan media soal milik `tenant` yang belum dihapus.
async fn absent_media<Q: QuestionStore>(
    store: &Q,
    tenant: TenantId,
    refs: BTreeSet<MediaAssetId>,
) -> Result<HashSet<MediaAssetId>, QuestionPortError> {
    if refs.is_empty() {
        return Ok(HashSet::new());
    }
    let refs: Vec<MediaAssetId> = refs.into_iter().collect();
    Ok(store
        .missing_media(tenant, &refs)
        .await?
        .into_iter()
        .collect())
}

/// Galat `missing_answer_key` atau `duplicate_options` untuk soal bernomor `numbers`.
fn numbered(code: ValidationCode, numbers: Vec<u32>) -> AppError {
    AppError::Validation {
        code,
        fields: Vec::new(),
        details: json!({ "numbers": numbers }),
    }
}

/// Hasil memeriksa satu body soal yang sudah dibaca.
enum Checked {
    Ready(QuestionType, QuestionBody),
    /// Ada galat field; sudah dicatat di `fields`.
    Invalid,
    MissingKey,
    Duplicates,
}

/// Memeriksa body yang sudah dibaca (`fields` berisi galat pembacaannya): rujukan media
/// (`missing` = media yang tidak ada), wacana (`passage_ok`), lalu [`validate_question`]. Galat
/// field didahulukan, lalu tanpa kunci, lalu isi kembar (Q-126).
fn check(
    fields: &mut Fields,
    parsed: Parsed,
    missing: &HashSet<MediaAssetId>,
    passage_ok: bool,
) -> Checked {
    let Parsed {
        kind,
        passage,
        weight,
        draft,
    } = parsed;
    let media_fields: Vec<String> = texts(&draft)
        .into_iter()
        .filter(|(_, text)| media_refs(text).iter().any(|id| missing.contains(id)))
        .map(|(field, _)| field)
        .collect();
    let validated = kind.map(|kind| (kind, validate_question(kind, draft)));
    if let Some((_, Err(issues))) = &validated {
        for (field, code) in &issues.fields {
            fields.push(field, code);
        }
    }
    for field in &media_fields {
        fields.push(field, "invalid");
    }
    if !passage_ok {
        fields.push("passage_id", "invalid");
    }
    if !fields.is_empty() {
        return Checked::Invalid;
    }
    match (validated, passage, weight) {
        (Some((_, Err(issues))), _, _) if issues.missing_key => Checked::MissingKey,
        (Some((_, Err(_))), _, _) => Checked::Duplicates,
        (Some((kind, Ok(valid))), Some(passage), Some(weight)) => {
            Checked::Ready(kind, body(valid, passage, weight))
        }
        // Tipe, wacana, atau bobot yang tidak terbaca selalu tercatat di `fields`.
        _ => Checked::Invalid,
    }
}

/// Galat import per soal (Q-136); nomor soal di berkas mulai 1.
#[derive(Debug, Default)]
pub(crate) struct BatchIssues {
    /// `(nomor, galat field)`; field tanpa awalan `questions[i].`.
    pub(crate) fields: Vec<(u32, FieldError)>,
    pub(crate) missing_key: Vec<u32>,
    pub(crate) duplicates: Vec<u32>,
}

impl BatchIssues {
    fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.missing_key.is_empty() && self.duplicates.is_empty()
    }

    /// Galat request: field `questions[i].…` (i mulai 0) didahulukan, lalu
    /// `missing_answer_key`, lalu `duplicate_options`, keduanya dengan `details.numbers`.
    pub(crate) fn into_error(self) -> AppError {
        if !self.fields.is_empty() {
            return AppError::validation(
                self.fields
                    .into_iter()
                    .map(|(number, error)| FieldError {
                        field: format!("questions[{}].{}", number.saturating_sub(1), error.field),
                        code: error.code,
                    })
                    .collect(),
            );
        }
        if !self.missing_key.is_empty() {
            return numbered(ValidationCode::MissingAnswerKey, self.missing_key);
        }
        numbered(ValidationCode::DuplicateOptions, self.duplicates)
    }
}

/// Memeriksa body soal import untuk `package` (Q-136) seperti membuat satu soal: ID turunan tidak
/// boleh dikirim, rujukan media dan wacana diperiksa sekali untuk semua soal.
pub(crate) async fn check_batch<Q: QuestionStore>(
    store: &Q,
    tenant: TenantId,
    package: QuestionPackageId,
    inputs: Vec<QuestionInput>,
) -> Result<Result<Vec<(QuestionType, QuestionBody)>, BatchIssues>, QuestionPortError> {
    let parsed: Vec<(Fields, Parsed)> = inputs
        .into_iter()
        .map(|input| {
            let mut fields = Fields::default();
            let parsed = parse(&mut fields, input, None);
            (fields, parsed)
        })
        .collect();
    let refs: BTreeSet<MediaAssetId> = parsed
        .iter()
        .flat_map(|(_, parsed)| draft_media(&parsed.draft))
        .collect();
    let missing = absent_media(store, tenant, refs).await?;
    let mut usable: HashMap<PassageId, bool> = HashMap::new();
    for (_, parsed) in &parsed {
        if let Some(Some(id)) = parsed.passage
            && !usable.contains_key(&id)
        {
            let ok = store.passage_usable(tenant, package, id).await?;
            usable.insert(id, ok);
        }
    }

    let mut issues = BatchIssues::default();
    let mut ready = Vec::with_capacity(parsed.len());
    for (at, (mut fields, parsed)) in parsed.into_iter().enumerate() {
        let number = u32::try_from(at + 1).map_err(QuestionPortError::new)?;
        let passage_ok = match parsed.passage {
            Some(Some(id)) => usable.get(&id).copied().unwrap_or(false),
            _ => true,
        };
        match check(&mut fields, parsed, &missing, passage_ok) {
            Checked::Ready(kind, body) => ready.push((kind, body)),
            Checked::Invalid if fields.is_empty() => {
                return Err(QuestionPortError::new(
                    "soal tidak lengkap setelah validasi",
                ));
            }
            Checked::Invalid => issues
                .fields
                .extend(fields.into_inner().into_iter().map(|error| (number, error))),
            Checked::MissingKey => issues.missing_key.push(number),
            Checked::Duplicates => issues.duplicates.push(number),
        }
    }
    Ok(if issues.is_empty() {
        Ok(ready)
    } else {
        Err(issues)
    })
}

/// Isi siap simpan: turunan tanpa ID mendapat ID baru.
fn body(valid: ValidQuestion, passage: Option<PassageId>, weight: QuestionWeight) -> QuestionBody {
    let id = |id: Option<QuestionPartId>| id.unwrap_or(QuestionPartId::from_uuid(Uuid::now_v7()));
    QuestionBody {
        passage_id: passage,
        content: valid.content,
        explanation: valid.explanation,
        weight,
        options: valid
            .options
            .into_iter()
            .map(|o| QuestionOption {
                id: id(o.id),
                content: o.content,
                is_correct: o.is_correct,
            })
            .collect(),
        statements: valid
            .statements
            .into_iter()
            .map(|s| QuestionStatement {
                id: id(s.id),
                content: s.content,
                is_true: s.is_true,
            })
            .collect(),
        pairs: valid
            .pairs
            .into_iter()
            .map(|p| QuestionPair {
                id: id(p.id),
                left_content: p.left_content,
                right_content: p.right_content,
            })
            .collect(),
    }
}

/// Soal tersimpan, atau galatnya: `not_found` (`missing`), atau `passage_id` tidak sah bila
/// wacana terhapus di antara pemeriksaan dan penyimpanan.
fn saved(outcome: QuestionSaved, missing: &'static str) -> Result<Question, AppError> {
    match outcome {
        QuestionSaved::Saved(question) => Ok(*question),
        QuestionSaved::NotFound => Err(AppError::not_found(missing)),
        QuestionSaved::PassageUnavailable => Err(crate::master::field("passage_id", "invalid")),
        QuestionSaved::Locked => Err(package_locked()),
    }
}

/// Kelola soal dalam paket.
#[derive(Clone)]
pub struct ManageQuestions<P, Q, A> {
    packages: ManagePackages<P, A>,
    store: Q,
}

impl<P, Q, A> ManageQuestions<P, Q, A>
where
    P: QuestionPackageStore,
    Q: QuestionStore,
    A: Authorizer,
{
    pub fn new(packages: ManagePackages<P, A>, store: Q) -> Self {
        Self { packages, store }
    }

    /// Validasi body soal di `package` sampai siap simpan; `number` = nomor soal untuk galat
    /// kunci dan kembar.
    async fn prepare(
        &self,
        who: &Principal,
        package: QuestionPackageId,
        input: QuestionInput,
        existing: Option<&Question>,
        number: u32,
    ) -> Result<(QuestionType, QuestionBody), AppError> {
        let mut fields = Fields::default();
        let parsed = parse(&mut fields, input, existing);
        let passage_ok = match parsed.passage {
            Some(Some(id)) => self.store.passage_usable(who.tenant, package, id).await?,
            _ => true,
        };
        let missing = absent_media(&self.store, who.tenant, draft_media(&parsed.draft)).await?;
        match check(&mut fields, parsed, &missing, passage_ok) {
            Checked::Ready(kind, body) => Ok((kind, body)),
            Checked::Invalid => {
                fields.finish()?;
                Err(AppError::internal("soal tidak lengkap setelah validasi"))
            }
            Checked::MissingKey => Err(numbered(ValidationCode::MissingAnswerKey, vec![number])),
            Checked::Duplicates => Err(numbered(ValidationCode::DuplicateOptions, vec![number])),
        }
    }

    /// Satu halaman soal paket yang terlihat oleh pelaku, urut `sort_order`, beserta jumlahnya.
    pub async fn list(
        &self,
        who: &Principal,
        package: QuestionPackageId,
        input: ListQuestionsInput,
    ) -> Result<QuestionList, AppError> {
        self.packages.visible(who, package).await?;
        let mut fields = Fields::default();
        let after = match input.cursor.as_deref() {
            None => Some(None),
            Some(cursor) => match decode_cursor::<QuestionCursor>(cursor) {
                Some(cursor) => Some(Some(cursor.sort_order)),
                None => {
                    fields.push("cursor", "invalid");
                    None
                }
            },
        };
        let limit = page_limit(input.limit);
        if limit.is_none() {
            fields.push("limit", "invalid");
        }
        let kind = match input.kind.as_deref() {
            None => Some(None),
            Some(kind) => match QuestionType::parse(kind) {
                Ok(kind) => Some(Some(kind)),
                Err(_) => {
                    fields.push("type", "invalid");
                    None
                }
            },
        };
        let missing_key = match input.missing_key.as_deref() {
            None => Some(None),
            Some("true") => Some(Some(true)),
            Some("false") => Some(Some(false)),
            Some(_) => {
                fields.push("missing_key", "invalid");
                None
            }
        };
        fields.finish()?;
        let (Some(after), Some(limit), Some(kind), Some(missing_key)) =
            (after, limit, kind, missing_key)
        else {
            return Err(AppError::internal("saringan soal tidak lengkap"));
        };
        let query = QuestionQuery {
            after,
            fetch: limit.saturating_add(1),
            kind,
            missing_key,
        };
        let rows = self.store.list(who.tenant, package, &query).await?;
        let summary = self.store.summary(who.tenant, package).await?;
        Ok(QuestionList {
            page: Page::from_rows(rows, limit, |question| QuestionCursor {
                sort_order: question.sort_order,
            }),
            summary,
        })
    }

    /// Satu soal di paket yang terlihat oleh pelaku.
    pub async fn get(
        &self,
        who: &Principal,
        package: QuestionPackageId,
        id: QuestionId,
    ) -> Result<Question, AppError> {
        self.packages.visible(who, package).await?;
        self.store
            .find(who.tenant, package, id)
            .await?
            .ok_or(AppError::not_found(ENTITY))
    }

    /// Soal baru di akhir paket.
    pub async fn create(
        &self,
        who: &Principal,
        package: QuestionPackageId,
        input: QuestionInput,
    ) -> Result<Question, AppError> {
        self.packages
            .authorizer
            .authorize(who, perm::QUESTIONS_CREATE, &Resource::tenant(who.tenant))
            .await?;
        self.packages
            .permitted(who, package, perm::QUESTIONS_UPDATE)
            .await?;
        let number = self.store.next_number(who.tenant, package).await?;
        let (kind, body) = self.prepare(who, package, input, None, number).await?;
        let id = QuestionId::from_uuid(Uuid::now_v7());
        let question = NewQuestion {
            id,
            package_id: package,
            kind,
            body,
            created_by: who.user,
        };
        let entry = audit(who, AuditAction::QuestionCreate, package, id);
        saved(
            self.store.create(who.tenant, &question, &entry).await?,
            "question_package",
        )
    }

    /// Mengganti isi soal; tipe dan urutannya tetap.
    pub async fn update(
        &self,
        who: &Principal,
        package: QuestionPackageId,
        id: QuestionId,
        input: QuestionInput,
    ) -> Result<Question, AppError> {
        self.packages
            .permitted(who, package, perm::QUESTIONS_UPDATE)
            .await?;
        let existing = self
            .store
            .find(who.tenant, package, id)
            .await?
            .ok_or(AppError::not_found(ENTITY))?;
        let (_, body) = self
            .prepare(who, package, input, Some(&existing), existing.number)
            .await?;
        let entry = audit(who, AuditAction::QuestionUpdate, package, id);
        saved(
            self.store
                .update(who.tenant, package, id, &body, &entry)
                .await?,
            ENTITY,
        )
    }

    /// Soft delete; soal lain tidak berubah urutan.
    pub async fn delete(
        &self,
        who: &Principal,
        package: QuestionPackageId,
        id: QuestionId,
    ) -> Result<(), AppError> {
        self.packages
            .permitted(who, package, perm::QUESTIONS_DELETE)
            .await?;
        let entry = audit(who, AuditAction::QuestionDelete, package, id);
        match self.store.delete(who.tenant, package, id, &entry).await? {
            QuestionDeleted::Deleted => Ok(()),
            QuestionDeleted::NotFound => Err(AppError::not_found(ENTITY)),
            QuestionDeleted::Locked => Err(package_locked()),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Mutex;

    use domain::question_import::DuplicateMode;
    use shared::error::ErrorCode;
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::questions::{ImportItem, ImportSaved};
    use crate::question_bank::packages::tests::{
        Fake, GURU, OTHER, PACKAGE, fields, guru, package, pairs, principal,
    };

    const QUESTION: QuestionId = QuestionId::from_uuid(Uuid::from_u128(20));
    const OPT_A: QuestionPartId = QuestionPartId::from_uuid(Uuid::from_u128(21));
    const OPT_B: QuestionPartId = QuestionPartId::from_uuid(Uuid::from_u128(22));
    const MEDIA: &str = "0193a000-0000-7000-8000-0000000000a1";

    #[derive(Default)]
    pub(crate) struct Store {
        pub(crate) existing: Option<Question>,
        /// Isi paket untuk [`QuestionStore::all`].
        pub(crate) all: Vec<Question>,
        pub(crate) imports: Mutex<Vec<(Vec<ImportItem>, DuplicateMode)>>,
        /// Hasil [`QuestionStore::import`]; `None` = semua tersimpan.
        pub(crate) import_outcome: Option<ImportSaved>,
        pub(crate) next: u32,
        pub(crate) missing: Vec<MediaAssetId>,
        pub(crate) passages: Vec<PassageId>,
        pub(crate) passage_gone: bool,
        pub(crate) created: Mutex<Vec<(NewQuestion, AuditEntry)>>,
        pub(crate) updated: Mutex<Vec<QuestionBody>>,
        pub(crate) deleted: Option<QuestionDeleted>,
        /// Paket sudah dikerjakan peserta: buat dan ubah dijawab `Locked`.
        pub(crate) locked: bool,
        pub(crate) queries: Mutex<Vec<QuestionQuery>>,
    }

    impl QuestionStore for &Store {
        async fn list(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            query: &QuestionQuery,
        ) -> Result<Vec<Question>, QuestionPortError> {
            self.queries.lock().unwrap().push(*query);
            Ok(self.existing.clone().into_iter().collect())
        }

        async fn summary(
            &self,
            _: TenantId,
            _: QuestionPackageId,
        ) -> Result<QuestionSummary, QuestionPortError> {
            Ok(QuestionSummary {
                total: 3,
                missing_key: 1,
                by_type: QuestionType::ALL
                    .into_iter()
                    .map(|kind| (kind, 0))
                    .collect(),
            })
        }

        async fn find(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            _: QuestionId,
        ) -> Result<Option<Question>, QuestionPortError> {
            Ok(self.existing.clone())
        }

        async fn next_number(
            &self,
            _: TenantId,
            _: QuestionPackageId,
        ) -> Result<u32, QuestionPortError> {
            Ok(self.next)
        }

        async fn missing_media(
            &self,
            _: TenantId,
            ids: &[MediaAssetId],
        ) -> Result<Vec<MediaAssetId>, QuestionPortError> {
            Ok(ids
                .iter()
                .copied()
                .filter(|id| self.missing.contains(id))
                .collect())
        }

        async fn all(
            &self,
            _: TenantId,
            _: QuestionPackageId,
        ) -> Result<Vec<Question>, QuestionPortError> {
            Ok(self.all.clone())
        }

        async fn passage_usable(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            passage: PassageId,
        ) -> Result<bool, QuestionPortError> {
            Ok(self.passages.contains(&passage))
        }

        async fn import(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            items: &[ImportItem],
            mode: DuplicateMode,
        ) -> Result<ImportSaved, QuestionPortError> {
            self.imports.lock().unwrap().push((items.to_vec(), mode));
            Ok(self.import_outcome.clone().unwrap_or(ImportSaved::Saved {
                created: u32::try_from(items.len()).unwrap(),
                skipped: Vec::new(),
            }))
        }

        async fn create(
            &self,
            _: TenantId,
            new: &NewQuestion,
            audit: &AuditEntry,
        ) -> Result<QuestionSaved, QuestionPortError> {
            if self.locked {
                return Ok(QuestionSaved::Locked);
            }
            if self.passage_gone {
                return Ok(QuestionSaved::PassageUnavailable);
            }
            self.created
                .lock()
                .unwrap()
                .push((new.clone(), audit.clone()));
            Ok(QuestionSaved::Saved(Box::new(question(
                new.kind,
                new.body.clone(),
            ))))
        }

        async fn update(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            _: QuestionId,
            body: &QuestionBody,
            _: &AuditEntry,
        ) -> Result<QuestionSaved, QuestionPortError> {
            if self.locked {
                return Ok(QuestionSaved::Locked);
            }
            self.updated.lock().unwrap().push(body.clone());
            Ok(self.existing.clone().map_or(QuestionSaved::NotFound, |q| {
                QuestionSaved::Saved(Box::new(q))
            }))
        }

        async fn delete(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            _: QuestionId,
            _: &AuditEntry,
        ) -> Result<QuestionDeleted, QuestionPortError> {
            Ok(self.deleted.unwrap_or(QuestionDeleted::NotFound))
        }
    }

    pub(crate) fn question(kind: QuestionType, body: QuestionBody) -> Question {
        Question {
            id: QUESTION,
            package_id: PACKAGE,
            number: 2,
            sort_order: 7,
            kind,
            body,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    fn stored_choice() -> Question {
        question(
            QuestionType::MultipleChoice,
            QuestionBody {
                passage_id: None,
                content: "Ibu kota?".to_owned(),
                explanation: None,
                weight: QuestionWeight::DEFAULT,
                options: vec![
                    QuestionOption {
                        id: OPT_A,
                        content: "Jakarta".to_owned(),
                        is_correct: true,
                    },
                    QuestionOption {
                        id: OPT_B,
                        content: "Bandung".to_owned(),
                        is_correct: false,
                    },
                ],
                statements: Vec::new(),
                pairs: Vec::new(),
            },
        )
    }

    fn opt(id: Option<&str>, content: &str, is_correct: bool) -> OptionInput {
        OptionInput {
            id: id.map(str::to_owned),
            content: content.to_owned(),
            is_correct,
        }
    }

    fn choice(kind: &str, options: Vec<OptionInput>) -> QuestionInput {
        QuestionInput {
            kind: Some(kind.to_owned()),
            content: "Ibu kota Indonesia?".to_owned(),
            options,
            ..QuestionInput::default()
        }
    }

    fn numbers(err: &AppError, code: ErrorCode) -> serde_json::Value {
        assert_eq!(err.code(), code, "{err:?}");
        match err {
            AppError::Validation { details, .. } => details["numbers"].clone(),
            _ => serde_json::Value::Null,
        }
    }

    fn owned() -> Fake {
        guru(Some(package(GURU, Vec::new())))
    }

    #[tokio::test]
    async fn tanpa_kunci_dan_kembar_menyebut_nomor_soal() {
        let fake = owned();
        let store = Store {
            next: 3,
            ..Store::default()
        };
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        for kind in ["multiple_choice", "complex_multiple_choice", "true_false"] {
            let input = choice(
                kind,
                vec![opt(None, "Benar", false), opt(None, "Salah", false)],
            );
            let err = uc
                .create(&principal(GURU), PACKAGE, input)
                .await
                .unwrap_err();
            assert_eq!(
                numbers(&err, ErrorCode::MissingAnswerKey),
                json!([3]),
                "{kind}"
            );
        }
        let input = choice(
            "multiple_choice",
            vec![opt(None, "Jakarta", true), opt(None, " JAKARTA ", false)],
        );
        let err = uc
            .create(&principal(GURU), PACKAGE, input)
            .await
            .unwrap_err();
        assert_eq!(numbers(&err, ErrorCode::DuplicateOptions), json!([3]));
        assert!(store.created.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn galat_field_didahulukan() {
        let fake = owned();
        let store = Store::default();
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        let mut input = choice(
            "multiple_choice",
            vec![
                opt(Some(&OPT_A.to_string()), "A", false),
                opt(None, "A", false),
            ],
        );
        input.content = "  ".to_owned();
        input.weight = Some(0.0);
        let err = uc
            .create(&principal(GURU), PACKAGE, input)
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("weight", "invalid"),
                ("options[0].id", "invalid"),
                ("content", "required"),
            ])
        );

        let input = QuestionInput {
            content: "Tentukan.".to_owned(),
            statements: vec![StatementInput {
                id: None,
                content: "Pernyataan".to_owned(),
                is_true: None,
            }],
            ..QuestionInput::default()
        };
        let err = uc
            .create(&principal(GURU), PACKAGE, input)
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[("type", "required"), ("statements[0].is_true", "required")])
        );
    }

    #[tokio::test]
    async fn buat_memeriksa_kepemilikan_paket_dan_mencatat_audit() {
        let fake = owned();
        let store = Store {
            next: 1,
            ..Store::default()
        };
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        let mut input = choice(
            "multiple_choice",
            vec![opt(None, "Jakarta", true), opt(None, "Bandung", false)],
        );
        input.weight = Some(2.5);
        input.explanation = Some(format!("Lihat ![](media:{MEDIA})"));
        let created = uc.create(&principal(GURU), PACKAGE, input).await.unwrap();
        assert_eq!(created.body.weight.hundredths(), 250);
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            [("questions:create", None), ("questions:update", Some(GURU))]
        );
        let (new, entry) = store.created.lock().unwrap()[0].clone();
        assert_eq!(new.created_by, GURU);
        assert_eq!(new.body.options.len(), 2);
        assert_ne!(new.body.options[0].id, new.body.options[1].id);
        assert_eq!(entry.action, AuditAction::QuestionCreate);
        assert_eq!(entry.details["package_id"], json!(PACKAGE.to_string()));

        // Paket milik guru lain yang tidak dibagikan tidak terlihat.
        let fake = guru(Some(package(OTHER, Vec::new())));
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        let input = choice(
            "multiple_choice",
            vec![opt(None, "Jakarta", true), opt(None, "Bandung", false)],
        );
        let err = uc
            .create(&principal(GURU), PACKAGE, input)
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::NotFound);
    }

    #[tokio::test]
    async fn rujukan_media_tidak_ada_ditolak_pada_fieldnya() {
        let fake = owned();
        let store = Store {
            missing: vec![MediaAssetId::from_uuid(Uuid::parse_str(MEDIA).unwrap())],
            ..Store::default()
        };
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        let input = choice(
            "multiple_choice",
            vec![
                opt(None, &format!("![](media:{MEDIA})"), true),
                opt(None, "Bandung", false),
            ],
        );
        let err = uc
            .create(&principal(GURU), PACKAGE, input)
            .await
            .unwrap_err();
        assert_eq!(fields(&err), pairs(&[("options[0].content", "invalid")]));
    }

    #[tokio::test]
    async fn menyunting_mempertahankan_id_opsi_dan_tipe() {
        let fake = owned();
        let store = Store {
            existing: Some(stored_choice()),
            ..Store::default()
        };
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        let input = QuestionInput {
            content: "Ibu kota negara Indonesia?".to_owned(),
            options: vec![
                opt(Some(&OPT_B.to_string()), "Bandung", false),
                opt(None, "Jakarta", true),
            ],
            ..QuestionInput::default()
        };
        uc.update(&principal(GURU), PACKAGE, QUESTION, input)
            .await
            .unwrap();
        let body = store.updated.lock().unwrap()[0].clone();
        assert_eq!(body.options[0].id, OPT_B);
        assert_ne!(body.options[1].id, OPT_A);
        assert_eq!(body.content, "Ibu kota negara Indonesia?");

        // Tipe tidak boleh diubah; ID milik soal lain atau ganda ditolak.
        let foreign = QuestionPartId::from_uuid(Uuid::from_u128(99)).to_string();
        let input = choice(
            "complex_multiple_choice",
            vec![
                opt(Some(&foreign), "A", true),
                opt(Some(&OPT_A.to_string()), "B", false),
                opt(Some(&OPT_A.to_string()), "C", false),
            ],
        );
        let err = uc
            .update(&principal(GURU), PACKAGE, QUESTION, input)
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("type", "invalid"),
                ("options[0].id", "invalid"),
                ("options[2].id", "invalid"),
            ])
        );

        // Kunci hilang saat menyunting menyebut nomor soal itu.
        let input = choice(
            "multiple_choice",
            vec![
                opt(Some(&OPT_A.to_string()), "Jakarta", false),
                opt(None, "Bandung", false),
            ],
        );
        let err = uc
            .update(&principal(GURU), PACKAGE, QUESTION, input)
            .await
            .unwrap_err();
        assert_eq!(numbers(&err, ErrorCode::MissingAnswerKey), json!([2]));
    }

    #[tokio::test]
    async fn hapus_dan_soal_tidak_ada() {
        let fake = owned();
        let store = Store::default();
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        let err = uc
            .delete(&principal(GURU), PACKAGE, QUESTION)
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::NotFound);
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            [("questions:delete", Some(GURU))]
        );
        let err = uc
            .get(&principal(GURU), PACKAGE, QUESTION)
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::NotFound);
        let err = uc
            .list(
                &principal(GURU),
                PACKAGE,
                ListQuestionsInput {
                    cursor: Some("zz".to_owned()),
                    limit: Some(0),
                    kind: Some("pilihan_ganda".to_owned()),
                    missing_key: Some("1".to_owned()),
                },
            )
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("cursor", "invalid"),
                ("limit", "invalid"),
                ("type", "invalid"),
                ("missing_key", "invalid"),
            ])
        );
    }

    #[tokio::test]
    async fn saringan_tipe_dan_tanpa_kunci_beserta_ringkasan() {
        let fake = owned();
        let store = Store {
            existing: Some(stored_choice()),
            ..Store::default()
        };
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        let list = uc
            .list(
                &principal(GURU),
                PACKAGE,
                ListQuestionsInput {
                    kind: Some("true_false".to_owned()),
                    missing_key: Some("true".to_owned()),
                    ..ListQuestionsInput::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(list.page.items.len(), 1);
        assert_eq!((list.summary.total, list.summary.missing_key), (3, 1));
        let query = store.queries.lock().unwrap()[0];
        assert_eq!(query.kind, Some(QuestionType::TrueFalse));
        assert_eq!(query.missing_key, Some(true));
        uc.list(
            &principal(GURU),
            PACKAGE,
            ListQuestionsInput {
                missing_key: Some("false".to_owned()),
                ..ListQuestionsInput::default()
            },
        )
        .await
        .unwrap();
        let query = store.queries.lock().unwrap()[1];
        assert_eq!((query.kind, query.missing_key), (None, Some(false)));
    }

    #[test]
    fn tanpa_kunci_hanya_tipe_berkunci_opsi_tanpa_opsi_benar() {
        let mut choice = stored_choice();
        assert!(!choice.missing_key());
        for option in &mut choice.body.options {
            option.is_correct = false;
        }
        assert!(choice.missing_key());
        let essay = question(
            QuestionType::Essay,
            QuestionBody {
                options: Vec::new(),
                ..choice.body.clone()
            },
        );
        assert!(!essay.missing_key());
    }

    #[tokio::test]
    async fn paket_terkunci_menolak_buat_ubah_hapus() {
        let fake = owned();
        let store = Store {
            existing: Some(stored_choice()),
            deleted: Some(QuestionDeleted::Locked),
            locked: true,
            next: 3,
            ..Store::default()
        };
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        let who = principal(GURU);
        let valid = || {
            choice(
                "multiple_choice",
                vec![opt(None, "A", true), opt(None, "B", false)],
            )
        };
        let err = uc.create(&who, PACKAGE, valid()).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::PackageLocked);
        let err = uc
            .update(&who, PACKAGE, QUESTION, valid())
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::PackageLocked);
        let err = uc.delete(&who, PACKAGE, QUESTION).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::PackageLocked);
        // Body tidak sah tetap dijawab lebih dulu.
        let err = uc
            .create(&who, PACKAGE, choice("multiple_choice", Vec::new()))
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
    }

    #[tokio::test]
    async fn wacana_harus_milik_paket_dan_belum_dihapus() {
        const PASSAGE: PassageId = PassageId::from_uuid(Uuid::from_u128(30));
        let fake = owned();
        let valid = || {
            let mut input = choice(
                "multiple_choice",
                vec![opt(None, "Jakarta", true), opt(None, "Bandung", false)],
            );
            input.passage_id = Some(PASSAGE.to_string());
            input
        };
        let store = Store {
            passages: vec![PASSAGE],
            ..Store::default()
        };
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &store);
        let created = uc.create(&principal(GURU), PACKAGE, valid()).await.unwrap();
        assert_eq!(created.body.passage_id, Some(PASSAGE));

        // Bukan wacana paket ini, ID tidak sah, atau terhapus saat disimpan.
        let other = Store::default();
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &other);
        let err = uc
            .create(&principal(GURU), PACKAGE, valid())
            .await
            .unwrap_err();
        assert_eq!(fields(&err), pairs(&[("passage_id", "invalid")]));
        let mut input = valid();
        input.passage_id = Some("bukan-uuid".to_owned());
        let err = uc
            .create(&principal(GURU), PACKAGE, input)
            .await
            .unwrap_err();
        assert_eq!(fields(&err), pairs(&[("passage_id", "invalid")]));
        let mut input = valid();
        input.passage_id = Some("  ".to_owned());
        let created = uc.create(&principal(GURU), PACKAGE, input).await.unwrap();
        assert_eq!(created.body.passage_id, None);
        let gone = Store {
            passages: vec![PASSAGE],
            passage_gone: true,
            ..Store::default()
        };
        let uc = ManageQuestions::new(ManagePackages::new(&fake, &fake), &gone);
        let err = uc
            .create(&principal(GURU), PACKAGE, valid())
            .await
            .unwrap_err();
        assert_eq!(fields(&err), pairs(&[("passage_id", "invalid")]));
    }
}
