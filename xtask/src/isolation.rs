//! `cargo xtask isolation-list` (BE §2.3, §5.8): tabel tenant yang belum tercakup suite isolasi.
//!
//! Tabel tenant = tabel di skema `public` yang punya kolom `tenant_id` menurut `migrations/*.sql`,
//! dikurangi tabel platform (`tests/isolation/platform-tables.txt`, BE §5.5). Tercakup = punya
//! `tests/isolation/fixtures/<tabel>.sql`. Tanpa database; suite isolasi memeriksa katalog
//! PostgreSQL yang sebenarnya untuk menangkap yang terlewat oleh parser ini.

use std::collections::BTreeSet;

/// Tabel ber-`tenant_id` setelah semua migrasi dijalankan berurutan.
pub fn tenant_tables<'a>(migrations: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    let mut tables = BTreeSet::new();
    for sql in migrations {
        for statement in strip(sql).split(';') {
            apply(&tokens(statement), &mut tables);
        }
    }
    tables
}

/// Isi `platform-tables.txt`: satu nama per baris, `#` untuk komentar.
pub fn parse_table_list(text: &str) -> BTreeSet<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    Open,
    Close,
    Comma,
}

/// Membuang komentar serta isi string literal (`'…'`, `$tag$…$tag$`), agar `;` dan kata di
/// dalamnya tidak terbaca sebagai SQL. Identifier ber-kutip ganda dipertahankan.
fn strip(sql: &str) -> String {
    let chars: Vec<char> = sql.chars().collect();
    let mut out = String::with_capacity(sql.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '-' && next == Some('-') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
            out.push(' ');
        } else if c == '\'' {
            i += 1;
            while i < chars.len() {
                if chars[i] == '\'' && chars.get(i + 1) == Some(&'\'') {
                    i += 2;
                } else if chars[i] == '\'' {
                    break;
                } else {
                    i += 1;
                }
            }
            i += 1;
            out.push_str("''");
        } else if c == '$' {
            // Tag dollar-quote: $$ atau $nama$.
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            if j < chars.len() && chars[j] == '$' {
                let tag: String = chars[i..=j].iter().collect();
                let rest: String = chars[j + 1..].iter().collect();
                match rest.find(&tag) {
                    Some(end) => {
                        i = j + 1 + rest[..end].chars().count() + tag.chars().count();
                        out.push_str("''");
                    }
                    None => i = chars.len(),
                }
            } else {
                out.push(c);
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn tokens(statement: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let flush = |word: &mut String, tokens: &mut Vec<Token>| {
        if !word.is_empty() {
            tokens.push(Token::Word(std::mem::take(word).to_lowercase()));
        }
    };
    for c in statement.chars() {
        match c {
            '(' | ')' | ',' => {
                flush(&mut word, &mut tokens);
                tokens.push(match c {
                    '(' => Token::Open,
                    ')' => Token::Close,
                    _ => Token::Comma,
                });
            }
            '"' => {}
            c if c.is_alphanumeric() || c == '_' || c == '.' => word.push(c),
            _ => flush(&mut word, &mut tokens),
        }
    }
    flush(&mut word, &mut tokens);
    tokens
}

fn word(token: Option<&Token>) -> Option<&str> {
    match token {
        Some(Token::Word(w)) => Some(w),
        _ => None,
    }
}

/// Nama tabel di skema `public`; `None` untuk skema lain.
fn table_name(raw: &str) -> Option<String> {
    match raw.split_once('.') {
        None => Some(raw.to_owned()),
        Some(("public", name)) => Some(name.to_owned()),
        Some(_) => None,
    }
}

/// Melewati kata-kata opsional berurutan (misalnya `if not exists`) bila semuanya cocok.
fn skip(tokens: &[Token], at: usize, words: &[&str]) -> usize {
    let matches = words
        .iter()
        .enumerate()
        .all(|(k, w)| word(tokens.get(at + k)) == Some(w));
    if matches { at + words.len() } else { at }
}

fn apply(t: &[Token], tables: &mut BTreeSet<String>) {
    match (word(t.first()), word(t.get(1))) {
        (Some("create"), _) => {
            let mut at = 1;
            if matches!(word(t.get(at)), Some("unlogged" | "temp" | "temporary")) {
                at += 1;
            }
            if word(t.get(at)) != Some("table") {
                return;
            }
            at = skip(t, at + 1, &["if", "not", "exists"]);
            let Some(name) = word(t.get(at)).and_then(table_name) else {
                return;
            };
            // `PARTITION OF` dan `AS` tidak punya daftar kolom sendiri.
            if t.get(at + 1) != Some(&Token::Open) {
                return;
            }
            let mut depth = 0;
            let mut element_start = true;
            for token in &t[at + 1..] {
                match token {
                    Token::Open => {
                        depth += 1;
                        if depth == 1 {
                            element_start = true;
                        }
                    }
                    Token::Close => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    Token::Comma if depth == 1 => element_start = true,
                    Token::Word(w) if depth == 1 && element_start => {
                        if w == "tenant_id" {
                            tables.insert(name.clone());
                        }
                        element_start = false;
                    }
                    _ => {}
                }
            }
        }
        (Some("alter"), Some("table")) => {
            let mut at = skip(t, 2, &["if", "exists"]);
            at = skip(t, at, &["only"]);
            let Some(name) = word(t.get(at)).and_then(table_name) else {
                return;
            };
            for k in at + 1..t.len() {
                if word(t.get(k)) == Some("add") {
                    let mut c = skip(t, k + 1, &["column"]);
                    c = skip(t, c, &["if", "not", "exists"]);
                    if word(t.get(c)) == Some("tenant_id") {
                        tables.insert(name.clone());
                    }
                }
            }
        }
        (Some("drop"), Some("table")) => {
            let at = skip(t, 2, &["if", "exists"]);
            for token in &t[at..] {
                if let Token::Word(w) = token
                    && let Some(name) = table_name(w)
                {
                    tables.remove(&name);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn create_table_dengan_tenant_id() {
        let sql = "
            CREATE TABLE exams (
                tenant_id uuid NOT NULL REFERENCES tenants(id),
                id uuid NOT NULL,
                PRIMARY KEY (tenant_id, id)
            );
            CREATE TABLE IF NOT EXISTS public.\"Classes\" (id uuid, tenant_id uuid);
            create table plans (id uuid primary key, name text);";
        assert_eq!(tenant_tables([sql]), set(&["classes", "exams"]));
    }

    #[test]
    fn tenant_id_di_constraint_bukan_kolom() {
        let sql =
            "CREATE TABLE logs (id uuid, owner uuid, FOREIGN KEY (tenant_id, id) REFERENCES x);";
        assert!(tenant_tables([sql]).is_empty());
    }

    #[test]
    fn alter_add_column_dan_drop() {
        let a = "CREATE TABLE notes (id uuid);";
        let b = "ALTER TABLE IF EXISTS ONLY notes ADD COLUMN IF NOT EXISTS tenant_id uuid;
                 ALTER TABLE others ADD tenant_id uuid, ADD COLUMN x int;";
        assert_eq!(tenant_tables([a, b]), set(&["notes", "others"]));
        let c = "DROP TABLE IF EXISTS notes, others;";
        assert!(tenant_tables([a, b, c]).is_empty());
    }

    #[test]
    fn komentar_string_partisi_dan_skema_lain_diabaikan() {
        let sql = "
            -- CREATE TABLE commented (tenant_id uuid);
            /* CREATE TABLE blok (tenant_id uuid); */
            DO $$ BEGIN EXECUTE 'CREATE TABLE dinamis (tenant_id uuid)'; END $$;
            COMMENT ON TABLE x IS 'CREATE TABLE teks (tenant_id uuid); it''s';
            CREATE TABLE answers_2026_12 PARTITION OF answers FOR VALUES FROM ('a') TO ('b');
            CREATE TABLE audit.trail (tenant_id uuid);
            CREATE TABLE real_one (tenant_id uuid);";
        assert_eq!(tenant_tables([sql]), set(&["real_one"]));
    }

    #[test]
    fn migrasi_saat_ini() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files: Vec<_> = std::fs::read_dir(root.join("migrations"))
            .expect("migrations")
            .map(|e| e.expect("entri").path())
            .collect();
        files.sort();
        let sql: Vec<String> = files
            .iter()
            .map(|f| std::fs::read_to_string(f).expect("baca"))
            .collect();
        let found = tenant_tables(sql.iter().map(String::as_str));
        assert_eq!(
            found,
            set(&[
                "academic_years",
                "answers",
                "audit_logs",
                "authz_decision_logs",
                "authz_divergences",
                "authz_policies",
                "classes",
                "device_change_requests",
                "exam_classes",
                "exam_focus_indicators",
                "exam_force_submits",
                "exam_participants",
                "exam_questions",
                "exam_session_slots",
                "exam_session_windows",
                "exam_time_extensions",
                "exam_types",
                "exam_violations",
                "exam_warnings",
                "exams",
                "idempotency_keys",
                "impersonation_sessions",
                "job_runs",
                "job_schedules",
                "jobs",
                "login_attempts",
                "login_logs",
                "media_assets",
                "notification_reads",
                "notifications",
                "participant_question_orders",
                "participant_status_history",
                "passages",
                "platform_audit_logs",
                "question_options",
                "question_package_counters",
                "question_package_shares",
                "question_packages",
                "question_pairs",
                "question_statements",
                "questions",
                "role_cardinality",
                "role_closure",
                "role_hierarchy",
                "role_permissions",
                "roles",
                "rooms",
                "school_profiles",
                "session_active_roles",
                "sessions",
                "sod_constraints",
                "staff_profiles",
                "students",
                "subjects",
                "tenant_domains",
                "tenant_settings",
                "user_role_assignments",
                "users",
            ])
        );
        let platform = parse_table_list(
            &std::fs::read_to_string(root.join("tests/isolation/platform-tables.txt"))
                .expect("platform-tables"),
        );
        // Tabel platform dengan kolom tenant_id dikecualikan dari suite isolasi (BE §5.5).
        for table in [
            "tenant_domains",
            "jobs",
            "job_schedules",
            "platform_audit_logs",
            "impersonation_sessions",
        ] {
            assert!(platform.contains(table), "{table}");
        }
    }
}
