-- Mencabut izin peran lewat PUT /admin/access/roles/:id/permissions (F0-28; Q-055, Q-094).
-- Izin terkunci tidak pernah dicabut; aturan itu ditegakkan aplikasi dalam transaksi yang sama.
GRANT DELETE ON role_permissions TO ezcbt_app;
