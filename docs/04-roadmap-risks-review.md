# Product Requirements Document (PRD) — Daylog (Bagian 25–32)

## 25. MVP & Release Roadmap

### Hubungan Prioritas Requirement vs. Fase Rilis
**Prioritas (`P0`, `P1`, `P2`)** menunjukkan tingkat kekritisan sebuah kebutuhan terhadap nilai bisnis dan integritas sistem, sedangkan **Fase Rilis (`MVP`, `Phase 2`, `Phase 3`)** menunjukkan urutan waktu implementasi berdasarkan ketergantungan (*dependency*), risiko, dan kelayakan operasional. Suatu fitur berprioritas `P1` (seperti *AI Comparator* atau *Voice Input*) tetap bernilai tinggi, namun ditempatkan di **Phase 2** agar **MVP** dapat segera menggantikan sistem IS lama dengan fondasi yang stabil dan aman. Sesuai batasan PRD, dokumen ini **tidak menyertakan estimasi durasi, biaya, atau jumlah developer** karena kapasitas tim belum ditetapkan. `[Confirmed Requirement]`

### Pemetaan Roadmap Produk

| Modul / Fitur | Business Value | Prioritas | Fase | Dependency Utama | Risiko Utama | Kompleksitas | Alasan Penempatan Fase |
|---|---|---|---|---|---|---|---|
| Daylog Entry Core, Autosave, Draft Recovery, Versioning, H+1 Lock (`FR-DIARY-001..005`) | Menggantikan editor IS lama & menghilangkan insiden kehilangan data | P0 | MVP | Auth, Org Sync | Konflik konkurensi & sanitasi HTML | Medium | Fondasi utama operasional harian pegawai |
| Panel Konteks Eksternal Sales (`FR-DIARY-006`) | Menjaga paritas operasional harian tim Sales | P1 | MVP | Data Integration API, CRM | Kesiapan endpoint/payload CRM | Medium | Dibutuhkan agar tim Sales bisa beralih penuh dari IS lama |
| Sinkronisasi Nusawork, Tim Multi-Fungsi, Delegasi (`FR-ORG-001..002`) | Struktur organisasi akurat, cuti/presensi valid, bebas *hardcode* | P0 | MVP | Nusawork API | Perubahan/ketidaklengkapan skema Nusawork | Medium | Prasyarat RBAC, Comparator, dan kepatuhan yang adil |
| Autentikasi Google SSO + Lokal NIK & Password + RBAC (`FR-AUTH-001..002`) | Keamanan modern tanpa menyimpan password Nusawork | P0 | MVP | Google Workspace OAuth, Nusawork | Salah konfigurasi domain `hd` / *lockout* | Medium | Syarat mutlak keamanan sebelum *go-live* |
| Comparator Screen (8 Status, Fisher–Yates, Team/Branch Activity, Ekspor) (`FR-COMP-001..002`) | Mendukung briefing harian adil bagi Helpdesk, QA, HRD, Sales | P0 | MVP | Daylog Core, Org, Leave Data | Performa matriks pada tim besar | High | Fitur unggulan utama yang wajib menggantikan IS lama |
| Search & History Terstruktur (`FR-SRCH-001`) | Menelusuri progres & riwayat mingguan sesuai RBAC | P0 | MVP | Daylog Core, RBAC | Kebocoran cuplikan lintas akses | Medium | Paritas pencarian & tampilan mingguan IS lama |
| Dashboard Kepatuhan & Notifikasi In-App/Email (`FR-DASH-001`, `FR-NOTIF-001`) | Visibilitas kepatuhan adil & pengingat anti-spam | P1 | MVP | Work Calendar, Leave Data | Penalti palsu jika data cuti telat sinkron | Low–Medium | Mendorong adopsi dan kepatuhan pasca-peluncuran |
| Data Integration API Dasar (Push, Webhook, Batch, Mapping, Replay) (`FR-INT-001`, `FR-INT-003`) | Menghapus penulisan langsung ke DB & akun semu `"G12"` | P0 | MVP | Auth, Org Sync | Event gagal mapping menumpuk | High | Diperlukan sejak hari pertama untuk laporan engineer & Sales |
| AI Writing Assistant & AI Summarization + AI Governance (`FR-AI-001`) | Mengurangi waktu penulisan & mempercepat briefing | P1 | MVP | AI Gateway, RBAC, Legal Sign-off | Halusinasi, privasi data, pembengkakan biaya | Medium | Memberi diferensiasi nyata dibanding IS lama sejak rilis awal |
| Admin Settings & Audit Logs (`FR-ADMIN-001`) | Kendali operasional & kepatuhan keamanan | P0 | MVP | Seluruh Modul MVP | Hak baca admin tercampur konten diary | Medium | Dibutuhkan untuk mengoperasikan sistem secara mandiri |
| AI Comparator & AI Q&A (`FR-AI-002`) | Deteksi *blocker* berulang & tanya-jawab progres lintas waktu | P1 | Phase 2 | AI Governance, Indeks Daylog | Risiko halusinasi lintas periode & *prompt injection* | High | Butuh data diary yang cukup dan tata kelola AI yang sudah teruji |
| Voice Input STT Indonesia–Inggris (`FR-VOICE-001`) | Memudahkan pengisian cepat bagi pegawai mobile/lapangan | P1 | Phase 2 | STT Provider, Legal Sign-off | Akurasi *code-switching* & biaya transkripsi | Medium | Nilai tambah mobilitas; tidak memblokir penggantian IS lama |
| Scheduled Pull Connector & Notifikasi WA/Chat (`FR-INT-002`, `FR-NOTIF-002`) | Otomasi sumber pasif (Git/Jira) & jangkauan notifikasi mobile | P1–P2 | Phase 2 | External APIs, Chat/WA Gateway | *Rate limit* pihak ketiga & notifikasi berlebihan | Medium | Ekspansi ekosistem setelah integrasi push/webhook stabil |
| Mode 3 — Standalone (`FR-AUTH-003`) | Kemandirian penuh tanpa ketergantungan Nusawork | P2 | Phase 2 | Auth & Org Core | Kompleksitas pengelolaan struktur manual | Medium | Diperlukan saat Daylog mulai dipakai di luar lingkungan Nusawork |
| MCP Server OAuth (`FR-MCP-001`) | Integrasi asisten AI eksternal (Claude, dll.) atas nama user | P2 | Phase 3 | OAuth 2.1 Server, Concurrency Control | Risiko otorisasi & aksi tulis tanpa pengawasan | High | Kompleksitas keamanan tinggi; paling aman setelah API & audit matang |
| Mode 2 (External IdP OIDC/SAML/SCIM) & Identity Mode Migration (`FR-AUTH-003`) | Standar enterprise untuk ekspansi organisasi lain | P2 | Phase 3 | User Identity Architecture | Konflik pemetaan akun saat migrasi | High | Tidak mendesak untuk instalasi internal Nusawork |
| Semantic Search (`FR-SRCH-002`) | Pencarian lintas istilah berbasis makna | P2 | Phase 3 | AI Infra, Vector Index + RBAC | Kebocoran konteks pada *vector search* | Medium | Peningkatan kenyamanan setelah volume diary tumbuh |
| Migrasi Data Historis IS Lama (Bagian 24) | Konsolidasi arsip lama & penutupan total modul IS | P2 | Phase 3 | Pemetaan NIK & Sanitasi HTML | Data korup, duplikat, akun semu | Medium–High | Dipisah agar tidak menunda *go-live* MVP |

## 26. Dependencies

| ID | Jenis | Pihak / Sistem Terkait | Deskripsi Ketergantungan | Dampak Jika Tertunda | Status |
|---|---|---|---|---|---|
| `DEP-01` | Eksternal (Internal IT) | Tim / API Nusawork | Konfirmasi skema payload, paginasi, *rate limit*, dan ketersediaan field hierarki atasan, cuti, dan presensi pada endpoint Nusawork | Sinkronisasi struktur & status cuti di Comparator tertunda atau harus memakai *workaround* sementara | `External Dependency` |
| `DEP-02` | Eksternal | Google Workspace Admin | Penyediaan kredensial OAuth 2.0 Client ID/Secret serta daftar domain `hd` resmi perusahaan | Jalur login utama Google Sign-In tidak dapat diaktifkan | `External Dependency` |
| `DEP-03` | Eksternal | Penyedia AI (LLM) | Pemilihan penyedia AI enterprise yang menjamin kebijakan *zero data training* & SLA memadai | Fitur AI Writing Assistant & Summarization di MVP tertunda | `External Dependency` |
| `DEP-04` | Internal | Tim Legal / DPO & HRD | Validasi kepatuhan UU PDP untuk retensi diary, pemrosesan data teks/suara ke penyedia AI/STT, dan kebijakan *backdate* | Aktivasi fitur AI/Voice produksi tertahan | `Open Decision` |
| `DEP-05` | Eksternal (Internal IT) | Sistem Sumber (CRM Sales, Helpdesk, Laporan Engineer) | Penyesuaian sistem sumber untuk mengirim *Activity Items* melalui Data Integration API (menggantikan tulis langsung ke DB & cron 03.00) | Panel konteks Sales & laporan cabang belum terisi otomatis pada hari pertama | `External Dependency` |
| `DEP-06` | Internal | Infrastruktur & DevOps | Penyediaan sertifikat TLS valid, layanan SMTP/Email, *object storage* terenkripsi, serta mekanisme backup & PITR | Keamanan, lampiran, dan notifikasi email tidak siap produksi | `Confirmed Requirement` |
| `DEP-07` | Eksternal | Penyedia STT & Gateway WA/Chat (Phase 2) | Pemilihan layanan STT Bahasa Indonesia–Inggris dan API pesan perusahaan | Fitur Voice Input dan notifikasi chat di Phase 2 tertunda | `External Dependency` |

## 27. Risks & Mitigation

| Risk ID | Risiko | Dampak | Probabilitas | Strategi Mitigasi |
|---|---|---|---|---|
| `RSK-01` | Endpoint Nusawork tidak menyediakan hierarki atasan lengkap atau sering mengalami *downtime* | Tinggi | Sedang | Lakukan verifikasi payload Nusawork sebelum pengembangan; sediakan fitur *override* struktur/atasan manual oleh Admin dan cache lokal untuk *graceful degradation*. |
| `RSK-02` | Resistensi pegawai karena Daylog dipersepsikan sebagai alat pengawasan mikro (*micromanagement*) | Tinggi | Sedang | Sosialisasikan prinsip non-disipliner; larang metrik jumlah kata/skor AI di dashboard; tonjolkan manfaat AI Writing Assistant & autosave untuk mengurangi beban kerja pegawai. |
| `RSK-03` | Kebocoran data lintas hak akses melalui hasil AI, pencarian, atau tautan Comparator yang dibagikan | Kritis | Rendah–Sedang | Terapkan *server-side RBAC pre-filtering* pada setiap kueri, indeks pencarian, prompt AI, dan ekspor; wajib lulus uji penetrasi dan pengujian IDOR sebelum rilis. |
| `RSK-04` | Biaya pemakaian API AI (dan STT pada Phase 2) membengkak di luar kendali | Sedang | Sedang | Terapkan kuota harian/bulanan per pengguna & organisasi, caching ringkasan tim, pembatasan panjang konteks, serta peringatan ambang batas biaya bagi Admin. |
| `RSK-05` | Keterlambatan penyesuaian sistem sumber (CRM/Helpdesk) dalam mengadopsi Data Integration API baru | Sedang | Tinggi | Rilis spesifikasi OpenAPI 3.1 lebih awal dan sediakan adapter/bridge sementara yang memanggil Data Integration API (tetap tanpa tulis langsung ke DB Daylog). |
| `RSK-06` | Data cuti/hari libur belum tersinkronisasi akurat sehingga pegawai cuti ditandai tidak patuh | Sedang | Sedang | Pisahkan status *"Belum Diketahui Status Kerjanya"* dari *"Belum Mengisi"* dan sediakan override kalender libur/cuti manual bagi HRD/Admin. |
| `RSK-07` | Halusinasi atau *prompt injection* dari teks diary/aktivitas eksternal memengaruhi ringkasan AI | Sedang | Sedang | Isolasi data tak tepercaya di prompt, wajibkan sitasi sumber pada ringkasan AI, tampilkan badge *"Dihasilkan AI"*, dan pertahankan *human-in-the-loop*. |

## 28. Assumptions & Constraints

### Assumptions (Asumsi Sementara)
- `ASM-01`: Mayoritas pegawai target menggunakan akun email Google Workspace perusahaan yang alamat email-nya konsisten dengan data pada Nusawork.
- `ASM-02`: Skala beban kerja *single-tenant* berada pada kisaran 500–2.000 pegawai aktif dengan jam puncak briefing pagi dan sore WIB.
- `ASM-03`: Tim operasional (Helpdesk, QA, HRD, Sales) bersedia membekukan modul Diary/Scrum pada sistem IS lama menjadi *read-only* saat cutover MVP.
- `ASM-04`: Baseline waktu pengisian diary dan durasi briefing saat ini belum tersedia sehingga akan diukur selama masa pilot/awal adopsi.

### Constraints (Batasan Tegas)
- `CON-01`: Arsitektur awal adalah **single-tenant per instalasi** (bukan multi-tenant SaaS).
- `CON-02`: Dokumen ini **stack-agnostic** (tidak mengunci ke bahasa pemrograman, framework, database, atau vendor AI tertentu).
- `CON-03`: **Tidak ada autentikasi password ke Nusawork** dan **tidak ada penyimpanan password Nusawork** di Daylog; autentikasi murni Google SSO + lokal NIK & password yang dikelola Daylog.
- `CON-04`: Dilarang menggunakan akun pegawai semu (seperti `"G12"`) atau penulisan langsung ke database dari sistem eksternal.
- `CON-05`: Seluruh fitur AI dilarang beroperasi secara diam-diam (wajib berlabel dan melalui konfirmasi pengguna) dan dilarang menjadi dasar tunggal evaluasi kinerja/disipliner.
- `CON-06`: Kepatuhan terhadap UU Pelindungan Data Pribadi (UU No. 27 Tahun 2022) wajib menjadi acuan pengelolaan data pegawai.

## 29. Open Questions & Decision Log

### Decision Log (Keputusan Terkunci)

| ID | Keputusan | Tanggal | Pengambil Keputusan |
|---|---|---|---|
| `DEC-01` | Model deployment adalah **single-tenant per instalasi** (Opsi A). | 18 Des 2026 | Stakeholder / User |
| `DEC-02` | Ruang lingkup **MVP** adalah paket Lean pengganti IS lama + **AI Writing Assistant & AI Summarization** (Opsi B). | 18 Des 2026 | Stakeholder / User |
| `DEC-03` | Autentikasi Nusawork ditiadakan; login menggunakan **Google SSO** + **lokal NIK & password** yang dikelola Daylog. Nusawork murni sebagai *source of truth* HRIS. | 18 Des 2026 | Stakeholder / User |
| `DEC-04` | Kebijakan akses: **atasan baru melihat riwayat historis bawahan** (atasan lama kehilangan akses), **aktivitas tersembunyi tetap terlihat atasan**, dan **Admin sistem tidak otomatis berhak baca isi diary** (Opsi B). | 18 Des 2026 | Stakeholder / User |
| `DEC-05` | Aktivitas tanpa pemilik individual disimpan sebagai **Team/Branch Activity** di Comparator Screen, dan kebutuhan rencana 1 minggu Sales disajikan via **panel konteks eksternal read-only** (Opsi A). | 18 Des 2026 | Stakeholder / User |

### Open Questions (Menunggu Keputusan Stakeholder)

| ID | Pertanyaan Terbuka | Pemilik Keputusan | Rekomendasi Default |
|---|---|---|---|
| `OQ-01` | Apakah pengisian *backdate* (tanggal sebelumnya yang kosong) diperbolehkan hingga H-1, atau lebih jauh dengan penanda *late submission*? | Pak Wardi & HRD | Izinkan hingga **H-1 pukul 23:59** secara bebas; di luar itu hanya bisa melalui *unlock* Admin dengan alasan tercatat. |
| `OQ-02` | Apakah rekan satu tim (`Member`) secara default boleh membaca diary seluruh rekan di tim kerjanya, atau hanya atasan? | Pak Wardi & Kepala Unit | **Ya (dapat dikonfigurasi per tim)** agar mendukung transparansi briefing harian seperti IS lama. |
| `OQ-03` | Berapa jendela waktu historis yang dapat dilihat atasan baru saat pegawai berpindah (penuh sejak bergabung atau dibatasi misal 6 bulan terakhir)? | HRD & Legal | Default **penuh**, dengan pengaturan konfigurasi jendela waktu (misal 6/12 bulan) di halaman Admin. |
| `OQ-04` | Penyedia AI (cloud enterprise vs *self-hosted LLM*) dan masa retensi diary pegawai keluar (3 vs 5 tahun) mana yang disetujui secara hukum/UU PDP? | Legal / DPO & IT Security | API enterprise dengan *zero data retention/training* + retensi arsip 3 tahun (menunggu tinjauan Legal). |
| `OQ-05` | Apakah endpoint Nusawork saat ini sudah mengembalikan data hierarki atasan langsung (`manager_id`) secara akurat untuk seluruh cabang? | Tim IT / Nusawork | Wajib diverifikasi sebelum Sprint 1; siapkan *manual override* di Daylog jika data belum lengkap. |

## 30. Requirement Traceability Matrix

| Product Goal | User Story | Functional Requirement | Business Rules | Release | Metode Verifikasi QA |
|---|---|---|---|---|---|
| Zero Data Loss & Dokumentasi Harian | `US-01` | `FR-DIARY-001..005` | `BR-001`, `BR-002`, `BR-003` | MVP | Unit, Integration, E2E Offline/Session-Expiry & Concurrency Test |
| Paritas Operasional Sales & Integrasi Bersih | `US-04` | `FR-DIARY-006`, `FR-INT-001`, `FR-INT-003` | `BR-006`, `BR-007`, `BR-008` | MVP | API Contract Test, Idempotency/Webhook HMAC Test, E2E |
| Efisiensi & Objektivitas Briefing Harian | `US-02` | `FR-COMP-001`, `FR-COMP-002`, `FR-ORG-001..002` | `BR-005`, `BR-008`, `BR-009`, `BR-012` | MVP | E2E Matrix & Seed Determinism Test, RBAC Leakage Test, Load Test |
| Penelusuran & Kepatuhan yang Adil | — | `FR-SRCH-001`, `FR-DASH-001`, `FR-NOTIF-001` | `BR-005`, `BR-006` | MVP | Calculation Verification Test (Cuti/Libur), Search RBAC Test |
| Keamanan Identitas Modern | `US-05` | `FR-AUTH-001`, `FR-AUTH-002`, `FR-ADMIN-001` | `BR-010` | MVP | Security/PenTest (SSO `hd`, Brute-force, Deactivation Revocation) |
| Bantuan AI Aman & Bertanggung Jawab | `US-03` | `FR-AI-001` | `BR-011` | MVP | AI Governance Test (Label, Prompt Injection, Fallback, Quota) |
| Ekstensibilitas AI, Voice, Integrasi, & Mode Mandiri | — | `FR-AI-002`, `FR-VOICE-001`, `FR-INT-002`, `FR-NOTIF-002`, `FR-AUTH-003` | `BR-011` | Phase 2 | E2E STT/Audio-Deletion Test, AI Citation & RBAC Test |
| Ekosistem MCP, IdP Enterprise, & Migrasi Arsip | — | `FR-MCP-001`, `FR-SRCH-002`, `FR-AUTH-003` | Least Privilege | Phase 3 | OAuth 2.1 Conformance, MCP Concurrency Test, Migration Reconciliation |

## 31. Release Readiness Criteria (MVP)

Produk dinyatakan siap *go-live* MVP apabila seluruh kriteria berikut terpenuhi:
1. **Kelengkapan Fungsional & QA:** 100% requirement berprioritas `P0` MVP lulus pengujian fungsional, *edge cases* kritis (offline draft, sesi berakhir, konflik versi, aktivitas duplikat/terlambat, dan nonaktif akun), serta **0 bug berseverity Critical/Blocker**.
2. **Keamanan & Otorisasi:** Lulus pengujian keamanan internal/eksternal mencakup sanitasi XSS, proteksi CSRF/IDOR, verifikasi TLS penuh, validasi domain Google Workspace `hd`, pemisahan hak baca Admin sistem, dan *RBAC pre-filtering* pada Comparator, Search, Export, dan AI.
3. **Performa & Reliabilitas:** Lulus uji beban pada asumsi puncak 200–400 pengguna bersamaan (Comparator ≤ 1,5 detik P95; simpan diary ≤ 400 ms P95) dan telah dilakukan uji simulasi *backup & restore* sesuai target RPO/RTO.
4. **Kesiapan Integrasi & Observability:** Sinkronisasi Nusawork berjalan stabil tanpa error kritis; spesifikasi OpenAPI 3.1 terbit; minimal integrasi prioritas (Sales/Engineer) teruji; dashboard monitoring dan alerting kegagalan aktif.
5. **Kepatuhan & Kesiapan Pengguna:** Persetujuan Legal/DPO atas kebijakan privasi AI selesai (atau fitur AI diaktifkan dengan *feature flag* setelah disetujui); uji coba (*pilot*) pada minimal 1–2 tim (misal Helpdesk & Sales) selama 1–2 minggu berjalan lancar sebelum cutover penuh dari sistem IS lama.

## 32. Final PRD Review & Recommendations (Tahap 3)

Berikut ringkasan hasil pemeriksaan akhir terhadap seluruh 32 bagian PRD ini:

| Aspek Pemeriksaan | Status | Temuan & Catatan Review |
|---|---|---|
| 1. Kelengkapan Requirement | Memadai | Seluruh modul inti, 4 kapabilitas wajib (AI, MCP, Voice, Data Integration API), 3 mode identitas, NFR, model data konseptual, 20 edge cases, dan strategi migrasi telah tercakup dengan status jelas. |
| 2. Konsistensi Antarmodul | Konsisten | Istilah **Daylog** dan **diary entry** konsisten; keputusan *single-tenant*, pemisahan autentikasi dari Nusawork, *Team/Branch Activity*, dan akses historis atasan selaras dari Bagian 2 hingga Bagian 30. |
| 3. Konflik Aturan Bisnis | Terselesaikan | Tarik-menarik antara aturan `1 diary/pegawai/hari` vs laporan cabang tanpa individu diselesaikan lewat entitas terpisah `activity_items` (`team_id`/`branch_id`); tarik-menarik privasi vs briefing diselesaikan lewat pemisahan hak baca Admin & kontrol visibilitas draft. |
| 4. Hak Akses & Keamanan | Kuat | Prinsip *least privilege*, *deny by default*, penghapusan password Nusawork, TLS penuh, *pre-retrieval RBAC* untuk AI/Search/MCP, dan 6 jenis audit log terpisah telah didefinisikan tegas. |
| 5. Edge Cases | Lengkap | Seluruh 20 skenario kegagalan kritis (termasuk offline, konflik versi web vs MCP, lewat tengah malam, aktivitas terlambat pada diary `Locked`, dan HRIS *down*) telah memiliki *expected behavior* dan mekanisme *recovery*. |
| 6. Ketergantungan Fitur & Integrasi | Terpetakan | Ketergantungan eksternal (terutama kelengkapan API Nusawork, kesiapan CRM/Helpdesk, dan persetujuan Legal UU PDP untuk AI) telah ditandai eksplisit sebagai `External Dependency` / `Open Decision` tanpa mengarang kemampuan sistem pihak ketiga. |
| 7. Kelayakan MVP | Realistis | MVP terfokus pada paritas penggantian sistem IS lama + AI Writing/Summary; fitur berisiko/kompleks tinggi (MCP, Voice, External IdP, Identity Mode Migration, Migrasi Data Lama) dipisahkan bersih ke Phase 2–3. |
| 8. Acceptance Criteria yang Belum Lengkap | Perlu Diperluas di Tahap Berikutnya | User Story & skenario *Given–When–Then* rinci telah dibuat untuk 5 alur paling kritis (`US-01`–`US-05`). Requirement pendukung lainnya (misal `FR-DIARY-002`, `FR-DIARY-005`, `FR-DASH-001`, `FR-NOTIF-001`, `FR-ADMIN-001`, serta fitur Phase 2–3) saat ini baru memuat ringkasan kriteria di Bagian 14 dan **perlu dipecah menjadi skenario Given–When–Then detail saat Sprint Refinement / penyusunan QA Test Plan**. |
| 9. Kebutuhan Tanpa Keputusan Bisnis Final | 5 Item Terbuka | Terdapat 5 keputusan terbuka (`OQ-01` s.d. `OQ-05` di Bagian 29: batas *backdate*, visibilitas default antar-rekan tim, jendela historis atasan baru, validasi Legal/DPO atas vendor AI & retensi, serta verifikasi field hierarki Nusawork) yang sudah dilengkapi rekomendasi default namun tetap butuh persetujuan stakeholder. |

### Rekomendasi Langkah Selanjutnya
1. **Validasi Teknis Nusawork & CRM (Pra-Desain):** Segera lakukan audit kontrak API Nusawork (`OQ-05` / `DEP-01`) dan sumber data Sales/Engineer (`DEP-05`) sebelum tim engineering menyusun *Technical Design Document* (TDD).
2. **Konfirmasi 5 Open Questions & Legal Sign-Off:** Kunci `OQ-01`–`OQ-04` bersama Pak Wardi, HRD, dan Legal/DPO agar fitur AI MVP dapat aktif tanpa hambatan kepatuhan UU PDP.
3. **Lanjut ke UI/UX Wireframing & OpenAPI Contract:** Gunakan Bagian 9, 12, 19, dan 22 sebagai acuan langsung bagi tim UI/UX (terutama tata letak *Comparator Screen* dan *Editor + Panel Konteks Sales*) serta tim Backend untuk memfinalisasi spesifikasi OpenAPI 3.1.
