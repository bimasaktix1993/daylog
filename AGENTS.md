# AGENTS.md — Engineering & TDD Guidelines for `wardix/daylog`

Dokumen ini adalah panduan kerja wajib bagi seluruh AI coding agent (Claude Code, Codex, Gemini CLI, Cursor, Aider, dll.) yang berkontribusi pada repositori **Daylog**.

## 1. Source of Truth

Sebelum menulis test atau kode, selalu rujuk dokumen berikut:
- **Spesifikasi Produk & Requirement:** `PRD.md` (atau versi modular di `docs/01-overview-and-modules.md` s.d. `docs/04-roadmap-risks-review.md`)
- **Keputusan Arsitektur & Tech Stack:** `docs/adr/0001-tech-stack.md`

Setiap perubahan kode harus dapat ditelusuri ke minimal satu **Requirement ID (`FR-*`)**, **Business Rule (`BR-*`)**, atau **Edge Case (PRD Bagian 23)**.

## 2. Arsitektur & Batasan Workspace

- **Deployment:** Single-tenant per instalasi (tanpa `tenant_id` di seluruh tabel).
- **Backend (Rust Cargo Workspace):**
  - `crates/daylog-core/` — Domain models, business rules, RBAC engine, Fisher–Yates (`ChaCha8Rng`), sanitasi HTML (`ammonia`), error types.
  - `crates/daylog-db/` — Repositori `sqlx` + PostgreSQL migrations (`migrations/`).
  - `crates/daylog-integrations/` — Konektor Nusawork, AI Gateway (`AiProvider`), Data Integration API & webhook verifier.
  - `crates/daylog-server/` — Binary `axum` + background worker `apalis` (`apalis-sql` di PostgreSQL, tanpa Redis di MVP) + (Phase 3) MCP Server (`rmcp`).
- **Frontend (`web/`):** Vite + React + TypeScript + Tailwind CSS + TanStack Query + TipTap. **Di-build terpisah (`web/dist`)** — jangan pernah meng-embed frontend ke binary Rust (`rust-embed` dilarang).
- **Kontrak API:** Ekspor OpenAPI 3.1 dari `utoipa` di backend dan generate tipe TypeScript di `web/` via `openapi-typescript`.

## 3. Wajib TDD (Red → Green → Refactor)

Seluruh perubahan fungsional dan perbaikan bug **wajib** mengikuti siklus TDD berikut secara ketat:

1. **RED — Tulis Test Lebih Dulu:**
   - Identifikasi `FR-*`, `BR-*`, dan skenario *happy path*, *negative path*, serta *edge case* terkait.
   - Tulis test sebelum menulis kode implementasi.
   - Jalankan test dan **verifikasi bahwa test gagal dengan alasan yang benar** (assertion gagal atau perilaku belum ada, bukan sekadar typo sintaks).
2. **GREEN — Implementasi Minimal:**
   - Tulis kode produksi seminimal mungkin agar seluruh test lulus.
   - Jangan menambahkan fitur spekulatif di luar cakupan task/issue.
3. **REFACTOR — Rapikan dengan Test Hijau:**
   - Bersihkan duplikasi, perbaiki penamaan, dan optimalkan query sambil menjaga seluruh test tetap hijau.

### Larangan Keras TDD
- **Dilarang** menulis implementasi penuh terlebih dahulu lalu baru menambahkan test di akhir.
- **Dilarang** mengubah, menghapus, atau melemahkan *assertion* pada test yang sudah disepakati hanya agar kode yang bermasalah bisa lulus.
- **Dilarang** menonaktifkan test dengan `#[ignore]`, `.skip()`, atau mock palsu yang melewati logika nyata.
- **Dilarang** menyatakan tugas selesai sebelum seluruh perintah verifikasi pada Bagian 6 lulus tanpa error maupun warning.

## 4. Strategi Pengujian per Lapisan

| Lapisan | Jenis Test & Tooling | Fokus Wajib |
|---|---|---|
| `crates/daylog-core` | Pure Unit Tests (`cargo test`) | Aturan `BR-001..012`, evaluasi RBAC + scope, rumus kepatuhan (`BR-005` mengecualikan cuti/libur/off & aktivitas integrasi), determinisme Fisher–Yates (`ChaCha8Rng`), sanitasi HTML (`ammonia`) |
| `crates/daylog-db` & `crates/daylog-server` | Integration Tests dengan PostgreSQL nyata (`#[sqlx::test]`) | Uniqueness `(user_id, entry_date)`, *optimistic concurrency control* (`409 Conflict`), penguncian H+1, idempotency `(integration_source_id, external_id)`, verifikasi webhook HMAC, penegakan RBAC lintas cabang pada API/Search/Comparator/Export |
| `crates/daylog-integrations` | HTTP Mock Tests (`wiremock`) | Sinkronisasi Nusawork, Google OIDC (`hd` & `email_verified`), AI Gateway (*masking*, timeout, fallback `503` saat layanan eksternal *down*) |
| `web/` | Component & Hook Tests (`Vitest` + React Testing Library + `MSW`) | Autosave, *offline/401 local draft recovery*, dialog konflik versi, rendering 8 status sel Comparator Screen, label *"Dihasilkan AI"* |
| End-to-End | `Playwright` | Alur kritis: login, isi & recovery draft, briefing Comparator dengan URL seed + RBAC |

## 5. Guardrail Keamanan & Domain (Non-Negotiable)

- **Identitas & Autentikasi:**
  - Nusawork hanya sebagai *source of truth* kepegawaian/struktur/cuti/presensi — **tidak ada autentikasi password ke Nusawork dan tidak ada penyimpanan password Nusawork**.
  - Login hanya lewat Google SSO (wajib cek `email_verified=true` dan klaim `hd`) serta lokal NIK + password (Argon2id).
  - User nonaktif di Nusawork wajib ditolak di semua metode login dan seluruh sesinya dicabut.
- **Otorisasi:**
  - Terapkan *deny by default* dan *least privilege* di sisi server untuk UI, API, Search, Comparator, Export, lampiran, AI *pre-retrieval*, dan MCP.
  - Administrator sistem **tidak otomatis** berhak membaca isi diary pegawai.
  - Atasan baru melihat riwayat historis bawahan; atasan lama langsung kehilangan akses saat perpindahan efektif.
- **Aktivitas Eksternal & Akun Semu:**
  - Dilarang membuat akun pegawai semu (seperti `"G12"`). Aktivitas tanpa individu wajib masuk `activity_items` dengan `team_id`/`branch_id`.
  - Aktivitas integrasi yang disembunyikan pegawai tetap terlihat oleh atasan dengan penanda status.
- **Privasi & Logging:**
  - Dilarang mencatat password, token OAuth, API key, webhook secret, atau PII mentah sensitif pada log aplikasi maupun *error trace*.
- **AI Governance:**
  - Seluruh output AI wajib berlabel *"Dihasilkan AI"*, tidak boleh *auto-publish* tanpa konfirmasi pengguna, dan dilarang menghasilkan skor kinerja/disipliner tunggal.

## 6. Perintah Verifikasi Sebelum Selesai / Commit

Setiap perubahan harus lulus seluruh pemeriksaan yang relevan pada lapisan yang disentuh:

```bash
# Backend (Rust)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Frontend (Vite + React + TypeScript)
cd web
npm run typecheck
npm run lint
npm test
npm run build
```

## 7. Konvensi Git & PR

- Gunakan *Conventional Commits* (`feat:`, `fix:`, `test:`, `refactor:`, `docs:`, `chore:`) dengan referensi ID PRD bila relevan, misalnya: `feat(diary): enforce optimistic version check on update (FR-DIARY-003)`.
- Kerjakan perubahan dalam *vertical slice* kecil (1 issue = 1 cakupan fokus) agar test mudah ditinjau sebelum dan sesudah implementasi.
