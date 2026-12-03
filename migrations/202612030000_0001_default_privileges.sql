-- Hak bawaan tertutup (BE §5.1, Q-019): objek baru milik ezcbt_owner tidak memberi hak apa pun
-- kepada PUBLIC. Setiap migrasi memberi GRANT eksplisit per role; GRANT yang terlupa menghasilkan
-- "permission denied", bukan akses yang tidak disengaja.
ALTER DEFAULT PRIVILEGES FOR ROLE ezcbt_owner REVOKE ALL ON TABLES FROM PUBLIC;
ALTER DEFAULT PRIVILEGES FOR ROLE ezcbt_owner REVOKE ALL ON SEQUENCES FROM PUBLIC;
ALTER DEFAULT PRIVILEGES FOR ROLE ezcbt_owner REVOKE ALL ON FUNCTIONS FROM PUBLIC;
