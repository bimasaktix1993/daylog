# Daylog MVP Load Test (PRD Bagian 15.3)

Menguji beban puncak **200–400 concurrent users** (jam briefing pagi 08:30–10:00 WIB dan sore 16:30–17:30 WIB).

## Target SLA (P95)
- Simpan / autosave diary (`PUT /api/v1/diaries/{date}`): **≤ 400 ms**
- Comparator Screen 20 anggota × 8 hari (`GET /api/v1/comparator?days=8&limit=20&seed=42`): **≤ 1,5 detik**
- Error rate (`http_req_failed`): **< 1%**

## Cara Menjalankan
```bash
k6 run \
  -e DAYLOG_BASE_URL=https://staging.daylog.internal \
  -e DAYLOG_SESSION_COOKIE="daylog_session=<token_staging>" \
  scripts/load-test/k6-mvp-peak.js
```
