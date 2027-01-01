# ADR-0036 — Halaman pengawasan, event, dan notifikasi menurut penugasan

Tanggal: 2027-01-01
Tugas: F2-09.3
Mengubah: BE §11.3 (syarat langganan `exam:{eid}:staff` dan penerima kanal `staff`), §11.4 (event pengganti); ADR-0022 (penugasan ruang atau sesi dapat memutuskan permintaan perangkat); ADR-0032 (isi lonceng); ADR-0033 (penerima `violation`, `decided`)
Rujukan: Q-177, Q-179 (jawaban (a)); PRD 3.3, PRC-13, NTF-04, NTF-05, NTF-06; BE §9.3, §11.2..11.5; FE §10.3; Q-086, Q-089, Q-131, Q-157, Q-159; ADR-0026, ADR-0034, ADR-0035

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

Halaman pengawasan dan kanal `exam:{eid}:staff` memeriksa ujian utuh, sehingga penugasan ruang atau sesi dijawab 403. Kanal `staff` mengirim pelanggaran dan kejadian perangkat ke semua staf. Klien memuat ulang data setiap kali `seq` melompat (FE §10.3), sehingga event yang tidak boleh dilihat tidak bisa dibuang begitu saja.

## Keputusan

- **Cakupan satu ujian** dihitung `Authorizer`: seluruh ujian, hanya ruang dan sesi tertentu, atau ditolak. Ujian utuh diperiksa lebih dulu; bila ditolak, setiap penugasan ruang dan sesi pelaku di ujian itu diperiksa dengan kebijakan yang sama (ABAC-05, 06, 07). Hanya kebijakan yang ditegakkan yang mempersempit cakupan.
- **Halaman yang mengikuti cakupan:** daftar peserta beserta ringkasannya, detail jawaban, permintaan perangkat, Laporan Pelanggaran beserta ekspornya, Indikasi Fokus, dan detail ujian. Yang dipakai adalah ruang dan sesi siswa saat ini.
  - Peserta di luar cakupan dijawab `not_found` pada detail jawaban. Permintaan perangkatnya diperlakukan seperti permintaan yang tidak ada di ujian itu.
  - *Tambah Waktu* satu sesi tetap tampil di Laporan Pelanggaran bagi penugasan sesi itu, dan bagi penugasan ruang yang siswanya ada di sesi itu.
- **`GET /admin/exams/{id}/participants` ditambah `whole_exam`** (boolean). Layar menyembunyikan *Tambah Waktu* untuk semua peserta bila `false` (ADR-0034).
- **Langganan `exam:{eid}:staff`** diterima untuk cakupan ruang atau sesi. Node menyaring event menurut `student_id` yang sudah ada di isinya; `progress_batch` hanya berisi siswanya. Event tanpa siswa, yaitu `system_notice`, hanya untuk cakupan seluruh ujian.
- **Kanal `staff`:** `violation`, `device_event`, dan `system_notice` hanya diteruskan ke staf yang saat itu boleh membuka Live Monitoring siswanya (`exams:monitor`). `device_event` tanpa ujian hanya untuk staf yang mengawasi seluruh sekolah; saat `assigned_only` ditegakkan, hanya Operator ke atas. Isi `student_ids` pada `decided` hanya memuat siswa dalam cakupan. Event lain tidak berubah.
- **Event pengganti.** Event yang tidak diteruskan diganti `{type: "withheld", tenant_id, topic, seq, at, data: {}}`, sehingga `seq` tetap berurutan dan layar tidak memuat ulang. Klien mengabaikannya.
- **Penugasan yang berakhir.** Cakupan langganan dihitung ulang setelah `authz_changed` dan pada `ping` klien tiap 15 detik. Bila ditolak, klien menerima `error` `forbidden` dan kanalnya dilepas, seperti sekarang (Q-159). Cakupan untuk kanal `staff` disimpan paling lama 15 detik.
- **Lonceng** memakai aturan yang sama saat dibaca, termasuk `unread`. Hak membuka lonceng tidak berubah; staf tanpa cakupan melihat daftar kosong.
- **Pencatatan.** Perhitungan ulang berkala, penyaringan event, dan lonceng tidak menulis log keputusan maupun divergensi, karena bukan permintaan pengguna. Membuka halaman dan `subscribe` tetap mencatatnya.

## Alternatif

- **Kanal per ruang dan per sesi.** Penyaringan dilakukan Dragonfly, tetapi setiap event dikirim ke beberapa kanal, siswa yang pindah ruang membutuhkan perpindahan langganan, dan kanal `staff` tetap harus disaring.
- **Ruang dan sesi ditulis di setiap event.** Tidak perlu memuat daftar siswa, tetapi semua pengirim event harus mencarinya, termasuk jalur simpan jawaban.
- **Notifikasi tetap ke semua staf (Q-179 b) atau lonceng bertahan setelah jam penugasan (Q-179 c).** Keduanya menampilkan kejadian yang tautannya tidak dapat dibuka.

## Konsekuensi

- Guru dan Koordinator Kurikulum tanpa peran pengawas berhenti menerima kartu dan isi lonceng sejak tugas ini dirilis. Akun hasil migrasi v1.6 (Guru + Proktor) tidak terpengaruh.
- Siswa yang pindah ruang tampil di layar dan kartu pengawas ruang barunya paling lama 15 detik kemudian; riwayatnya ikut berpindah.
- Pengawas ruang dapat mengetahui bahwa ada kejadian di ruang lain dari event pengganti, tetapi tidak jenis maupun siswanya.
- Setiap langganan menambah satu keputusan tiap 15 detik, dan kejadian pertama sebuah ujian menambah satu keputusan per staf yang tersambung.
- Klien lama yang belum mengenal `whole_exam` tetap menampilkan *Tambah Waktu* untuk semua peserta; server menolaknya.

## Status

Accepted — disetujui pemilik produk pada 2027-01-01.
