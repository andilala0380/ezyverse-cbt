//! Detail jawaban seorang peserta bagi pengawas (PRD PRC-02, 9; Q-164 opsi a, ADR-0027).
//!
//! - **Izin** `exams:monitor` pada ujian, sama dengan daftar peserta.
//! - **Hasil per soal** berasal dari `domain::scoring`, fungsi yang juga menilai submit.
//! - **Kunci** hanya disertakan bila paket soal ujian itu terlihat oleh pelaku di bank soal.

use std::collections::HashMap;

use domain::answer::AnswerValue;
use domain::authz::catalog::perm;
use domain::exam::ExamId;
use domain::participant::ParticipantId;
use domain::scoring::Mark;
use serde_json::Value;
use shared::error::AppError;

use crate::exams;
use crate::ports::authz::{Authorizer, Principal};
use crate::ports::exams::ExamStore;
use crate::ports::monitoring::{AnswerReviewStore, ReviewedAnswer};
use crate::ports::question_packages::QuestionPackageStore;
use crate::ports::student_exams::{PaperPassage, PaperQuestion};
use crate::question_bank::packages::ManagePackages;

const PARTICIPANT: &str = "participant";

/// Satu soal paper beserta jawabannya. Tanpa `Debug`: kunci tidak boleh masuk log.
pub struct ReviewedQuestion {
    pub question: PaperQuestion,
    /// `None` bila tidak pernah dijawab.
    pub answer: Option<AnswerValue>,
    pub doubtful: bool,
    /// `None` bila belum dijawab atau dikosongkan.
    pub mark: Option<Mark>,
    /// `None` untuk uraian dan soal yang belum dijawab.
    pub points: Option<f64>,
    pub weight: f64,
    /// Bentuknya di `AnswerKey::as_answer`; `None` bila kunci tidak boleh dilihat, dan untuk uraian.
    pub key: Option<Value>,
}

pub struct AnswerReview {
    pub keys_visible: bool,
    /// Urutan peserta; kosong bila belum pernah mulai.
    pub questions: Vec<ReviewedQuestion>,
    pub passages: Vec<PaperPassage>,
}

/// Detail jawaban peserta.
#[derive(Clone)]
pub struct ReviewAnswers<E, R, S, A> {
    exams: E,
    answers: R,
    packages: ManagePackages<S, A>,
}

impl<E, R, S, A> ReviewAnswers<E, R, S, A>
where
    E: ExamStore,
    R: AnswerReviewStore,
    S: QuestionPackageStore,
    A: Authorizer,
{
    pub fn new(exams: E, answers: R, packages: ManagePackages<S, A>) -> Self {
        Self {
            exams,
            answers,
            packages,
        }
    }

    pub async fn review(
        &self,
        who: &Principal,
        exam: ExamId,
        participant: ParticipantId,
    ) -> Result<AnswerReview, AppError> {
        let found = self
            .exams
            .find(who.tenant, exam)
            .await?
            .ok_or_else(|| AppError::not_found(exams::ENTITY))?;
        let coverage = self
            .packages
            .authorizer
            .exam_coverage(who, perm::EXAMS_MONITOR, &exams::exam_ref(&found))
            .await?;
        let stored = self
            .answers
            .answers(who.tenant, exam, &coverage, participant)
            .await?
            .ok_or_else(|| AppError::not_found(PARTICIPANT))?;
        let keys_visible = self.packages.is_visible(who, found.body.package_id).await?;
        let mut answers: HashMap<_, _> = stored
            .answers
            .into_iter()
            .map(|answer| (answer.question, answer))
            .collect();
        // Soal yang dihapus di antara kedua pembacaan hanya ada di salah satunya; dilewati.
        let questions = stored
            .paper
            .questions
            .into_iter()
            .filter_map(|question| {
                let answer = answers.remove(&question.id)?;
                Some(reviewed(question, answer, keys_visible))
            })
            .collect();
        Ok(AnswerReview {
            keys_visible,
            questions,
            passages: stored.paper.passages,
        })
    }
}

fn reviewed(
    question: PaperQuestion,
    ReviewedAnswer {
        doubtful, scored, ..
    }: ReviewedAnswer,
    keys_visible: bool,
) -> ReviewedQuestion {
    let (mark, points) = scored.mark().unzip();
    ReviewedQuestion {
        question,
        doubtful,
        mark,
        points: points.flatten(),
        weight: scored.weight,
        key: keys_visible.then(|| scored.key.as_answer()).flatten(),
        answer: scored.answer,
    }
}
