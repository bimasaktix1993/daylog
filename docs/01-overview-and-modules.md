# Product Requirements Document (PRD) — Daylog (Bagian 1–9)

## 1. Document Information & Version History

| Atribut | Nilai |
|---|---|
| Nama Produk | Daylog |
| Jenis Dokumen | Product Requirements Document (PRD) |
| Versi | 1.0 (Draft) |
| Tanggal | 18 Desember 2026 |
| Project Sponsor | Pak Wardi |
| Model Deployment | Single-tenant (per instalasi organisasi) `[Confirmed Requirement]` |
| Target Pembaca | Stakeholder, Product Manager, UI/UX Designer, Software Engineer, QA Engineer, Security & IT Ops |

### Riwayat Versi

| Versi | Tanggal | Perubahan Utama | Status |
|---|---|---|---|
| 0.1 | 18 Desember 2026 | Requirement Discovery & penguncian 5 keputusan kunci | Selesai |
| 1.0 | 18 Desember 2026 | Penyusunan PRD lengkap (Bagian 1–32) | Draft |

## 2. Executive Summary

**Daylog** adalah aplikasi catatan kerja harian pegawai (*daily work report / asynchronous daily standup*) yang modern, modular, dan mandiri untuk menggantikan modul lama **"Diary/Scrum"** pada sistem internal (IS). Produk ini dirancang untuk memudahkan pegawai mendokumentasikan progres, rencana, dan kendala harian sekaligus mempermudah briefing tim lintas fungsi (Helpdesk, QA, HRD, dan Sales) tanpa bergantung pada arsitektur IS lama. `[Confirmed Requirement]`

Berdasarkan tahap *Requirement Discovery*, lima keputusan arsitektur dan ruang lingkup berikut menjadi fondasi PRD ini:
1. **Single-tenant per instalasi:** Sistem beroperasi untuk satu organisasi per instalasi agar fokus pada keandalan operasional internal tanpa kompleksitas *multi-tenant SaaS*. `[Confirmed Requirement]`
2. **MVP Lean + AI Dasar:** Rilis pertama mencakup modul inti pengganti IS lama (Daylog Entry dengan autosave/recovery, Comparator Screen, Tim & RBAC, sinkronisasi HRIS Nusawork, Data Integration API dasar) ditambah **AI Writing Assistant** dan **AI Summarization**; sementara MCP, Voice Input, External IdP, Standalone mode, dan migrasi data lama ditempatkan pada fase lanjutan. `[Confirmed Requirement]`
3. **Pemisahan Autentikasi dari Nusawork:** Nusawork berfungsi murni sebagai *source of truth* data kepegawaian, struktur organisasi, cuti, dan presensi. Autentikasi pengguna menggunakan **Google Sign-In (SSO)** dan **lokal NIK + password** yang dikelola secara aman oleh Daylog. `[Confirmed Requirement]`
4. **Kontinuitas Manajerial & Privasi Ketat:** Atasan baru dapat melihat riwayat diary historis bawahannya (atasan lama kehilangan akses saat perpindahan), aktivitas integrasi yang disembunyikan pegawai tetap terlihat oleh atasan dengan penanda status, dan Administrator sistem tidak otomatis memiliki hak baca seluruh isi diary. `[Confirmed Requirement]`
5. **Pemisahan Aktivitas Tim/Cabang & Panel Konteks Sales:** Aktivitas tanpa pemilik individual disimpan sebagai *Team/Branch Activity* (menggantikan akun semu seperti `"G12"`), dan kebutuhan perencanaan mingguan Sales disajikan melalui panel konteks eksternal (*read-only*) di samping editor diary. `[Confirmed Requirement]`

## 3. Background & Problem Statement

Modul **"Diary/Scrum"** pada sistem internal lama (IS) telah lama menjadi tulang punggung dokumentasi harian dan bahan briefing rutin bagi tim Helpdesk, QA, HRD, dan Sales. Namun, pertumbuhan organisasi dan kebutuhan integrasi modern memunculkan sejumlah permasalahan struktural:

- **Kehilangan data & ketiadaan auditabilitas:** Penyimpanan ulang pada tanggal yang sama menimpa catatan sebelumnya tanpa riwayat versi (*versioning*) maupun *audit trail*. Jika sesi login berakhir atau koneksi terputus saat menulis, catatan pegawai langsung hilang. `[Confirmed Requirement]`
- **Struktur tim tidak mencerminkan organisasi nyata:** Pengelompokan baca diary pada sistem lama menumpang pada grup penanggung jawab tiket helpdesk, sedangkan tim sales memakai hierarki atasan–bawahan yang sebagian di-hardcode. `[Confirmed Requirement]`
- **Integrasi rapuh dan merusak model data:** Sistem lama menulis data langsung ke database (cron pukul 03.00 untuk Daily Plan sales) dan menggunakan akun pegawai semu per cabang (misalnya `"G12"`) untuk menampung laporan harian engineer. `[Confirmed Requirement]`
- **Celah keamanan serius:** Password pengguna dari Nusawork disimpan ulang secara lokal, verifikasi sertifikat SSL/TLS dinonaktifkan, dan mapping departemen bergantung pada pencocokan nama string yang rawan rusak. `[Confirmed Requirement]`
- **Utang pemeliharaan:** Penamaan fitur, tabel, kolom, dan variabel tidak konsisten, sehingga menyulitkan pengembangan fitur baru seperti AI, input suara, dan integrasi dengan sistem modern. `[Confirmed Requirement]`

**Pernyataan Masalah:** Organisasi membutuhkan aplikasi Daylog yang berdiri sendiri, aman, andal mencegah kehilangan data, memiliki model organisasi dan integrasi berbasis API yang bersih, serta memanfaatkan AI untuk mengurangi beban administratif tanpa mengorbankan privasi pegawai.

## 4. Product Vision

Menjadikan **Daylog** sebagai pusat dokumentasi aktivitas kerja harian yang membantu pegawai dan organisasi bekerja secara transparan, terkoordinasi, dan berbasis bukti:
- Mendokumentasikan pekerjaan secara cepat, konsisten, dan aman dari kehilangan data.
- Meningkatkan transparansi lintas tim dan mempermudah briefing harian yang objektif.
- Membandingkan rencana kerja dengan realisasi secara sistematis untuk mendeteksi hambatan (*blocker*) lebih dini.
- Mengurangi pekerjaan administratif berulang melalui integrasi aktivitas otomatis dan bantuan AI.

**Prinsip Produk:**
1. **Alat produktivitas, bukan alat pengawasan semata:** Daylog tidak dirancang untuk menghukum pegawai berbasis jumlah kata, jumlah aktivitas, atau skor AI. `[Confirmed Requirement]`
2. **Independen terhadap stack & vendor:** Kebutuhan produk tidak mengunci implementasi pada bahasa pemrograman, database, atau penyedia model AI tertentu. `[Confirmed Requirement]`
3. **Security & Privacy by Design:** Prinsip *least privilege*, *deny by default*, pemisahan autentikasi dari data HRIS, dan kepatuhan UU Pelindungan Data Pribadi (UU PDP) diterapkan sejak fondasi awal. `[Confirmed Requirement]`

## 5. Product Goals & Non-Goals

### Product Goals
1. **Paritas & Penggantian Sistem Lama:** Menggantikan seluruh fungsi operasional utama modul Diary/Scrum pada sistem IS tanpa ketergantungan database bersama. `[Confirmed Requirement]`
2. **Keandalan Penyimpanan (Zero Data Loss):** Menghilangkan insiden kehilangan catatan akibat sesi berakhir atau gangguan jaringan melalui *autosave* dan *draft recovery*. `[Confirmed Requirement]`
3. **Efisiensi Briefing Harian:** Menyediakan *Comparator Screen* yang lebih informatif, responsif, dan diperkuat ringkasan AI untuk mempersingkat waktu briefing rutin. `[Confirmed Requirement]`
4. **Integrasi Terstandar:** Menggantikan seluruh penulisan langsung ke database dan akun semu dengan *Data Integration API* yang terautentikasi, idempoten, dan dapat diaudit. `[Confirmed Requirement]`
5. **Ekstensibilitas Masa Depan:** Menyiapkan fondasi bersih untuk kapabilitas lanjutan (AI Comparator & Q&A, MCP Server, Voice Input, External IdP, dan Standalone Mode). `[Confirmed Requirement]`

### Non-Goals
- **Bukan sistem evaluasi kinerja atau tindakan disipliner otomatis:** Daylog dan fitur AI-nya tidak menghasilkan skor kinerja tunggal atau keputusan HR otomatis. `[Confirmed Requirement]`
- **Bukan pengganti sistem sumber (CRM, Helpdesk, HRIS, Jira, Git):** Daylog hanya mengonsumsi dan menampilkan ringkasan aktivitas dari sistem tersebut sebagai konteks kerja. `[Confirmed Requirement]`
- **Bukan platform Multi-Tenant SaaS publik pada fase awal:** Arsitektur awal difokuskan pada *single-tenant per instalasi*. `[Confirmed Requirement]`
- **Bukan proyek migrasi data wajib untuk MVP:** Migrasi data historis dari sistem IS lama dijalankan sebagai fase terpisah agar tidak memblokir peluncuran MVP. `[Confirmed Requirement]`

## 6. Success Metrics

Baseline historis dari sistem IS lama belum tersedia sehingga tidak diasumsikan; pengukuran baseline wajib dilakukan pada 2–4 minggu pertama pasca-peluncuran (atau pra-cutover jika log IS memungkinkan). `[Assumption]`

| Metrik | Definisi & Rumus Penghitungan | Sumber Data | Target Rekomendasi `[Recommendation]` | Periode Evaluasi |
|---|---|---|---|---|
| Daily Daylog Completion Rate | `(Jumlah pegawai wajib isi yang mempublikasikan diary / Jumlah pegawai wajib isi aktif pada hari kerja tersebut) × 100%` (mengecualikan cuti, libur, tidak dijadwalkan) | Database Daylog + data cuti/jadwal kerja | ≥ 85% dalam 60 hari pasca-adopsi penuh | Mingguan & Bulanan |
| Weekly Active Users (WAU) | Jumlah pengguna unik yang login dan membuka/menulis/membaca diary minimal 1 kali dalam 7 hari | Application analytics / session log | ≥ 90% dari total pegawai aktif target | Mingguan |
| Adoption Rate | `(Jumlah unit/tim yang beralih penuh dari IS lama ke Daylog / Total unit target) × 100%` | Admin tracking & log penggunaan | 100% unit target (Helpdesk, QA, HRD, Sales) dalam 90 hari | Bulanan |
| Rata-rata Waktu Pengisian Daylog | Median durasi dari membuka editor hingga menyimpan/publikasi diary harian | Frontend telemetry | ≤ 5 menit per hari (atau turun ≥ 30% dibanding baseline) | Bulanan |
| Efisiensi Briefing Harian | Rata-rata durasi sesi briefing tim menggunakan Comparator Screen & AI Summary | Survei berkala lead tim + telemetry Mode Presentasi | Penurunan durasi briefing ≥ 20% dari baseline | Triwulanan |
| Tingkat Penggunaan Comparator Screen | `(Jumlah sesi briefing/minggu yang membuka Comparator Screen / Total jadwal briefing tim) × 100%` | Frontend telemetry | ≥ 80% untuk tim operasional rutin | Mingguan |
| Tingkat Penerimaan Hasil AI | `(Jumlah saran AI Writing/Summary yang diterima atau disunting ringan / Total generasi AI) × 100%` | AI usage log | ≥ 60% acceptance rate | Bulanan |
| Tingkat Keberhasilan Integrasi | `(Jumlah event integrasi sukses diproses / Total event integrasi diterima) × 100%` | Integration event log | ≥ 99,5% sukses pada percobaan pertama/retry | Harian & Mingguan |
| Tingkat Kegagalan Penyimpanan | `(Jumlah aksi simpan gagal permanen / Total aksi simpan) × 100%` | Backend & client error log | < 0,1% kegagalan simpan; 0 kasus kehilangan draft terverifikasi | Harian |
| Kepuasan Pengguna (CSAT / SUS) | Skor survei kepuasan pengguna (skala 1–5) atau System Usability Scale (0–100) | Survei internal berkala | CSAT ≥ 4,2/5 atau SUS ≥ 75 | Triwulanan |

## 7. Stakeholders & User Personas

### Stakeholders

| Stakeholder | Peran | Kepentingan Utama |
|---|---|---|
| Pak Wardi | Project Sponsor | Penggantian modul IS lama secara tuntas, produk modern & modular, keamanan terjaga, adopsi tinggi |
| Kepala Unit / Manager (Helpdesk, QA, HRD, Sales) | Business Owner Operasional | Visibilitas progres harian, kemudahan briefing lewat Comparator Screen, deteksi dini kendala |
| Tim HRD | Pemilik Kebijakan Kepegawaian | Kepatuhan data cuti/presensi dari Nusawork, keadilan metrik kepatuhan, perlindungan privasi pegawai |
| IT Infrastructure & Security | Penjaga Keamanan & Integrasi | Kepatuhan TLS, eliminasi password lokal Nusawork, stabilitas API integrasi, auditabilitas |
| Product, UI/UX, Engineering, QA | Tim Pengembangan | Kejelasan requirement, kelayakan MVP, spesifikasi yang dapat diuji dan dipelihara |

### User Personas

1. **Pegawai Operasional / Engineer / QA (Member):** Mengisi diary harian di tengah kesibukan kerja. *Pain point:* sering lupa detail pekerjaan di akhir hari, takut tulisan hilang saat sesi habis, malas menulis ulang aktivitas yang sudah tercatat di sistem tiket/Git.
2. **Pegawai Sales (Member — Sales):** Bekerja mobile/lapangan dan perlu menyelaraskan aktivitas harian dengan prospek serta rencana kunjungan 1 minggu ke depan. *Pain point:* harus bolak-balik membuka CRM dan Daylog saat menyusun laporan harian.
3. **Manager / Team Lead (Manager):** Memimpin briefing harian 5–20 anggota tim. *Pain point:* butuh membandingkan rencana kemarin dengan realisasi hari ini secara cepat, menghindari bias urutan pembahasan, dan memantau anggota lintas departemen.
4. **Administrator Sistem (Admin):** Mengelola konfigurasi organisasi, mode identitas, integrasi API, kuota AI, dan audit log. *Pain point:* pada sistem lama sering menangani data rusak, akun semu, dan mapping departemen manual.
5. **Pimpinan / Auditor / Stakeholder Terbatas (Viewer):** Memantau ringkasan progres, tren kepatuhan, atau kendala strategis pada cabang/unit tertentu tanpa perlu mengubah catatan harian.

## 8. Product Scope

| Kategori | Cakupan Fitur | Fase | Status |
|---|---|---|---|
| **In Scope — MVP** | Daylog Entry Management (rich text, struktur/bebas, autosave, draft recovery, versioning, audit trail, aturan 1 entri/hari, batas edit H+1, template departemen, lampiran/tag/link, komentar/reaksi/mention) | MVP | `Confirmed Requirement` |
| **In Scope — MVP** | Team & Organization Management (sinkronisasi Nusawork: pegawai, cabang, departemen, jabatan, hierarki, cuti, presensi; dukungan multi-tim & delegasi) | MVP | `Confirmed Requirement` |
| **In Scope — MVP** | Comparator Screen (matriks tanggal × anggota, Fisher–Yates seed di URL, mode presentasi, 8 status visual, baris Team/Branch Activity, ekspor PDF/Excel) | MVP | `Confirmed Requirement` |
| **In Scope — MVP** | Search & History (kata kunci, pegawai, filter tanggal/tim/cabang, tampilan harian & mingguan berbasis RBAC) | MVP | `Confirmed Requirement` |
| **In Scope — MVP** | Dashboard Kepatuhan & Notifikasi Dasar (in-app & email; perhitungan kepatuhan adil terhadap cuti/libur) | MVP | `Confirmed Requirement` |
| **In Scope — MVP** | Autentikasi: Google Sign-In (SSO) + Lokal NIK & Password; RBAC & Scope Akses | MVP | `Confirmed Requirement` |
| **In Scope — MVP** | Data Integration API Dasar (REST push, webhook, idempotency, identity mapping, Activity Items, panel konteks eksternal Sales, admin log & replay) | MVP | `Confirmed Requirement` |
| **In Scope — MVP** | AI Dasar: AI Writing Assistant (rapikan, format terstruktur, draft dari integrasi) & AI Summarization (pribadi, tim, briefing) + AI Governance dasar | MVP | `Confirmed Requirement` |
| **In Scope — Phase 2** | AI Lanjutan (AI Comparator, AI Q&A bahasa alami), Voice Input (STT Indonesia–Inggris), Scheduled Pull Connector integrasi, Notifikasi WhatsApp/Chat, Mode 3 (Standalone) | Phase 2 | `Recommendation` |
| **In Scope — Phase 3** | MCP Server (OAuth per pengguna untuk asisten AI eksternal), Mode 2 (External IdP: OIDC/SAML/SCIM), Semantic Search, Identity Mode Migration, Migrasi Data Historis IS Lama | Phase 3 | `Recommendation` |
| **Out of Scope** | Multi-tenant SaaS publik, sistem payroll/penilaian kinerja otomatis, manajemen tiket helpdesk/CRM penuh di dalam Daylog, aplikasi native iOS/Android terpisah (cukup web responsif/PWA) | Out of Scope | `Confirmed Requirement` / `Recommendation` |

## 9. Product Modules

### 9.1. Daylog Entry Management
Mengelola siklus hidup *diary entry* harian setiap pegawai secara andal dan teraudit.
- **Aturan Identitas Unik:** Satu *diary entry* per kombinasi `(user_id, entry_date)` berdasarkan zona waktu kerja pegawai/organisasi. `[Confirmed Requirement]`
- **Editor & Format:** Mendukung *rich text* (WYSIWYG tersanitasi), opsi penulisan bebas maupun terstruktur berbasis template departemen (misal: *Selesai, Sedang Dikerjakan, Rencana, Kendala*), lampiran berkas, tag, tautan eksternal, serta komentar, reaksi, dan `@mention`. `[Confirmed Requirement]`
- **Autosave & Draft Recovery:** Menyimpan draft otomatis secara berkala ke server dan *local storage* browser sehingga bila koneksi terputus atau sesi login berakhir, isi catatan tidak hilang dan otomatis ditawarkan untuk dipulihkan saat login kembali. `[Confirmed Requirement]`
- **Rekomendasi Lifecycle Sederhana:** Alih-alih memakai 5 status yang terlalu kompleks (`Draft, Submitted, Edited, Locked, Archived`), direkomendasikan **3 status inti**:
  1. `Draft` — sedang ditulis/tersimpan otomatis, belum dipublikasikan ke tim.
  2. `Published` — sudah diserahkan dan terlihat oleh pihak berwenang; perubahan setelah publikasi tetap berstatus `Published` dengan indikator visual *"Diedit pada [timestamp]"* dan tercatat di riwayat versi (sehingga tidak perlu status terpisah `Edited`).
  3. `Locked` — otomatis terkunci setelah melewati batas waktu perubahan (default **H+1 pukul 23:59** waktu lokal, dapat dikonfigurasi admin per organisasi), hanya dapat dibuka sementara oleh admin dengan alasan tercatat di audit log. Status `Archived` tidak diperlukan pada level entri harian karena retensi ditangani oleh kebijakan arsip sistem. `[Recommendation]`
- **Pengisian Tanggal Sebelumnya (Backdating):** Pegawai dapat mengisi atau mengubah diary pada tanggal sebelumnya dalam rentang toleransi yang dikonfigurasi (default H-1 / H+1). Pengisian di luar batas memerlukan izin/unlock atau dicatat sebagai *late entry* jika diizinkan kebijakan. `[Open Decision]`
- **Penanganan Konflik Konkurensi (Multi-Perangkat / MCP):** Menggunakan *optimistic concurrency control* (nomor `version` / ETag pada setiap penyimpanan). Jika versi di server lebih baru daripada versi yang sedang diedit klien/MCP, sistem menolak penimpaan diam-diam dan menampilkan dialog resolusi konflik (perbandingan sisi-ke-sisi atau opsi salin perubahan) agar tidak ada data yang tertimpa. `[Recommendation]`
- **Panel Konteks Eksternal (Khusus Sales & Modul Terintegrasi):** Menampilkan panel samping (*read-only*) berisi data eksternal relevan—seperti prospek baru, log aktivitas prospek, serta rencana kunjungan/telepon 1 minggu ke depan untuk tim Sales—tanpa mencampurnya langsung ke teks diary kecuali pegawai memilih menariknya. `[Confirmed Requirement]`

### 9.2. Team & Organization Management
Memisahkan secara tegas tiga konsep yang sebelumnya tercampur di sistem lama:
1. **Struktur Organisasi (*Organizational Units*):** Hierarki formal perusahaan (Cabang, Departemen, Divisi) yang disinkronkan dari Nusawork. `[Confirmed Requirement]`
2. **Hierarki Pelaporan (*Reporting Relationships*):** Relasi atasan langsung–bawahan (termasuk dukungan lintas departemen dan delegasi/atasan sementara pada periode tertentu). `[Confirmed Requirement]`
3. **Tim Kerja (*Teams*):** Grup kolaborasi fungsional atau lintas fungsi (misal Tim Briefing Helpdesk, Tim Proyek X) di mana satu pegawai dapat menjadi anggota lebih dari satu tim. `[Confirmed Requirement]`

**Dampak Perubahan Struktur terhadap Akses Historis `[Confirmed Requirement]`:**
- Ketika pegawai berpindah tim/cabang atau berganti atasan, kepemilikan *diary entry* tetap melekat pada `user_id` internal yang stabil.
- **Atasan baru** memperoleh akses baca terhadap riwayat diary historis bawahannya (dengan opsi pembatasan jendela waktu, misalnya penuh atau 6 bulan terakhir sesuai pengaturan admin) untuk menjaga kontinuitas manajerial.
- **Atasan lama** otomatis kehilangan akses terhadap diary pegawai tersebut segera setelah perpindahan efektif (kecuali masih memiliki hak akses dari cakupan lain seperti cabang/viewer).

### 9.3. Comparator Screen
Fitur inti untuk briefing harian berbentuk matriks **Baris = Anggota Tim** dan **Kolom = Tanggal**, dilengkapi baris/bagian terpisah untuk **Team/Branch Activity** (aktivitas tanpa pemilik individual seperti laporan cabang engineer). `[Confirmed Requirement]`

- **Evaluasi Batas 8 Kolom:** Batas maksimal 8 kolom dari sistem lama **direkomendasikan tetap dipertahankan sebagai batas default tampilan layar** (misalnya 2 kolom bawaan: hari kerja sebelumnya & hari ini; dapat ditambah mundur 1 hari per klik hingga maksimal 8 kolom sekaligus di viewport) agar keterbacaan matriks tetap optimal di layar desktop/proyektor. Untuk rentang lebih dari 8 hari, pengguna diarahkan ke paginasi kolom atau ekspor PDF/Excel. `[Recommendation]`
- **Hari Kerja Sebelumnya vs. Hari Kalender Sebelumnya:** Direkomendasikan **default menggunakan hari kerja sebelumnya** (berdasarkan kalender kerja organisasi, sehingga pada hari Senin perbandingan otomatis menampilkan Jumat dan Senin), dengan tombol toggle cepat untuk menyertakan hari libur/akhir pekan bila diperlukan (misal untuk tim shift/Helpdesk 24/7). `[Recommendation]`
- **Pengacakan Urutan & Berbagi Tautan:** Menggunakan algoritma **Fisher–Yates** dengan `seed` acak yang disimpan pada parameter URL agar urutan konsisten dalam satu sesi dan saat tautan dibagikan, namun berubah ketika sesi baru dibuka. Tersedia opsi pengurutan manual atau alfabetis (nama). Setiap penerima tautan tetap wajib melewati pemeriksaan autentikasi dan RBAC; baris pegawai yang tidak berhak diakses disaring otomatis oleh server. `[Confirmed Requirement]`
- **8 Kondisi Status Sel (Visual & Logis) `[Confirmed Requirement]`:**

| Status | Makna Logis | Penanda Visual (Rekomendasi) |
|---|---|---|
| Sudah mengisi | Entri berstatus `Published` atau `Locked` | Latar putih bersih + badge hijau "Terisi" |
| Belum mengisi | Hari kerja aktif, belum ada entri maupun draft | Latar merah muda lembut + badge merah "Kosong" |
| Masih draft | Ada entri berstatus `Draft` (hanya terlihat oleh pemilik; bagi pihak lain tampil sebagai "Belum dipublikasikan" agar isi draft tetap privat) | Badge kuning/oranye "Draft" / "Belum Dipublikasikan" |
| Cuti | Terdaftar cuti disetujui pada data HRIS/kalender | Latar abu-abu kebiruan + badge "Cuti" |
| Hari libur | Hari libur nasional/perusahaan pada kalender kerja | Kolom/sel berarsir abu-abu + label "Libur" |
| Tidak dijadwalkan bekerja | Hari non-kerja sesuai jadwal/shift pegawai | Latar abu-abu terang + label "Off / Tidak Dijadwalkan" |
| Belum diketahui status kerjanya | Data jadwal/presensi dari HRIS belum tersedia/gagal sinkron | Badge abu-abu bergaris putus "Status Tidak Diketahui" |
| Hanya aktivitas otomatis | Tidak ada catatan manual pegawai, tetapi terdapat *Activity Items* dari integrasi | Latar biru muda + badge "Hanya Aktivitas Integrasi" |

- **Fitur Pendukung:** Mode presentasi (*fullscreen* dengan navigasi fokus per pegawai), filter tim/departemen/cabang/pegawai, panel ringkasan/perbandingan AI, ekspor PDF & Excel, serta *virtual scrolling* atau paginasi untuk tim beranggota banyak (> 30 orang). `[Confirmed Requirement]`

### 9.4. Search & History
- **Pencarian Terstruktur:** Mendukung pencarian kata kunci (isi diary, komentar, aktivitas integrasi), pegawai, rentang tanggal, tim, departemen, cabang, tag, dan sumber integrasi. `[Confirmed Requirement]`
- **Riwayat Harian & Mingguan:** Tampilan linimasa pribadi dan per pegawai (bawaan 7 hari terakhir dengan rentang kustom), tetap menampilkan hari kosong beserta status hari kerja/cuti/libur. `[Confirmed Requirement]`
- **Keamanan Hasil Pencarian:** Filter hak akses (*authorization filter*) diterapkan langsung pada level kueri/indeks sehingga potongan teks (*snippet*) maupun jumlah hasil tidak pernah membocorkan keberadaan atau isi diary di luar kewenangan pengguna. `[Confirmed Requirement]`
- **Semantic Search:** Dijadwalkan pada Phase 3 sebagai ekstensi pencarian berbasis makna setelah tata kelola AI dan indeks vektor matang. `[Recommendation]`

### 9.5. Dashboard & Reporting
Menyediakan tampilan ringkas yang berbeda sesuai peran: **Pegawai** (riwayat kepatuhan pribadi, draft tertunda, ringkasan aktivitas), **Manager** (kepatuhan tim, tren pengisian, daftar kendala/blocker, ringkasan aktivitas tim), dan **Admin** (statistik adopsi aplikasi, kesehatan integrasi, penggunaan kuota AI). `[Confirmed Requirement]`

- **Rumus Kepatuhan Eksplisit `[Confirmed Requirement]`:**
  $$\text{Tingkat Kepatuhan (\%)} = \frac{\text{Jumlah Hari Kerja Wajib dengan Status Published/Locked}}{\text{Total Hari Kerja Wajib}} \times 100\%$$
  - **Hari Kerja Wajib** = Total hari dalam periode dikurangi hari **Cuti**, **Hari Libur**, dan **Tidak Dijadwalkan Bekerja**.
  - Hari dengan status **Hanya Aktivitas Integrasi** atau **Masih Draft** **tidak dihitung** sebagai diary yang diselesaikan, kecuali pegawai telah meninjau dan mempublikasikannya.
  - Hari dengan status **Belum Diketahui Status Kerjanya** dipisahkan dalam catatan tersendiri agar tidak memicu penalti kepatuhan palsu saat sinkronisasi HRIS terganggu.
- **Batasan Etis:** Dashboard dilarang menampilkan peringkat "pegawai paling produktif" berdasarkan jumlah kata, jumlah item integrasi, atau opini AI. `[Confirmed Requirement]`

### 9.6. Notification & Reminder
- **Jenis Notifikasi:** Pengingat pengisian diary harian, pengingat diary masih berstatus `Draft` menjelang batas waktu, pengingat batas waktu perubahan (`H+1`), notifikasi komentar & `@mention`, serta notifikasi kegagalan integrasi/sinkronisasi bagi Admin. `[Confirmed Requirement]`
- **Prioritas Channel `[Recommendation]`:**
  1. **P0 (MVP):** In-app notification + Email (untuk mention, komentar, alert admin, dan pengingat terlewat).
  2. **P1 (Phase 2):** Web Push Notification (PWA) + integrasi WhatsApp / platform chat perusahaan (misal Google Chat / Slack).
- **Aturan Anti-Spam & Konteks Kerja:** Pengingat harian otomatis dilewati jika pegawai sudah mempublikasikan diary, sedang cuti, hari libur, atau di luar hari/jam kerja sesuai zona waktu lokal. Pengguna dapat mengatur preferensi notifikasi pribadi (dengan batas minimum pengingat wajib yang dapat diatur organisasi). `[Confirmed Requirement]`
