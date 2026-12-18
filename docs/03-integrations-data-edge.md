# Product Requirements Document (PRD) — Daylog (Bagian 17–24)

## 17. MCP Integration

Server **Model Context Protocol (MCP)** dijadwalkan pada **Phase 3** agar asisten AI eksternal (seperti Claude) dapat membaca dan membantu pengelolaan diary atas nama pengguna yang memberikan otorisasi eksplisit. `[Recommendation]`

### 17.1. Arsitektur Keamanan & Otorisasi MCP `[Confirmed Requirement]`
- **Autentikasi OAuth 2.1 per Pengguna:** Menggunakan OAuth 2.1 dengan PKCE sesuai spesifikasi otorisasi MCP yang berlaku. Tidak ada API key global untuk MCP.
- **Token Lifecycle & Revocation:** *Access token* berumur pendek (rekomendasi 15–60 menit) dengan *refresh token rotation*. Pengguna dapat mencabut koneksi klien MCP kapan saja di Pengaturan Pribadi; pencabutan juga berjalan otomatis saat akun dinonaktifkan.
- **Least Privilege & Permission Scopes:** Klien MCP hanya meminta scope minimum yang disetujui pengguna (`diary:read_own`, `diary:write_own`, `diary:read_team`, `activity:read`, `ai:summarize`), dan tetap dibatasi oleh RBAC + *data scope* aktual pengguna di server.
- **Konkurensi & Proteksi Operasi Tulis:** Seluruh operasi tulis (`create`/`update`) mewajibkan parameter `expected_version` atau `idempotency_key` untuk mencegah duplikasi dan penimpaan. Secara default, aksi tulis dari MCP hanya menyimpan ke status `Draft` atau memerlukan konfirmasi eksplisit dari klien sebelum mempublikasikan (`publish`). `[Recommendation]`
- **Rate Limit & Audit:** Dibatasi per pengguna dan per klien MCP (misal 60 permintaan/menit); setiap pemanggilan tool dicatat pada *MCP Invocation Log* (user, klien, tool, status, timestamp).

### 17.2. Daftar Usulan MCP Tools

| Tool Name | Deskripsi | Input Utama | Output Utama | Required Scope | Operasi | Validasi & Konfirmasi | Error Handling |
|---|---|---|---|---|---|---|---|
| `get_my_diary` | Membaca diary pribadi pada tanggal atau rentang tertentu | `date` atau `start_date`, `end_date` | Daftar entri (status, versi, konten, timestamp) | `diary:read_own` | Read-only | Validasi format tanggal & kepemilikan | `400` tanggal invalid, `404` belum ada entri |
| `create_diary_entry` | Membuat entri diary baru untuk tanggal terkait | `entry_date`, `content`, `mode` (`draft`/`publish`), `idempotency_key` | `entry_id`, `version`, `status` | `diary:write_own` | Write | Cek `BR-001` (belum ada entri) & batas backdate; `publish` wajib konfirmasi pengguna | `409` entri sudah ada, `422` melewati batas waktu |
| `update_diary_entry` | Memperbarui diary pribadi yang belum `Locked` | `entry_date`, `content`, `expected_version`, `mode` | `entry_id`, `new_version`, `status` | `diary:write_own` | Write | Cek `expected_version` & status belum `Locked`; perubahan `Published` wajib konfirmasi | `409` konflik versi, `423` entri terkunci |
| `get_team_diaries` | Membaca diary tim dalam cakupan akses pengguna | `team_id`/`branch_id`, `start_date`, `end_date` | Daftar entri `Published`/`Locked` + status cuti/kosong | `diary:read_team` | Read-only | Filter RBAC ketat; tidak pernah mengembalikan `Draft` orang lain | `403` di luar cakupan akses |
| `search_diaries` | Mencari diary berdasarkan kata kunci dan filter | `query`, `filters` (tanggal, pegawai, tag) | Cuplikan entri & metadata sesuai hak akses | `diary:read_own` atau `diary:read_team` | Read-only | Terapkan filter RBAC sebelum kueri indeks | `400` query kosong, `429` rate limit |
| `get_integrated_activities` | Mengambil daftar *Activity Items* terintegrasi pada tanggal tertentu | `date`, `include_hidden` (boolean, default false) | Daftar aktivitas (sumber, judul, waktu, URL) | `activity:read` | Read-only | Hanya data milik sendiri atau tim sesuai scope | `403` akses ditolak |
| `summarize_diaries` | Membuat ringkasan AI terhadap diary pribadi/tim sesuai izin | `scope` (`own`/`team`), `target_id`, `start_date`, `end_date` | Ringkasan berlabel AI + daftar sitasi entri sumber | `ai:summarize` | Read-only | Cek kuota AI & RBAC pre-retrieval | `429` kuota habis, `503` layanan AI tidak tersedia |

## 18. Voice Input

Fitur pengisian catatan melalui suara dijadwalkan pada **Phase 2** untuk mempercepat pencatatan harian, terutama bagi pegawai mobile/lapangan (seperti Sales dan Engineer). `[Recommendation]`

- **Kapabilitas Bahasa & Platform:** Mendukung *Speech-to-Text* (STT) **Bahasa Indonesia** yang tangguh terhadap *code-switching* istilah teknis Bahasa Inggris (misal *deploy, ticket, follow-up, pipeline, bug fix*) pada web desktop dan mobile browser. `[Confirmed Requirement]`
- **Pengalaman Pengguna & Fallback:** Menampilkan indikator perekaman aktif (gelombang audio & timer) serta status transkripsi. Jika izin mikrofon ditolak, tampilkan panduan mengaktifkan izin browser bersama tombol kembali ke input teks. Jika koneksi terputus atau transkripsi gagal, audio sementara di browser tidak langsung hilang sehingga pengguna dapat mencoba kirim ulang atau langsung beralih ke ketik manual. `[Confirmed Requirement]`
- **Preview & AI Polish:** Hasil transkripsi selalu masuk ke area preview agar dapat disunting pengguna atau dirapikan melalui **AI Writing Assistant** sebelum dimasukkan ke editor diary. `[Confirmed Requirement]`
- **Rekomendasi Batas Teknis, Privasi & Biaya `[Recommendation]`:**
  - **Durasi maksimum:** 3 menit per sesi rekaman (pengguna dapat menambahkan beberapa klip ke diary yang sama).
  - **Format audio:** `WebM/Opus` (desktop/Android) atau `M4A/AAC` (iOS Safari) dengan bitrate 32–64 kbps untuk efisiensi unggah di jaringan seluler.
  - **Retensi & Minimisasi Audio:** Audio asli **tidak disimpan secara permanen**; file audio sementara dihapus segera setelah teks transkripsi dikembalikan (maksimal TTL 5 menit bila diproses asinkron).
  - **Persetujuan & Kontrol Biaya:** Meminta persetujuan eksplisit pengguna pada penggunaan pertama (menjelaskan pemrosesan audio oleh layanan STT) dan menerapkan kuota durasi harian per pengguna (misal 15 menit/hari) yang dapat diatur Admin.

## 19. External Data Integration

*Data Integration API* (MVP untuk Push/Webhook/Batch; Phase 2 untuk Scheduled Pull Connector) menggantikan seluruh mekanisme penulisan langsung ke database dan akun semu sistem IS lama. `[Confirmed Requirement]`

### 19.1. Model Data Aktivitas & Tampilan
Aktivitas dari sistem eksternal (CRM, Helpdesk, Work Order, Laporan Engineer, HRIS, Kalender, Git, Jira) disimpan terpisah sebagai **`activity_items`** (bukan ditempel langsung ke teks diary), mencakup: `id`, `integration_source_id`, `external_id`, `user_id` (nullable bila milik tim/cabang), `team_id` / `branch_id` (untuk *Team/Branch Activity*), `activity_type`, `title`, `description`, `activity_timestamp`, `received_timestamp`, `source_url`, `status`, dan `metadata` (JSON). `[Confirmed Requirement]`

- **Aksi Pegawai:** Melihat aktivitas pada tanggal terkait, menarik ringkasannya ke editor diary, menambahkan komentar/konteks (disimpan di kolom catatan terpisah agar data asli sumber tidak berubah), memakai sebagai bahan draft AI, atau menyembunyikan dari tampilan umum.
- **Visibilitas Item Tersembunyi:** Aktivitas yang disembunyikan pegawai tetap terlihat oleh atasan yang berwenang dengan penanda visual *"Disembunyikan oleh pegawai"*. `[Confirmed Requirement]`
- **Aktivitas Tim/Cabang & Panel Konteks Sales:** Aktivitas tanpa pemilik individual dipetakan ke `team_id`/`branch_id` dan tampil pada baris khusus di Comparator Screen. Untuk tim Sales, data prospek baru, log aktivitas, dan rencana kunjungan/telepon 1 minggu ke depan ditampilkan pada panel konteks eksternal (*read-only*) di samping editor diary. `[Confirmed Requirement]`

### 19.2. Mekanisme, Identity Mapping, & Reliabilitas `[Confirmed Requirement]`
- **Mekanisme & Keamanan:** Mendukung REST API Push, Incoming Webhook (wajib verifikasi signature HMAC-SHA256 + timestamp anti-replay 5 menit), Batch Ingestion (maks 100 item/request), dan Scheduled Pull Connector (Phase 2). Setiap sumber integrasi memiliki API Key atau OAuth2 `client_credentials` dengan scope terbatas pada sumbernya sendiri.
- **Identity Mapping:** Pemetaan berurutan berdasarkan `external_user_id` (prioritas utama), `NIK`, atau `email`. Jika pegawai tidak ditemukan, terjadi identitas ganda/konflik, atau pegawai sudah nonaktif, event dimasukkan ke **Admin Review Queue** tanpa menggagalkan batch lain. Jika payload menandai cakupan tim/cabang tanpa individu, event masuk sebagai *Team/Branch Activity*.
- **Konsistensi & Data Terlambat:** Menegakkan keunikan `(integration_source_id, external_id)` dan header `Idempotency-Key`. Pembaruan (*upsert*) dan penghapusan lunak (*soft-delete*) dari sistem sumber diperbarui secara aman dengan membandingkan versi/timestamp agar data *out-of-order* tidak menimpa versi lebih baru. Jika aktivitas datang terlambat untuk tanggal yang diary-nya sudah `Published` atau `Locked`, sistem tetap melampirkan *Activity Item* pada tanggal `activity_date` dengan penanda *"Diterima terlambat pada [received_timestamp]"* tanpa membuka kunci teks diary manual.
- **Administrasi Integrasi:** Halaman Admin menyediakan pendaftaran sumber baru, pengaturan mapping, rotasi/pencabutan kredensial (mendukung *grace period* dual-key saat rotasi), status kesehatan, log sukses/gagal, fitur **Replay** event gagal, dan sakelar nonaktif sementara.

### 19.3. High-Level API Specification (OpenAPI 3.1)
Dokumentasi lengkap disediakan otomatis dalam format **OpenAPI 3.1**. Endpoint inti:
- `POST /api/v1/integrations/activities` — Kirim satu atau batch *Activity Items* (upsert idempoten).
- `PATCH /api/v1/integrations/activities/{external_id}` — Perbarui status/detail aktivitas sumber.
- `DELETE /api/v1/integrations/activities/{external_id}` — Tandai aktivitas sumber sebagai dibatalkan/dihapus.
- `POST /api/v1/integrations/webhooks/{source_slug}` — Terima webhook masuk bertanda tangan HMAC.
- `GET /api/v1/integrations/context/sales/{nik}?days_ahead=7` — (Internal/Connector) Mengambil panel konteks rencana Sales 7 hari ke depan. `[Recommendation]`

**Contoh Request (`POST /api/v1/integrations/activities`):**
```json
{
  "activities": [
    {
      "external_id": "TKT-2026-88412",
      "employee_ref": { "nik": "20210451" },
      "activity_type": "helpdesk_ticket_resolved",
      "title": "Perbaikan koneksi fiber pelanggan korporat #88412",
      "description": "Penggantian patch cord dan verifikasi redaman normal.",
      "activity_timestamp": "2026-12-18T09:15:00+07:00",
      "source_url": "https://helpdesk.internal/tickets/88412",
      "status": "completed",
      "metadata": { "branch_code": "MDN", "priority": "high" }
    }
  ]
}
```

**Contoh Response Sukses (`202 Accepted` / `200 OK`):**
```json
{
  "batch_id": "evt_01JF9X8K2M",
  "processed": 1,
  "queued_for_mapping": 0,
  "failed": 0,
  "results": [
    { "external_id": "TKT-2026-88412", "internal_id": "act_01JF9X8K3P", "status": "upserted" }
  ]
}
```

**Contoh Error Response (`422 Unprocessable Entity`):**
```json
{
  "error": {
    "code": "SCHEMA_VALIDATION_FAILED",
    "message": "Field activity_timestamp wajib menyertakan offset zona waktu (ISO-8601).",
    "request_id": "req_99182ab"
  }
}
```

### 19.4. Batas Tanggung Jawab: Data Integration API vs. MCP `[Confirmed Requirement]`

| Aspek | Data Integration API | MCP Server |
|---|---|---|
| Aktor Utama | Sistem eksternal (*machine-to-machine*: CRM, Helpdesk, Git, Jira) | Asisten AI eksternal (*user-delegated*: Claude, dsb.) |
| Autentikasi | API Key / OAuth2 `client_credentials` per integrasi | OAuth 2.1 per pengguna dengan scope RBAC pengguna |
| Data Target | Entitas terpisah `activity_items` & panel konteks eksternal | Membaca/menulis `diary_entries`, mencari, & meringkas |
| Tujuan Utama | Otomatisasi ingesti bukti aktivitas kerja secara massal/terjadwal | Interaksi percakapan personal atas nama pegawai/atasan |

## 20. Identity & Authentication Management

Sistem memisahkan secara tegas antara **Source of Truth Kepegawaian**, **User Provisioning**, **Organization Synchronization**, **Authentication**, **Identity Linking**, **Authorization**, dan **Account Lifecycle Management**. `[Confirmed Requirement]`

### 20.1. Mode 1 — Nusawork HRIS Integration (MVP)
- **Peran Nusawork:** Murni sebagai *source of truth* data pegawai, cabang, departemen, jabatan, hierarki atasan, jadwal cuti, dan presensi. **Nusawork tidak digunakan untuk autentikasi login**, tidak ada verifikasi password grant ke Nusawork, dan tidak ada penyimpanan ulang password Nusawork di Daylog. Seluruh komunikasi API wajib menggunakan TLS dengan verifikasi sertifikat penuh. `[Confirmed Requirement]`
- **Integrasi & External Dependency:** Menggunakan token aplikasi OAuth2 `client_credentials` (`POST /auth/api/oauth/token`) untuk mengakses endpoint data (`/emp/api/v4.1/client/employee/all`, `/api/v2/requests/time-offs/schedule`, `/attendance/api/client/list-presence`, `/emp/api/v1.1/employee`). Kelengkapan payload, paginasi, batas rate, dan ketersediaan webhook dari Nusawork ditandai sebagai **`External Dependency`** yang wajib diverifikasi bersama tim Nusawork sebelum implementasi konektor.
- **Sinkronisasi & Lifecycle:** Sinkronisasi terjadwal (rekomendasi tiap 4–6 jam untuk profil/struktur dan tiap 1–2 jam untuk cuti/presensi) plus pemicu manual oleh Admin. Pemetaan menggunakan identifier eksternal stabil (seperti `user_uuid` / `employee_id` Nusawork, bukan nama string departemen). Pegawai yang berstatus keluar/nonaktif otomatis dinonaktifkan di Daylog dan seluruh sesi aktifnya dicabut. Bila Nusawork tidak dapat dijangkau, Daylog tetap beroperasi menggunakan data sinkronisasi terakhir dan mengirim alert ke Admin. `[Confirmed Requirement]`

### 20.2. Metode Autentikasi (Google Sign-In + Lokal NIK & Password) `[Confirmed Requirement]`
Kedua metode berikut dapat diaktifkan/dikonfigurasi Admin (termasuk opsi mewajibkan Google-only bagi unit tertentu):
1. **Google Sign-In (SSO — OAuth 2.0 / OIDC):**
   - Memvalidasi `email_verified = true` dan membatasi domain Google Workspace perusahaan melalui klaim `hd` (menolak akun Gmail pribadi kecuali secara eksplisit diizinkan Admin).
   - Menyimpan identitas tertaut pada `user_identities` menggunakan Google `sub` (stabil meski email berubah).
   - **Anti-Account Takeover:** Penautan akun otomatis hanya diizinkan pada email perusahaan terverifikasi yang cocok dengan pegawai aktif dari Nusawork; perubahan/penautan ulang akun memerlukan re-autentikasi.
2. **Lokal NIK + Password:**
   - Dikelola penuh di Daylog (hash Argon2id/bcrypt), tidak pernah dikirim ke Nusawork.
   - Login pertama pegawai baru menggunakan tautan aktivasi/reset password sekali pakai yang dikirim ke email terverifikasi (atau penetapan awal oleh Admin dengan paksa ganti password saat login pertama).
   - Mendukung reset password aman, MFA opsional (TOTP), dan kebijakan *lockout* sementara terhadap percobaan brute-force.
3. **Aturan Lintas Metode:** Pegawai yang berstatus nonaktif di Nusawork **ditolak login** baik lewat Google SSO maupun lokal NIK+password. Sistem mencegah pengguna menghapus metode login terakhirnya agar tidak terkunci (*lockout*).

### 20.3. Mode 2 (External IdP) & Mode 3 (Standalone) — Phase 2–3
- **Mode 3 — Standalone (Phase 2):** Beroperasi mandiri tanpa Nusawork. Admin mengundang pegawai via email, mengelola profil, role, tim, cabang, departemen, dan hierarki pelaporan secara langsung. Kebijakan default Google Sign-In pada Mode 3 direkomendasikan **invitation-only** (hanya email yang sudah diundang Admin dapat masuk) untuk mencegah akses tidak sah. `[Recommendation]`
- **Mode 2 — External Identity Provider (Phase 3):** Mendukung standar OIDC/SAML 2.0 untuk SSO serta SCIM 2.0 (atau REST/webhook alternatif) untuk provisioning, deprovisioning, dan *configurable attribute/group mapping*. `[Recommendation]`

### 20.4. Identity Mode Migration (Phase 3)
Setiap pegawai memiliki `user_id` internal permanen (UUID/ULID) yang terpisah dari `nik`, `email`, atau `external_id`. Jika suatu instalasi berpindah mode identitas (misal Standalone → Nusawork/IdP), migrasi dilakukan melalui wizard Admin dengan tahap: (1) *dry-run* pemetaan akun lama vs sumber baru, (2) penyelesaian konflik/duplikat secara eksplisit, (3) jendela pemeliharaan & pencabutan seluruh sesi aktif, (4) pembaruan tabel `user_identities` tanpa mengubah `user_id` agar 100% diary historis tetap utuh, serta (5) kemampuan *rollback* sebelum konfirmasi final. `[Recommendation]`

## 21. Conceptual Data Model & ERD

Model data berikut bersifat konseptual, *stack-agnostic*, dan dirancang untuk arsitektur **single-tenant per instalasi** (tanpa `tenant_id`, menggunakan `installation_settings`). Konvensi: nama entitas plural `snake_case`, atribut `snake_case`, surrogate key internal `id`, serta `created_at` dan `updated_at` pada seluruh entitas. `[Confirmed Requirement]`

### 21.1. Entitas Utama

| Entitas | Tujuan & Atribut Kunci | Source of Truth & Unique Constraint | Lifecycle / Retensi |
|---|---|---|---|
| `users` | Identitas internal pegawai (`id`, `nik`, `email`, `full_name`, `job_title`, `status`, `timezone`, `primary_branch_id`, `primary_dept_id`) | HRIS Nusawork (Mode 1) / Lokal (Mode 3); unik: `nik`, `email` | `active` → `inactive` (tidak hard-delete agar histori utuh) |
| `user_identities` | Pemetaan metode login & ID eksternal (`id`, `user_id`, `provider`, `provider_subject`, `password_hash`, `mfa_enabled`) | Daylog; unik: `(provider, provider_subject)` | Dicabut/dinonaktifkan saat unlink atau user keluar |
| `organizational_units` | Cabang, departemen, divisi (`id`, `external_id`, `type`, `name`, `parent_unit_id`) | HRIS Nusawork / Lokal; unik: `(type, external_id)` | Aktif / arsip |
| `reporting_relationships` | Hierarki atasan–bawahan & delegasi (`id`, `employee_id`, `manager_id`, `relationship_type`, `effective_from`, `effective_to`) | HRIS Nusawork + override/delegasi Admin | Historis disimpan untuk jejak transisi |
| `teams` & `team_memberships` | Grup kerja/briefing lintas fungsi (`team_id`, `user_id`, `team_role`) | Daylog; unik: `(team_id, user_id)` | Aktif / arsip |
| `user_roles` | Penetapan role & cakupan akses (`id`, `user_id`, `role_code`, `scope_type`, `scope_target_id`) | Daylog Admin; unik: `(user_id, role_code, scope_type, scope_target_id)` | Aktif / dicabut |
| `diary_entries` | Catatan harian pegawai (`id`, `user_id`, `entry_date`, `content_html`, `content_json`, `status`, `version`, `published_at`, `locked_at`) | Daylog; unik: `(user_id, entry_date)` | `draft` → `published` → `locked`; retensi 3–5 tahun |
| `diary_entry_versions` | Snapshot versi & audit perubahan konten (`id`, `diary_entry_id`, `version_number`, `content_snapshot`, `edited_by`, `edit_reason`) | Daylog; unik: `(diary_entry_id, version_number)` | Immutable (append-only) |
| `diary_templates` | Template struktur catatan per departemen (`id`, `org_unit_id`, `name`, `schema_json`, `is_default`) | Daylog Admin | Aktif / arsip |
| `activity_items` | Aktivitas kerja dari sistem eksternal (`id`, `integration_source_id`, `external_id`, `user_id`, `team_id`, `branch_id`, `activity_type`, `title`, `activity_date`, `activity_timestamp`, `received_timestamp`, `is_hidden_by_user`, `user_note`, `source_url`, `metadata`) | Sistem Eksternal; unik: `(integration_source_id, external_id)` | Aktif / soft-deleted oleh sumber |
| `integration_sources` & `integration_events` | Konfigurasi konektor, kredensial terenkripsi, log event masuk & antrean replay (`id`, `slug`, `auth_type`, `status`; `event_id`, `idempotency_key`, `payload_status`, `retry_count`) | Daylog Admin; unik: `slug`, `(source_id, idempotency_key)` | Log mentah 90 hari, ringkasan 1 tahun |
| `comments`, `reactions`, `attachments`, `tags` | Kolaborasi & pengayaan diary (`diary_entry_id`, `author_id`, `body`/`emoji`/`file_key`/`tag_name`) | Daylog | Mengikuti retensi `diary_entries` |
| `work_calendars` & `leave_records` | Hari libur, jadwal kerja, dan cuti pegawai (`calendar_date`, `is_holiday`; `user_id`, `leave_date`, `leave_type`, `status`) | HRIS Nusawork + Admin; unik: `(user_id, leave_date, leave_type)` | Sinkronisasi berkala |
| `ai_generations`, `mcp_authorizations`, `audit_logs`, `installation_settings` | Log penggunaan AI, otorisasi OAuth MCP, audit log keamanan/aktivitas, serta konfigurasi global instalasi | Daylog | `audit_logs` immutable 2–3 tahun |

### 21.2. Conceptual ERD (Mermaid)

```mermaid
erDiagram
    users ||--o{ user_identities : has
    users ||--o{ user_roles : assigned
    users ||--o{ team_memberships : joins
    teams ||--o{ team_memberships : contains
    organizational_units ||--o{ users : primary_unit
    users ||--o{ reporting_relationships : employee_or_manager
    users ||--o{ diary_entries : writes
    diary_entries ||--o{ diary_entry_versions : snapshots
    diary_entries ||--o{ comments : receives
    diary_entries ||--o{ attachments : includes
    integration_sources ||--o{ activity_items : ingests
    integration_sources ||--o{ integration_events : logs
    users |o--o{ activity_items : owns_optional
    teams |o--o{ activity_items : team_activity
    users ||--o{ leave_records : takes
    users ||--o{ ai_generations : triggers
    users ||--o{ mcp_authorizations : grants
```

## 22. Information Architecture

Struktur navigasi dirancang ringkas agar pengguna mencapai tugas harian (mengisi diary dan briefing) dalam maksimal 2 klik:
- **Navigasi Utama (Semua Pengguna):**
  1. **Daylog Hari Ini (*Today*):** Editor diary, template, *autosave*, panel *Activity Items*, panel konteks eksternal Sales (jika relevan), AI Writing Assistant, Voice Input (Phase 2).
  2. **Riwayat Saya (*My History*):** Daftar harian/mingguan pribadi, pencarian pribadi, riwayat versi, dan status kepatuhan pribadi.
  3. **Tim & Comparator (*Team Briefing*):**
     - **Comparator Screen** (matriks tanggal × anggota, mode presentasi, baris *Team/Branch Activity*, AI Summary/Comparator, ekspor PDF/Excel).
     - **Tampilan Mingguan Tim** & **Feed Aktivitas Tim**.
  4. **Pencarian (*Search & AI Q&A*):** Pencarian terstruktur lintas filter + tab AI Q&A (Phase 2).
  5. **Dashboard (*Insights*):** Kepatuhan, tren pengisian, daftar *blocker* (sesuai role).
  6. **Notifikasi & Pengaturan Pribadi:** Kotak notifikasi, preferensi pengingat, keamanan akun (tautan Google / ubah password / MFA), dan Koneksi MCP (Phase 3).
- **Navigasi Administrator (Khusus Role Administrator):**
  1. **Profil & Kalender Kerja** (zona waktu, hari kerja, libur, aturan batas edit H+1).
  2. **Pengguna, Tim & Hak Akses** (hasil sinkronisasi Nusawork, role/scope, tim lintas fungsi, delegasi).
  3. **Template Daylog** (per departemen).
  4. **Integrasi Eksternal** (sumber API/webhook, *identity mapping*, antrean review, log & replay).
  5. **AI, Voice & MCP Settings** (provider, kuota, kebijakan masking, izin MCP).
  6. **Identitas & Keamanan** (mode identitas, Google Workspace domain, kebijakan password/MFA, retensi data).
  7. **Audit Log & Monitoring** (security log, integration log, AI/MCP log, kesehatan sistem).

## 23. Edge Cases & Failure Scenarios

| # | Skenario | Expected Behavior | Dampak Pengguna & Pesan Error | Mekanisme Recovery & Audit |
|---|---|---|---|---|
| 1 | Koneksi internet putus saat menulis | Autosave berpindah ke *local storage* browser tanpa memblokir ketikan | Banner kuning: *"Koneksi terputus. Perubahan disimpan sementara di perangkat ini."* | Sinkronisasi otomatis saat koneksi pulih dengan cek versi |
| 2 | Sesi login berakhir sebelum disimpan | Draft tetap aman di *local storage*; permintaan API mengembalikan `401` | Modal login ulang tanpa me-refresh/menghapus editor | Setelah re-login, draft lokal dipulihkan otomatis ke server |
| 3 | Mengubah diary dari 2 perangkat bersamaan | Server menolak simpan versi lama (`409 Conflict`) | Dialog: *"Daylog diperbarui dari perangkat lain. Bandingkan versi sebelum menyimpan."* | Pengguna memilih gabung/timpa; kedua versi tetap tercatat di riwayat versi |
| 4 | Pengguna & MCP mengubah diary bersamaan | Sama seperti #3 via *optimistic version check*; MCP menerima error `409` | Pengguna di web diberi notifikasi; asisten AI menerima pesan konflik versi | MCP wajib membaca ulang versi terbaru sebelum mencoba edit ulang; tercatat di MCP log |
| 5 | Pegawai mengisi diary melewati tengah malam | Entri tetap terikat pada `entry_date` saat editor dibuka (bukan otomatis loncat tanggal) | Banner info: *"Hari telah berganti. Anda masih mengedit diary tanggal [kemarin]."* | Pegawai menyelesaikan entri kemarin lalu klik tombol ke diary hari ini |
| 6 | Pegawai berada pada zona waktu berbeda | Tanggal kerja dan batas edit H+1 dihitung konsisten berdasarkan zona waktu profil/cabang | Timestamp tampilan menyesuaikan zona waktu lokal pengguna dengan label zona waktu | Semua penyimpanan internal dalam UTC + `entry_date` eksplisit |
| 7 | Pegawai cuti namun tetap mengisi diary / kerja di hari libur | Sistem tetap mengizinkan pengisian diary; status sel berubah menjadi *"Terisi (Saat Cuti/Libur)"* | Tidak memicu pengingat; tidak mengganggu pembagi kepatuhan hari wajib | Tercatat wajar pada riwayat tanpa penalti |
| 8 | Pegawai pindah tim atau cabang | `user_id` dan diary historis tetap utuh; cakupan baca bergeser ke unit baru | Pegawai langsung muncul pada filter tim/cabang baru | Dicatat pada riwayat perubahan organisasi & security audit log |
| 9 | Atasan berganti | Atasan baru langsung mendapat akses baca riwayat historis bawahan; atasan lama langsung kehilangan akses | Atasan lama tidak lagi melihat bawahan di Comparator/Search | Berlaku otomatis pasca-sinkronisasi; tercatat di audit log |
| 10 | Akun pegawai dinonaktifkan | Login ditolak di semua metode; seluruh sesi web & token MCP dicabut; diary historis tetap arsip | Pesan login: *"Akun Anda sudah tidak aktif. Hubungi Administrator."* | Dicatat di security audit log |
| 11 | Integrasi mengirim aktivitas ganda | Cek `(integration_source_id, external_id)` & `Idempotency-Key` mencegah duplikasi | Tidak ada item ganda di UI pegawai | Respons idempoten `200 OK`; tercatat di integration log |
| 12 | Integrasi mengirim aktivitas terlambat (diary sudah `Locked`) | *Activity Item* tetap disimpan pada `activity_date` terkait tanpa membuka kunci teks diary manual | Muncul penanda *"Diterima terlambat pada [waktu]"* di panel aktivitas | Teks diary manual tetap terkunci utuh; tercatat di integration log |
| 13 | Aktivitas eksternal diperbarui atau dihapus di sumber | Upsert memperbarui metadata terbaru (abaikan timestamp lebih lama); delete menandai *soft-deleted* | Item berstatus *"Dihapus di sistem sumber"*; catatan pribadi pegawai tetap aman | Tidak menghapus teks yang sudah ditarik pegawai ke diary |
| 14 | Pemetaan identitas pegawai tidak ditemukan | Event ditahan di *Admin Review Queue* tanpa menggagalkan item lain dalam batch | Admin menerima notifikasi antrean mapping tertunda | Admin membuat mapping lalu klik **Replay**; tercatat di integration log |
| 15 | Sistem HRIS Nusawork tidak tersedia | Login tetap berjalan (Google SSO / lokal NIK); struktur & cuti memakai cache terakhir | Banner status pada halaman Admin; sel cuti tak pasti ditandai *"Status Tidak Diketahui"* | Retry otomatis berkala; alert dikirim ke Admin IT |
| 16 | Layanan AI tidak tersedia atau menghasilkan output keliru | Fitur non-AI tetap normal; output AI selalu dapat ditolak/disunting pengguna | Pesan: *"Layanan AI sedang tidak tersedia. Anda tetap dapat menulis secara manual."* | Fallback otomatis ke penyedia cadangan (opsional); pengguna dapat lapor output keliru |
| 17 | Transkripsi suara gagal (Phase 2) | Audio sementara di browser dipertahankan untuk 1× coba ulang; tersedia fallback ketik manual | Pesan: *"Transkripsi gagal. Coba ulang atau ketik catatan secara manual."* | Audio sementara dihapus otomatis saat ditutup/selesai |
| 18 | Pengguna mencoba membuka URL/API diary tanpa izin | Server menolak dengan `403 Forbidden` tanpa membocorkan eksistensi entri | Halaman: *"Anda tidak memiliki izin mengakses halaman ini."* | Upaya akses tidak sah berulang dicatat di security audit log |
| 19 | Tautan Comparator dibagikan ke pengguna tanpa hak akses penuh | Server memfilter baris sesuai RBAC penerima; jika 0 baris berhak, tampilkan `403` | Pesan info halus: *"Menampilkan anggota sesuai hak akses Anda."* | Urutan Fisher–Yates tetap konsisten untuk baris yang berhak diakses |
| 20 | Migrasi identity mode mengalami kegagalan (Phase 3) | Transaksi migrasi dibatalkan otomatis (*rollback*) ke mode sebelumnya | Admin melihat laporan detail konflik yang menyebabkan kegagalan | Seluruh `user_id` dan diary historis tidak tersentuh; tercatat di security audit log |

## 24. Legacy Data Migration

Migrasi data dari sistem internal lama (IS) ditetapkan sebagai **fase terpisah (Phase 3)** dan **bukan merupakan dependency peluncuran MVP** agar tim dapat segera beralih ke aplikasi baru dengan risiko rendah. `[Confirmed Requirement]`

- **Ruang Lingkup & Pemisahan Data:** Data diary historis dari IS lama (misal 1–3 tahun terakhir sesuai kebutuhan operasional) dimigrasikan ke ruang baca historis (*read-only archive*) yang terindeks dalam pencarian, namun ditandai jelas sebagai **"Arsip Sistem Lama (IS)"** agar tidak tercampur dengan metrik kepatuhan sistem baru. `[Recommendation]`
- **Pemetaan Identitas Pegawai:** Pegawai dicocokkan berdasarkan `NIK` dan `email` terhadap `user_id` internal hasil sinkronisasi Nusawork. Pegawai yang sudah keluar sebelum cutover dibuatkan record arsip `inactive` agar kepemilikan catatan historis tetap akurat.
- **Penanganan Akun Semu (misal `"G12"`):** Akun semu tidak pernah dimigrasikan sebagai `users`. Seluruh catatan milik akun semu dipetakan ke entitas **`activity_items` (Team/Branch Activity)** yang terikat pada `branch_id` terkait, atau disimpan pada arsip laporan cabang *read-only*. `[Confirmed Requirement]`
- **Sanitasi & Pembersihan Data:** Seluruh HTML lama dari editor WYSIWYG IS wajib melewati *sanitizer* ketat untuk membuang script/tag berbahaya dan memperbaiki encoding rusak. Data ganda pada `(user, date)` atau tanggal tidak valid diekstrak ke laporan pengecualian (*exception report*) untuk diverifikasi sebelum impor final.
- **Validasi, Strategi Cutover, & Rollback:**
  - **Validasi:** Rekonsiliasi jumlah baris total, *checksum* sampel acak per cabang/tahun, dan verifikasi hak akses RBAC pada data arsip.
  - **Cutover:** Untuk MVP, sistem IS lama dibekukan menjadi *read-only* bagi modul Diary/Scrum mulai tanggal *go-live* Daylog baru; setelah migrasi Phase 3 selesai dan tervalidasi, akses modul lama di IS dapat dipensiunkan sepenuhnya.
  - **Rollback:** Proses impor migrasi bersifat *batch-tagged* (`migration_batch_id`), sehingga bila ditemukan anomali pasca-impor, seluruh batch dapat ditarik kembali (*rollback*) tanpa memengaruhi data baru yang sudah dibuat pengguna di Daylog.
