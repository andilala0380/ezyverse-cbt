//! Gateway WebSocket (BE §11.1, §11.3, §11.7; Q-085, Q-086, Q-087, Q-089): tiket sekali pakai,
//! konteks koneksi, evaluasi ulang peran aktif, dan presence. Fan-out ada di `api::ws`.

use std::net::IpAddr;

use domain::identity::{SessionId, UserId, UserRole};
use domain::tenant::TenantId;
use shared::error::{AppError, UnauthorizedCode};

use crate::identity::Sessions;
use crate::ports::authz::{Principal, SessionRoleStore, SessionRoles};
use crate::ports::identity::{RevocationCache, SessionDevices, SessionRegistry, SessionStore};
use crate::ports::realtime::{TicketHolder, WsTickets};
use crate::session_roles::GetSessionRoles;

/// Panjang tiket: 256 bit dalam hex huruf kecil (BE §11.1, Q-087).
const TICKET_LEN: usize = 64;

/// Konteks koneksi WebSocket (BE §11.1). `authz_epoch` tidak disimpan: perubahan otorisasi sampai
/// lewat `authz_changed` dan koneksi mengevaluasi ulang [`Realtime::recheck`] (Q-086).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnCtx {
    pub tenant: TenantId,
    pub user: UserId,
    pub session: SessionId,
    /// `sessions.device_id`, nilai presence (BE §11.7). `None`: presence tidak ditulis.
    pub device: Option<String>,
    /// Kunci peran aktif sesi.
    pub active_roles: Vec<String>,
    /// Alamat saat menyambung, untuk konteks kebijakan.
    pub client_ip: IpAddr,
}

impl ConnCtx {
    /// Staf = minimal satu peran aktif selain `siswa` (Q-086).
    pub fn is_staff(&self) -> bool {
        is_staff(&self.active_roles)
    }

    /// Pelaku untuk port otorisasi. Sesi impersonasi tidak membuka WebSocket (Q-105).
    pub fn principal(&self) -> Principal {
        Principal {
            tenant: self.tenant,
            user: self.user,
            session: self.session,
            impersonating: false,
            client_ip: self.client_ip,
        }
    }
}

/// Staf = minimal satu peran aktif selain `siswa` (Q-086).
pub fn is_staff(active_roles: &[String]) -> bool {
    active_roles
        .iter()
        .any(|key| key != UserRole::Siswa.as_str())
}

pub(crate) fn active_keys(roles: SessionRoles) -> Vec<String> {
    roles
        .roles
        .into_iter()
        .filter(|role| role.active)
        .map(|role| role.key)
        .collect()
}

fn ticket_invalid() -> AppError {
    AppError::Unauthorized {
        code: UnauthorizedCode::WsTicketInvalid,
    }
}

fn well_formed(ticket: &str) -> bool {
    ticket.len() == TICKET_LEN
        && ticket
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Use case gateway WebSocket.
pub struct Realtime<T, S, R, G, Z, D> {
    tickets: T,
    sessions: Sessions<S, R, G>,
    registry: G,
    roles: GetSessionRoles<Z>,
    devices: D,
}

impl<T, S, R, G, Z, D> Realtime<T, S, R, G, Z, D>
where
    T: WsTickets,
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry + Clone,
    Z: SessionRoleStore,
    D: SessionDevices,
{
    pub fn new(tickets: T, sessions: S, revocations: R, registry: G, roles: Z, devices: D) -> Self {
        Self {
            tickets,
            sessions: Sessions::new(sessions, revocations, registry.clone()),
            registry,
            roles: GetSessionRoles::new(roles),
            devices,
        }
    }

    /// `POST /ws/ticket` (Q-087). Pemanggil sudah lolos `Principal` (sesi aktif).
    pub async fn issue(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
    ) -> Result<String, AppError> {
        Ok(self
            .tickets
            .issue(tenant, TicketHolder { user, session })
            .await?)
    }

    /// `GET /ws?ticket=` (Q-085): tiket tidak sah, kedaluwarsa, atau sudah dipakai →
    /// `ws_ticket_invalid`; sesi pemiliknya sudah dicabut → `session_revoked`.
    pub async fn open(
        &self,
        tenant: TenantId,
        ticket: &str,
        client_ip: IpAddr,
    ) -> Result<ConnCtx, AppError> {
        if !well_formed(ticket) {
            return Err(ticket_invalid());
        }
        let holder = self
            .tickets
            .take(tenant, ticket)
            .await?
            .ok_or_else(ticket_invalid)?;
        self.sessions.ensure_active(tenant, holder.session).await?;
        let device = self.devices.device(tenant, holder.session).await?;
        let roles = self
            .roles
            .execute(tenant, holder.user, holder.session)
            .await?;
        Ok(ConnCtx {
            tenant,
            user: holder.user,
            session: holder.session,
            device,
            active_roles: active_keys(roles),
            client_ip,
        })
    }

    /// Peran aktif terbaru, setelah `authz_changed` (Q-086). `session_revoked` bila sesi dicabut.
    pub async fn recheck(&self, ctx: &ConnCtx) -> Result<Vec<String>, AppError> {
        self.sessions.ensure_active(ctx.tenant, ctx.session).await?;
        let roles = self
            .roles
            .execute(ctx.tenant, ctx.user, ctx.session)
            .await?;
        Ok(active_keys(roles))
    }

    /// Frame `ping` (BE §11.7): memperbarui presence perangkat sesi.
    pub async fn heartbeat(&self, ctx: &ConnCtx) -> Result<(), AppError> {
        if let Some(device) = &ctx.device {
            self.registry
                .touch_presence(ctx.tenant, ctx.user, device)
                .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};
    use std::future::Future;
    use std::sync::Mutex;
    use std::time::Duration;

    use shared::error::ErrorCode;
    use uuid::Uuid;

    use super::*;
    use crate::ports::audit::AuditEntry;
    use crate::ports::authz::{AuthzPortError, SessionRole, SetRolesOutcome};
    use crate::ports::identity::{
        Account, ClaimMode, Claimed, LoginDevices, NewSession, PortError, SessionAdmission,
        SessionState, SessionUpdate,
    };

    const IP: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    #[derive(Default)]
    struct Fake {
        tickets: Mutex<HashMap<String, TicketHolder>>,
        revoked: bool,
        device: Option<String>,
        roles: Vec<(&'static str, bool)>,
        presence: Mutex<Vec<(UserId, String)>>,
    }

    impl WsTickets for &Fake {
        async fn issue(&self, _: TenantId, holder: TicketHolder) -> Result<String, PortError> {
            let ticket = "a".repeat(TICKET_LEN);
            self.tickets.lock().unwrap().insert(ticket.clone(), holder);
            Ok(ticket)
        }

        async fn take(&self, _: TenantId, ticket: &str) -> Result<Option<TicketHolder>, PortError> {
            Ok(self.tickets.lock().unwrap().remove(ticket))
        }
    }

    impl RevocationCache for &Fake {
        async fn mark(&self, _: TenantId, _: SessionId, _: Duration) {}

        async fn is_marked(&self, _: TenantId, _: SessionId) -> Option<bool> {
            Some(self.revoked)
        }

        async fn allow_answers(&self, _: TenantId, _: SessionId, _: Duration) {}

        async fn answers_allowed(&self, _: TenantId, _: SessionId) -> bool {
            unreachable!()
        }
    }

    impl SessionStore for &Fake {
        async fn create(&self, _: TenantId, _: &NewSession) -> Result<(), PortError> {
            unreachable!()
        }

        async fn update<T, F>(
            &self,
            _: TenantId,
            _: SessionId,
            _: F,
        ) -> Result<Option<T>, PortError>
        where
            T: Send,
            F: FnOnce(&SessionState) -> (SessionUpdate, T) + Send,
        {
            unreachable!()
        }

        async fn is_revoked(&self, _: TenantId, _: SessionId) -> Result<bool, PortError> {
            unreachable!()
        }

        async fn create_exclusive<T, E, F, Fut>(
            &self,
            _: TenantId,
            _: &NewSession,
            _: F,
        ) -> Result<(Vec<SessionId>, T), E>
        where
            T: Send,
            E: From<PortError> + Send,
            F: FnOnce(LoginDevices) -> Fut + Send,
            Fut: Future<Output = Result<(SessionAdmission, T), E>> + Send,
        {
            unreachable!()
        }

        async fn revoke_student_sessions<E, F, Fut>(
            &self,
            _: TenantId,
            _: UserId,
            _: Option<&AuditEntry>,
            _: F,
        ) -> Result<Option<Vec<SessionId>>, E>
        where
            E: From<PortError> + Send,
            F: FnOnce() -> Fut + Send,
            Fut: Future<Output = Result<(), E>> + Send,
        {
            unreachable!()
        }
    }

    impl SessionRegistry for &Fake {
        async fn claim(
            &self,
            _: TenantId,
            _: UserId,
            _: SessionId,
            _: &str,
            _: ClaimMode,
        ) -> Result<Claimed, PortError> {
            unreachable!()
        }

        async fn extend(&self, _: TenantId, _: UserId, _: SessionId) {}

        async fn touch_presence(
            &self,
            _: TenantId,
            user: UserId,
            device: &str,
        ) -> Result<(), PortError> {
            self.presence
                .lock()
                .unwrap()
                .push((user, device.to_owned()));
            Ok(())
        }

        async fn in_use_notice_due(&self, _: TenantId, _: UserId) -> bool {
            unreachable!()
        }

        async fn release(&self, _: TenantId, _: UserId) -> Result<(), PortError> {
            unreachable!()
        }

        async fn release_if(&self, _: TenantId, _: UserId, _: SessionId) {}
    }

    impl SessionRoleStore for &Fake {
        async fn resolve(
            &self,
            _: TenantId,
            _: UserId,
            _: SessionId,
        ) -> Result<SessionRoles, AuthzPortError> {
            Ok(SessionRoles {
                roles: self
                    .roles
                    .iter()
                    .map(|(key, active)| SessionRole {
                        id: domain::authz::RoleId::from_uuid(Uuid::now_v7()),
                        key: (*key).to_owned(),
                        name: (*key).to_owned(),
                        active: *active,
                    })
                    .collect(),
                role_switch_required: false,
            })
        }

        async fn set(
            &self,
            _: TenantId,
            _: UserId,
            _: SessionId,
            _: &BTreeSet<domain::authz::RoleId>,
            _: &AuditEntry,
        ) -> Result<SetRolesOutcome, AuthzPortError> {
            unreachable!()
        }

        async fn account(&self, _: TenantId, _: UserId) -> Result<Option<Account>, AuthzPortError> {
            unreachable!()
        }

        async fn support_role(&self, _: TenantId) -> Result<Option<SessionRole>, AuthzPortError> {
            unreachable!()
        }
    }

    impl SessionDevices for &Fake {
        async fn device(&self, _: TenantId, _: SessionId) -> Result<Option<String>, PortError> {
            Ok(self.device.clone())
        }
    }

    type Uc<'a> = Realtime<&'a Fake, &'a Fake, &'a Fake, &'a Fake, &'a Fake, &'a Fake>;

    fn uc(fake: &Fake) -> Uc<'_> {
        Realtime::new(fake, fake, fake, fake, fake, fake)
    }

    fn tenant() -> TenantId {
        TenantId::from_uuid(Uuid::now_v7())
    }

    fn code(err: &AppError) -> ErrorCode {
        err.code()
    }

    #[tokio::test]
    async fn tiket_sekali_pakai_menghasilkan_konteks_koneksi() {
        let fake = Fake {
            device: Some("dev-1".to_owned()),
            roles: vec![("guru", true), ("proktor", false)],
            ..Fake::default()
        };
        let (t, user, session) = (
            tenant(),
            UserId::from_uuid(Uuid::now_v7()),
            SessionId::from_uuid(Uuid::now_v7()),
        );
        let ticket = uc(&fake).issue(t, user, session).await.unwrap();

        let ctx = uc(&fake).open(t, &ticket, IP).await.unwrap();
        assert_eq!(ctx.user, user);
        assert_eq!(ctx.session, session);
        assert_eq!(ctx.device.as_deref(), Some("dev-1"));
        assert_eq!(ctx.active_roles, ["guru"]);
        assert!(ctx.is_staff());

        let again = uc(&fake).open(t, &ticket, IP).await.unwrap_err();
        assert_eq!(code(&again), ErrorCode::WsTicketInvalid);
    }

    #[tokio::test]
    async fn tiket_tidak_sah_ditolak_tanpa_membaca_penyimpanan() {
        let fake = Fake::default();
        for ticket in ["", "abc", &"A".repeat(TICKET_LEN), &"g".repeat(TICKET_LEN)] {
            let err = uc(&fake).open(tenant(), ticket, IP).await.unwrap_err();
            assert_eq!(code(&err), ErrorCode::WsTicketInvalid);
        }
    }

    #[tokio::test]
    async fn sesi_dicabut_ditolak_session_revoked() {
        let fake = Fake {
            revoked: true,
            ..Fake::default()
        };
        let t = tenant();
        let ticket = uc(&fake)
            .issue(
                t,
                UserId::from_uuid(Uuid::now_v7()),
                SessionId::from_uuid(Uuid::now_v7()),
            )
            .await
            .unwrap();
        let err = uc(&fake).open(t, &ticket, IP).await.unwrap_err();
        assert_eq!(code(&err), ErrorCode::SessionRevoked);
    }

    #[test]
    fn staf_adalah_peran_aktif_selain_siswa() {
        let keys = |k: &[&str]| k.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(!is_staff(&keys(&[])));
        assert!(!is_staff(&keys(&["siswa"])));
        assert!(is_staff(&keys(&["siswa", "pengawas"])));
        assert!(is_staff(&keys(&["kepala_sekolah_kustom"])));
    }

    #[tokio::test]
    async fn heartbeat_menulis_presence_hanya_bila_ada_perangkat() {
        let fake = Fake::default();
        let mut ctx = ConnCtx {
            tenant: tenant(),
            user: UserId::from_uuid(Uuid::now_v7()),
            session: SessionId::from_uuid(Uuid::now_v7()),
            device: None,
            active_roles: vec!["siswa".to_owned()],
            client_ip: IP,
        };
        uc(&fake).heartbeat(&ctx).await.unwrap();
        assert!(fake.presence.lock().unwrap().is_empty());

        ctx.device = Some("dev-9".to_owned());
        uc(&fake).heartbeat(&ctx).await.unwrap();
        assert_eq!(
            *fake.presence.lock().unwrap(),
            [(ctx.user, "dev-9".to_owned())]
        );
    }

    #[tokio::test]
    async fn recheck_mengikuti_peran_aktif_terbaru_dan_pencabutan() {
        let mut fake = Fake {
            roles: vec![("pengawas", false), ("siswa", true)],
            ..Fake::default()
        };
        let ctx = ConnCtx {
            tenant: tenant(),
            user: UserId::from_uuid(Uuid::now_v7()),
            session: SessionId::from_uuid(Uuid::now_v7()),
            device: None,
            active_roles: vec!["pengawas".to_owned()],
            client_ip: IP,
        };
        assert_eq!(uc(&fake).recheck(&ctx).await.unwrap(), ["siswa"]);
        fake.revoked = true;
        let err = uc(&fake).recheck(&ctx).await.unwrap_err();
        assert_eq!(code(&err), ErrorCode::SessionRevoked);
    }
}
