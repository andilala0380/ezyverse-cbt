-- Jadwal sesi ujian per tenant A dan B: ujian dari exam_classes.sql dan sesi dari
-- exam_session_slots.sql, keduanya berjalan lebih dulu (urut nama). Data sintetis.
INSERT INTO exam_session_windows (tenant_id, exam_id, session_slot_id, starts_at, ends_at) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000270a3', '0193a000-0000-7000-8000-0000000200a1',
     '2027-01-11 07:30:00+07', '2027-01-11 08:30:00+07'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000270b3', '0193a000-0000-7000-8000-0000000201b1',
     '2027-01-12 10:00:00+07', '2027-01-12 11:00:00+07');
