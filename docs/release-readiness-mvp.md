# MVP Release Readiness & PITR Backup Drill Runbook (PRD Bag. 31)

## Checklist 5 Kriteria Release Readiness (PRD Bag. 31)

| # | Kriteria | Bukti & Artefak | Status |
|---|---|---|---|
| 1 | **Kelengkapan Fungsional & QA** (`P0` MVP, edge cases kritis, 0 Critical/Blocker) | Unit/integration test Rust (`daylog-core`, `daylog-server`), Vitest+RTL+MSW (`web/` 11/11), dan Playwright E2E (`web/e2e/mvp-critical-flows.spec.ts`) untuk `US-01..05` & Edge Cases Bag. 23 | Siap verifikasi staging |
| 2 | **Keamanan & Otorisasi** (XSS, CSRF, IDOR, TLS, Google `hd`, pemisahan Admin, RBAC pre-filter) | `crates/daylog-core/src/security.rs`, `security_idor_rbac_regression.rs`, `docs/security-audit-mvp.md`, `deploy/nginx/daylog.conf`, `deploy/caddy/Caddyfile` | Lulus audit internal |
| 3 | **Performa & Reliabilitas** (200–400 concurrent users: simpan ≤ 400 ms, Comparator ≤ 1,5 s P95; PITR RPO ≤ 15 m, RTO ≤ 2 j) | `scripts/load-test/k6-mvp-peak.js`, `scripts/backup/pitr-backup.sh`, `scripts/backup/pitr-restore-drill.sh` | Siap dijalankan di staging |
| 4 | **Kesiapan Integrasi & Observability** (Nusawork, OpenAPI 3.1, Sales/Engineer, alerting) | Endpoint Nusawork & Integration API (`daylog-server`), unit `deploy/systemd/daylog-server.service` | Siap monitoring produksi |
| 5 | **Kepatuhan & Kesiapan Pengguna** (persetujuan Legal/DPO AI + pilot 1–2 tim) | Feature flag AI di Admin Settings (`ai_enabled`), label `"Dihasilkan AI"`, dan alur pilot Helpdesk/Sales | Menunggu sign-off Legal/DPO & pilot |

## Prosedur Uji Backup & Restore PITR PostgreSQL

### Prasyarat PostgreSQL (`postgresql.conf`)
```ini
wal_level = replica
archive_mode = on
archive_command = 'test ! -f /var/backups/daylog/wal/%f && cp %p /var/backups/daylog/wal/%f'
archive_timeout = 300
```
(`archive_timeout = 300` memastikan WAL diarsipkan maksimal tiap 5 menit sehingga target **RPO ≤ 15 menit** terpenuhi.)

### 1. Menjalankan Backup Harian Terenkripsi (AES-256)
```bash
chmod +x scripts/backup/pitr-backup.sh scripts/backup/pitr-restore-drill.sh
./scripts/backup/pitr-backup.sh
```

### 2. Menjalankan Simulasi Restore PITR (Target RTO ≤ 2 Jam)
```bash
./scripts/backup/pitr-restore-drill.sh \
  /var/backups/daylog/base/daylog-base-20261218T000000Z.tar.gz.enc \
  "2026-12-18 09:15:00+00"
```
Skrip memverifikasi checksum SHA-256, mendekripsi base backup, memutar ulang WAL hingga `recovery_target_time`, mengecek jumlah baris `diary_entries` & `audit_logs`, dan gagal otomatis jika durasi melebihi 7.200 detik (2 jam).
