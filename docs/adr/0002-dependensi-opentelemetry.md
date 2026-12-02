# ADR-0002 — Dependensi `opentelemetry` dan `opentelemetry_sdk` untuk ekspor trace OTLP

Tanggal: 2026-12-02
Tugas: F0-21
Mengubah: ARCHITECTURE-BACKEND.md §3 (baris Observability)

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

BE §3 mencantumkan `tracing-opentelemetry` dan `opentelemetry-otlp`, tetapi keduanya tidak bisa dipakai tanpa dua crate yang tidak tercantum:

1. `opentelemetry` (API): `tracing-opentelemetry` membutuhkan tracer yang mengimplementasikan trait dari crate ini.
2. `opentelemetry_sdk`: tempat `SdkTracerProvider`, batch exporter, dan `Resource` (`service.name`). Tanpa crate ini, exporter `opentelemetry-otlp` tidak bisa dipasang ke `tracing`.

Selain itu, BE §16 mewajibkan redaksi field sensitif. Field `tracing` juga menjadi atribut span lewat `tracing-opentelemetry`, sehingga redaksi juga harus dilakukan sebelum span diekspor. Hal itu membutuhkan trait `SpanExporter` dari `opentelemetry_sdk`.

BE §4 menyebut `OTEL_EXPORTER_OTLP_ENDPOINT` tanpa menentukan transport.

## Keputusan

Opsi (a) dari Q-013:

- `opentelemetry` dan `opentelemetry_sdk` diizinkan sebagai pendamping `opentelemetry-otlp`. Versinya disamakan dengan `opentelemetry-otlp` (saat ini 0.33). Hanya fitur `trace` yang diaktifkan.
- Transport OTLP adalah HTTP/protobuf (`http-proto`) dengan klien `reqwest` blocking. Jalur `/v1/traces` ditambahkan ke `OTEL_EXPORTER_OTLP_ENDPOINT`.
- Klien OTLP tidak memakai TLS. Kolektor berada di jaringan privat (BE §19.3), seperti port metrik (Q-012).
- Span yang diekspor melewati `RedactingExporter`, yang memakai daftar field sensitif yang sama dengan formatter log.

## Alternatif

- (b) Transport gRPC (`tonic`). Tidak dipilih: menambah `tonic` beserta tumpukan HTTP/2-nya, padahal crate itu tidak ada di BE §3.
- (c) Menunda trace OTLP dan hanya menulis log JSON. Tidak dipilih: BE §3 dan §4 sudah mengharapkan ekspor OTLP.

## Konsekuensi

- Kolektor (misalnya OpenTelemetry Collector) harus menerima OTLP/HTTP di port 4318.
- Kolektor di luar jaringan privat memerlukan TLS. Itu butuh fitur TLS di `reqwest` dan keputusan baru.
- Versi `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp`, dan `tracing-opentelemetry` harus dinaikkan bersama.
- BE §3 belum ditulis ulang. ADR ini yang berlaku (AGENT.md §1.1) sampai dokumen diperbarui lewat perubahan kontrak.

## Status

Accepted — disetujui pemilik produk pada 2026-12-02 (Q-013, opsi a).
