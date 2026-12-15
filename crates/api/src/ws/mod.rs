//! Gateway WebSocket (BE §11; PRD 7; Q-044, Q-084 s.d. Q-090).
//!
//! Per node: satu subscriber Dragonfly, [`Hub`] yang menghitung penerima lokal per kanal dan hanya
//! melanggani kanal yang punya penerima, serta antrean keluar terbatas per koneksi.

mod conn;
mod frame;
mod hub;
pub mod routes;

pub use hub::{Hub, HubConfig};
pub use routes::{TicketResponse, WsState, routes};
