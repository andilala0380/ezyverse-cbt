-- Satu jawaban per tenant A dan B untuk soal participant_question_orders.sql. Berkas itu berjalan
-- sesudah ini (urut nama), jadi pemeriksaan kunci asing dimatikan selama sisipan ini saja.
-- Data sintetis.
SET session_replication_role = replica;
INSERT INTO answers (tenant_id, participant_id, question_id, created_at, value, version) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000271a3',
     '0193a000-0000-7000-8000-0000000269a3', now(), '"Jawaban sintetis A"', 1),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000271b3',
     '0193a000-0000-7000-8000-0000000269b3', now(), '"Jawaban sintetis B"', 1);
RESET session_replication_role;
