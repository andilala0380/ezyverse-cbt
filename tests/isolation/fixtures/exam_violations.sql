-- Satu pelanggaran per tenant A dan B untuk peserta exam_participants.sql (berjalan lebih dulu,
-- urut nama). Data sintetis.
INSERT INTO exam_violations (tenant_id, id, exam_id, participant_id, client_event_id, type,
                             occurred_at) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000281a1',
     '0193a000-0000-7000-8000-0000000270a3', '0193a000-0000-7000-8000-0000000271a3',
     '0193a000-0000-7000-8000-0000000281a2', 'tab_hidden', now()),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000281b1',
     '0193a000-0000-7000-8000-0000000270b3', '0193a000-0000-7000-8000-0000000271b3',
     '0193a000-0000-7000-8000-0000000281b2', 'fullscreen_exit', now());
