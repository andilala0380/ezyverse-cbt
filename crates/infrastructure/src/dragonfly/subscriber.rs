//! Subscriber Dragonfly per node (BE §11.2; ADR-0007 keputusan 2).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use application::ports::identity::PortError;
use application::ports::realtime::{BusMessage, BusReceiver, TopicBus};
use fred::clients::SubscriberClient;
use fred::interfaces::{ClientLike, EventInterface, PubsubInterface};
use fred::types::Builder;
use fred::types::Message;
use fred::types::config::{Config, ReconnectPolicy};
use tokio::sync::{Mutex, broadcast};

use super::DragonflyError;

/// Kapasitas antrean pesan `fred` (ADR-0007 butir 2), bukan bawaan 32.
const MESSAGE_CAPACITY: usize = 1024;

/// Langganan kanal node. Kanal yang diminta diingat dan dilanggani ulang setelah setiap reconnect,
/// di bawah kunci yang sama dengan `SUBSCRIBE`/`UNSUBSCRIBE`.
#[derive(Clone)]
pub struct DragonflySubscriber {
    client: SubscriberClient,
    desired: Arc<Mutex<BTreeSet<String>>>,
}

/// Aliran pesan [`DragonflySubscriber`].
pub struct DragonflyMessages {
    rx: broadcast::Receiver<Message>,
}

/// Membuka klien subscriber; batas waktu perintah sama dengan klien biasa (Q-035).
pub async fn subscriber(
    url: &str,
    command_timeout: Duration,
) -> Result<(DragonflySubscriber, DragonflyMessages), DragonflyError> {
    let mut builder = Builder::from_config(Config::from_url(url)?);
    builder.set_policy(ReconnectPolicy::default());
    builder.with_performance_config(|performance| {
        performance.default_command_timeout = command_timeout;
        performance.broadcast_channel_capacity = MESSAGE_CAPACITY;
    });
    let client = builder.build_subscriber_client()?;
    let rx = client.message_rx();
    let reconnects = client.reconnect_rx();
    client.init().await?;
    let subscriber = DragonflySubscriber {
        client,
        desired: Arc::new(Mutex::new(BTreeSet::new())),
    };
    tokio::spawn(subscriber.clone().resubscribe_on_reconnect(reconnects));
    Ok((subscriber, DragonflyMessages { rx }))
}

impl DragonflySubscriber {
    async fn resubscribe_on_reconnect<T: Clone>(self, mut reconnects: broadcast::Receiver<T>) {
        loop {
            match reconnects.recv().await {
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return,
            }
            let desired = self.desired.lock().await;
            if desired.is_empty() {
                continue;
            }
            let channels: Vec<String> = desired.iter().cloned().collect();
            match self.client.subscribe(channels).await {
                Ok(()) => {
                    tracing::info!(channels = desired.len(), "langganan Dragonfly dipulihkan")
                }
                Err(err) => {
                    tracing::error!(error = %err, "gagal berlangganan ulang kanal Dragonfly")
                }
            }
        }
    }
}

impl TopicBus for DragonflySubscriber {
    async fn subscribe(&self, channel: &str) -> Result<(), PortError> {
        let mut desired = self.desired.lock().await;
        desired.insert(channel.to_owned());
        self.client.subscribe(channel).await.map_err(PortError::new)
    }

    async fn unsubscribe(&self, channel: &str) -> Result<(), PortError> {
        let mut desired = self.desired.lock().await;
        desired.remove(channel);
        self.client
            .unsubscribe(channel)
            .await
            .map_err(PortError::new)
    }
}

impl BusReceiver for DragonflyMessages {
    async fn recv(&mut self) -> Option<BusMessage> {
        loop {
            match self.rx.recv().await {
                Ok(message) => match message.value.as_string() {
                    Some(payload) => {
                        return Some(BusMessage {
                            channel: message.channel.to_string(),
                            payload,
                        });
                    }
                    None => tracing::warn!(channel = %message.channel, "pesan kanal bukan teks"),
                },
                Err(broadcast::error::RecvError::Lagged(lost)) => {
                    metrics::counter!("ws_subscriber_lagged_total").increment(lost);
                    tracing::warn!(lost, "pesan kanal dibuang karena dispatch tertinggal");
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}
