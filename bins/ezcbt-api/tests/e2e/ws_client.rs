//! Klien WebSocket minimal untuk uji (RFC 6455): handshake HTTP/1.1, frame teks bertopeng, dan
//! pembacaan frame server yang tidak terfragmentasi. Hanya untuk uji; tanpa dependensi tambahan.

use std::net::SocketAddr;
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(15);
const MASK: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];

/// Frame dari server.
#[derive(Debug, PartialEq)]
pub enum Frame {
    Text(String),
    Close(Option<u16>),
}

impl Frame {
    /// Isi frame teks sebagai JSON.
    pub fn json(&self) -> Value {
        match self {
            Frame::Text(text) => serde_json::from_str(text).expect("frame JSON"),
            Frame::Close(code) => panic!("frame tutup {code:?}, bukan teks"),
        }
    }
}

pub struct WsClient {
    stream: BufReader<TcpStream>,
}

/// Hasil handshake: tersambung, atau respons HTTP biasa (status dan body JSON).
pub enum Upgrade {
    Open(WsClient),
    Rejected(u16, Value),
}

impl Upgrade {
    pub fn open(self) -> WsClient {
        match self {
            Upgrade::Open(client) => client,
            Upgrade::Rejected(status, body) => panic!("upgrade ditolak {status}: {body}"),
        }
    }

    pub fn rejected(self) -> (u16, Value) {
        match self {
            Upgrade::Open(_) => panic!("upgrade seharusnya ditolak"),
            Upgrade::Rejected(status, body) => (status, body),
        }
    }
}

/// `GET {path}` dengan header upgrade ke `addr`, `Host: host`.
pub async fn connect(addr: SocketAddr, host: &str, path: &str) -> Upgrade {
    let mut stream = BufReader::new(TcpStream::connect(addr).await.expect("tcp"));
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream
        .get_mut()
        .write_all(request.as_bytes())
        .await
        .expect("kirim handshake");
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let byte = timeout(WAIT, stream.read_u8())
            .await
            .expect("handshake tepat waktu")
            .expect("baca handshake");
        head.push(byte);
    }
    let head = String::from_utf8(head).expect("header utf-8");
    let status: u16 = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("status");
    if status == 101 {
        return Upgrade::Open(WsClient { stream });
    }
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.expect("body");
    Upgrade::Rejected(status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

impl WsClient {
    async fn send_frame(&mut self, opcode: u8, payload: &[u8]) {
        let mut frame = vec![0x80 | opcode];
        match payload.len() {
            len @ 0..=125 => frame.push(0x80 | u8::try_from(len).expect("len")),
            len @ 126..=0xffff => {
                frame.push(0x80 | 126);
                frame.extend(u16::try_from(len).expect("len").to_be_bytes());
            }
            len => {
                frame.push(0x80 | 127);
                frame.extend(u64::try_from(len).expect("len").to_be_bytes());
            }
        }
        frame.extend(MASK);
        frame.extend(
            payload
                .iter()
                .enumerate()
                .map(|(i, byte)| byte ^ MASK[i % 4]),
        );
        self.stream
            .get_mut()
            .write_all(&frame)
            .await
            .expect("kirim frame");
    }

    pub async fn send_text(&mut self, text: &str) {
        self.send_frame(0x1, text.as_bytes()).await;
    }

    pub async fn send_json(&mut self, value: Value) {
        self.send_text(&value.to_string()).await;
    }

    /// Frame teks atau tutup berikutnya; ping/pong dilewati.
    pub async fn recv(&mut self) -> Frame {
        timeout(WAIT, self.read_frame())
            .await
            .expect("frame tepat waktu")
    }

    /// Seperti [`WsClient::recv`], dengan batas tunggu sendiri; `None` bila tidak ada frame.
    pub async fn recv_within(&mut self, wait: Duration) -> Option<Frame> {
        timeout(wait, self.read_frame()).await.ok()
    }

    async fn read_frame(&mut self) -> Frame {
        loop {
            let first = match self.stream.read_u8().await {
                Ok(byte) => byte,
                // Soket ditutup tanpa frame tutup.
                Err(_) => return Frame::Close(None),
            };
            let second = self.stream.read_u8().await.expect("header frame");
            assert_eq!(second & 0x80, 0, "frame server tidak bertopeng");
            let len = match second & 0x7f {
                126 => usize::from(self.stream.read_u16().await.expect("panjang")),
                127 => {
                    usize::try_from(self.stream.read_u64().await.expect("panjang")).expect("len")
                }
                len => usize::from(len),
            };
            let mut payload = vec![0; len];
            self.stream
                .read_exact(&mut payload)
                .await
                .expect("isi frame");
            assert_eq!(first & 0x80, 0x80, "frame server tidak terfragmentasi");
            match first & 0x0f {
                0x1 => return Frame::Text(String::from_utf8(payload).expect("teks utf-8")),
                0x8 => {
                    let code =
                        (payload.len() >= 2).then(|| u16::from_be_bytes([payload[0], payload[1]]));
                    return Frame::Close(code);
                }
                0x9 | 0xa => {}
                other => panic!("opcode tak terduga {other}"),
            }
        }
    }
}
