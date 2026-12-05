//! F0-11: `DragonflySessionRegistry` dan `DragonflyPublisher` dengan Dragonfly asli lewat
//! testcontainers (BE §8.4, §11.4; ADR-0007). Tenant, pengguna, dan sesi sintetis.

use std::time::Duration;

use application::ports::identity::{ClaimMode, Claimed, SessionRegistry};
use application::ports::realtime::{Event, EventPublisher};
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use fred::clients::Client;
use fred::interfaces::{
    EventInterface as _, HashesInterface as _, KeysInterface as _, LuaInterface as _,
    PubsubInterface as _,
};
use infrastructure::dragonfly::{self, DragonflyPublisher, DragonflySessionRegistry};
use serde_json::Value;
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use uuid::Uuid;

const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0xa));
const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0xb));
const USER: UserId = UserId::from_uuid(Uuid::from_u128(0x11));
const SESSION_TTL: Duration = Duration::from_secs(604_800);

fn sid(n: u128) -> SessionId {
    SessionId::from_uuid(Uuid::from_u128(0x5100 + n))
}

async fn dragonfly() -> (ContainerAsync<GenericImage>, String, Client) {
    let container = GenericImage::new("docker.dragonflydb.io/dragonflydb/dragonfly", "v2.1.0")
        .with_exposed_port(6379.tcp())
        .with_wait_for(WaitFor::message_on_stderr("AcceptServer - listening on"))
        // Sama dengan dev/compose.yaml (ADR-0007).
        .with_cmd(["--proactor_threads=4", "--maxmemory=2gb"])
        .start()
        .await
        .expect("kontainer dragonfly");
    let host = container.get_host().await.expect("host");
    let port = container.get_host_port_ipv4(6379).await.expect("port");
    let url = format!("redis://{host}:{port}");
    let client = dragonfly::connect(&url, Duration::from_millis(500))
        .await
        .expect("klien dragonfly");
    (container, url, client)
}

async fn session_key(client: &Client, tenant: TenantId) -> (Option<String>, Option<String>) {
    let fields: Vec<Option<String>> = client
        .hmget(
            format!("t:{tenant}:session:{USER}"),
            vec!["sid", "device_id"],
        )
        .await
        .expect("hmget");
    (fields[0].clone(), fields[1].clone())
}

async fn ttl(client: &Client, key: String) -> i64 {
    client.ttl(key).await.expect("ttl")
}

#[tokio::test]
async fn claim_tiga_mode_presence_dan_isolasi_tenant() {
    let (_container, _, client) = dragonfly().await;
    let registry = DragonflySessionRegistry::new(client.clone(), SESSION_TTL);
    let claim = |session, device, mode, in_exam| {
        let registry = registry.clone();
        async move {
            registry
                .claim(A, USER, session, device, mode, in_exam)
                .await
                .expect("claim")
        }
    };

    // Belum ada sesi.
    assert_eq!(
        claim(sid(1), "perangkat-a", ClaimMode::Login, false).await,
        Claimed::Ok
    );
    assert_eq!(
        session_key(&client, A).await,
        (Some(sid(1).to_string()), Some("perangkat-a".to_owned()))
    );
    let session_ttl = ttl(&client, format!("t:{A}:session:{USER}")).await;
    assert!((604_790..=604_800).contains(&session_ttl), "{session_ttl}");

    // Tanpa presence: perangkat lain mengambil alih.
    assert_eq!(
        claim(sid(2), "perangkat-b", ClaimMode::Login, false).await,
        Claimed::Ok
    );
    registry
        .touch_presence(A, USER, "perangkat-b")
        .await
        .expect("presence");
    let presence_ttl = ttl(&client, format!("t:{A}:presence:{USER}")).await;
    assert!((40..=45).contains(&presence_ttl), "{presence_ttl}");

    // Perangkat b terhubung: perangkat lain ditolak, kunci tidak berubah.
    assert_eq!(
        claim(sid(3), "perangkat-c", ClaimMode::Login, false).await,
        Claimed::AccountInUse
    );
    assert_eq!(
        claim(sid(3), "perangkat-c", ClaimMode::Login, true).await,
        Claimed::DeviceApprovalPending
    );
    assert_eq!(session_key(&client, A).await.0, Some(sid(2).to_string()));
    // Perangkat yang sama boleh login lagi.
    assert_eq!(
        claim(sid(4), "perangkat-b", ClaimMode::Login, false).await,
        Claimed::Ok
    );
    // Izin pengawas dan Reset Login melewati pemeriksaan presence.
    for (n, mode) in [
        (5, ClaimMode::ApprovedChange),
        (6, ClaimMode::ApprovedReset),
    ] {
        assert_eq!(claim(sid(n), "perangkat-c", mode, true).await, Claimed::Ok);
        assert_eq!(session_key(&client, A).await.0, Some(sid(n).to_string()));
    }

    // Tenant lain: kunci terpisah.
    assert_eq!(session_key(&client, B).await, (None, None));
    assert_eq!(
        registry
            .claim(B, USER, sid(9), "perangkat-z", ClaimMode::Login, false)
            .await
            .expect("claim"),
        Claimed::Ok
    );
    assert_eq!(session_key(&client, A).await.0, Some(sid(6).to_string()));
}

#[tokio::test]
async fn release_if_hanya_untuk_sesi_pemilik_kunci() {
    let (_container, _, client) = dragonfly().await;
    let registry = DragonflySessionRegistry::new(client.clone(), SESSION_TTL);
    let presence = format!("t:{A}:presence:{USER}");
    let exists = |key: String| {
        let client = client.clone();
        async move { client.exists::<i64, _>(key).await.expect("exists") }
    };

    registry
        .claim(A, USER, sid(1), "perangkat-a", ClaimMode::Login, false)
        .await
        .expect("claim");
    registry
        .touch_presence(A, USER, "perangkat-a")
        .await
        .expect("presence");

    // Logout sesi lama yang sudah diganti: kunci tidak disentuh.
    registry.release_if(A, USER, sid(0)).await;
    assert_eq!(session_key(&client, A).await.0, Some(sid(1).to_string()));
    assert_eq!(exists(presence.clone()).await, 1);

    registry.release_if(A, USER, sid(1)).await;
    assert_eq!(session_key(&client, A).await, (None, None));
    assert_eq!(exists(presence.clone()).await, 0);

    // Presence perangkat lain tidak ikut dihapus.
    registry
        .claim(A, USER, sid(2), "perangkat-a", ClaimMode::Login, false)
        .await
        .expect("claim");
    registry
        .touch_presence(A, USER, "perangkat-b")
        .await
        .expect("presence");
    registry.release_if(A, USER, sid(2)).await;
    assert_eq!(exists(presence.clone()).await, 1);

    // `release` menghapus keduanya.
    registry
        .claim(A, USER, sid(3), "perangkat-a", ClaimMode::Login, false)
        .await
        .expect("claim");
    registry.release(A, USER).await.expect("release");
    assert_eq!(session_key(&client, A).await, (None, None));
    assert_eq!(exists(presence).await, 0);
}

/// ADR-0008: kunci `session` yang hilang (kedaluwarsa atau data Dragonfly hilang) tidak membuka
/// jalan bagi perangkat lain selama `presence` perangkat aktif masih ada.
#[tokio::test]
async fn claim_memakai_presence_bila_kunci_session_hilang() {
    let (_container, _, client) = dragonfly().await;
    let registry = DragonflySessionRegistry::new(client.clone(), SESSION_TTL);
    let claim = |session, device, in_exam| {
        let registry = registry.clone();
        async move {
            registry
                .claim(A, USER, session, device, ClaimMode::Login, in_exam)
                .await
                .expect("claim")
        }
    };

    registry
        .touch_presence(A, USER, "perangkat-a")
        .await
        .expect("presence");
    assert_eq!(session_key(&client, A).await, (None, None));
    assert_eq!(
        claim(sid(1), "perangkat-b", false).await,
        Claimed::AccountInUse
    );
    assert_eq!(
        claim(sid(1), "perangkat-b", true).await,
        Claimed::DeviceApprovalPending
    );
    assert_eq!(
        session_key(&client, A).await,
        (None, None),
        "kunci tidak dibuat"
    );

    // Perangkat yang masih terhubung boleh login lagi.
    assert_eq!(claim(sid(2), "perangkat-a", false).await, Claimed::Ok);
    assert_eq!(
        session_key(&client, A).await,
        (Some(sid(2).to_string()), Some("perangkat-a".to_owned()))
    );

    // Tanpa presence: perangkat lain boleh login.
    registry.release(A, USER).await.expect("release");
    assert_eq!(claim(sid(3), "perangkat-b", false).await, Claimed::Ok);
}

#[tokio::test]
async fn extend_menghitung_ulang_ttl_hanya_untuk_sesi_pemilik_kunci() {
    let (_container, _, client) = dragonfly().await;
    let registry = DragonflySessionRegistry::new(client.clone(), SESSION_TTL);
    let key = format!("t:{A}:session:{USER}");
    let expire = |seconds: i64| {
        let client = client.clone();
        let key = key.clone();
        async move {
            client
                .expire::<i64, _>(key, seconds, None)
                .await
                .expect("expire")
        }
    };

    registry
        .claim(A, USER, sid(1), "perangkat-a", ClaimMode::Login, false)
        .await
        .expect("claim");
    expire(100).await;

    // Refresh sesi lama yang sudah diganti: TTL tidak berubah.
    registry.extend(A, USER, sid(0)).await;
    assert!(ttl(&client, key.clone()).await <= 100);

    registry.extend(A, USER, sid(1)).await;
    let renewed = ttl(&client, key.clone()).await;
    assert!((604_790..=604_800).contains(&renewed), "{renewed}");

    // Kunci yang tidak ada tidak dibuat.
    registry.release(A, USER).await.expect("release");
    registry.extend(A, USER, sid(1)).await;
    assert_eq!(session_key(&client, A).await, (None, None));
    assert_eq!(ttl(&client, key).await, -2);
}

#[tokio::test]
async fn skrip_dimuat_ulang_setelah_cache_skrip_kosong() {
    let (_container, _, client) = dragonfly().await;
    let registry = DragonflySessionRegistry::new(client.clone(), SESSION_TTL);
    for n in 1..=2 {
        assert_eq!(
            registry
                .claim(A, USER, sid(n), "perangkat-a", ClaimMode::Login, false)
                .await
                .expect("claim"),
            Claimed::Ok
        );
        // Seperti Dragonfly restart: EVALSHA berikutnya dijawab NOSCRIPT.
        client.script_flush(false).await.expect("script flush");
    }
    assert_eq!(session_key(&client, A).await.0, Some(sid(2).to_string()));
}

#[tokio::test]
async fn dragonfly_mati_claim_gagal() {
    let (container, _, client) = dragonfly().await;
    let registry = DragonflySessionRegistry::new(client, SESSION_TTL);
    container.stop().await.expect("hentikan dragonfly");
    let result = tokio::time::timeout(
        Duration::from_secs(30),
        registry.claim(A, USER, sid(1), "perangkat-a", ClaimMode::Login, false),
    )
    .await
    .expect("tidak menggantung");
    assert!(result.is_err());
    // Perpanjangan saat refresh hanya dicatat; refresh tidak ikut gagal.
    tokio::time::timeout(Duration::from_secs(30), registry.extend(A, USER, sid(1)))
        .await
        .expect("tidak menggantung");
}

#[tokio::test]
async fn publish_berurutan_dengan_seq_per_topik() {
    let (_container, url, client) = dragonfly().await;
    let publisher = DragonflyPublisher::new(client.clone());
    let listener = dragonfly::connect(&url, Duration::from_millis(500))
        .await
        .expect("klien pendengar");
    let mut messages = listener.message_rx();
    listener
        .subscribe(format!("t:{A}:user:{USER}"))
        .await
        .expect("subscribe");

    for n in 1..=3 {
        publisher
            .publish(
                A,
                &Event::ForceLogout {
                    user: USER,
                    session: sid(n),
                },
            )
            .await;
    }
    for n in 1..=3u64 {
        let message = tokio::time::timeout(Duration::from_secs(5), messages.recv())
            .await
            .expect("pesan tiba")
            .expect("pesan");
        assert_eq!(&*message.channel, format!("t:{A}:user:{USER}"));
        let envelope: Value =
            serde_json::from_str(&message.value.convert::<String>().expect("teks")).expect("json");
        assert_eq!(envelope["type"], "force_logout");
        assert_eq!(envelope["tenant_id"], A.to_string());
        assert_eq!(envelope["topic"], format!("user:{USER}"));
        assert_eq!(envelope["seq"], n);
        assert_eq!(
            envelope["data"]["session_id"],
            sid(u128::from(n)).to_string()
        );
    }
    let seq: Option<i64> = client
        .get(format!("t:{A}:seq:user:{USER}"))
        .await
        .expect("seq");
    assert_eq!(seq, Some(3));
}
