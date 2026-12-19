-- Pernyataan soal Benar/Salah Majemuk per tenant A dan B; soalnya dari question_options.sql yang
-- berjalan lebih dulu (urut nama). Data sintetis.
INSERT INTO question_statements (tenant_id, id, question_id, sort_order, content, is_true) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000265a1', '0193a000-0000-7000-8000-0000000263a2', 1, '"Rajin" adalah kata sifat', true),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000265b1', '0193a000-0000-7000-8000-0000000263b2', 1, '"Lari" adalah kata benda', false);
