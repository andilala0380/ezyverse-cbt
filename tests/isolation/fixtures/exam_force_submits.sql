-- Satu paksa kumpul per tenant A dan B untuk peserta exam_focus_indicators.sql (berjalan lebih
-- dulu, urut nama). Pelakunya sistem, sehingga tidak bergantung pada users.sql. Data sintetis.
INSERT INTO exam_force_submits (tenant_id, id, exam_id, participant_id, actor_type, previous_status, reason) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000360a1',
     '0193a000-0000-7000-8000-0000000270a3', '0193a000-0000-7000-8000-0000000280a3',
     'system', 'berlangsung', 'time_over'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000360b1',
     '0193a000-0000-7000-8000-0000000270b3', '0193a000-0000-7000-8000-0000000280b3',
     'system', 'berlangsung', 'time_over');
