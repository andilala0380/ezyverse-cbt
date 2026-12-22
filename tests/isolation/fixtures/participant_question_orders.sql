-- Satu baris urutan per peserta tenant A dan B (exam_participants.sql) untuk soal uraian
-- exam_questions.sql; keduanya berjalan lebih dulu (urut nama). Data sintetis.
INSERT INTO participant_question_orders (tenant_id, participant_id, question_id, position, option_ids, pair_ids) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000271a3',
     '0193a000-0000-7000-8000-0000000269a3', 1, '{}', '{}'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000271b3',
     '0193a000-0000-7000-8000-0000000269b3', 1, '{}', '{}');
