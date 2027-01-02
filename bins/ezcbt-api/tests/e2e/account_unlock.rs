//! F3-11.1: buka kunci login `POST /api/v1/admin/users/unlock` dan tanda akun terkunci di kedua
//! daftar akun (PRD AUTH-02; Q-181), dengan PostgreSQL dan Dragonfly asli: akun langsung dapat login
//! dari hitungan Dragonfly maupun cadangannya, akun berperan terkunci, yang dilewati beserta
//! alasannya, permintaan bersamaan, audit, dan isolasi tenant. Akses per peran diuji suite
//! `tests/authz`. Semua data sintetis.

use std::time::Duration;

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::identity::UserRole;
use fred::interfaces::KeysInterface;
use serde_json::{Value, json};

use crate::authz::{Login, PASSWORD, login, seed};
use crate::support::{A, Env, HOST_A, HOST_B, Reply, setup};

const B: &str = "0193a000-0000-7000-8000-00000000b001";
const UNLOCK: &str = "/api/v1/admin/users/unlock";
const STUDENTS: &str = "/api/v1/admin/students";
const STAFF: &str = "/api/v1/admin/system-users";

struct Room {
    env: Env,
    admin: Login,
    operator: Login,
}

async fn room() -> Room {
    let env = setup().await;
    let users = seed(&env).await;
    let mut logins = Vec::new();
    for wanted in [UserRole::AdminSekolah, UserRole::Operator] {
        let (_, id, username) = users
            .iter()
            .find(|(role, _, _)| *role == wanted)
            .expect("peran");
        logins.push(login(&env, id, username).await);
    }
    let operator = logins.pop().expect("operator");
    let admin = logins.pop().expect("admin");
    Room {
        env,
        admin,
        operator,
    }
}

impl Room {
    async fn call(&self, who: &Login, method: Method, path: &str, body: Option<Value>) -> Reply {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(HOST, HOST_A)
            .header(AUTHORIZATION, format!("Bearer {}", who.access))
            .header(CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .expect("request");
        self.env.send(request).await
    }

    async fn unlock(&self, who: &Login, ids: &[&str]) -> Reply {
        self.call(who, Method::POST, UNLOCK, Some(json!({ "user_ids": ids })))
            .await
    }

    async fn login(&self, host: &str, username: &str, password: &str) -> Reply {
        let body = json!({ "username": username, "password": password, "device_id": "uji" });
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/auth/login")
            .header(HOST, host)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("request");
        self.env.send(request).await
    }

    async fn fail(&self, host: &str, username: &str, times: usize) {
        for _ in 0..times {
            let reply = self.login(host, username, "salah").await;
            assert_eq!(reply.body["code"], "invalid_credentials", "{}", reply.body);
        }
    }

    /// Lima kali salah password; password benar pun lalu ditolak.
    async fn lock(&self, host: &str, username: &str) {
        self.fail(host, username, 5).await;
        self.assert_locked(host, username).await;
    }

    async fn assert_locked(&self, host: &str, username: &str) {
        let reply = self.login(host, username, PASSWORD).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
        assert_eq!(reply.body["code"], "account_locked");
    }

    async fn assert_can_login(&self, username: &str) {
        let reply = self.login(HOST_A, username, PASSWORD).await;
        assert_eq!(reply.status, StatusCode::OK, "{username}: {}", reply.body);
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut self.env.superuser().await)
            .await
            .expect("sql");
    }

    async fn staff(&self, username: &str, role: &str) -> String {
        self.env
            .add_user_as(A, username, PASSWORD, role, "active")
            .await
    }

    /// Siswa lengkap dengan kelasnya; mengembalikan ID akunnya.
    async fn student(&self, username: &str) -> String {
        let id = self.env.add_user(A, username, PASSWORD, "active").await;
        self.exec(&format!(
            "WITH kelas AS (
                 INSERT INTO classes (tenant_id, id, class_code, grade_level)
                 VALUES ('{A}', uuidv7(), upper('X-{username}'), 10) RETURNING id
             )
             INSERT INTO students (tenant_id, id, user_id, name, class_id, card_password_enc)
             SELECT '{A}', uuidv7(), '{id}', '{username}', kelas.id,
                    decode(repeat('01', 40), 'hex') FROM kelas"
        ))
        .await;
        id
    }

    /// `(username, login_locked)` semua halaman daftar.
    async fn listed(&self, path: &str, query: &str) -> Vec<(String, bool)> {
        let mut rows = Vec::new();
        let mut cursor = String::new();
        loop {
            let reply = self
                .call(
                    &self.operator,
                    Method::GET,
                    &format!("{path}?limit=2{query}{cursor}"),
                    None,
                )
                .await;
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
            for item in reply.body["items"].as_array().expect("items") {
                rows.push((
                    item["username"].as_str().expect("username").to_owned(),
                    item["login_locked"].as_bool().expect("login_locked"),
                ));
            }
            match reply.body["next_cursor"].as_str() {
                Some(next) => cursor = format!("&cursor={next}"),
                None => return rows,
            }
        }
    }

    async fn locked(&self, path: &str) -> Vec<String> {
        let rows = self.listed(path, "&login_locked=true").await;
        assert!(rows.iter().all(|(_, locked)| *locked), "{rows:?}");
        rows.into_iter().map(|(username, _)| username).collect()
    }

    /// `actor_id|resource_id` audit buka kunci, urut akunnya.
    async fn audits(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT actor_id || '|' || resource_id FROM audit_logs
              WHERE tenant_id = $1::uuid AND action = 'user:unlock' AND resource_type = 'user'
                AND ip IS NOT NULL
              ORDER BY resource_id",
        )
        .bind(A)
        .fetch_all(&mut self.env.superuser().await)
        .await
        .expect("audit")
    }
}

fn done(reply: &Reply) -> (Vec<&str>, Vec<(&str, &str)>) {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    (
        reply.body["processed"]
            .as_array()
            .expect("processed")
            .iter()
            .map(|id| id.as_str().expect("id"))
            .collect(),
        reply.body["skipped"]
            .as_array()
            .expect("skipped")
            .iter()
            .map(|skip| {
                (
                    skip["id"].as_str().expect("id"),
                    skip["reason"].as_str().expect("reason"),
                )
            })
            .collect(),
    )
}

fn sorted<T: Ord>(mut items: Vec<T>) -> Vec<T> {
    items.sort();
    items
}

#[tokio::test]
async fn operator_membuka_siswa_dan_guru_yang_lain_dilewati_dengan_alasan() {
    let room = room().await;
    let student = room.student("ani").await;
    let calm = room.student("budi").await;
    let teacher = room.staff("guru-1", "guru").await;
    let other_operator = room.staff("operator-2", "operator").await;
    let deleted = room.staff("guru-2", "guru").await;
    room.exec(&format!(
        "INSERT INTO staff_profiles (tenant_id, user_id, name, deleted_at)
         VALUES ('{A}', '{deleted}', 'Terhapus', now())"
    ))
    .await;
    let foreign = room.env.add_user(B, "ani", PASSWORD, "active").await;
    for username in ["ani", "guru-1", "operator-2"] {
        room.lock(HOST_A, username).await;
    }
    room.lock(HOST_B, "ani").await;
    room.fail(HOST_A, "budi", 4).await;

    assert_eq!(
        room.listed(STUDENTS, "").await,
        [("ani".to_owned(), true), ("budi".to_owned(), false)]
    );
    assert_eq!(room.locked(STUDENTS).await, ["ani"]);
    assert_eq!(sorted(room.locked(STAFF).await), ["guru-1", "operator-2"]);

    let missing = "0193a000-0000-7000-8000-00000000dead";
    let ids = [
        student.as_str(),
        &calm,
        &teacher,
        &other_operator,
        &deleted,
        &foreign,
        missing,
    ];
    let reply = room.unlock(&room.operator, &ids).await;
    let (processed, skipped) = done(&reply);
    assert_eq!(processed, sorted(vec![student.as_str(), &teacher]));
    assert_eq!(
        skipped,
        sorted(vec![
            (calm.as_str(), "not_locked"),
            (&other_operator, "forbidden"),
            (&deleted, "not_found"),
            (&foreign, "not_found"),
            (missing, "not_found"),
        ])
    );

    room.assert_can_login("ani").await;
    room.assert_can_login("guru-1").await;
    room.assert_locked(HOST_A, "operator-2").await;
    room.assert_locked(HOST_B, "ani").await;
    // Hitungan akun yang tidak terkunci tidak berubah: salah sekali lagi tetap mengunci.
    room.fail(HOST_A, "budi", 1).await;
    room.assert_locked(HOST_A, "budi").await;
    assert_eq!(room.locked(STAFF).await, ["operator-2"]);

    let reply = room.unlock(&room.admin, &[&other_operator]).await;
    assert_eq!(done(&reply), (vec![other_operator.as_str()], vec![]));
    room.assert_can_login("operator-2").await;
    assert_eq!(
        room.audits().await,
        sorted(
            vec![
                (student.clone(), &room.operator),
                (teacher.clone(), &room.operator),
                (other_operator.clone(), &room.admin),
            ]
            .into_iter()
            .map(|(id, who)| (id, who.user.clone()))
            .collect()
        )
        .into_iter()
        .map(|(id, who)| format!("{who}|{id}"))
        .collect::<Vec<_>>()
    );
}

/// Memakai akun staf: login siswa memang ditolak selama Dragonfly mati (Q-040).
#[tokio::test]
async fn kunci_dari_cadangan_postgresql_dibuka_saat_dragonfly_mati() {
    let room = room().await;
    let teacher = room.staff("guru-1", "guru").await;
    room.env.dragonfly.stop().await.expect("hentikan dragonfly");
    tokio::time::timeout(Duration::from_secs(90), async {
        room.lock(HOST_A, "guru-1").await;
        assert_eq!(room.locked(STAFF).await, ["guru-1"]);
        let reply = room.unlock(&room.operator, &[&teacher]).await;
        assert_eq!(done(&reply), (vec![teacher.as_str()], vec![]));
        room.assert_can_login("guru-1").await;
        assert!(room.locked(STAFF).await.is_empty());
    })
    .await
    .expect("request tidak menggantung");
    assert_eq!(room.audits().await.len(), 1);
}

/// Dragonfly sudah pulih, tetapi kunci dari masa matinya masih tersimpan di cadangan.
#[tokio::test]
async fn kunci_yang_tertinggal_di_cadangan_ikut_dibuka() {
    let room = room().await;
    let student = room.student("ani").await;
    room.exec(&format!(
        "INSERT INTO login_attempts (tenant_id, username, failures, first_failed_at, locked_until)
         VALUES ('{A}', 'ani', 5, now(), now() + interval '15 minutes')"
    ))
    .await;
    let reply = room.unlock(&room.operator, &[&student]).await;
    assert_eq!(done(&reply), (vec![student.as_str()], vec![]));
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM login_attempts")
        .fetch_one(&mut room.env.superuser().await)
        .await
        .expect("login_attempts");
    assert_eq!(left, 0);
}

#[tokio::test]
async fn permintaan_bersamaan_membuka_dan_mencatat_sekali() {
    let room = room().await;
    let student = room.student("ani").await;
    let teacher = room.staff("guru-1", "guru").await;
    // Satu kunci di tiap penyimpanan, agar keduanya teruji terhadap perebutan.
    room.lock(HOST_A, "ani").await;
    room.exec(&format!(
        "INSERT INTO login_attempts (tenant_id, username, failures, first_failed_at, locked_until)
         VALUES ('{A}', 'guru-1', 5, now(), now() + interval '15 minutes')"
    ))
    .await;
    let ids = [student.as_str(), teacher.as_str()];
    let (one, two, three, four) = tokio::join!(
        room.unlock(&room.operator, &ids),
        room.unlock(&room.admin, &ids),
        room.unlock(&room.operator, &ids),
        room.unlock(&room.admin, &ids),
    );
    let mut opened = Vec::new();
    for reply in [&one, &two, &three, &four] {
        let (processed, skipped) = done(reply);
        assert!(skipped.iter().all(|(_, reason)| *reason == "not_locked"));
        opened.extend(processed);
    }
    assert_eq!(sorted(opened), sorted(ids.to_vec()));
    assert_eq!(room.audits().await.len(), 2);
}

#[tokio::test]
async fn sekolah_yang_ditangguhkan_tidak_dapat_membuka_kunci() {
    let room = room().await;
    let student = room.student("ani").await;
    room.lock(HOST_A, "ani").await;
    room.exec("UPDATE tenants SET status = 'suspended'").await;
    let _: i64 = room
        .env
        .redis
        .del(format!("host:{HOST_A}"))
        .await
        .expect("cache host");
    let reply = room.unlock(&room.admin, &[&student]).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(reply.body["code"], "tenant_suspended");
    assert!(room.audits().await.is_empty());
}

#[tokio::test]
async fn saringan_terkunci_berhalaman_dan_hanya_menerima_true() {
    let room = room().await;
    for n in 1..=5 {
        let username = format!("siswa-{n}");
        room.student(&username).await;
        if n != 3 {
            room.lock(HOST_A, &username).await;
        }
    }
    assert_eq!(
        room.locked(STUDENTS).await,
        ["siswa-1", "siswa-2", "siswa-4", "siswa-5"]
    );
    for path in [STUDENTS, STAFF] {
        let reply = room
            .call(
                &room.operator,
                Method::GET,
                &format!("{path}?login_locked=false"),
                None,
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.body["details"]["fields"],
            json!([{ "field": "login_locked", "code": "invalid" }])
        );
    }
}
