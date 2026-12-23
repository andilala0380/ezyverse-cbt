-- Kunci paket soal (PRD QB-12, LOGIC-007; Q-135 opsi a).
--
-- Paket terkunci bila ada ujian dengan paket itu, termasuk ujian yang sudah dihapus, yang punya
-- peserta dengan `started_at` terisi (pernah mulai; tidak dikosongkan Keluarkan atau selesai).
-- Kunci permanen. Satu definisi ini dipakai adapter untuk menolak mutasi soal dan wacana
-- `package_locked` dan untuk `locked` di respons paket.
--
-- SECURITY INVOKER (bawaan): RLS tenant tetap berlaku pada `exams` dan `exam_participants`.

CREATE FUNCTION question_package_locked(p_tenant uuid, p_package uuid)
RETURNS boolean
LANGUAGE sql
STABLE
SET search_path = pg_catalog, pg_temp
AS $$
    SELECT EXISTS (
        SELECT 1
          FROM public.exams e
          JOIN public.exam_participants p ON p.tenant_id = e.tenant_id AND p.exam_id = e.id
         WHERE e.tenant_id = p_tenant
           AND e.package_id = p_package
           AND p.started_at IS NOT NULL
    )
$$;

REVOKE ALL ON FUNCTION question_package_locked(uuid, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION question_package_locked(uuid, uuid) TO ezcbt_app;

-- Ujian yang sudah dihapus ikut dihitung, jadi indeks paket ujian tidak lagi parsial.
DROP INDEX exams_package_idx;
CREATE INDEX exams_package_idx ON exams (tenant_id, package_id);
