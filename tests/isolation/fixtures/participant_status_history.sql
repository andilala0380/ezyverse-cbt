-- Jejak status peserta exam_participants.sql per tenant A dan B (berjalan lebih dulu, urut nama);
-- pelaku pengguna dari exam_participants.sql dan exam_classes.sql. Data sintetis.
INSERT INTO participant_status_history (tenant_id, id, participant_id, from_status, to_status, event,
                                        actor_type, actor_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000272a1',
     '0193a000-0000-7000-8000-0000000271a3', 'terjadwal', 'berlangsung', 'start', 'user',
     '0193a000-0000-7000-8000-0000000271a1'),
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000272a2',
     '0193a000-0000-7000-8000-0000000271a3', 'berlangsung', 'selesai', 'auto_submit', 'system', NULL),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000272b1',
     '0193a000-0000-7000-8000-0000000271b3', 'berlangsung', 'terjadwal', 'kick', 'user',
     '0193a000-0000-7000-8000-0000000262b1');
