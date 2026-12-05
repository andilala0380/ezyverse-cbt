//! Skrip Lua lewat `EVALSHA` (ADR-0007 keputusan 4).

use std::sync::OnceLock;

use fred::clients::Client;
use fred::interfaces::{ClientLike, LuaInterface};
use fred::types::FromValue;

use super::{DragonflyError, fail_fast};

/// Skrip dimuat (`SCRIPT LOAD`) saat pertama dipakai, lalu dipanggil dengan `EVALSHA`. Dragonfly
/// menjawab `NOSCRIPT` setelah restart (cache skrip hilang): skrip dimuat ulang sekali lalu
/// dipanggil lagi. Semua kunci yang disentuh skrip wajib ada di `keys`, karena menurut dokumentasi
/// Dragonfly skrip secara bawaan hanya boleh menyentuh kunci yang dideklarasikan.
pub(super) struct LuaScript {
    body: &'static str,
    /// SHA-1 isi skrip; tetap sama setelah dimuat ulang.
    sha: OnceLock<String>,
}

impl LuaScript {
    pub(super) const fn new(body: &'static str) -> Self {
        Self {
            body,
            sha: OnceLock::new(),
        }
    }

    async fn load(&self, client: &Client) -> Result<String, DragonflyError> {
        let sha: String = client
            .with_options(&fail_fast())
            .script_load(self.body)
            .await?;
        // Pemuatan serentak menghasilkan SHA yang sama; yang pertama disimpan.
        Ok(self.sha.get_or_init(|| sha).clone())
    }

    pub(super) async fn call<R: FromValue>(
        &self,
        client: &Client,
        keys: Vec<String>,
        args: Vec<String>,
    ) -> Result<R, DragonflyError> {
        let sha = match self.sha.get() {
            Some(sha) => sha.clone(),
            None => self.load(client).await?,
        };
        let client_ff = client.with_options(&fail_fast());
        match client_ff.evalsha(&sha, keys.clone(), args.clone()).await {
            Err(error) if error.details().starts_with("NOSCRIPT") => {
                let sha = self.load(client).await?;
                client_ff.evalsha(&sha, keys, args).await
            }
            result => result,
        }
    }
}
