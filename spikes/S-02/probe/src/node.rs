//! Satu node API tiruan (BE §11.2): satu klien subscriber per node, `TopicRouter` ber-refcount,
//! antrean keluar per koneksi terbatas (kode 4008 bila penuh), dan publisher event yang menulis
//! `seq` dengan `INCR` lalu `PUBLISH`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use axum::Router;
use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::Response;
use axum::routing::get;
use fred::clients::{Client, SubscriberClient};
use fred::interfaces::{EventInterface, KeysInterface, PubsubInterface};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{Mutex, Notify, mpsc};
use tokio::time::MissedTickBehavior;

use crate::claim;
use crate::common::{
    EXAMS, Envelope, RUN_KEY, Res, RunWindow, STUDENTS, Script, client, env, env_num,
    exam_staff, exam_students, now_us, sleep_until_us, subscriber, user,
};

const CLOSE_OVERFLOW: u16 = 4008;

#[derive(Default)]
struct Stats {
    connections: AtomicU64,
    peak_connections: AtomicU64,
    closed_4008: AtomicU64,
    lagged: AtomicU64,
    messages_in: AtomicU64,
    deliveries: AtomicU64,
    reconnects: AtomicU64,
    resubscribe_us_max: AtomicU64,
    published: AtomicU64,
    publish_errors: AtomicU64,
    claim_errors: AtomicU64,
}

struct ConnHandle {
    id: u64,
    tx: mpsc::Sender<Utf8Bytes>,
    overflow: Arc<Notify>,
}

struct Node {
    subscriber: SubscriberClient,
    /// Jalur baca saat dispatch.
    topics: RwLock<HashMap<String, Vec<ConnHandle>>>,
    /// Mengurutkan SUBSCRIBE/UNSUBSCRIBE dengan perubahan peta.
    membership: Mutex<()>,
    next_id: AtomicU64,
    queue: usize,
    /// `Some` bila `PROBE_PUBLISH=lua`.
    publish_script: Option<Script>,
    stats: Stats,
}

impl Node {
    async fn join(&self, topics: &[String], handle: impl Fn() -> ConnHandle) -> Res<()> {
        let _guard = self.membership.lock().await;
        for topic in topics {
            let fresh = !self
                .topics
                .read()
                .map_err(|_| "poison")?
                .contains_key(topic);
            if fresh {
                self.subscriber.subscribe(topic.as_str()).await?;
            }
            self.topics
                .write()
                .map_err(|_| "poison")?
                .entry(topic.clone())
                .or_default()
                .push(handle());
        }
        Ok(())
    }

    async fn leave(&self, topics: &[String], id: u64) {
        let _guard = self.membership.lock().await;
        for topic in topics {
            let empty = match self.topics.write() {
                Ok(mut map) => {
                    let empty = map.get_mut(topic).is_some_and(|conns| {
                        conns.retain(|c| c.id != id);
                        conns.is_empty()
                    });
                    if empty {
                        map.remove(topic);
                    }
                    empty
                }
                Err(_) => false,
            };
            if empty {
                let _ = self.subscriber.unsubscribe(topic.as_str()).await;
            }
        }
    }

    fn dispatch(&self, topic: &str, payload: Utf8Bytes) {
        let Ok(map) = self.topics.read() else { return };
        let Some(conns) = map.get(topic) else { return };
        for conn in conns {
            match conn.tx.try_send(payload.clone()) {
                Ok(()) => {
                    self.stats.deliveries.fetch_add(1, Ordering::Relaxed);
                }
                Err(mpsc::error::TrySendError::Full(_)) => conn.overflow.notify_one(),
                Err(mpsc::error::TrySendError::Closed(_)) => {}
            }
        }
    }
}

#[derive(Deserialize)]
struct WsQuery {
    topics: String,
}

async fn ws(
    State(node): State<Arc<Node>>,
    Query(query): Query<WsQuery>,
    upgrade: WebSocketUpgrade,
) -> Response {
    let topics: Vec<String> = query.topics.split(',').map(str::to_owned).collect();
    upgrade.on_upgrade(move |socket| serve(node, topics, socket))
}

async fn serve(node: Arc<Node>, topics: Vec<String>, socket: WebSocket) {
    let id = node.next_id.fetch_add(1, Ordering::Relaxed);
    let (tx, mut rx) = mpsc::channel::<Utf8Bytes>(node.queue);
    let overflow = Arc::new(Notify::new());
    let handle = || ConnHandle {
        id,
        tx: tx.clone(),
        overflow: Arc::clone(&overflow),
    };
    if let Err(e) = node.join(&topics, handle).await {
        eprintln!("subscribe gagal: {e}");
        return;
    }
    drop(tx);
    let now = node.stats.connections.fetch_add(1, Ordering::Relaxed) + 1;
    node.stats.peak_connections.fetch_max(now, Ordering::Relaxed);

    let (mut sink, mut stream) = socket.split();
    let writer = async {
        loop {
            tokio::select! {
                msg = rx.recv() => match msg {
                    Some(text) => if sink.send(Message::Text(text)).await.is_err() { break },
                    None => break,
                },
                () = overflow.notified() => {
                    node.stats.closed_4008.fetch_add(1, Ordering::Relaxed);
                    let frame = CloseFrame { code: CLOSE_OVERFLOW, reason: "antrean penuh".into() };
                    // Penulisan close bisa ikut tertahan bila klien tidak membaca: dibatasi waktu.
                    let _ = tokio::time::timeout(
                        Duration::from_secs(2),
                        sink.send(Message::Close(Some(frame))),
                    ).await;
                    break;
                }
            }
        }
    };
    let reader = async { while let Some(Ok(_)) = stream.next().await {} };
    tokio::select! {
        () = writer => {},
        () = reader => {},
    }
    node.leave(&topics, id).await;
    node.stats.connections.fetch_sub(1, Ordering::Relaxed);
}

/// Pesan dari subscriber diteruskan ke koneksi lokal. `Lagged` = pesan dibuang oleh kanal
/// broadcast `fred` karena loop ini tertinggal (`broadcast_channel_capacity`).
async fn pump(node: Arc<Node>) {
    let mut rx = node.subscriber.message_rx();
    loop {
        match rx.recv().await {
            Ok(message) => {
                node.stats.messages_in.fetch_add(1, Ordering::Relaxed);
                if let Some(text) = message.value.as_str() {
                    node.dispatch(&message.channel, Utf8Bytes::from(text.into_owned()));
                }
            }
            Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                node.stats.lagged.fetch_add(n, Ordering::Relaxed);
            }
            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
        }
    }
}

/// Pengganti `manage_subscriptions` yang juga mengukur lama berlangganan ulang.
async fn resubscribe(node: Arc<Node>) {
    let mut reconnects = node.subscriber.reconnect_rx();
    while reconnects.recv().await.is_ok() {
        node.stats.reconnects.fetch_add(1, Ordering::Relaxed);
        let begun = now_us();
        let _guard = node.membership.lock().await;
        match node.subscriber.resubscribe_all().await {
            Ok(()) => {
                node.stats
                    .resubscribe_us_max
                    .fetch_max(now_us() - begun, Ordering::Relaxed);
                eprintln!(
                    "berlangganan ulang {} kanal dalam {} µs",
                    node.subscriber.tracked_channels().len(),
                    now_us() - begun
                );
            }
            Err(e) => eprintln!("berlangganan ulang gagal: {e}"),
        }
    }
}

/// Alternatif `PROBE_PUBLISH=lua`: `INCR` dan `PUBLISH` dalam satu skrip, agar urutan `seq` sama
/// dengan urutan `PUBLISH` di Dragonfly. ARGV = kanal, amplop sebelum nilai `seq`, sesudahnya.
pub const PUBLISH_SCRIPT: &str = r#"
local seq = redis.call('INCR', KEYS[1])
redis.call('PUBLISH', ARGV[1], ARGV[2] .. seq .. ARGV[3])
return seq
"#;

async fn publish(client: &Client, node: &Node, tid: &str, topic: &str, kind: &str) {
    let at = now_us();
    let result: Res<()> = async {
        let mut envelope = Envelope {
            kind: kind.to_owned(),
            tenant_id: tid.to_owned(),
            topic: topic.to_owned(),
            seq: 0,
            at,
            data: json!({ "pad": "x".repeat(120) }),
        };
        let seq_key = format!("t:{tid}:seq:{topic}");
        let channel = format!("t:{tid}:{topic}");
        match &node.publish_script {
            Some(script) => {
                let json = serde_json::to_string(&envelope)?;
                let (head, tail) = json.split_once("\"seq\":0").ok_or("amplop tanpa seq")?;
                let args = vec![channel, format!("{head}\"seq\":"), tail.to_owned()];
                let _: i64 = script.call(client, vec![seq_key], args).await?;
            }
            None => {
                envelope.seq = client.incr(seq_key).await?;
                let _: i64 = client
                    .publish(channel, serde_json::to_string(&envelope)?)
                    .await?;
            }
        }
        Ok(())
    }
    .await;
    match result {
        Ok(()) => node.stats.published.fetch_add(1, Ordering::Relaxed),
        Err(_) => node.stats.publish_errors.fetch_add(1, Ordering::Relaxed),
    };
}

/// Menerbitkan bagian node ini dari profil beban selama jendela run.
async fn publisher(node: Arc<Node>, client: Client, index: usize, nodes: usize, window: RunWindow) {
    let staff_rate: f64 = env_num("PROBE_STAFF_RATE", 245.0) / nodes as f64;
    let user_rate: f64 = env_num("PROBE_USER_RATE", 20.0) / nodes as f64;
    let broadcast_every = Duration::from_secs(env_num("PROBE_BROADCAST_SECS", 30));
    sleep_until_us(window.start_us).await;
    let mut tasks = Vec::new();
    // Kanal staf per ujian: semua node menerbitkan ke semua ujian (peserta satu ujian tersebar).
    for exam in 0..EXAMS {
        let (node, client) = (Arc::clone(&node), client.clone());
        tasks.push(tokio::spawn(async move {
            let (tid, topic) = exam_staff(exam);
            let mut tick = tokio::time::interval(Duration::from_secs_f64(1.0 / staff_rate));
            tick.set_missed_tick_behavior(MissedTickBehavior::Burst);
            while now_us() < window.until_us {
                tick.tick().await;
                publish(&client, &node, &tid, &topic, "participant_progress").await;
            }
        }));
    }
    // Siaran ke semua peserta ujian: ujian dibagi antar-node.
    {
        let (node, client) = (Arc::clone(&node), client.clone());
        tasks.push(tokio::spawn(async move {
            let mine: Vec<usize> = (0..EXAMS).filter(|e| e % nodes == index).collect();
            let mut tick = tokio::time::interval(broadcast_every);
            while now_us() < window.until_us {
                tick.tick().await;
                for &exam in &mine {
                    let (tid, topic) = exam_students(exam);
                    publish(&client, &node, &tid, &topic, "time_extension").await;
                }
            }
        }));
    }
    // Kanal user: siswa acak.
    {
        let (node, client) = (Arc::clone(&node), client.clone());
        tasks.push(tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs_f64(1.0 / user_rate));
            let mut student = index * 997;
            while now_us() < window.until_us {
                tick.tick().await;
                student = (student + 1_621) % STUDENTS;
                let (tid, topic) = user(student);
                publish(&client, &node, &tid, &topic, "proctor_warning").await;
            }
        }));
    }
    for task in tasks {
        let _ = task.await;
    }
}

/// Satu `claim` per detik lewat `EVALSHA`: membuktikan skrip dimuat ulang setelah Dragonfly
/// restart (`NOSCRIPT`).
async fn claim_heartbeat(node: Arc<Node>, client: Client, index: usize, script: Arc<Script>) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tick.tick().await;
        let sid = uuid::Uuid::new_v4().to_string();
        let uid = format!("heartbeat-{index}");
        if claim::claim(&script, &client, "t0", &uid, &sid, "dh").await.is_err() {
            node.stats.claim_errors.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn summary(node: &Node, index: usize, script: &Script) -> serde_json::Value {
    let s = &node.stats;
    let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
    json!({
        "mode": "node", "node": index,
        "broadcast_capacity": env_num("PROBE_BROADCAST_CAPACITY", 32usize),
        "queue": node.queue,
        "connections": get(&s.connections), "peak_connections": get(&s.peak_connections),
        "subscribed_channels": node.subscriber.tracked_channels().len(),
        "closed_4008": get(&s.closed_4008), "lagged": get(&s.lagged),
        "messages_in": get(&s.messages_in), "deliveries": get(&s.deliveries),
        "published": get(&s.published), "publish_errors": get(&s.publish_errors),
        "reconnects": get(&s.reconnects), "resubscribe_us_max": get(&s.resubscribe_us_max),
        "publish_mode": if node.publish_script.is_some() { "lua" } else { "incr+publish" },
        "noscript_reloads": script.reloads.load(Ordering::Relaxed),
        "publish_noscript_reloads": node.publish_script.as_ref()
            .map_or(0, |s| s.reloads.load(Ordering::Relaxed)),
        "claim_errors": get(&s.claim_errors),
    })
}

/// `PROBE_MODE=node`.
pub async fn run() -> Res<()> {
    let url = env("PROBE_DRAGONFLY_URL", "redis://dragonfly:6379");
    let index: usize = env_num("PROBE_NODE", 0);
    let nodes: usize = env_num("PROBE_NODES", 3);
    let client = client(&url).await?;
    let publish_script = match env("PROBE_PUBLISH", "incr").as_str() {
        "lua" => Some(Script::load(&client, PUBLISH_SCRIPT).await?),
        _ => None,
    };
    let node = Arc::new(Node {
        subscriber: subscriber(&url).await?,
        topics: RwLock::new(HashMap::new()),
        membership: Mutex::new(()),
        next_id: AtomicU64::new(0),
        queue: env_num("PROBE_QUEUE", 256),
        publish_script,
        stats: Stats::default(),
    });
    let script = Arc::new(Script::load(&client, claim::SCRIPT).await?);
    tokio::spawn(pump(Arc::clone(&node)));
    tokio::spawn(resubscribe(Arc::clone(&node)));
    tokio::spawn(claim_heartbeat(
        Arc::clone(&node),
        client.clone(),
        index,
        Arc::clone(&script),
    ));

    // Setiap jendela run baru di `s02:run` menjalankan publisher, lalu ringkasan dicetak.
    {
        let (node, client, script) = (Arc::clone(&node), client.clone(), Arc::clone(&script));
        tokio::spawn(async move {
            let mut last = 0;
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let raw: Option<String> = client.get(RUN_KEY).await.unwrap_or(None);
                let Some(window) = raw.and_then(|r| serde_json::from_str::<RunWindow>(&r).ok())
                else {
                    continue;
                };
                if window.start_us == last {
                    continue;
                }
                last = window.start_us;
                publisher(Arc::clone(&node), client.clone(), index, nodes, window).await;
                sleep_until_us(window.until_us + 3_000_000).await;
                println!("{}", summary(&node, index, &script));
            }
        });
    }

    let app = Router::new()
        .route("/ws", get(ws))
        .with_state(Arc::clone(&node));
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    eprintln!("node {index} siap");
    axum::serve(listener, app).await?;
    Ok(())
}
