-- Satu teguran per tenant A dan B untuk peserta exam_participants.sql (berjalan lebih dulu, urut
-- nama). Pelakunya akun di berkas itu, karena users.sql berjalan sesudahnya. Data sintetis.
INSERT INTO exam_warnings (tenant_id, id, exam_id, participant_id, message, created_by) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000350a1',
     '0193a000-0000-7000-8000-0000000270a3', '0193a000-0000-7000-8000-0000000271a3',
     'Teguran sintetis A.', '0193a000-0000-7000-8000-0000000271a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000350b1',
     '0193a000-0000-7000-8000-0000000270b3', '0193a000-0000-7000-8000-0000000271b3',
     'Teguran sintetis B.', '0193a000-0000-7000-8000-0000000271b1');
