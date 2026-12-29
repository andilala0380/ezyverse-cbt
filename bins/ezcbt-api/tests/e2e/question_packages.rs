//! F1-05.1: paket soal `/api/v1/admin/question-packages` (PRD QB-01, QB-02, QB-15, ABAC-02; Q-125
//! opsi a) dengan PostgreSQL asli: kode `MAPEL-TINGKAT-JENIS-NNN` tanpa nomor kembar saat dibuat
//! bersamaan, aturan lihat per peran, berbagi lihat/salin tanpa hak ubah, penolakan hapus mapel
//! yang dipakai, dan isolasi tenant. Akses per izin diuji suite `tests/authz`.

use std::collections::BTreeSet;

use application::ports::question_packages::{PackageQuery, QuestionPackageStore as _};
use application::ports::rbac::RbacStore as _;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use domain::audit::Actor;
use domain::authz::catalog::SYSTEM_ROLES;
use domain::identity::UserRole;
use domain::question_bank::QuestionPackageId;
use domain::tenant::TenantId;
use infrastructure::postgres::{PgQuestionPackages, PgRbacStore};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::authz::{Login, PASSWORD, login, seed};
use crate::support::{A, Env, HOST_A, NODES, Reply, setup};

pub(crate) const B: &str = "0193a000-0000-7000-8000-00000000b001";
pub(crate) const PACKAGES: &str = "/api/v1/admin/question-packages";

/// Pengguna masuk per peran sistem, ditambah guru kedua (`guru-b`) dan siswa.
pub(crate) struct Users {
    pub(crate) env: Env,
    pub(crate) admin: Login,
    pub(crate) operator: Login,
    pub(crate) guru: Login,
    pub(crate) guru_b: Login,
    pub(crate) siswa_id: String,
}

pub(crate) async fn prepared() -> Users {
    prepared_in(setup().await).await
}

/// Seperti `prepared`, di lingkungan yang sudah disiapkan (misalnya dengan penyimpanan objek).
pub(crate) async fn prepared_in(env: Env) -> Users {
    let users = seed(&env).await;
    env.add_user_as(A, "guru-b", PASSWORD, "guru", "active")
        .await;
    let siswa_id = env
        .add_user_as(A, "siswa-paket", PASSWORD, "siswa", "active")
        .await;
    // Seed idempoten: menugaskan peran sistem kepada akun yang baru ditambahkan (Q-057).
    PgRbacStore::new(env.app_pool().await)
        .seed_system_roles(tenant(A), SYSTEM_ROLES, Actor::System)
        .await
        .expect("peran sistem");
    let who = |role: UserRole| {
        let (_, id, username) = users
            .iter()
            .find(|(r, _, _)| *r == role)
            .expect("peran")
            .clone();
        (id, username)
    };
    let (id, name) = who(UserRole::AdminSekolah);
    let admin = login(&env, &id, &name).await;
    let (id, name) = who(UserRole::Operator);
    let operator = login(&env, &id, &name).await;
    let (id, name) = who(UserRole::Guru);
    let guru = login(&env, &id, &name).await;
    let guru_b_id: String = sqlx::query_scalar(
        "SELECT id::text FROM users WHERE tenant_id = $1::uuid AND username = 'guru-b'",
    )
    .bind(A)
    .fetch_one(&mut env.superuser().await)
    .await
    .expect("guru-b");
    let guru_b = login(&env, &guru_b_id, "guru-b").await;
    Users {
        env,
        admin,
        operator,
        guru,
        guru_b,
        siswa_id,
    }
}

pub(crate) fn tenant(id: &str) -> TenantId {
    TenantId::from_uuid(Uuid::parse_str(id).expect("uuid"))
}

pub(crate) fn request(
    method: Method,
    path: &str,
    who: &Login,
    body: Option<Value>,
) -> Request<Body> {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(HOST, HOST_A)
        .header(AUTHORIZATION, format!("Bearer {}", who.access));
    match body {
        Some(body) => request
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&body).expect("json"))),
        None => request.body(Body::empty()),
    }
    .expect("request")
}

pub(crate) async fn call(
    env: &Env,
    method: Method,
    path: &str,
    who: &Login,
    body: Option<Value>,
) -> Reply {
    env.send(request(method, path, who, body)).await
}

/// Mapel dan jenis ujian lewat API; mengembalikan ID-nya.
async fn master(env: &Env, admin: &Login, path: &str, code: &str) -> String {
    let reply = call(
        env,
        Method::POST,
        path,
        admin,
        Some(json!({ "code": code, "name": code })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body["id"].as_str().expect("id").to_owned()
}

/// Mapel `BING` dan jenis ujian `PSAT`.
pub(crate) async fn bing_psat(users: &Users) -> (String, String) {
    let subject = master(&users.env, &users.admin, "/api/v1/admin/subjects", "BING").await;
    let exam_type = master(&users.env, &users.admin, "/api/v1/admin/exam-types", "PSAT").await;
    (subject, exam_type)
}

fn package_body(name: &str, subject: &str, exam_type: &str) -> Value {
    json!({ "name": name, "subject_id": subject, "grade_level": 10, "exam_type_id": exam_type })
}

pub(crate) async fn create(
    env: &Env,
    who: &Login,
    subject: &str,
    exam_type: &str,
    name: &str,
) -> Value {
    let reply = call(
        env,
        Method::POST,
        PACKAGES,
        who,
        Some(package_body(name, subject, exam_type)),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body
}

pub(crate) fn id(package: &Value) -> String {
    package["id"].as_str().expect("id").to_owned()
}

/// Kode paket di daftar yang terlihat oleh `who`.
async fn visible_codes(env: &Env, who: &Login) -> BTreeSet<String> {
    let reply = call(env, Method::GET, PACKAGES, who, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["code"].as_str().expect("code").to_owned())
        .collect()
}

fn codes(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|code| (*code).to_owned()).collect()
}

pub(crate) fn fields(reply: &Reply) -> Value {
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["code"], "validation_failed");
    reply.body["details"]["fields"].clone()
}

#[tokio::test]
async fn paket_yang_dibuat_bersamaan_tidak_mendapat_nomor_sama() {
    let users = prepared().await;
    let env = &users.env;
    let (subject, exam_type) = bing_psat(&users).await;
    for round in 0..3 {
        let send = |i: usize| {
            env.send_to(
                i % NODES,
                request(
                    Method::POST,
                    PACKAGES,
                    &users.guru,
                    Some(package_body(
                        &format!("Paket {round}-{i}"),
                        &subject,
                        &exam_type,
                    )),
                ),
            )
        };
        let replies = tokio::join!(send(0), send(1), send(2), send(3));
        for reply in [&replies.0, &replies.1, &replies.2, &replies.3] {
            assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        }
    }
    let expected: BTreeSet<String> = (1..=12).map(|n| format!("BING-X-PSAT-{n:03}")).collect();
    assert_eq!(visible_codes(env, &users.guru).await, expected);

    // Nomor paket yang dihapus tidak dipakai ulang.
    let reply = call(
        env,
        Method::GET,
        &format!("{PACKAGES}?q=PSAT-012"),
        &users.guru,
        None,
    )
    .await;
    let last = reply.body["items"][0]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let deleted = call(
        env,
        Method::DELETE,
        &format!("{PACKAGES}/{last}"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let next = create(env, &users.guru, &subject, &exam_type, "Paket baru").await;
    assert_eq!(next["code"], "BING-X-PSAT-013");
    assert_eq!(next["owner_username"], "authz-guru");
    // Nama pemilik ikut tampil begitu akunnya punya profil staf (Q-125, Q-142).
    assert_eq!(next["owner_name"], Value::Null);
    sqlx::query(
        "INSERT INTO staff_profiles (tenant_id, user_id, name)
         SELECT tenant_id, id, 'Bu Guru' FROM users
          WHERE tenant_id = $1::uuid AND username = 'authz-guru'",
    )
    .bind(A)
    .execute(&mut env.superuser().await)
    .await
    .expect("profil");
    let named = call(
        env,
        Method::GET,
        &format!("{PACKAGES}?q=PSAT-013"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(named.body["items"][0]["owner_name"], "Bu Guru");
    assert_eq!(next["grade_level"], 10);
}

#[tokio::test]
async fn guru_hanya_melihat_miliknya_atau_yang_dibagikan_admin_dan_operator_semua() {
    let users = prepared().await;
    let env = &users.env;
    let (subject, exam_type) = bing_psat(&users).await;
    let mine = create(env, &users.guru, &subject, &exam_type, "Milik guru").await;
    let theirs = create(env, &users.guru_b, &subject, &exam_type, "Milik guru B").await;
    assert_eq!(mine["code"], "BING-X-PSAT-001");
    assert_eq!(theirs["code"], "BING-X-PSAT-002");

    assert_eq!(
        visible_codes(env, &users.guru).await,
        codes(&["BING-X-PSAT-001"])
    );
    assert_eq!(
        visible_codes(env, &users.guru_b).await,
        codes(&["BING-X-PSAT-002"])
    );
    let all = codes(&["BING-X-PSAT-001", "BING-X-PSAT-002"]);
    assert_eq!(visible_codes(env, &users.admin).await, all);
    assert_eq!(visible_codes(env, &users.operator).await, all);

    // Paket orang lain yang tidak dibagikan tidak terlihat sama sekali.
    let theirs_path = format!("{PACKAGES}/{}", id(&theirs));
    for (method, body) in [
        (Method::GET, None),
        (Method::PATCH, Some(json!({ "name": "Diambil alih" }))),
        (Method::DELETE, None),
    ] {
        let reply = call(env, method, &theirs_path, &users.guru, body).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
        assert_eq!(reply.body["details"]["entity"], "question_package");
    }

    // Admin (cabang kurikulum) boleh mengubah paket siapa pun (ADR-0009).
    let renamed = call(
        env,
        Method::PATCH,
        &theirs_path,
        &users.admin,
        Some(json!({ "name": "  Diubah admin " })),
    )
    .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    assert_eq!(renamed.body["name"], "Diubah admin");
    assert_eq!(renamed.body["code"], "BING-X-PSAT-002");
}

#[tokio::test]
async fn berbagi_memberi_lihat_atau_salin_tanpa_hak_ubah() {
    let users = prepared().await;
    let env = &users.env;
    let (subject, exam_type) = bing_psat(&users).await;
    let theirs = create(env, &users.guru_b, &subject, &exam_type, "Milik guru B").await;
    let path = format!("{PACKAGES}/{}", id(&theirs));
    let shares = format!("{path}/shares");
    let copy = format!("{path}/copy");

    // Penerima tidak sah: siswa, pemilik sendiri, ganda, mode tak dikenal.
    let reply = call(
        env,
        Method::PUT,
        &shares,
        &users.guru_b,
        Some(json!({ "shares": [
            { "user_id": users.siswa_id, "mode": "view" },
            { "user_id": users.guru_b.user, "mode": "view" },
            { "user_id": users.guru.user, "mode": "edit" },
        ] })),
    )
    .await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "shares[0].user_id", "code": "invalid" },
            { "field": "shares[1].user_id", "code": "invalid" },
            { "field": "shares[2].mode", "code": "invalid" },
        ])
    );

    let reply = call(
        env,
        Method::PUT,
        &shares,
        &users.guru_b,
        Some(json!({ "shares": [{ "user_id": users.guru.user, "mode": "view" }] })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body["shares"],
        json!([{ "user_id": users.guru.user, "mode": "view" }])
    );

    // Mode view: terlihat, tetapi tidak bisa diubah, dihapus, dibagikan ulang, atau disalin.
    assert_eq!(
        visible_codes(env, &users.guru).await,
        codes(&["BING-X-PSAT-001"])
    );
    let seen = call(env, Method::GET, &path, &users.guru, None).await;
    assert_eq!(seen.status, StatusCode::OK, "{}", seen.body);
    for (method, target, body) in [
        (Method::PATCH, &path, Some(json!({ "name": "Diubah" }))),
        (Method::DELETE, &path, None),
        (Method::PUT, &shares, Some(json!({ "shares": [] }))),
        (Method::POST, &copy, None),
    ] {
        let reply = call(env, method.clone(), target, &users.guru, body).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {target}");
        assert_eq!(reply.body["code"], "forbidden");
    }

    // Mode copy: salinan menjadi milik penyalin dengan kode baru.
    let reply = call(
        env,
        Method::PUT,
        &shares,
        &users.guru_b,
        Some(json!({ "shares": [{ "user_id": users.guru.user, "mode": "copy" }] })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let copied = call(env, Method::POST, &copy, &users.guru, None).await;
    assert_eq!(copied.status, StatusCode::CREATED, "{}", copied.body);
    assert_eq!(copied.body["code"], "BING-X-PSAT-002");
    assert_eq!(copied.body["name"], "Milik guru B");
    assert_eq!(copied.body["owner_id"], users.guru.user.as_str());
    assert_eq!(copied.body["shares"], json!([]));
    let still = call(
        env,
        Method::PATCH,
        &path,
        &users.guru,
        Some(json!({ "name": "X" })),
    )
    .await;
    assert_eq!(still.status, StatusCode::FORBIDDEN);

    // Audit dicatat dalam transaksi perubahan.
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_logs
          WHERE tenant_id = $1::uuid AND resource_type = 'question_package'
          ORDER BY created_at, id",
    )
    .bind(A)
    .fetch_all(&mut env.superuser().await)
    .await
    .expect("audit");
    assert_eq!(
        actions,
        [
            "question_package:create",
            "question_package:share",
            "question_package:share",
            "question_package:copy",
        ]
    );
}

/// Username di satu halaman daftar penerima.
async fn recipients(env: &Env, path: &str, who: &Login) -> (Vec<String>, Option<String>) {
    let reply = call(env, Method::GET, path, who, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let names = reply.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["username"].as_str().expect("username").to_owned())
        .collect();
    let next = reply.body["next_cursor"].as_str().map(str::to_owned);
    (names, next)
}

#[tokio::test]
async fn guru_tanpa_users_view_mendapat_daftar_penerima_dari_tenantnya_saja() {
    let users = prepared().await;
    let env = &users.env;
    let (subject, exam_type) = bing_psat(&users).await;
    let package = create(env, &users.guru, &subject, &exam_type, "Milik guru").await;
    let path = format!("{PACKAGES}/{}", id(&package));
    let list = format!("{path}/share-recipients");

    // Yang tidak boleh muncul: guru nonaktif, guru yang dihapus, peran lain, dan tenant lain.
    env.add_user_as(A, "guru-nonaktif", PASSWORD, "guru", "inactive")
        .await;
    env.add_user_as(B, "guru-sekolah-lain", PASSWORD, "guru", "active")
        .await;
    let removed = env
        .add_user_as(A, "guru-dihapus", PASSWORD, "guru", "active")
        .await;
    let guru_10 = env
        .add_user_as(A, "guru-10", PASSWORD, "guru", "active")
        .await;
    let guru_9 = env
        .add_user_as(A, "guru-9", PASSWORD, "guru", "active")
        .await;
    for (user, name) in [(&guru_10, "Guru 10"), (&guru_9, "Guru 9")] {
        sqlx::query(
            "INSERT INTO staff_profiles (tenant_id, user_id, name) VALUES ($1::uuid, $2::uuid, $3)",
        )
        .bind(A)
        .bind(user)
        .bind(name)
        .execute(&mut env.superuser().await)
        .await
        .expect("profil");
    }
    let reply = call(
        env,
        Method::DELETE,
        &format!("/api/v1/admin/system-users/{removed}"),
        &users.admin,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);

    let staff = call(
        env,
        Method::GET,
        "/api/v1/admin/system-users",
        &users.guru,
        None,
    )
    .await;
    assert_eq!(staff.status, StatusCode::FORBIDDEN);

    // Urut nama secara alami, lalu akun tanpa nama (`authz-publik` dari `seed`); pemilik tidak
    // termasuk.
    let expected = ["guru-9", "guru-10", "authz-publik", "guru-b"];
    assert_eq!(
        recipients(env, &list, &users.guru).await,
        (expected.map(str::to_owned).to_vec(), None)
    );
    let mut paged = Vec::new();
    let mut next = Some(format!("{list}?limit=1"));
    while let Some(url) = next {
        let (names, cursor) = recipients(env, &url, &users.guru).await;
        assert_eq!(names.len(), 1);
        paged.extend(names);
        next = cursor.map(|cursor| format!("{list}?limit=1&cursor={cursor}"));
    }
    assert_eq!(paged, expected);
    let reply = call(env, Method::GET, &list, &users.guru, None).await;
    assert_eq!(
        reply.body["items"][0],
        json!({ "user_id": guru_9, "name": "Guru 9", "username": "guru-9" })
    );

    // Pemiliknya yang dikecualikan, bukan pemanggilnya.
    assert_eq!(
        recipients(env, &list, &users.admin).await.0,
        expected.map(str::to_owned)
    );

    // Semua yang tampil diterima saat disimpan.
    let shares: Vec<Value> = reply.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| json!({ "user_id": item["user_id"], "mode": "view" }))
        .collect();
    // Belum dibagikan: paket tidak terlihat oleh guru lain.
    let hidden = call(env, Method::GET, &list, &users.guru_b, None).await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    let saved = call(
        env,
        Method::PUT,
        &format!("{path}/shares"),
        &users.guru,
        Some(json!({ "shares": shares })),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    // Penerima berbagi melihat paketnya, tetapi tidak daftar gurunya.
    let refused = call(env, Method::GET, &list, &users.guru_b, None).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    let reply = call(
        env,
        Method::GET,
        &format!("{list}?cursor=salah&limit=1"),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "cursor", "code": "invalid" }])
    );
}

#[tokio::test]
async fn validasi_dan_mapel_yang_dipakai_tidak_dapat_dihapus() {
    let users = prepared().await;
    let env = &users.env;
    let (subject, exam_type) = bing_psat(&users).await;
    let reply = call(env, Method::POST, PACKAGES, &users.guru, Some(json!({}))).await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "name", "code": "required" },
            { "field": "subject_id", "code": "required" },
            { "field": "grade_level", "code": "required" },
            { "field": "exam_type_id", "code": "required" },
        ])
    );
    let reply = call(
        env,
        Method::POST,
        PACKAGES,
        &users.guru,
        Some(json!({
            "name": "x".repeat(201),
            "subject_id": Uuid::now_v7().to_string(),
            "grade_level": 13,
            "exam_type_id": exam_type,
        })),
    )
    .await;
    assert_eq!(
        fields(&reply),
        json!([
            { "field": "name", "code": "invalid" },
            { "field": "grade_level", "code": "invalid" },
        ])
    );
    let reply = call(
        env,
        Method::POST,
        PACKAGES,
        &users.guru,
        Some(package_body(
            "Paket",
            &Uuid::now_v7().to_string(),
            &exam_type,
        )),
    )
    .await;
    assert_eq!(
        fields(&reply),
        json!([{ "field": "subject_id", "code": "invalid" }])
    );

    let package = create(env, &users.guru, &subject, &exam_type, "Paket").await;
    for path in [
        format!("/api/v1/admin/subjects/{subject}"),
        format!("/api/v1/admin/exam-types/{exam_type}"),
    ] {
        let reply = call(env, Method::DELETE, &path, &users.admin, None).await;
        assert_eq!(
            fields(&reply),
            json!([{ "field": "id", "code": "in_use" }]),
            "{path}"
        );
    }
    let deleted = call(
        env,
        Method::DELETE,
        &format!("{PACKAGES}/{}", id(&package)),
        &users.guru,
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let reply = call(
        env,
        Method::DELETE,
        &format!("/api/v1/admin/subjects/{subject}"),
        &users.admin,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

#[tokio::test]
async fn paket_terisolasi_per_tenant() {
    let users = prepared().await;
    let env = &users.env;
    let (subject, exam_type) = bing_psat(&users).await;
    let package = create(env, &users.guru, &subject, &exam_type, "Paket").await;
    let package_id = QuestionPackageId::from_uuid(Uuid::parse_str(&id(&package)).expect("uuid"));
    let store = PgQuestionPackages::new(env.app_pool().await);
    assert!(
        store
            .find(tenant(A), package_id)
            .await
            .expect("find")
            .is_some()
    );
    assert_eq!(store.find(tenant(B), package_id).await.expect("find"), None);
    let query = PackageQuery {
        fetch: 10,
        ..PackageQuery::default()
    };
    assert_eq!(store.list(tenant(A), &query).await.expect("list").len(), 1);
    assert!(
        store
            .list(tenant(B), &query)
            .await
            .expect("list")
            .is_empty()
    );
}
