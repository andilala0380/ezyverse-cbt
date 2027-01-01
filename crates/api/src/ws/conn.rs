//! Satu koneksi WebSocket: antrean keluar → soket, frame klien → hub (BE §11.2, §11.7; Q-088,
//! Q-089).

use std::time::Duration;

use application::realtime::ConnCtx;
use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket};
use shared::error::ErrorCode;
use time::OffsetDateTime;
use tokio::time::{Instant, sleep, timeout};

use super::frame::{self, FRAME_LIMIT, Inbound, Topic};
use super::hub::{ConnId, Hub, Outbound, Registration, Watch, close};

/// Batas tunggu mengirim frame tutup ke klien yang tidak lagi membaca.
const CLOSE_GRACE: Duration = Duration::from_secs(5);

/// Menjalankan koneksi sampai ditutup salah satu pihak.
pub(crate) async fn serve(hub: Hub, mut socket: WebSocket, ctx: ConnCtx) {
    let Some(mut registration) = hub.register(ctx.clone()).await else {
        // Node sedang berhenti (Q-090).
        let hint = frame::reconnect_hint(ctx.tenant, OffsetDateTime::now_utc());
        let _ = timeout(CLOSE_GRACE, socket.send(Message::Text(hint.into()))).await;
        shut(&mut socket, close::GOING_AWAY).await;
        return;
    };
    let code = run(&hub, &mut socket, &ctx, &mut registration).await;
    hub.unregister(registration.id).await;
    if let Some(code) = code {
        shut(&mut socket, code).await;
    }
}

async fn shut(socket: &mut WebSocket, code: u16) {
    let frame = CloseFrame {
        code,
        reason: Utf8Bytes::default(),
    };
    let _ = timeout(CLOSE_GRACE, socket.send(Message::Close(Some(frame)))).await;
}

/// Kode tutup yang dikirim server; `None` bila klien sudah pergi.
async fn run(
    hub: &Hub,
    socket: &mut WebSocket,
    ctx: &ConnCtx,
    registration: &mut Registration,
) -> Option<u16> {
    let idle_timeout = hub.config().idle_timeout;
    let idle = sleep(idle_timeout);
    tokio::pin!(idle);
    loop {
        tokio::select! {
            biased;
            _ = registration.kill.changed() => return *registration.kill.borrow(),
            () = &mut idle => return Some(close::NORMAL),
            out = registration.outbound.recv() => match out? {
                Outbound::Close(code) => return Some(code),
                out => {
                    let id = registration.id;
                    tokio::select! {
                        biased;
                        _ = registration.kill.changed() => return *registration.kill.borrow(),
                        sent = forward(hub, id, socket, out) => if let Err(code) = sent {
                            return code;
                        },
                    }
                }
            },
            incoming = socket.recv() => {
                let message = incoming?.ok()?;
                idle.as_mut().reset(Instant::now() + idle_timeout);
                let reply = match message {
                    Message::Text(text) if text.as_str().len() > FRAME_LIMIT => return Some(close::TOO_BIG),
                    Message::Binary(bytes) if bytes.len() > FRAME_LIMIT => {
                        return Some(close::TOO_BIG);
                    }
                    Message::Text(text) => {
                        handle(hub, registration.id, ctx, frame::parse(text.as_str())).await
                    }
                    Message::Binary(_) => Some(invalid(None)),
                    Message::Ping(_) | Message::Pong(_) => None,
                    Message::Close(_) => return None,
                };
                if let Some(reply) = reply {
                    socket.send(Message::Text(reply.into())).await.ok()?;
                }
            }
        }
    }
}

/// Mengirim satu isi antrean; `Err` berisi hasil [`run`] bila koneksi berakhir.
async fn forward(
    hub: &Hub,
    id: ConnId,
    socket: &mut WebSocket,
    out: Outbound,
) -> Result<(), Option<u16>> {
    let text = match out {
        Outbound::Text(text) => Some(text),
        Outbound::Staff(event) => hub.deliver(id, &event).await.map_err(Some)?,
        Outbound::Close(code) => return Err(Some(code)),
    };
    match text {
        Some(text) => socket.send(Message::Text(text)).await.map_err(|_| None),
        None => Ok(()),
    }
}

fn reply(topic: Option<&str>, code: ErrorCode) -> String {
    frame::error(topic, code, OffsetDateTime::now_utc())
}

fn invalid(topic: Option<&str>) -> String {
    reply(topic, ErrorCode::ValidationFailed)
}

/// Balasan untuk frame klien, bila ada (Q-088, Q-159).
async fn handle(hub: &Hub, id: ConnId, ctx: &ConnCtx, inbound: Inbound) -> Option<String> {
    match inbound {
        Inbound::Ping => {
            // Tidak dibalas (Q-089); kegagalan presence tidak memutus koneksi.
            if let Err(err) = hub.access().heartbeat(ctx).await {
                tracing::warn!(error = %err, "presence gagal diperbarui");
            }
            hub.refresh(id).await;
            None
        }
        Inbound::Ack => None,
        Inbound::Subscribe(topic) => match frame::classify(&topic) {
            Topic::ExamStaff(exam) => match hub.watch(id, exam).await {
                Watch::Active => Some(frame::subscribed(&topic, OffsetDateTime::now_utc())),
                Watch::Denied => Some(reply(Some(&topic), ErrorCode::Forbidden)),
                Watch::Closing => None,
            },
            Topic::Known | Topic::Foreign => Some(reply(Some(&topic), ErrorCode::Forbidden)),
            Topic::Unknown => Some(invalid(Some(&topic))),
        },
        Inbound::Unsubscribe(topic) => match frame::classify(&topic) {
            Topic::ExamStaff(exam) => {
                hub.unwatch(id, exam).await;
                None
            }
            Topic::Known => None,
            Topic::Foreign => Some(reply(Some(&topic), ErrorCode::Forbidden)),
            Topic::Unknown => Some(invalid(Some(&topic))),
        },
        Inbound::Invalid { topic } => Some(invalid(topic.as_deref())),
    }
}
