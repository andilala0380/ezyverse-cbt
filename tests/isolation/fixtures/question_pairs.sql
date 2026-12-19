-- Pasangan soal Menjodohkan per tenant A dan B; soalnya dari question_options.sql yang berjalan
-- lebih dulu (urut nama). Data sintetis.
INSERT INTO question_pairs (tenant_id, id, question_id, sort_order, left_content, right_content) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000266a1', '0193a000-0000-7000-8000-0000000263a3', 1, 'Besar', 'Kecil'),
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000266a2', '0193a000-0000-7000-8000-0000000263a3', 2, 'Panjang', 'Pendek'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000266b1', '0193a000-0000-7000-8000-0000000263b3', 1, 'Indah', 'Elok'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000266b2', '0193a000-0000-7000-8000-0000000263b3', 2, 'Cepat', 'Lekas');
