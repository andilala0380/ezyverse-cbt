-- Satu notifikasi per tenant A dan B untuk peserta exam_participants.sql (berjalan lebih dulu, urut
-- nama). Data sintetis.
INSERT INTO notifications (tenant_id, id, kind, exam_id, participant_id, data) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000360a1', 'violation',
     '0193a000-0000-7000-8000-0000000270a3', '0193a000-0000-7000-8000-0000000271a3', '{}'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000360b1', 'violation',
     '0193a000-0000-7000-8000-0000000270b3', '0193a000-0000-7000-8000-0000000271b3', '{}');
