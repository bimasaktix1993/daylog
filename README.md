# Daylog — Product Requirements Document (PRD)

Repositori dokumentasi **Product Requirements Document (PRD)** untuk aplikasi **Daylog** — aplikasi catatan kerja harian pegawai (*daily work report / asynchronous daily standup*) yang menggantikan modul lama **"Diary/Scrum"** pada sistem internal (IS).

## Ringkasan Keputusan Arsitektur & Ruang Lingkup

- **Model Deployment:** Single-tenant (per instalasi organisasi)
- **Ruang Lingkup MVP:** Paket pengganti IS lama (Daylog Entry, Autosave/Recovery, Comparator Screen, Tim & RBAC, Sinkronisasi HRIS Nusawork, Data Integration API dasar) + **AI Writing Assistant** & **AI Summarization**
- **Autentikasi & Identitas:** Nusawork murni sebagai *source of truth* kepegawaian (tanpa autentikasi password ke Nusawork); login menggunakan **Google Sign-In (SSO)** dan **lokal NIK + password**
- **Privasi & Akses Historis:** Atasan baru melihat riwayat historis bawahan (atasan lama kehilangan akses); aktivitas integrasi yang disembunyikan pegawai tetap terlihat atasan dengan penanda status; Administrator sistem tidak otomatis memiliki hak baca isi diary
- **Aktivitas Tim & Sales:** Aktivitas tanpa pemilik individual disimpan sebagai *Team/Branch Activity* (menggantikan akun semu seperti `"G12"`); kebutuhan rencana 1 minggu Sales disajikan via panel konteks eksternal (*read-only*)

## Struktur Dokumen

- **Panduan AI Coding Agent & TDD:** [AGENTS.md](./AGENTS.md)
- **Versi Utuh (Semua 32 Bagian):** [PRD.md](./PRD.md)
- **Versi Modular (Direkomendasikan untuk Review PR):**
  1. [Bagian 1–9: Overview, Visi, Metrics, Scope, & Product Modules](./docs/01-overview-and-modules.md)
  2. [Bagian 10–16: RBAC, Business Rules, User Flows, User Stories, FR, NFR, & AI Governance](./docs/02-requirements-and-ai.md)
  3. [Bagian 17–24: MCP, Voice Input, Data Integration API, Identity, ERD, IA, Edge Cases, & Legacy Migration](./docs/03-integrations-data-edge.md)
  4. [Bagian 25–32: Roadmap, Dependencies, Risks, Assumptions, Decisions, Traceability, Readiness, & Final Review](./docs/04-roadmap-risks-review.md)

- **Architecture Decision Records (ADR):**
  - [ADR-0001: Tech Stack & Workspace Architecture](./docs/adr/0001-tech-stack.md)

## Inisialisasi ke GitHub Repository

```bash
cd daylog
git init
git add .
git commit -m "docs: add initial PRD for Daylog v1.0"
git branch -M main
git remote add origin https://github.com/wardix/daylog.git
git push -u origin main
```
