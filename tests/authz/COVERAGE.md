# Laporan cakupan rute

Dihasilkan tes `laporan_cakupan_rute_mutakhir` di `tests/authz/routes.rs` dari registri rute dan kasus suite otorisasi;
jangan disunting tangan. Perbarui dengan `UPDATE_AUTHZ_COVERAGE=1 cargo test -p ezcbt-api --test e2e authz::laporan`.

Jumlah rute: 123 (publik 5, terautentikasi 8, berizin 105, platform 5). Setiap rute punya kasus positif dan negatif.

| Metode | Path | Akses | Positif (2xx) | Negatif |
| --- | --- | --- | --- | --- |
| GET | `/api/v1/bootstrap` | publik | tanpa token | – (rute publik) |
| POST | `/api/v1/auth/login` | publik | tanpa token | – (rute publik) |
| POST | `/api/v1/auth/refresh` | publik | tanpa token | – (rute publik) |
| POST | `/api/v1/auth/logout` | terautentikasi | token sah | tanpa token: 401 `token_expired` |
| GET | `/api/v1/auth/session/roles` | terautentikasi | token sah | tanpa token: 401 `token_expired` |
| PUT | `/api/v1/auth/session/roles` | terautentikasi | token sah | tanpa token: 401 `token_expired` |
| GET | `/api/v1/auth/me` | terautentikasi | token sah | tanpa token: 401 `token_expired` |
| POST | `/api/v1/ws/ticket` | terautentikasi | token sah | tanpa token: 401 `token_expired` |
| GET | `/ws` | publik | tanpa token | – (rute publik) |
| GET | `/api/v1/media/{media_id}` | publik | tanpa token | – (rute publik) |
| GET | `/api/v1/admin/access/review/permissions/{key}` | izin `access:review` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/access/review/users/{id}` | izin `access:review` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/access/simulate` | izin `access:review` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/access/divergences` | izin `access:review` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/access/permissions` | izin `access:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/access/roles` | izin `access:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PUT | `/api/v1/admin/access/roles/{id}/permissions` | izin `access:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/access/assignments` | izin `access:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/access/assignments` | izin `access:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/access/assignments/{id}` | izin `access:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/access/constraints` | izin `access:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/access/policies` | izin `access:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/access/policies/{id}` | izin `access:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/academic-years` | izin `master:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/academic-years` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/academic-years/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/academic-years/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/classes` | izin `master:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/classes` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/classes/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/classes/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/subjects` | izin `master:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/subjects` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/subjects/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/subjects/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/exam-types` | izin `master:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exam-types` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/exam-types/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/exam-types/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/session-slots` | izin `master:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/session-slots` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/session-slots/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/session-slots/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/rooms` | izin `master:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/rooms` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/rooms/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/rooms/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/students` | izin `master:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/students` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/students/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/students/{id}` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/system-users` | izin `users:view` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/system-users` | izin `users:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/system-users/{id}` | izin `users:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/system-users/{id}` | izin `users:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/users/unlock` | izin `accounts:unlock` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/students/credentials/reset` | izin `credentials:reset` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/students/credentials/reveal` | izin `credentials:decrypt` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/system-users/import` | izin `users:manage` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/students/import` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/students/photos` | izin `master:manage` | `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/media` | izin `questions:create` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/question-packages` | izin `questions:view` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/question-packages` | izin `questions:create` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/question-packages/{id}` | izin `questions:view` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PATCH | `/api/v1/admin/question-packages/{id}` | izin `questions:update` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/question-packages/{id}` | izin `questions:delete` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PUT | `/api/v1/admin/question-packages/{id}/shares` | izin `questions:update` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/question-packages/{id}/share-recipients` | izin `questions:update` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/question-packages/{id}/copy` | izin `questions:create` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/question-packages/{id}/questions` | izin `questions:view` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/question-packages/{id}/questions` | izin `questions:create` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/question-packages/{id}/questions/bulk` | izin `questions:create` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/question-packages/{id}/questions/{question_id}` | izin `questions:view` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PUT | `/api/v1/admin/question-packages/{id}/questions/{question_id}` | izin `questions:update` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/question-packages/{id}/questions/{question_id}` | izin `questions:delete` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/passages` | izin `questions:view` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/passages` | izin `questions:create` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/passages/{id}` | izin `questions:view` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PUT | `/api/v1/admin/passages/{id}` | izin `questions:update` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/passages/{id}` | izin `questions:delete` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/exams` | izin `exams:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams` | izin `exams:create` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/exams/{id}` | izin `exams:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PUT | `/api/v1/admin/exams/{id}` | izin `exams:update` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| DELETE | `/api/v1/admin/exams/{id}` | izin `exams:delete` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/settings` | izin `settings:view` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| PUT | `/api/v1/admin/settings` | izin `settings:security` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/settings/auto-submit-preview` | izin `settings:security` | `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/exams/{id}/device-requests` | izin `devices:decide` | `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/device-requests/decide` | izin `devices:decide` | `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/students/{id}/end-session` | izin `students:end_session` | `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/exams/{id}/violations` | izin `violations:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/exams/{id}/focus-indicators` | izin `violations:view` | `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/violations/export` | izin `exports:create` | `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `proktor`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/exams/{id}/participants` | izin `exams:monitor` | `pengawas`, `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/admin/exams/{id}/participants/{pid}/answers` | izin `exams:monitor` | `pengawas`, `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/participants/{pid}/warn` | izin `participants:warn` | `pengawas`, `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/extend-time` | izin `participants:extend_time` | `pengawas`, `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/participants/{pid}/unblock` | izin `participants:unblock` | `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/participants/{pid}/reopen` | izin `participants:reopen` | `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/participants/{pid}/force-submit` | izin `participants:force_submit` | `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/participants/{pid}/kick` | izin `participants:kick` | `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/participants/unblock-all` | izin `participants:unblock` | `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/admin/exams/{id}/participants/force-submit-all` | izin `participants:force_submit` | `proktor`, `operator`, `admin_sekolah` | tanpa token: 401; `pengawas`, `guru`, `koordinator_kurikulum`, `siswa`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/student/exams` | izin `exams:take` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/student/exams/{id}/start` | izin `exams:take` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/student/exams/{id}/paper` | izin `exams:take` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/student/exams/{id}/state` | izin `exams:take` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| PUT | `/api/v1/student/exams/{id}/answers/{qid}` | izin `answers:save` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/student/exams/{id}/answers/sync` | izin `answers:save` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/student/exams/{id}/submit` | izin `exams:submit` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/student/exams/{id}/violations` | izin `exams:take` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/student/exams/{id}/indicators` | izin `exams:take` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| POST | `/api/v1/student/exams/{id}/warnings/{wid}/ack` | izin `exams:take` | `siswa` | tanpa token: 401; `pengawas`, `proktor`, `guru`, `koordinator_kurikulum`, `operator`, `admin_sekolah`: 403 `forbidden` + `authz_decision_logs` |
| GET | `/api/v1/jobs/{id}` | terautentikasi | token sah | tanpa token: 401 `token_expired` |
| GET | `/api/v1/admin/notifications` | terautentikasi | token sah | tanpa token: 401 `token_expired` |
| POST | `/api/v1/admin/notifications/read` | terautentikasi | token sah | tanpa token: 401 `token_expired` |
| GET | `/api/v1/platform/plans` | platform `super_admin_platform` | `super_admin_platform` | tanpa token: 401; host tenant: 404; `support_platform`: 403 `forbidden` + `platform_audit_logs` |
| GET | `/api/v1/platform/tenants` | platform `super_admin_platform` | `super_admin_platform` | tanpa token: 401; host tenant: 404; `support_platform`: 403 `forbidden` + `platform_audit_logs` |
| POST | `/api/v1/platform/tenants` | platform `super_admin_platform` | `super_admin_platform` | tanpa token: 401; host tenant: 404; `support_platform`: 403 `forbidden` + `platform_audit_logs` |
| PATCH | `/api/v1/platform/tenants/{id}` | platform `super_admin_platform` | `super_admin_platform` | tanpa token: 401; host tenant: 404; `support_platform`: 403 `forbidden` + `platform_audit_logs` |
| POST | `/api/v1/platform/tenants/{id}/impersonate` | platform `support_platform` | `super_admin_platform`, `support_platform` | tanpa token: 401; host tenant: 404 |
