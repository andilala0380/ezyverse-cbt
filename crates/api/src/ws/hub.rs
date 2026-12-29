//! Hub per node (BE §11.2): penerima lokal per kanal (refcount), langganan Dragonfly, antrean keluar
//! per koneksi, dan kanal ujian (Q-159, ADR-0023).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use application::exam_channels::ExamChannels;
use application::ports::authz::{Authorizer, SessionRoleStore};
use application::ports::exams::ExamStore;
use application::ports::identity::{
    PortError, RevocationCache, SessionDevices, SessionRegistry, SessionStore,
};
use application::ports::realtime::{
    BusEvent, BusMessage, BusReceiver, PLATFORM_BROADCAST, TopicBus, WsTickets, tenant_channel,
};
use application::ports::student_exams::StudentExamStore;
use application::realtime::{ConnCtx, Realtime, is_staff};
use axum::extract::ws::Utf8Bytes;
use domain::exam::ExamId;
use domain::identity::{PRESENCE_TTL, SessionId, UserId};
use domain::tenant::TenantId;
use serde_json::Value;
use shared::error::{AppError, ErrorCode};
use time::OffsetDateTime;
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{Notify, mpsc, watch};
use uuid::Uuid;

use super::frame::{self, Head};

/// Kode tutup WebSocket (RFC 6455; BE §11.2; Q-088, Q-089, Q-090).
pub(crate) mod close {
    /// Ditutup normal: diam, `force_logout`, atau sesi dicabut (Q-089).
    pub const NORMAL: u16 = 1000;
    /// Node berhenti (Q-090).
    pub const GOING_AWAY: u16 = 1001;
    /// Frame klien terlalu besar (Q-088).
    pub const TOO_BIG: u16 = 1009;
    /// Antrean keluar penuh (BE §11.2).
    pub const QUEUE_FULL: u16 = 4008;
}

/// Jeda antar `progress_batch` per ujian (PRD 7.4).
const PROGRESS_BATCH_INTERVAL: Duration = Duration::from_secs(1);

type Pending<'a, T> = Pin<Box<dyn Future<Output = Result<T, AppError>> + Send + 'a>>;
type PendingPort<'a> = Pin<Box<dyn Future<Output = Result<(), PortError>> + Send + 'a>>;

/// Use case gateway tanpa parameter tipe, agar [`Hub`] bertipe konkret.
pub(crate) trait Access: Send + Sync {
    fn issue(&self, tenant: TenantId, user: UserId, session: SessionId) -> Pending<'_, String>;
    fn open<'a>(
        &'a self,
        tenant: TenantId,
        ticket: &'a str,
        client_ip: IpAddr,
    ) -> Pending<'a, ConnCtx>;
    fn recheck<'a>(&'a self, ctx: &'a ConnCtx) -> Pending<'a, Vec<String>>;
    fn heartbeat<'a>(&'a self, ctx: &'a ConnCtx) -> Pending<'a, ()>;
}

impl<T, S, R, G, Z, D> Access for Realtime<T, S, R, G, Z, D>
where
    T: WsTickets,
    S: SessionStore,
    R: RevocationCache,
    G: SessionRegistry + Clone,
    Z: SessionRoleStore,
    D: SessionDevices,
{
    fn issue(&self, tenant: TenantId, user: UserId, session: SessionId) -> Pending<'_, String> {
        Box::pin(Realtime::issue(self, tenant, user, session))
    }

    fn open<'a>(
        &'a self,
        tenant: TenantId,
        ticket: &'a str,
        client_ip: IpAddr,
    ) -> Pending<'a, ConnCtx> {
        Box::pin(Realtime::open(self, tenant, ticket, client_ip))
    }

    fn recheck<'a>(&'a self, ctx: &'a ConnCtx) -> Pending<'a, Vec<String>> {
        Box::pin(Realtime::recheck(self, ctx))
    }

    fn heartbeat<'a>(&'a self, ctx: &'a ConnCtx) -> Pending<'a, ()> {
        Box::pin(Realtime::heartbeat(self, ctx))
    }
}

/// [`ExamChannels`] tanpa parameter tipe.
pub(crate) trait ExamAccess: Send + Sync {
    fn monitor<'a>(&'a self, ctx: &'a ConnCtx, exam: ExamId) -> Pending<'a, ()>;
    fn joined<'a>(&'a self, ctx: &'a ConnCtx) -> Pending<'a, Vec<ExamId>>;
}

impl<E, X, A> ExamAccess for ExamChannels<E, X, A>
where
    E: ExamStore,
    X: StudentExamStore,
    A: Authorizer,
{
    fn monitor<'a>(&'a self, ctx: &'a ConnCtx, exam: ExamId) -> Pending<'a, ()> {
        Box::pin(ExamChannels::monitor(self, ctx, exam))
    }

    fn joined<'a>(&'a self, ctx: &'a ConnCtx) -> Pending<'a, Vec<ExamId>> {
        Box::pin(ExamChannels::joined(self, ctx, OffsetDateTime::now_utc()))
    }
}

/// [`TopicBus`] tanpa parameter tipe.
pub(crate) trait Bus: Send + Sync {
    fn subscribe<'a>(&'a self, channel: &'a str) -> PendingPort<'a>;
    fn unsubscribe<'a>(&'a self, channel: &'a str) -> PendingPort<'a>;
}

impl<B: TopicBus> Bus for B {
    fn subscribe<'a>(&'a self, channel: &'a str) -> PendingPort<'a> {
        Box::pin(TopicBus::subscribe(self, channel))
    }

    fn unsubscribe<'a>(&'a self, channel: &'a str) -> PendingPort<'a> {
        Box::pin(TopicBus::unsubscribe(self, channel))
    }
}

/// Pengaturan hub.
#[derive(Debug, Clone, Copy)]
pub struct HubConfig {
    /// `WS_OUTBOUND_QUEUE` (BE §4, §11.2).
    pub outbound_queue: usize,
    /// Koneksi tanpa frame klien selama ini ditutup 1000 (Q-089): `PRESENCE_TTL`.
    pub idle_timeout: Duration,
}

impl HubConfig {
    pub fn new(outbound_queue: usize) -> Self {
        Self {
            outbound_queue,
            idle_timeout: PRESENCE_TTL,
        }
    }
}

/// Pesan untuk task penulis koneksi, dikirim berurutan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outbound {
    Text(Utf8Bytes),
    /// Tutup setelah pesan sebelumnya terkirim.
    Close(u16),
}

pub(crate) type ConnId = u64;

/// Hasil [`Hub::watch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Watch {
    /// Event ujian itu sampai ke koneksi ini mulai sekarang.
    Active,
    Denied,
    /// Koneksi ditutup, sehingga tidak perlu dibalas.
    Closing,
}

/// Koneksi yang terdaftar di hub.
pub(crate) struct Registration {
    pub id: ConnId,
    pub outbound: mpsc::Receiver<Outbound>,
    /// Tutup seketika, tanpa menunggu antrean (penuh atau node berhenti).
    pub kill: watch::Receiver<Option<u16>>,
}

struct Conn {
    ctx: ConnCtx,
    staff: bool,
    tx: mpsc::Sender<Outbound>,
    kill: watch::Sender<Option<u16>>,
    channels: BTreeSet<String>,
    /// Ujian yang `exam:{eid}:staff`-nya diikuti lewat frame `subscribe`.
    watching: BTreeSet<ExamId>,
    /// Evaluasi ulang terbaru; hasil evaluasi yang lebih lama diabaikan.
    recheck: u64,
}

impl Conn {
    fn push(&self, out: Outbound) {
        match self.tx.try_send(out) {
            Ok(()) | Err(TrySendError::Closed(_)) => {}
            Err(TrySendError::Full(_)) => {
                if self.kill(close::QUEUE_FULL) {
                    metrics::counter!("ws_queue_overflow_total", "tenant" => self.ctx.tenant.to_string())
                        .increment(1);
                }
            }
        }
    }

    /// `true` bila koneksi belum diminta tutup sebelumnya.
    fn kill(&self, code: u16) -> bool {
        self.kill.send_if_modified(|current| {
            if current.is_some() {
                return false;
            }
            *current = Some(code);
            true
        })
    }
}

#[derive(Default)]
struct State {
    conns: HashMap<ConnId, Conn>,
    channels: HashMap<String, HashSet<ConnId>>,
    /// Progres per kanal ujian yang menunggu `progress_batch` berikutnya: angka terbaru per
    /// peserta.
    progress: HashMap<String, BTreeMap<Uuid, Value>>,
    draining: bool,
}

struct Inner {
    access: Arc<dyn Access>,
    exams: Arc<dyn ExamAccess>,
    bus: Arc<dyn Bus>,
    config: HubConfig,
    /// Menyerialkan perubahan keanggotaan kanal beserta `SUBSCRIBE`/`UNSUBSCRIBE`-nya (ADR-0007
    /// butir 2), sehingga refcount dan langganan Dragonfly tidak berselisih.
    transitions: tokio::sync::Mutex<()>,
    state: Mutex<State>,
    next_id: AtomicU64,
    /// Dibangunkan setiap kali koneksi keluar dari hub.
    left: Notify,
}

/// Hub WebSocket satu node.
#[derive(Clone)]
pub struct Hub {
    inner: Arc<Inner>,
}

fn kind(staff: bool) -> &'static str {
    if staff { "staff" } else { "student" }
}

fn connections_gauge(tenant: TenantId, staff: bool) -> metrics::Gauge {
    metrics::gauge!("ws_connections", "tenant" => tenant.to_string(), "kind" => kind(staff))
}

fn exam_staff(exam: ExamId) -> String {
    format!("exam:{exam}:staff")
}

fn exam_students(exam: ExamId) -> String {
    format!("exam:{exam}:students")
}

fn staff_channels(tenant: TenantId) -> [String; 2] {
    [
        tenant_channel(tenant, "staff"),
        PLATFORM_BROADCAST.to_owned(),
    ]
}

/// Kanal otomatis (BE §11.3, Q-086): kanal pengguna dan kanal internal tenant (tidak diteruskan),
/// ditambah kanal staf dan siaran platform untuk staf.
fn auto_channels(ctx: &ConnCtx, staff: bool) -> BTreeSet<String> {
    let mut channels = BTreeSet::from([
        tenant_channel(ctx.tenant, &format!("user:{}", ctx.user)),
        tenant_channel(ctx.tenant, "internal"),
    ]);
    if staff {
        channels.extend(staff_channels(ctx.tenant));
    }
    channels
}

/// Tenant pemilik kanal `t:{tid}:internal`.
fn internal_tenant(channel: &str) -> Option<&str> {
    channel.strip_prefix("t:")?.strip_suffix(":internal")
}

impl Hub {
    /// `bus`: subscriber Dragonfly node ini; pesannya dibaca [`Hub::run`].
    pub fn new<T, S, R, G, Z, D, E, X, A, B>(
        realtime: Realtime<T, S, R, G, Z, D>,
        exams: ExamChannels<E, X, A>,
        bus: B,
        config: HubConfig,
    ) -> Self
    where
        T: WsTickets + 'static,
        S: SessionStore + 'static,
        R: RevocationCache + 'static,
        G: SessionRegistry + Clone + 'static,
        Z: SessionRoleStore + 'static,
        D: SessionDevices + 'static,
        E: ExamStore + 'static,
        X: StudentExamStore + 'static,
        A: Authorizer + 'static,
        B: TopicBus + 'static,
    {
        Self::with(Arc::new(realtime), Arc::new(exams), Arc::new(bus), config)
    }

    pub(crate) fn with(
        access: Arc<dyn Access>,
        exams: Arc<dyn ExamAccess>,
        bus: Arc<dyn Bus>,
        config: HubConfig,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                access,
                exams,
                bus,
                config,
                transitions: tokio::sync::Mutex::new(()),
                state: Mutex::new(State::default()),
                next_id: AtomicU64::new(1),
                left: Notify::new(),
            }),
        }
    }

    pub(crate) fn access(&self) -> &dyn Access {
        self.inner.access.as_ref()
    }

    pub(crate) fn config(&self) -> HubConfig {
        self.inner.config
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Loop dispatch: meneruskan pesan kanal ke koneksi lokal sampai subscriber berhenti, dan
    /// mengirim progres yang terkumpul tiap [`PROGRESS_BATCH_INTERVAL`].
    pub async fn run<M: BusReceiver>(self, mut messages: M) {
        let dispatch = async {
            while let Some(event) = messages.recv().await {
                match event {
                    BusEvent::Message(message) => self.dispatch(message),
                    BusEvent::Disconnected => self.close_watchers(),
                }
            }
        };
        let batches = async {
            loop {
                tokio::time::sleep(PROGRESS_BATCH_INTERVAL).await;
                self.send_progress();
            }
        };
        tokio::select! {
            () = dispatch => {}
            () = batches => {}
        }
        tracing::warn!("subscriber Dragonfly berhenti; event realtime tidak lagi diteruskan");
    }

    /// Dragonfly terputus (Q-163): layar pengawas ujian akan tampak hidup padahal diam. Koneksinya
    /// ditutup seperti `subscribe` yang gagal, sehingga klien menyambung ulang lalu mengambil
    /// snapshot, atau beralih ke polling selama gangguan berlangsung. Koneksi lain dibiarkan.
    fn close_watchers(&self) {
        let state = self.state();
        let closed = state
            .conns
            .values()
            .filter(|conn| !conn.watching.is_empty() && conn.kill(close::NORMAL))
            .count();
        tracing::warn!(closed, "Dragonfly terputus; koneksi pengawas ujian ditutup");
    }

    /// Mendaftarkan koneksi dan melanggani kanal otomatisnya. `None` bila node sedang berhenti.
    pub(crate) async fn register(&self, ctx: ConnCtx) -> Option<Registration> {
        let registration = self.admit(ctx.clone()).await?;
        // Dibaca setelah kanal internal aktif: ujian yang dimulai bersamaan ada di daftar ini atau
        // datang lewat `exam_joined`.
        match self.inner.exams.joined(&ctx).await {
            Ok(exams) => self.join_exams(registration.id, ctx.tenant, exams).await,
            Err(err) => tracing::warn!(error = %err, "ujian yang diikuti siswa gagal dibaca"),
        }
        Some(registration)
    }

    async fn admit(&self, ctx: ConnCtx) -> Option<Registration> {
        let _transition = self.inner.transitions.lock().await;
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, outbound) = mpsc::channel(self.inner.config.outbound_queue.max(1));
        let (kill_tx, kill) = watch::channel(None);
        let staff = ctx.is_staff();
        let channels = auto_channels(&ctx, staff);
        {
            let mut state = self.state();
            if state.draining {
                return None;
            }
            connections_gauge(ctx.tenant, staff).increment(1.0);
            state.conns.insert(
                id,
                Conn {
                    ctx,
                    staff,
                    tx,
                    kill: kill_tx,
                    channels: BTreeSet::new(),
                    watching: BTreeSet::new(),
                    recheck: 0,
                },
            );
        }
        self.join(id, channels).await;
        Some(Registration { id, outbound, kill })
    }

    /// Mengeluarkan koneksi; kanal tanpa penerima lokal lagi di-`UNSUBSCRIBE`.
    pub(crate) async fn unregister(&self, id: ConnId) {
        let _transition = self.inner.transitions.lock().await;
        let channels = {
            let mut state = self.state();
            let Some(conn) = state.conns.remove(&id) else {
                return;
            };
            connections_gauge(conn.ctx.tenant, conn.staff).decrement(1.0);
            conn.channels
        };
        self.leave(id, channels).await;
        self.inner.left.notify_waiters();
    }

    /// Siswa mengikuti `exam:{eid}:students` ujian yang sudah dimulainya (BE §11.3).
    async fn join_exams(&self, id: ConnId, tenant: TenantId, exams: Vec<ExamId>) {
        if exams.is_empty() {
            return;
        }
        let _transition = self.inner.transitions.lock().await;
        let channels = exams
            .into_iter()
            .map(|exam| tenant_channel(tenant, &exam_students(exam)));
        self.join(id, channels).await;
    }

    /// Frame `subscribe` ke `exam:{eid}:staff`: `exams:monitor` diperiksa, lalu kanalnya
    /// dilanggani.
    pub(crate) async fn watch(&self, id: ConnId, exam: ExamId) -> Watch {
        loop {
            let Some((ctx, generation)) = self
                .state()
                .conns
                .get(&id)
                .map(|conn| (conn.ctx.clone(), conn.recheck))
            else {
                return Watch::Closing;
            };
            let allowed = self.may_monitor(&ctx, exam).await;
            let _transition = self.inner.transitions.lock().await;
            {
                let mut state = self.state();
                let Some(conn) = state.conns.get_mut(&id) else {
                    return Watch::Closing;
                };
                // Otorisasi berubah selama pemeriksaan: hasilnya mungkin sudah usang.
                if conn.recheck != generation {
                    continue;
                }
                if allowed {
                    conn.watching.insert(exam);
                } else {
                    conn.watching.remove(&exam);
                }
            }
            let channel = tenant_channel(ctx.tenant, &exam_staff(exam));
            if !allowed {
                self.leave(id, [channel]).await;
                return Watch::Denied;
            }
            if self.join(id, [channel.clone()]).await {
                return Watch::Active;
            }
            // Dragonfly tidak tersedia: tanpa langganan, layar pengawas akan tampak hidup padahal
            // diam. Klien menyambung ulang, dan beralih ke polling bila terus gagal.
            self.leave(id, [channel]).await;
            if let Some(conn) = self.state().conns.get_mut(&id) {
                conn.watching.remove(&exam);
                conn.push(Outbound::Close(close::NORMAL));
            }
            return Watch::Closing;
        }
    }

    /// Frame `unsubscribe` dari `exam:{eid}:staff`.
    pub(crate) async fn unwatch(&self, id: ConnId, exam: ExamId) {
        let _transition = self.inner.transitions.lock().await;
        let tenant = {
            let mut state = self.state();
            let Some(conn) = state.conns.get_mut(&id) else {
                return;
            };
            conn.watching.remove(&exam);
            conn.ctx.tenant
        };
        self.leave(id, [tenant_channel(tenant, &exam_staff(exam))])
            .await;
    }

    /// Galat evaluasi dianggap penolakan (BE §9.8).
    async fn may_monitor(&self, ctx: &ConnCtx, exam: ExamId) -> bool {
        match self.inner.exams.monitor(ctx, exam).await {
            Ok(()) => true,
            Err(err) => {
                if !matches!(err, AppError::Forbidden { .. }) {
                    tracing::warn!(error = %err, "pemeriksaan langganan ujian gagal");
                }
                false
            }
        }
    }

    /// Dipanggil dengan `transitions` terkunci. `false` bila ada `SUBSCRIBE` yang gagal.
    async fn join(&self, id: ConnId, channels: impl IntoIterator<Item = String>) -> bool {
        let mut active = true;
        for channel in channels {
            let first = {
                let mut state = self.state();
                let Some(conn) = state.conns.get_mut(&id) else {
                    return false;
                };
                if !conn.channels.insert(channel.clone()) {
                    continue;
                }
                let members = state.channels.entry(channel.clone()).or_default();
                members.insert(id);
                members.len() == 1
            };
            // Kegagalan dicatat; adapter tetap mengingat kanal dan berlangganan ulang setelah
            // koneksinya pulih.
            if first && let Err(err) = self.inner.bus.subscribe(&channel).await {
                tracing::warn!(error = %err, "SUBSCRIBE kanal gagal");
                active = false;
            }
        }
        active
    }

    /// Dipanggil dengan `transitions` terkunci.
    async fn leave(&self, id: ConnId, channels: impl IntoIterator<Item = String>) {
        for channel in channels {
            let last = {
                let mut state = self.state();
                if let Some(conn) = state.conns.get_mut(&id) {
                    conn.channels.remove(&channel);
                }
                let emptied = state
                    .channels
                    .get_mut(&channel)
                    .is_some_and(|members| members.remove(&id) && members.is_empty());
                if emptied {
                    state.channels.remove(&channel);
                }
                emptied
            };
            if last && let Err(err) = self.inner.bus.unsubscribe(&channel).await {
                tracing::warn!(error = %err, "UNSUBSCRIBE kanal gagal");
            }
        }
    }

    pub(crate) fn dispatch(&self, message: BusMessage) {
        let head = Head::parse(&message.payload);
        let kind = head.as_ref().map_or("", |head| head.kind.as_str());
        if let Some(tenant) = internal_tenant(&message.channel) {
            // Kanal internal antar node: tidak diteruskan ke klien (BE §9.8).
            if kind == "authz_changed" {
                let ids = self.mark_recheck(|conn| conn.ctx.tenant.to_string() == tenant);
                self.spawn_recheck(ids);
            }
            if let Some((user, exam)) = (kind == "exam_joined")
                .then(|| head.as_ref().and_then(Head::exam_joined))
                .flatten()
            {
                self.spawn_exam_joined(&format!("t:{tenant}:user:{user}"), exam);
            }
            return;
        }
        if let Some(age) = head
            .as_ref()
            .and_then(|head| head.age(OffsetDateTime::now_utc()))
        {
            metrics::histogram!("ws_event_latency_seconds", "type" => kind.to_owned()).record(age);
        }
        if kind == "participant_progress" {
            if let Some(head) = head {
                self.collect_progress(message.channel, head);
            }
            return;
        }
        let logout = (kind == "force_logout")
            .then(|| head.as_ref().and_then(Head::session_id))
            .flatten();
        let text = Utf8Bytes::from(message.payload);
        let mut recheck = Vec::new();
        {
            let mut state = self.state();
            let State {
                conns, channels, ..
            } = &mut *state;
            let Some(members) = channels.get(&message.channel) else {
                return;
            };
            for id in members {
                let Some(conn) = conns.get_mut(id) else {
                    continue;
                };
                conn.push(Outbound::Text(text.clone()));
                // Koneksi milik sesi yang dicabut ditutup setelah `force_logout` terkirim (Q-089).
                if logout == Some(conn.ctx.session.as_uuid()) {
                    conn.push(Outbound::Close(close::NORMAL));
                }
                if kind == "authz_changed" {
                    conn.recheck += 1;
                    recheck.push((*id, conn.recheck));
                }
            }
        }
        self.spawn_recheck(recheck);
    }

    /// `participant_progress` antar node ditahan sampai `progress_batch` berikutnya (ADR-0026).
    fn collect_progress(&self, channel: String, head: Head) {
        let mut state = self.state();
        if state.channels.contains_key(&channel) {
            let pending = state.progress.entry(channel).or_default();
            pending.extend(head.progress());
        }
    }

    /// Satu `progress_batch` per ujian ke setiap koneksi yang melanggani ujian itu.
    fn send_progress(&self) {
        let mut state = self.state();
        let State {
            conns,
            channels,
            progress,
            ..
        } = &mut *state;
        for (channel, participants) in progress.drain() {
            // Kanalnya bisa sudah dilepas sejak progres itu tiba.
            let Some(members) = channels.get(&channel) else {
                continue;
            };
            let Some(batch) =
                frame::progress_batch(&channel, participants, OffsetDateTime::now_utc())
            else {
                continue;
            };
            let text = Utf8Bytes::from(batch);
            for conn in members.iter().filter_map(|id| conns.get(id)) {
                conn.push(Outbound::Text(text.clone()));
            }
        }
    }

    /// `exam_joined`: koneksi pengguna `user_channel` di node ini mengikuti kanal siswa `exam`.
    fn spawn_exam_joined(&self, user_channel: &str, exam: ExamId) {
        let conns: Vec<(ConnId, TenantId)> = {
            let state = self.state();
            let Some(members) = state.channels.get(user_channel) else {
                return;
            };
            members
                .iter()
                .filter_map(|id| Some((*id, state.conns.get(id)?.ctx.tenant)))
                .collect()
        };
        let hub = self.clone();
        tokio::spawn(async move {
            for (id, tenant) in conns {
                hub.join_exams(id, tenant, vec![exam]).await;
            }
        });
    }

    fn mark_recheck(&self, select: impl Fn(&Conn) -> bool) -> Vec<(ConnId, u64)> {
        let mut state = self.state();
        state
            .conns
            .iter_mut()
            .filter(|(_, conn)| select(conn))
            .map(|(id, conn)| {
                conn.recheck += 1;
                (*id, conn.recheck)
            })
            .collect()
    }

    fn spawn_recheck(&self, ids: Vec<(ConnId, u64)>) {
        if ids.is_empty() {
            return;
        }
        let hub = self.clone();
        tokio::spawn(async move {
            for (id, generation) in ids {
                hub.recheck(id, generation).await;
            }
        });
    }

    /// Evaluasi ulang setelah `authz_changed` (Q-086, Q-089, Q-159): sesi dicabut → tutup 1000;
    /// status staf berubah → kanal staf dilanggani atau dilepas; ujian yang tidak lagi boleh
    /// diawasi → `error` `forbidden`, lalu kanalnya dilepas.
    async fn recheck(&self, id: ConnId, generation: u64) {
        let Some((ctx, watching)) = self
            .state()
            .conns
            .get(&id)
            .map(|conn| (conn.ctx.clone(), conn.watching.clone()))
        else {
            return;
        };
        let result = self.inner.access.recheck(&ctx).await;
        let mut denied = Vec::new();
        if result.is_ok() {
            for exam in watching {
                if !self.may_monitor(&ctx, exam).await {
                    denied.push(exam);
                }
            }
        }
        let _transition = self.inner.transitions.lock().await;
        let change = {
            let mut state = self.state();
            let Some(conn) = state.conns.get_mut(&id) else {
                return;
            };
            if conn.recheck != generation {
                return;
            }
            match result {
                Err(err) => {
                    if !matches!(err, AppError::Unauthorized { .. }) {
                        tracing::warn!(error = %err, "evaluasi ulang koneksi WebSocket gagal");
                    }
                    conn.push(Outbound::Close(close::NORMAL));
                    return;
                }
                Ok(roles) => {
                    let staff = is_staff(&roles);
                    conn.ctx.active_roles = roles;
                    let now = OffsetDateTime::now_utc();
                    for exam in &denied {
                        conn.watching.remove(exam);
                        let topic = exam_staff(*exam);
                        let error = frame::error(Some(&topic), ErrorCode::Forbidden, now);
                        conn.push(Outbound::Text(error.into()));
                    }
                    if staff == conn.staff {
                        None
                    } else {
                        connections_gauge(conn.ctx.tenant, conn.staff).decrement(1.0);
                        connections_gauge(conn.ctx.tenant, staff).increment(1.0);
                        conn.staff = staff;
                        Some(staff)
                    }
                }
            }
        };
        let denied = denied
            .into_iter()
            .map(|exam| tenant_channel(ctx.tenant, &exam_staff(exam)));
        self.leave(id, denied).await;
        match change {
            Some(true) => {
                self.join(id, staff_channels(ctx.tenant)).await;
            }
            Some(false) => self.leave(id, staff_channels(ctx.tenant)).await,
            None => {}
        }
    }

    /// Node berhenti (BE §19.4, Q-090): setiap koneksi menerima `reconnect_hint`; yang masih
    /// terbuka setelah `timeout` ditutup 1001. Koneksi baru ditolak dengan petunjuk yang sama.
    pub async fn drain(&self, timeout: Duration) {
        let now = OffsetDateTime::now_utc();
        {
            let mut state = self.state();
            state.draining = true;
            for conn in state.conns.values() {
                let hint = frame::reconnect_hint(conn.ctx.tenant, now);
                conn.push(Outbound::Text(Utf8Bytes::from(hint)));
            }
        }
        let empty = async {
            loop {
                let left = self.inner.left.notified();
                if self.state().conns.is_empty() {
                    return;
                }
                left.await;
            }
        };
        if tokio::time::timeout(timeout, empty).await.is_err() {
            let state = self.state();
            tracing::info!(
                connections = state.conns.len(),
                "menutup koneksi WebSocket yang tersisa"
            );
            for conn in state.conns.values() {
                conn.kill(close::GOING_AWAY);
            }
        }
    }

    #[cfg(test)]
    fn connections(&self) -> usize {
        self.state().conns.len()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex as StdMutex;

    use serde_json::{Value, json};
    use shared::error::UnauthorizedCode;
    use uuid::Uuid;

    use super::*;

    #[derive(Default)]
    struct FakeBus {
        calls: StdMutex<Vec<(bool, String)>>,
        down: StdMutex<bool>,
    }

    impl TopicBus for FakeBus {
        async fn subscribe(&self, channel: &str) -> Result<(), PortError> {
            if *self.down.lock().unwrap() {
                return Err(PortError::new(std::io::Error::other("Dragonfly mati")));
            }
            self.calls.lock().unwrap().push((true, channel.to_owned()));
            Ok(())
        }

        async fn unsubscribe(&self, channel: &str) -> Result<(), PortError> {
            self.calls.lock().unwrap().push((false, channel.to_owned()));
            Ok(())
        }
    }

    /// `recheck` mengembalikan `roles`, atau `session_revoked` bila `revoked`.
    #[derive(Default)]
    struct FakeAccess {
        roles: StdMutex<Vec<String>>,
        revoked: StdMutex<bool>,
    }

    impl Access for FakeAccess {
        fn issue(&self, _: TenantId, _: UserId, _: SessionId) -> Pending<'_, String> {
            unreachable!()
        }

        fn open<'a>(
            &'a self,
            _: TenantId,
            _: &'a str,
            _: std::net::IpAddr,
        ) -> Pending<'a, ConnCtx> {
            unreachable!()
        }

        fn recheck<'a>(&'a self, _: &'a ConnCtx) -> Pending<'a, Vec<String>> {
            let result = if *self.revoked.lock().unwrap() {
                Err(AppError::Unauthorized {
                    code: UnauthorizedCode::SessionRevoked,
                })
            } else {
                Ok(self.roles.lock().unwrap().clone())
            };
            Box::pin(async move { result })
        }

        fn heartbeat<'a>(&'a self, _: &'a ConnCtx) -> Pending<'a, ()> {
            Box::pin(async { Ok(()) })
        }
    }

    /// `monitored`: ujian yang boleh diawasi. `gate` menahan jawaban `monitor` sampai izinnya
    /// tersedia. `joined`: ujian yang sudah dimulai siswa saat menyambung.
    struct FakeExams {
        monitored: StdMutex<BTreeSet<ExamId>>,
        joined: StdMutex<Vec<ExamId>>,
        gate: tokio::sync::Semaphore,
    }

    impl ExamAccess for FakeExams {
        fn monitor<'a>(&'a self, _: &'a ConnCtx, exam: ExamId) -> Pending<'a, ()> {
            let allowed = self.monitored.lock().unwrap().contains(&exam);
            Box::pin(async move {
                self.gate.acquire().await.unwrap().forget();
                if allowed {
                    Ok(())
                } else {
                    Err(AppError::Forbidden {
                        reason: shared::error::DenyReason::Forbidden,
                        details: Value::Null,
                    })
                }
            })
        }

        fn joined<'a>(&'a self, _: &'a ConnCtx) -> Pending<'a, Vec<ExamId>> {
            let exams = self.joined.lock().unwrap().clone();
            Box::pin(async move { Ok(exams) })
        }
    }

    struct Rig {
        hub: Hub,
        bus: Arc<FakeBus>,
        access: Arc<FakeAccess>,
        exams: Arc<FakeExams>,
    }

    fn rig(permits: usize) -> Rig {
        let bus = Arc::new(FakeBus::default());
        let access = Arc::new(FakeAccess::default());
        let exams = Arc::new(FakeExams {
            monitored: StdMutex::default(),
            joined: StdMutex::default(),
            gate: tokio::sync::Semaphore::new(permits),
        });
        let hub = Hub::with(
            access.clone(),
            exams.clone(),
            bus.clone(),
            HubConfig::new(8),
        );
        Rig {
            hub,
            bus,
            access,
            exams,
        }
    }

    fn hub(queue: usize) -> (Hub, Arc<FakeBus>, Arc<FakeAccess>) {
        let Rig {
            bus, access, exams, ..
        } = rig(0);
        let hub = Hub::with(access.clone(), exams, bus.clone(), HubConfig::new(queue));
        (hub, bus, access)
    }

    fn ctx(tenant: TenantId, roles: &[&str]) -> ConnCtx {
        ConnCtx {
            tenant,
            user: UserId::from_uuid(Uuid::now_v7()),
            session: SessionId::from_uuid(Uuid::now_v7()),
            device: None,
            active_roles: roles.iter().map(|r| (*r).to_owned()).collect(),
            client_ip: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        }
    }

    fn tenant() -> TenantId {
        TenantId::from_uuid(Uuid::now_v7())
    }

    fn event(tenant: TenantId, kind: &str, topic: &str, data: Value) -> String {
        json!({"type": kind, "tenant_id": tenant.to_string(), "topic": topic, "seq": 1,
               "at": "2026-12-01T08:15:02.120Z", "data": data})
        .to_string()
    }

    fn message(channel: String, payload: String) -> BusMessage {
        BusMessage { channel, payload }
    }

    fn drained(reg: &mut Registration) -> Vec<Outbound> {
        let mut out = Vec::new();
        while let Ok(item) = reg.outbound.try_recv() {
            out.push(item);
        }
        out
    }

    fn subscribed(bus: &FakeBus) -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        for (sub, channel) in bus.calls.lock().unwrap().iter() {
            if *sub {
                assert!(set.insert(channel.clone()), "SUBSCRIBE ganda {channel}");
            } else {
                assert!(set.remove(channel), "UNSUBSCRIBE tanpa SUBSCRIBE {channel}");
            }
        }
        set
    }

    #[tokio::test]
    async fn kanal_otomatis_ber_refcount() {
        let (hub, bus, _) = hub(8);
        let t = tenant();
        let student = hub.register(ctx(t, &["siswa"])).await.unwrap();
        let staff_a = hub.register(ctx(t, &["pengawas"])).await.unwrap();
        let staff_b = hub.register(ctx(t, &["guru", "siswa"])).await.unwrap();
        let staff = tenant_channel(t, "staff");
        let internal = tenant_channel(t, "internal");
        let set = subscribed(&bus);
        assert!(
            set.contains(&staff) && set.contains(&internal) && set.contains(PLATFORM_BROADCAST)
        );
        assert_eq!(
            set.len(),
            3 + 3,
            "3 kanal user + staff + internal + platform"
        );

        hub.unregister(staff_a.id).await;
        assert!(subscribed(&bus).contains(&staff), "masih ada staf lain");
        hub.unregister(staff_b.id).await;
        let set = subscribed(&bus);
        assert!(!set.contains(&staff) && !set.contains(PLATFORM_BROADCAST));
        assert!(set.contains(&internal));
        hub.unregister(student.id).await;
        assert!(subscribed(&bus).is_empty());
        assert_eq!(hub.connections(), 0);
    }

    #[tokio::test]
    async fn event_diteruskan_hanya_ke_penerima_kanal_dan_internal_tidak() {
        let (hub, _, _) = hub(8);
        let t = tenant();
        let student_ctx = ctx(t, &["siswa"]);
        let mut student = hub.register(student_ctx.clone()).await.unwrap();
        let mut staff = hub.register(ctx(t, &["pengawas"])).await.unwrap();

        let payload = event(t, "device_event", "staff", json!({}));
        hub.dispatch(message(tenant_channel(t, "staff"), payload.clone()));
        let user_payload = event(t, "kick", "user", json!({}));
        hub.dispatch(message(
            tenant_channel(t, &format!("user:{}", student_ctx.user)),
            user_payload.clone(),
        ));
        hub.dispatch(message(
            tenant_channel(t, "internal"),
            event(t, "authz_changed", "internal", json!({})),
        ));

        assert_eq!(drained(&mut staff), [Outbound::Text(payload.into())]);
        assert_eq!(drained(&mut student), [Outbound::Text(user_payload.into())]);
    }

    #[tokio::test]
    async fn antrean_penuh_menutup_4008() {
        let (hub, _, _) = hub(2);
        let t = tenant();
        let mut staff = hub.register(ctx(t, &["pengawas"])).await.unwrap();
        for _ in 0..3 {
            hub.dispatch(message(
                tenant_channel(t, "staff"),
                event(t, "violation", "staff", json!({})),
            ));
        }
        assert_eq!(*staff.kill.borrow_and_update(), Some(close::QUEUE_FULL));
        assert_eq!(drained(&mut staff).len(), 2);
    }

    #[tokio::test]
    async fn force_logout_menutup_hanya_koneksi_sesi_itu() {
        let (hub, _, _) = hub(8);
        let t = tenant();
        let first = ctx(t, &["siswa"]);
        let second = ConnCtx {
            session: SessionId::from_uuid(Uuid::now_v7()),
            ..first.clone()
        };
        let mut a = hub.register(first.clone()).await.unwrap();
        let mut b = hub.register(second).await.unwrap();
        let payload = event(
            t,
            "force_logout",
            "user",
            json!({"session_id": first.session.to_string()}),
        );
        hub.dispatch(message(
            tenant_channel(t, &format!("user:{}", first.user)),
            payload.clone(),
        ));
        assert_eq!(
            drained(&mut a),
            [
                Outbound::Text(payload.clone().into()),
                Outbound::Close(close::NORMAL)
            ]
        );
        assert_eq!(drained(&mut b), [Outbound::Text(payload.into())]);
    }

    async fn settle() {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn authz_changed_melepas_kanal_staf_dan_sesi_dicabut_ditutup() {
        let (hub, bus, access) = hub(8);
        let t = tenant();
        let staff_ctx = ctx(t, &["pengawas"]);
        let mut staff = hub.register(staff_ctx.clone()).await.unwrap();
        let staff_channel = tenant_channel(t, "staff");
        assert!(subscribed(&bus).contains(&staff_channel));

        // Peran aktif diganti menjadi siswa saja (Q-086).
        *access.roles.lock().unwrap() = vec!["siswa".to_owned()];
        let changed = event(t, "authz_changed", "user", json!({}));
        hub.dispatch(message(
            tenant_channel(t, &format!("user:{}", staff_ctx.user)),
            changed.clone(),
        ));
        settle().await;
        assert!(!subscribed(&bus).contains(&staff_channel));
        hub.dispatch(message(
            staff_channel.clone(),
            event(t, "violation", "staff", json!({})),
        ));
        assert_eq!(drained(&mut staff), [Outbound::Text(changed.into())]);

        // Kembali staf lewat kanal internal tenant, lalu sesi dicabut.
        *access.roles.lock().unwrap() = vec!["proktor".to_owned()];
        hub.dispatch(message(
            tenant_channel(t, "internal"),
            event(t, "authz_changed", "internal", json!({})),
        ));
        settle().await;
        assert!(subscribed(&bus).contains(&staff_channel));

        *access.revoked.lock().unwrap() = true;
        hub.dispatch(message(
            tenant_channel(t, "internal"),
            event(t, "authz_changed", "internal", json!({})),
        ));
        settle().await;
        assert_eq!(drained(&mut staff), [Outbound::Close(close::NORMAL)]);
    }

    fn exam() -> ExamId {
        ExamId::from_uuid(Uuid::now_v7())
    }

    fn staff_topic(t: TenantId, exam: ExamId) -> String {
        tenant_channel(t, &format!("exam:{exam}:staff"))
    }

    fn students_topic(t: TenantId, exam: ExamId) -> String {
        tenant_channel(t, &format!("exam:{exam}:students"))
    }

    #[tokio::test]
    async fn langganan_ujian_hanya_bagi_yang_berhak_dan_dilepas_saat_unsubscribe() {
        let rig = rig(100);
        let (t, watched, other) = (tenant(), exam(), exam());
        rig.exams.monitored.lock().unwrap().insert(watched);
        let mut a = rig.hub.register(ctx(t, &["pengawas"])).await.unwrap();
        let b = rig.hub.register(ctx(t, &["pengawas"])).await.unwrap();
        assert_eq!(rig.hub.watch(a.id, watched).await, Watch::Active);
        assert_eq!(rig.hub.watch(b.id, watched).await, Watch::Active);
        assert_eq!(rig.hub.watch(a.id, watched).await, Watch::Active, "ulang");
        assert_eq!(rig.hub.watch(a.id, other).await, Watch::Denied);
        assert!(!subscribed(&rig.bus).contains(&staff_topic(t, other)));

        let payload = event(t, "violation", "exam", json!({}));
        rig.hub
            .dispatch(message(staff_topic(t, watched), payload.clone()));
        assert_eq!(drained(&mut a), [Outbound::Text(payload.clone().into())]);

        rig.hub.unwatch(a.id, watched).await;
        assert!(subscribed(&rig.bus).contains(&staff_topic(t, watched)));
        rig.hub.dispatch(message(staff_topic(t, watched), payload));
        assert!(drained(&mut a).is_empty());
        rig.hub.unregister(b.id).await;
        assert!(!subscribed(&rig.bus).contains(&staff_topic(t, watched)));
    }

    struct Messages(mpsc::UnboundedReceiver<BusEvent>);

    impl BusReceiver for Messages {
        async fn recv(&mut self) -> Option<BusEvent> {
            self.0.recv().await
        }
    }

    fn progress(t: TenantId, exam: ExamId, rows: &[(u128, u32)]) -> BusMessage {
        let rows: Vec<_> = rows
            .iter()
            .map(|(id, answered)| {
                let id = Uuid::from_u128(*id).to_string();
                json!({ "participant_id": id, "student_id": id, "answered": answered, "doubtful": 0 })
            })
            .collect();
        let data = json!({ "exam_id": exam.to_string(), "participants": rows });
        message(
            staff_topic(t, exam),
            event(t, "participant_progress", "exam", data),
        )
    }

    /// Isi `progress_batch`: ujian dan `(peserta, answered)`.
    fn batch(out: &Outbound) -> (String, Vec<(u128, u64)>) {
        let Outbound::Text(text) = out else {
            panic!("{out:?}");
        };
        let batch: Value = serde_json::from_str(text.as_str()).unwrap();
        assert_eq!(batch["type"], "progress_batch");
        assert_eq!(batch["seq"], Value::Null);
        let exam = batch["data"]["exam_id"].as_str().unwrap().to_owned();
        assert_eq!(batch["topic"], format!("exam:{exam}:staff"));
        let rows = batch["data"]["participants"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let id = Uuid::parse_str(row["participant_id"].as_str().unwrap()).unwrap();
                (id.as_u128(), row["answered"].as_u64().unwrap())
            })
            .collect();
        (exam, rows)
    }

    #[tokio::test(start_paused = true)]
    async fn progres_digabung_satu_batch_per_detik_dan_event_lain_tidak_ditahan() {
        let rig = rig(100);
        let (t, watched, other) = (tenant(), exam(), exam());
        rig.exams.monitored.lock().unwrap().extend([watched, other]);
        let mut a = rig.hub.register(ctx(t, &["pengawas"])).await.unwrap();
        let mut b = rig.hub.register(ctx(t, &["pengawas"])).await.unwrap();
        assert_eq!(rig.hub.watch(a.id, watched).await, Watch::Active);
        assert_eq!(rig.hub.watch(b.id, other).await, Watch::Active);
        let (tx, rx) = mpsc::unbounded_channel();
        let running = tokio::spawn(rig.hub.clone().run(Messages(rx)));

        // 100 event selama 5 detik dari beberapa node, dua peserta bergantian.
        let mut batches = Vec::new();
        for n in 0..100_u32 {
            let who = u128::from(n % 2) + 1;
            tx.send(BusEvent::Message(progress(t, watched, &[(who, n)])))
                .unwrap();
            tokio::time::sleep(Duration::from_millis(50)).await;
            let now = tokio::time::Instant::now();
            batches.extend(drained(&mut a).iter().map(|out| (now, batch(out))));
        }
        // Berhenti di antara dua batch, agar bagian berikutnya tidak bertepatan dengan pengiriman.
        tokio::time::sleep(PROGRESS_BATCH_INTERVAL + Duration::from_millis(300)).await;
        let now = tokio::time::Instant::now();
        batches.extend(drained(&mut a).iter().map(|out| (now, batch(out))));
        assert!((5..=6).contains(&batches.len()), "{}", batches.len());
        for pair in batches.windows(2) {
            assert!(pair[1].0 - pair[0].0 >= PROGRESS_BATCH_INTERVAL);
        }
        // Tiap peserta sekali per batch, dengan angka terbarunya.
        assert!(batches.iter().all(|(_, (_, rows))| rows.len() == 2));
        assert_eq!(
            batches.last().unwrap().1,
            (watched.to_string(), vec![(1, 98), (2, 99)])
        );
        assert!(drained(&mut b).is_empty(), "pengawas ujian lain");

        // Pelanggaran diteruskan seketika, mendahului progres yang masih tertahan.
        tx.send(BusEvent::Message(progress(t, watched, &[(1, 100)])))
            .unwrap();
        let violation = event(t, "violation", "exam", json!({}));
        let sent = message(staff_topic(t, watched), violation.clone());
        tx.send(BusEvent::Message(sent)).unwrap();
        settle().await;
        assert_eq!(drained(&mut a), [Outbound::Text(violation.into())]);

        // Berhenti berlangganan sebelum batch berikutnya: tidak ada yang terkirim.
        rig.hub.unwatch(a.id, watched).await;
        tokio::time::sleep(PROGRESS_BATCH_INTERVAL * 2).await;
        assert!(drained(&mut a).is_empty());
        running.abort();
    }

    #[tokio::test]
    async fn izin_dicabut_melepas_hanya_ujian_itu_dan_memberi_tahu() {
        let rig = rig(100);
        let (t, lost, kept) = (tenant(), exam(), exam());
        rig.exams.monitored.lock().unwrap().extend([lost, kept]);
        *rig.access.roles.lock().unwrap() = vec!["pengawas".to_owned()];
        let mut staff = rig.hub.register(ctx(t, &["pengawas"])).await.unwrap();
        for id in [lost, kept] {
            assert_eq!(rig.hub.watch(staff.id, id).await, Watch::Active);
        }
        rig.exams.monitored.lock().unwrap().remove(&lost);
        rig.hub.dispatch(message(
            tenant_channel(t, "internal"),
            event(t, "authz_changed", "internal", json!({})),
        ));
        settle().await;
        let set = subscribed(&rig.bus);
        assert!(!set.contains(&staff_topic(t, lost)) && set.contains(&staff_topic(t, kept)));
        let out = drained(&mut staff);
        let [Outbound::Text(text)] = out.as_slice() else {
            panic!("{out:?}");
        };
        let error: Value = serde_json::from_str(text.as_str()).unwrap();
        assert_eq!(error["type"], "error");
        assert_eq!(error["topic"], format!("exam:{lost}:staff"));
        assert_eq!(error["data"], json!({ "code": "forbidden" }));
    }

    #[tokio::test]
    async fn izin_berubah_saat_berlangganan_diperiksa_ulang() {
        let rig = rig(0);
        let (t, id) = (tenant(), exam());
        rig.exams.monitored.lock().unwrap().insert(id);
        let staff = rig.hub.register(ctx(t, &["pengawas"])).await.unwrap();
        let watching = tokio::spawn({
            let hub = rig.hub.clone();
            let conn = staff.id;
            async move { hub.watch(conn, id).await }
        });
        settle().await;
        // Pemeriksaan pertama sudah membaca "boleh", tetapi belum selesai saat izinnya dicabut.
        rig.exams.monitored.lock().unwrap().clear();
        rig.hub.dispatch(message(
            tenant_channel(t, "internal"),
            event(t, "authz_changed", "internal", json!({})),
        ));
        rig.exams.gate.add_permits(10);
        assert_eq!(watching.await.unwrap(), Watch::Denied);
        assert!(!subscribed(&rig.bus).contains(&staff_topic(t, id)));
    }

    #[tokio::test]
    async fn langganan_yang_gagal_menutup_koneksi() {
        let rig = rig(100);
        let (t, id) = (tenant(), exam());
        rig.exams.monitored.lock().unwrap().insert(id);
        let mut staff = rig.hub.register(ctx(t, &["pengawas"])).await.unwrap();
        *rig.bus.down.lock().unwrap() = true;
        assert_eq!(rig.hub.watch(staff.id, id).await, Watch::Closing);
        assert_eq!(drained(&mut staff), [Outbound::Close(close::NORMAL)]);
    }

    #[tokio::test]
    async fn dragonfly_putus_menutup_hanya_koneksi_pengawas_ujian() {
        let rig = rig(100);
        let (t, watched) = (tenant(), exam());
        rig.exams.monitored.lock().unwrap().insert(watched);
        rig.exams.joined.lock().unwrap().push(watched);
        let watching = rig.hub.register(ctx(t, &["pengawas"])).await.unwrap();
        let stopped = rig.hub.register(ctx(t, &["pengawas"])).await.unwrap();
        let student = rig.hub.register(ctx(t, &["siswa"])).await.unwrap();
        for id in [watching.id, stopped.id] {
            assert_eq!(rig.hub.watch(id, watched).await, Watch::Active);
        }
        rig.hub.unwatch(stopped.id, watched).await;
        let (tx, rx) = mpsc::unbounded_channel();
        let running = tokio::spawn(rig.hub.clone().run(Messages(rx)));

        tx.send(BusEvent::Disconnected).unwrap();
        settle().await;
        assert_eq!(*watching.kill.borrow(), Some(close::NORMAL));
        assert_eq!(*stopped.kill.borrow(), None, "tidak lagi mengawasi");
        assert_eq!(*student.kill.borrow(), None, "siswa");
        assert!(!running.is_finished(), "node tetap melayani");
        running.abort();
    }

    #[tokio::test]
    async fn siswa_mengikuti_ujian_yang_dimulai_di_node_lain_dan_saat_menyambung() {
        let rig = rig(0);
        let (t, before, now) = (tenant(), exam(), exam());
        let student = ctx(t, &["siswa"]);
        let mut other = rig.hub.register(ctx(t, &["siswa"])).await.unwrap();
        rig.exams.joined.lock().unwrap().push(before);
        let mut mine = rig.hub.register(student.clone()).await.unwrap();
        assert!(subscribed(&rig.bus).contains(&students_topic(t, before)));

        let joined = json!({ "user_id": student.user.to_string(), "exam_id": now.to_string() });
        rig.hub.dispatch(message(
            tenant_channel(t, "internal"),
            event(t, "exam_joined", "internal", joined),
        ));
        settle().await;
        let payload = event(t, "time_extension", "exam", json!({}));
        rig.hub
            .dispatch(message(students_topic(t, now), payload.clone()));
        assert_eq!(
            drained(&mut mine),
            [Outbound::Text(payload.into())],
            "exam_joined sendiri tidak diteruskan"
        );
        assert!(drained(&mut other).is_empty());
        rig.hub.unregister(mine.id).await;
        let set = subscribed(&rig.bus);
        assert!(
            !set.contains(&students_topic(t, before)) && !set.contains(&students_topic(t, now))
        );
    }

    #[tokio::test]
    async fn drain_mengirim_reconnect_hint_lalu_menutup_1001() {
        let (hub, _, _) = hub(8);
        let t = tenant();
        let mut conn = hub.register(ctx(t, &["siswa"])).await.unwrap();
        hub.drain(Duration::from_millis(50)).await;
        let out = drained(&mut conn);
        let [Outbound::Text(text)] = out.as_slice() else {
            panic!("{out:?}");
        };
        let hint: Value = serde_json::from_str(text.as_str()).unwrap();
        assert_eq!(hint["type"], "reconnect_hint");
        assert_eq!(hint["tenant_id"], t.to_string());
        assert_eq!(*conn.kill.borrow_and_update(), Some(close::GOING_AWAY));
        assert!(hub.register(ctx(t, &["siswa"])).await.is_none());
    }

    #[tokio::test]
    async fn drain_selesai_saat_koneksi_terakhir_keluar() {
        let (hub, _, _) = hub(8);
        let conn = hub.register(ctx(tenant(), &["siswa"])).await.unwrap();
        let waiting = tokio::spawn({
            let hub = hub.clone();
            async move { hub.drain(Duration::from_secs(60)).await }
        });
        settle().await;
        hub.unregister(conn.id).await;
        tokio::time::timeout(Duration::from_secs(5), waiting)
            .await
            .expect("drain berhenti")
            .expect("task");
    }
}
