-- Penanda baca satu akun per tenant A dan B; akunnya dari exam_participants.sql (berjalan lebih
-- dulu, urut nama), karena users.sql berjalan sesudahnya. Data sintetis.
INSERT INTO notification_reads (tenant_id, user_id, read_through) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000271a1',
     '0193a000-0000-7000-8000-0000000360a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000271b1',
     '0193a000-0000-7000-8000-0000000360b1');
