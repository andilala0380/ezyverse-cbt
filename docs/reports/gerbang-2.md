# Laporan Gerbang 2 (G2)

Tanggal: 2027-01-02
Tugas: F2-10.1
Commit yang ditinjau: `main` 8ee2f3f (merge PR #215)

## Kesimpulan

Gerbang 2 lulus. Ke-25 baris paritas PRD 6.7–6.9 dan kelima kriteria penerimaan PRD 6.2 dan 6.9 terbukti oleh tes otomatis. Peninjauan ini tidak mengubah kode.

Dua syarat P0 di luar cakupan gerbang ini ternyata belum punya rute dan kini mendapat tugas di Fase 3; lihat [Temuan](#temuan).

## Dasar bukti

| Pemeriksaan | Hasil | Tempat |
| --- | --- | --- |
| Tes backend | 986 lulus, 0 gagal, 1 dilewati | CI run [53163704150](https://github.com/andilala0380/ezyverse-cbt/actions/runs/53163704150) di 8ee2f3f |
| Job Backend, Frontend, Supply chain, SBOM | Sukses | Run yang sama |
| Tes browser (Chromium dan WebKit) | 76 dari 76 lulus | Lokal, di 11ca1a7. Selisihnya dengan 8ee2f3f hanya `docs/TASKLIST.md` |
| Cakupan otorisasi | 120 rute, semuanya punya kasus positif dan negatif | [`tests/authz/COVERAGE.md`](../../tests/authz/COVERAGE.md), diperiksa CI |
| Isolasi lintas tenant | 52 tabel tenant tercakup | `cargo xtask isolation-list` di run yang sama |

Tes browser tidak berjalan di CI, sehingga hasilnya berasal dari satu komputer pengembangan. Putaran pertamanya 74 dari 76: dua tes WebKit gagal karena masalah lingkungan uji, lalu seluruh suite diulang dan lulus (PR #214).

Setiap baris di bawah ditinjau dengan membaca isi tesnya, bukan hanya namanya. Singkatan lokasi:

| Singkatan | Folder |
| --- | --- |
| `e2e` | `bins/ezcbt-api/tests/e2e` |
| `infra` | `crates/infrastructure/tests` |
| `worker` | `crates/worker/tests` |
| `web` | `frontend/src` |
| `browser` | `frontend/e2e` |

## Kriteria penerimaan

| Kriteria | Hasil | Bukti |
| --- | --- | --- |
| 6.2: token sah tenant X di host tenant Y ditolak 401 tanpa query ke data tenant Y | Lulus | `e2e/bootstrap.rs` › `token_tenant_a_di_host_b_401_tanpa_query_data_tenant`. Ketiadaan query dibuktikan lewat cache host yang baru terisi setelah query tenant pertama |
| 6.2: izin pindah perangkat hanya sekali pakai dan tidak menghalangi permintaan berikutnya | Lulus | `e2e/device_requests.rs` › `pindah_perangkat_saat_ujian_butuh_izin_sekali_pakai` |
| 6.2: tiga node API menangani login siswa yang sama, tepat satu sesi aktif | Lulus | `e2e/session_registry.rs` › `tiga_node_login_bersamaan_tepat_satu_sesi_aktif` (20 putaran); dengan izin: `e2e/device_requests.rs` › `tiga_node_bersamaan_dengan_izin_menyisakan_tepat_satu_sesi` |
| 6.9: 200 pelanggaran dalam 10 detik, paling banyak 4 kartu, bunyi sekali, halaman tetap dipakai | Lulus | `browser/notices.spec.ts` › `200 pelanggaran dalam 10 detik` |
| 6.9: kumpul otomatis tepat sekali per peserta dengan 3 worker | Lulus | `worker/auto_submit.rs` › `tiga_worker_mengumpulkan_setiap_peserta_tepat_sekali` |

## Paritas 6.7 Anti-cheat

| Baris | Hasil | Bukti |
| --- | --- | --- |
| AC-01 Layar penuh dan deteksi pergi | Lulus | `browser/anticheat.spec.ts` › `pelanggaran berulang sampai batas sekolah`; `web/shared/lib/anticheat/departures.test.ts` › `pindah tab memicu blur dan visibilitychange`, `jendela lain di depan` |
| AC-02 Strike dihitung server, blokir di batas tenant | Lulus | `infra/anticheat.rs` › `strike_mencapai_batas_memblokir_dan_dihitung_ulang_sejak_buka_blokir`; `browser/anticheat.spec.ts` › `pelanggaran berulang sampai batas sekolah` |
| AC-03 Riwayat tidak pernah dihapus | Lulus | `infra/anticheat.rs` › `riwayat_append_only_di_partisi_bulan_berjalan`; `infra/student_exams.rs` › `strike_dihitung_ulang_dan_pelanggaran_ditandai_tanpa_dihapus` |
| AC-04 Indikasi Fokus | Lulus | `web/shared/lib/anticheat/focus-indicators.test.ts` › `API palsu dilaporkan sekali per temuan`, `fokus hilang tanpa blur dilaporkan sekali`, `halaman tidak dirender lebih dari 5 detik`; `infra/anticheat.rs` › `indikasi_fokus_bukan_strike_dan_berhenti_di_100`; `browser/anticheat.spec.ts` › `ekstensi pemalsu fokus` |
| AC-05 Status siswa mengikuti server | Lulus | `web/features/student-exams/proctor/ProctorNotices.test.tsx` › `blokir dibuka → Lanjutkan Ujian membuka halaman pengerjaan tanpa token`; `web/features/student-exams/pages/ExamListPage.test.tsx` › `dimuat ulang tiap 15 detik hanya selama ada ujian yang diblokir` |
| AC-06 Batas body dan rate limit laporan | Lulus | `e2e/student_exams.rs` › `pelanggaran_memblokir_indikasi_dan_rate_limit_laporan`; `infra/realtime.rs` › `laporan_ke_61_dalam_jendela_ditolak_per_peserta_dan_tenant` |

## Paritas 6.8 Live Monitoring

| Baris | Hasil | Bukti |
| --- | --- | --- |
| PRC-01 Enam kartu, saringan, kartu dan tabel, realtime | Lulus | `browser/monitoring.spec.ts` › `masuk, mulai, menjawab, dan selesai tampil di halaman pengawas tanpa muat ulang`; `web/features/monitoring/pages/MonitoringPage.test.tsx` › `kartu, kelas, dan pencarian menyaring; tabel berisi peserta yang sama`; `infra/monitoring.rs` › `peserta_hitungan_dan_ringkasan_di_setiap_kombinasi_saringan` |
| PRC-02 Detail jawaban menurut urutan peserta | Lulus | `e2e/answer_review.rs` › `urutan_dan_hasil_sama_dengan_paper_dan_submit`; `browser/answers.spec.ts` › `jawaban enam tipe soal menurut urutan siswa` |
| PRC-03 Peringatkan | Lulus | `e2e/warnings.rs` › `teguran_sampai_ke_siswa_dan_muncul_lagi_sampai_dikonfirmasi`, `preset_bawaan_dan_penolakan` |
| PRC-04 Tambah Waktu | Lulus | `e2e/extend_time.rs` › `tambahan_sampai_ke_siswa_dan_kiriman_ulang_tidak_menambah_lagi`, `penugasan_satu_sesi_hanya_untuk_pesertanya_dan_isi_diperiksa` (batas 120 menit dan 200 karakter) |
| PRC-05 Buka blokir, satu dan semua | Lulus | `e2e/reopen.rs` › `blokir_dibuka_lalu_siswa_menjawab_lagi_dengan_strike_nol`; `e2e/bulk_actions.rs` › `buka_semua_blokir_melewati_peserta_di_luar_penugasan_dan_isi_diperiksa`; `web/features/monitoring/components/BulkDialog.test.tsx` › `Buka Semua Blokir: semua terpilih; yang dilewati disebut nama dan alasannya` |
| PRC-06 Buka Kembali, `no_time_left` | Lulus | `e2e/reopen.rs` › `ujian_dibuka_kembali_setelah_waktunya_ditambah_cukup` |
| PRC-07 Paksa Kumpul, satu dan massal | Lulus | `e2e/force_submit_kick.rs` › `paksa_kumpul_menutup_ujian_siswa_sekali`; `e2e/bulk_actions.rs` › `paksa_kumpul_massal_sampai_ke_siswa_dan_kiriman_ulang_memberi_hasil_yang_sama`; `web/features/monitoring/components/BulkDialog.test.tsx` › `Paksa Kumpul: hanya yang sedang ujian, dengan persentase, dan belum ada yang terpilih` (termasuk konfirmasi kedua) |
| PRC-08 Keluarkan | Lulus | `e2e/force_submit_kick.rs` › `siswa_dikeluarkan_mengirim_jawaban_terakhir_lalu_melanjutkan`; `infra/student_exams.rs` › `keluarkan_mencabut_semua_sesi_siswa_bersama_statusnya` |
| PRC-09 Panel perangkat, tanda lebih dari 15 menit | Lulus | `e2e/device_decisions.rs` › `setujui_massal_melewati_yang_lama_dan_penolakan_membawa_alasan`; `web/features/monitoring/components/DevicePanel.test.tsx` › `Pilih Semua melewati yang lama; Setujui Terpilih menyebut yang dilewati`; `browser/device-requests.spec.ts` › `alur 1: reset login diajukan siswa` |
| PRC-10 Kumpulkan otomatis | Lulus | `worker/auto_submit.rs` › `hanya_yang_lewat_dua_menit_di_tenant_yang_menyalakannya` |
| PRC-11 Pratinjau sebelum sakelar dinyalakan | Lulus | `e2e/settings.rs` › `pratinjau_lalu_nyala_dan_mati_tercatat_di_audit`; `browser/settings.spec.ts` › `admin melihat jumlah siswa sebelum menyalakan` |
| PRC-12 Pelaku setiap aksi tercatat | Lulus | Diperiksa di tes aksi masing-masing: PRC-03, 04, 05, 06, 07, dan `e2e/device_decisions.rs` › `disetujui_pengawas_lalu_siswa_masuk` |
| PRC-13 Penugasan bercakupan dan `proctor_scope` | Lulus | `e2e/proctor_scope.rs` › `pengawas_ruang_hanya_melihat_siswanya`, `penugasan_menentukan_rute_pengawasan_saat_ditegakkan`, `sekolah_menegakkan_penugasan_lalu_mengembalikannya`; `browser/access-control.spec.ts` › `admin membatasi pengawas, menegakkannya, lalu mengembalikannya` |

## Paritas 6.9 Notifikasi

| Baris | Hasil | Bukti |
| --- | --- | --- |
| NTF-01 Kartu pelanggaran per siswa per ujian | Lulus | `web/features/notices/notices.test.ts` › `satu per siswa per ujian`, `hilang setelah 7 detik kecuali siswanya diblokir`; `web/features/notices/StaffNotices.test.tsx` › `diblokir: tautan membuka Live Monitoring ujian itu` |
| NTF-02 Paling banyak 4 kartu | Lulus | `web/features/notices/StaffNotices.test.tsx` › `200 siswa: paling banyak 4 kartu, yang diblokir didahulukan, bunyi sekali`; semua tetap di lonceng: `infra/notifications.rs` › `dua_ratus_pelanggaran_bersamaan_tepat_dua_ratus_notifikasi` |
| NTF-03 Kartu perangkat dan bunyi per gelombang | Lulus | `web/features/notices/notices.test.ts` › `satu baris per siswa; percobaan berulang memperbarui barisnya`, `info hilang setelah 20 detik, permintaan bertahan`; `web/features/notices/StaffNotices.test.tsx` › `bunyi berikutnya paling cepat 10 detik kemudian` |
| NTF-04 Kartu Tindakan Sistem | Lulus | `web/features/notices/StaffNotices.test.tsx` › `Tindakan Sistem menyebut jumlah dan ujiannya` |
| NTF-05 Lonceng persisten per pengguna | Lulus | `e2e/notifications.rs` › `kejadian_saat_staf_tidak_terhubung_tersimpan_dan_dapat_ditandai`; `web/features/notices/NotificationBell.test.tsx` › `tautan hanya untuk entri berujian dan pemegang exams:monitor` |
| NTF-06 Hanya staf tenant yang sama dan pengawas terkait | Lulus | `infra/notifications.rs` › `hanya_kejadian_siswa_yang_diawasi`; `e2e/exam_channels.rs` › `ujian_sekolah_lain_ditolak_seperti_ujian_yang_tidak_ada`; `e2e/proctor_scope.rs` › `pengawas_ruang_hanya_melihat_siswanya` |

## Temuan

1. **AUTH-02, buka kunci akun.** Akun terkunci 15 menit setelah 5 kali salah password sudah bekerja (F0-10), tetapi buka kunci per akun, massal, dan untuk staf belum ada. `POST /admin/users/unlock` (PRD 9) belum dibuat. Ditugaskan ke F3-11.1.
2. **AUTH-10, password Kartu Login baru.** Password terenkripsi dibuat saat siswa dibuat atau diimpor (F1-02.1), tetapi belum dapat diganti. `POST /admin/students/credentials/reset` (PRD 9) belum dibuat. Ditugaskan ke F3-11.2.

Keduanya P0, tetapi bukan bagian kriteria G2. Tanpa F3-11, siswa yang terkunci harus menunggu 15 menit.

## Batas bukti

- Batas waktu kartu dan indikasi (5, 7, 10, 20, dan 30 detik) diuji dengan jam tiruan di tes komponen.
- Uji browser memakai Chromium dan WebKit di Windows. Perangkat siswa yang sebenarnya, termasuk iPhone dan iPad, belum diuji.
- Beberapa tes browser peka terhadap waktu: `question-bank.spec.ts`, `device-requests.spec.ts`, `notices.spec.ts`, dan `monitoring.spec.ts` pernah gagal sesekali tanpa perubahan kode.

## Yang masih terbuka

| Hal | Pengaruh |
| --- | --- |
| Gerbang 1 (S-03, F1-16.1) tertahan Q-005 | Kinerja pada 10.000 peserta belum terbukti. Wajib selesai sebelum rilis ke sekolah (TASKLIST §0) |
| Q-005 (server target) | Gerbang 3 mensyaratkan paritas di staging, sehingga F3-10.1 kemungkinan ikut tertahan |
| Q-015 (backup object storage) | Logo, tanda tangan, dan hasil ekspor dari Fase 3 ikut membutuhkan backup |

## Fase berikutnya

Epic Fase 3 dipecah menjadi 30 tugas rinci di TASKLIST §6.1. Setelah F2-10.1 `DONE`, tujuh tugas dapat dimulai: F3-01.1, F3-06.3, F3-08.1, F3-08.2, F3-09.1, F3-11.1, dan F3-11.2.
