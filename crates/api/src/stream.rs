//! Body respons yang dialirkan dari [`ByteSource`] port storage (BE §14; ADR-0013), sehingga
//! berkas besar tidak pernah dimuat utuh ke memori API.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use application::ports::storage::{ByteSource, StreamError};
use axum::body::{Body, Bytes};
use futures_core::Stream;

type Pending<R> =
    Pin<Box<dyn Future<Output = (Box<R>, Result<Option<Vec<u8>>, StreamError>)> + Send>>;

/// [`Stream`] chunk dari `R`: chunk kosong dilewati, aliran berakhir di akhir sumber, dan galat
/// sumber diteruskan sekali lalu aliran berhenti (koneksi diputus oleh server HTTP).
struct SourceStream<R> {
    reader: Option<Box<R>>,
    pending: Option<Pending<R>>,
}

impl<R: ByteSource + 'static> Stream for SourceStream<R> {
    type Item = Result<Bytes, StreamError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        loop {
            if this.pending.is_none() {
                let Some(mut reader) = this.reader.take() else {
                    return Poll::Ready(None);
                };
                this.pending = Some(Box::pin(async move {
                    let chunk = reader.next_chunk().await;
                    (reader, chunk)
                }));
            }
            let Some(pending) = this.pending.as_mut() else {
                return Poll::Ready(None);
            };
            let (reader, chunk) = match pending.as_mut().poll(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(done) => done,
            };
            this.pending = None;
            match chunk {
                Ok(Some(chunk)) => {
                    this.reader = Some(reader);
                    if !chunk.is_empty() {
                        return Poll::Ready(Some(Ok(Bytes::from(chunk))));
                    }
                }
                Ok(None) => return Poll::Ready(None),
                Err(error) => return Poll::Ready(Some(Err(error))),
            }
        }
    }
}

/// Body HTTP yang membaca `reader` per chunk saat dikirim.
pub fn body_from<R: ByteSource + 'static>(reader: R) -> Body {
    Body::from_stream(SourceStream {
        reader: Some(Box::new(reader)),
        pending: None,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    struct Script(VecDeque<Result<Option<Vec<u8>>, StreamError>>);

    impl ByteSource for Script {
        async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
            tokio::task::yield_now().await;
            self.0.pop_front().unwrap_or(Ok(None))
        }
    }

    async fn collect(
        items: Vec<Result<Option<Vec<u8>>, StreamError>>,
    ) -> Vec<Result<Vec<u8>, String>> {
        let mut stream = SourceStream {
            reader: Some(Box::new(Script(items.into()))),
            pending: None,
        };
        let mut out = Vec::new();
        while let Some(item) = std::future::poll_fn(|cx| Pin::new(&mut stream).poll_next(cx)).await
        {
            out.push(item.map(|bytes| bytes.to_vec()).map_err(|e| e.to_string()));
        }
        out
    }

    #[tokio::test]
    async fn chunk_diteruskan_berurutan_dan_yang_kosong_dilewati() {
        let out = collect(vec![
            Ok(Some(b"ab".to_vec())),
            Ok(Some(Vec::new())),
            Ok(Some(b"cde".to_vec())),
            Ok(None),
            Ok(Some(b"tidak dibaca".to_vec())),
        ])
        .await;
        assert_eq!(out, vec![Ok(b"ab".to_vec()), Ok(b"cde".to_vec())]);
    }

    #[tokio::test]
    async fn galat_sumber_menghentikan_aliran() {
        let out = collect(vec![
            Ok(Some(b"ab".to_vec())),
            Err(StreamError::Broken("putus".into())),
            Ok(Some(b"tidak dibaca".to_vec())),
        ])
        .await;
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], Ok(b"ab".to_vec()));
        assert!(out[1].is_err());
    }

    #[tokio::test]
    async fn body_berisi_seluruh_chunk() {
        let body = body_from(Script(
            vec![Ok(Some(b"halo ".to_vec())), Ok(Some(b"dunia".to_vec()))].into(),
        ));
        let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        assert_eq!(&bytes[..], b"halo dunia");
    }
}
