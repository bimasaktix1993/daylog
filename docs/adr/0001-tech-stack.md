# ADR-0001: Tech Stack & Workspace Architecture

- **Status:** Accepted
- **Tanggal:** 18 Desember 2026
- **Konteks:** Implementasi produk **Daylog** berdasarkan [PRD v1.0](../../PRD.md) (Single-tenant per instalasi)

## 1. Context

Daylog dibangun sebagai aplikasi catatan kerja harian pegawai (*daily work report / asynchronous daily standup*) yang mandiri untuk menggantikan modul lama "Diary/Scrum" pada sistem internal (IS). Berdasarkan PRD v1.0, arsitektur teknis harus memenuhi kebutuhan utama berikut:

- **Single-tenant per instalasi** dengan operasional sederhana di server Linux (`systemd` + reverse proxy).
- **Keamanan & auditabilitas tinggi:** Google Sign-In (validasi `hd` & `email_verified`), lokal NIK + password (Argon2id), RBAC + *data scope* konsisten di seluruh permukaan, sanitasi HTML ketat, dan verifikasi webhook HMAC-SHA256.
- **Keandalan operasional:** *Autosave*, *offline draft recovery*, *optimistic concurrency control*, antrean *retry/replay* integrasi, dan sinkronisasi HRIS Nusawork tanpa ketergantungan infrastruktur berlebihan.
- **Ekstensibilitas lintas fase:** Mendukung AI Writing & Summarization (MVP), AI Comparator/Q&A dan Voice STT (Phase 2), serta MCP Server OAuth 2.1 dan Semantic Search (Phase 3).

## 2. Decision

### 2.1. Backend — Rust (`axum` + `sqlx` + PostgreSQL)

Backend dibangun sebagai **Cargo workspace** berbasis Rust dengan komponen inti:

| Lapisan | Crate / Teknologi | Peran |
|---|---|---|
| Web & API Framework | `axum`, `tokio`, `tower-http`, `tower_governor` | REST API, middleware RBAC, CORS, *tracing*, dan *rate limiting* |
| OpenAPI & Kontrak API | `utoipa`, `utoipa-axum` | Generasi spesifikasi **OpenAPI 3.1** otomatis untuk Data Integration API & klien frontend |
| Database & Migrasi | **PostgreSQL** + `sqlx` (+ `pgvector` di Phase 2–3) | Query SQL terverifikasi saat *compile-time*, `JSONB`, *full-text search*, *optimistic locking* (`version`), dan pencarian vektor |
| Background Jobs & Queue | `apalis` (`apalis-sql` di atas PostgreSQL) | Sinkronisasi Nusawork, retry & *failed event queue* (replay), email, dan penguncian otomatis H+1 tanpa butuh Redis di MVP |
| Autentikasi & Sesi | `openidconnect`, `argon2`, `totp-rs`, `tower-sessions` (`tower-sessions-sqlx-store`) | Google OIDC, lokal NIK + password (Argon2id), MFA opsional, dan pencabutan sesi massal saat pegawai nonaktif |
| Keamanan & Sanitasi | `ammonia`, `hmac`, `sha2`, `subtle` | Sanitasi HTML allowlist (anti-XSS) dan verifikasi signature webhook *constant-time* |
| Comparator Seed | `rand`, `rand_chacha` (`ChaCha8Rng`) | Algoritma Fisher–Yates 100% deterministik dari `seed` URL |
| AI Gateway & MCP | `reqwest` + trait `AiProvider`; `rmcp` (Phase 3) | Abstraksi penyedia AI (*vendor-agnostic*) dan MCP Server resmi berbasis Rust |
| Export, Email, & Storage | `rust_xlsxwriter`, `typst`, `lettre`, `object_store` | Ekspor `.xlsx` native, ekspor PDF ringan via Typst, SMTP async TLS, dan penyimpanan lampiran S3-compatible / lokal terenkripsi |

### 2.2. Frontend — Vite + React + TypeScript (Build Terpisah)

Frontend dibangun sebagai **Single-Page Application (SPA)** menggunakan **Vite + React + TypeScript**, Tailwind CSS, TanStack Query, dan **TipTap (ProseMirror)** untuk editor *rich text* serta *offline draft* (`IndexedDB` / `localStorage`).

- **Build Terpisah (Tanpa `rust-embed`):** Aset statis hasil build (`web/dist`) **tidak** di-embed ke dalam binary backend Rust.
- **Kontrak API End-to-End:** Skema OpenAPI 3.1 yang diekspor dari `utoipa` dikonsumsi oleh `openapi-typescript` di folder `web/` untuk menjaga *type-safety* antara backend Rust dan frontend TypeScript.

### 2.3. Topologi Deployment

```text
[Browser / Mobile]
        |
     HTTPS (TLS)
        v
[Nginx / Caddy Reverse Proxy]
   ├── /            --> Static files (web/dist) + strict CSP & asset caching
   ├── /api/*       --> Reverse proxy ke binary `daylog-server` (systemd)
   └── /mcp/*       --> Reverse proxy ke `daylog-server` (Phase 3)
                                |
                                v
                          [PostgreSQL]
                 (Data + Sessions + Apalis Queue + pgvector)
```

### 2.4. Struktur Repositori (`wardix/daylog`)

```text
daylog/
├── docs/                        # PRD, ADR, dan dokumentasi teknis
│   └── adr/
│       └── 0001-tech-stack.md
├── crates/
│   ├── daylog-core/              # Domain models, business rules, RBAC engine, Fisher-Yates
│   ├── daylog-db/                # Repositori sqlx & migrasi PostgreSQL
│   ├── daylog-integrations/      # Konektor Nusawork, AI Gateway, Data Integration API
│   └── daylog-server/            # Binary axum + worker apalis + (Phase 3) rmcp
└── web/                         # Frontend SPA (Vite + React + TypeScript), build terpisah
```

## 3. Consequences

### Keuntungan
- **Infrastruktur MVP sangat ramping:** Produksi cukup menjalankan 1 binary Rust (`systemd`), 1 instance PostgreSQL, dan aset statis di Nginx/Caddy—tanpa Redis dan tanpa headless Chromium.
- **Siklus build & rilis independen:** Pembaruan UI di `web/` dapat di-deploy tanpa kompilasi ulang Rust, dan ukuran binary `daylog-server` tetap kecil.
- **Keamanan & determinisme tinggi:** *Memory safety*, verifikasi SQL saat *compile-time* (`sqlx`), sanitasi HTML cepat (`ammonia`), serta Fisher–Yates deterministik (`ChaCha8Rng`).

### Trade-off
- Waktu kompilasi awal Rust lebih lambat dibanding runtime dinamis (dapat dimitigasi dengan pemisahan crate di Cargo workspace dan *build cache*).
- Integrasi ke penyedia AI (LLM/STT) ditulis secara eksplisit melalui lapisan klien HTTP (`reqwest`), bukan SDK *high-level* JavaScript—namun hal ini justru memudahkan kontrol *vendor-agnostic*, *masking*, dan audit log sesuai AI Governance pada PRD.

## 4. Alternatives Considered

1. **Full-Stack TypeScript (Bun + Hono + Vite React):** Sangat cepat untuk *prototyping* dan berbagi skema Zod, tetapi memiliki *memory footprint* lebih besar dan belum memberikan jaminan keamanan kompilasi setara Rust.
2. **Rust Frontend WASM (Leptos / Dioxus):** Ditolak karena ekosistem editor WYSIWYG *rich text* (TipTap/ProseMirror) dan interaksi matriks kompleks jauh lebih matang di React/TypeScript.
3. **Embedded SPA via `rust-embed`:** Ditolak karena menggabungkan siklus rilis frontend dan backend serta memperbesar ukuran binary tanpa manfaat signifikan di lingkungan server dengan Nginx/Caddy.
