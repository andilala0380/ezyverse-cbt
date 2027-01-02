//! Membuka password Kartu Login untuk dicetak (PRD ADM-01; BE §8.6; Q-183) dengan
//! `credentials:decrypt`. Setiap kelas yang passwordnya dibuka tercatat di `audit_logs` sebelum
//! passwordnya dikembalikan.

use std::collections::BTreeMap;

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::master::ClassId;
use serde_json::json;
use shared::error::AppError;

use super::{permitted, selected_students};
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Authorizer, Principal};
use crate::ports::student_credentials::{CardVault, RevealDone, RevealSkip};

/// `POST /admin/students/credentials/reveal`.
#[derive(Clone)]
pub struct RevealCardPasswords<V, A> {
    vault: V,
    authorizer: A,
}

impl<V, A> RevealCardPasswords<V, A>
where
    V: CardVault,
    A: Authorizer,
{
    pub fn new(vault: V, authorizer: A) -> Self {
        Self { vault, authorizer }
    }

    pub async fn execute(
        &self,
        who: &Principal,
        student_ids: &[String],
    ) -> Result<RevealDone, AppError> {
        let ids = selected_students(student_ids)?;
        let mut sealed = self.vault.sealed(who.tenant, &ids).await?;
        let mut done = RevealDone::default();
        let mut allowed = Vec::new();
        for id in ids {
            let Some(card) = sealed.remove(&id) else {
                done.skipped.push((id, RevealSkip::NotFound));
                continue;
            };
            let action = perm::CREDENTIALS_DECRYPT;
            if permitted(&self.authorizer, who, action, &card.holder).await? {
                allowed.push((id, card));
            } else {
                done.skipped.push((id, RevealSkip::Forbidden));
            }
        }

        let mut opened = self.vault.open(who.tenant, &allowed).await?;
        let mut classes = BTreeMap::<ClassId, usize>::new();
        for (id, card) in &allowed {
            match opened.remove(id) {
                Some(password) => {
                    *classes.entry(card.holder.class).or_default() += 1;
                    done.credentials.push((*id, password));
                }
                None => done.skipped.push((*id, RevealSkip::Unreadable)),
            }
        }
        done.skipped.sort_by_key(|(id, _)| *id);

        let audits: Vec<_> = classes
            .into_iter()
            .map(|(class, students)| audit(who, class, students))
            .collect();
        // Gagal mencatat berarti tidak ada password yang keluar.
        self.vault.record(who.tenant, &audits).await?;
        Ok(done)
    }
}

fn audit(who: &Principal, class: ClassId, students: usize) -> AuditEntry {
    let mut entry = AuditEntry::new(
        Actor::User(who.user),
        AuditAction::CredentialsDecrypt,
        Some(who.client_ip),
    );
    entry.resource_type = Some("class".to_owned());
    entry.resource_id = Some(class.to_string());
    entry.details.insert("students".to_owned(), json!(students));
    entry
}

#[cfg(test)]
mod tests;
