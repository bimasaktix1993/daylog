# Product Requirements Document (PRD) — Daylog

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

## 10. User Roles & Permission Matrix

Sistem menerapkan **Role-Based Access Control (RBAC)** yang dipadukan dengan **Data Access Scope** berprinsip *least privilege* dan *deny by default*. Seluruh kebijakan otorisasi wajib ditegakkan secara konsisten di sisi server untuk UI, REST API, MCP, pencarian, ekspor PDF/Excel, unduhan lampiran, notifikasi, dan konteks yang dikirim ke model AI. `[Confirmed Requirement]`

### Definisi Role & Cakupan Akses (*Scope*)
Hanya digunakan **4 role inti** agar pengelolaan hak akses tetap sederhana; kebutuhan baca lintas organisasi (misal untuk audit khusus) diberikan melalui penetapan *scope* pada role **Viewer**, bukan dengan menambah role baru. `[Recommendation]`

- **Member (Pegawai):** Pengguna reguler yang mengisi diary harian dan berkolaborasi dalam tim. Cakupan default: `Own Data` (tulis/baca) + `Assigned Teams` (baca diary rekan satu tim jika diaktifkan oleh kebijakan tim/organisasi).
- **Manager (Atasan):** Pemimpin tim atau atasan langsung. Cakupan default: `Own Data` + `Direct Team` + `Organizational Hierarchy` (bawahan langsung & tidak langsung sesuai struktur pelaporan) + `Assigned Teams` + delegasi sementara jika aktif.
- **Viewer:** Pihak dengan kebutuhan pemantauan/briefing terbatas (misal pimpinan cabang, HRD, atau auditor). Cakupan dikonfigurasi secara eksplisit per pengguna: `Assigned Teams`, `Department`, `Branch`, atau `Organization-wide` (khusus baca).
- **Administrator:** Pengelola konfigurasi sistem, pengguna, integrasi, dan keamanan. Cakupan: konfigurasi sistem penuh, namun **tidak otomatis memiliki hak baca isi diary pegawai** kecuali secara terpisah diberi role/scope `Viewer` dengan jejak audit. `[Confirmed Requirement]`

### Permission Matrix

| Operasi Utama | Member (Pegawai) | Manager (Atasan) | Viewer | Administrator |
|---|---|---|---|---|
| Membaca diary | Own + Assigned Teams (jika diizinkan) | Own + Hierarchy + Assigned Teams + Delegasi | Sesuai scope ditetapkan (read-only) | Tidak default (hanya metadata/kepatuhan; isi butuh izin terpisah) |
| Membuat diary | Own (1/hari) | Own (1/hari) | Tidak | Tidak (kecuali juga berperan Member) |
| Mengubah diary | Own (sebelum `Locked`) | Own (sebelum `Locked`) | Tidak | Unlock entri `Locked` (dengan alasan tercatat); tidak mengedit konten |
| Menghapus / mengarsipkan | Hapus `Draft` sendiri saja | Hapus `Draft` sendiri saja | Tidak | Arsipkan/kelola kebijakan retensi sistem |
| Mengomentari & reaksi | Pada diary yang berhak dibaca | Pada diary yang berhak dibaca | Opsional (default: tidak, dapat diaktifkan per scope) | Tidak |
| Mengekspor (PDF/Excel) | Own | Sesuai cakupan baca | Sesuai cakupan baca (jika diizinkan) | Laporan kepatuhan agregat (tanpa isi diary) |
| Menggunakan AI | Writing Assistant & Summary (Own) | Writing Assistant + Summary/Comparator/Q&A (sesuai scope) | Summary & Q&A (sesuai scope) | Konfigurasi provider & kuota AI |
| Menggunakan MCP (Phase 3) | Ya (sesuai izin & scope sendiri) | Ya (sesuai izin & scope sendiri) | Read-only (sesuai scope) | Konfigurasi kebijakan & pencabutan token MCP |
| Mengelola integrasi | Tidak | Tidak | Tidak | Ya (CRUD sumber, mapping, kredensial, replay) |
| Mengelola pengguna & tim | Tidak | Usulkan/kelola tim kerja miliknya (opsional) | Tidak | Ya (user, role, scope, struktur manual/override) |
| Melihat audit log | Riwayat versi diary sendiri | Riwayat versi diary dalam scope | Tidak (kecuali diberi izin audit) | Ya (security, system, integration, AI, MCP log) |

### Skenario Otorisasi Khusus `[Confirmed Requirement]`
1. **Pegawai menjadi anggota beberapa tim:** Hak akses merupakan gabungan (*union*) dari seluruh tim aktif yang diikutinya; pada Comparator Screen, pegawai dapat memilih filter tim tertentu.
2. **Atasan memiliki bawahan lintas departemen:** Evaluasi akses memprioritaskan `Reporting Relationships` secara langsung sehingga atasan tetap dapat melihat seluruh bawahannya meskipun berbeda departemen atau cabang.
3. **Pegawai pindah cabang/departemen:** Kepemilikan diary tetap terikat pada `user_id` internal. Atasan/viewer pada cabang lama otomatis kehilangan akses begitu perpindahan efektif, sedangkan atasan/viewer cabang baru memperoleh akses sesuai kebijakan kontinuitas.
4. **Atasan berganti:** Sesuai keputusan bisnis, **atasan baru memperoleh akses baca terhadap riwayat diary historis bawahannya** (dapat dibatasi jendela waktu oleh admin, default penuh untuk konteks kerja), dan **atasan lama langsung kehilangan akses** saat relasi pelaporan berakhir. `[Confirmed Requirement]`
5. **User dinonaktifkan (keluar/resign):** Seluruh sesi web, token Google SSO, token lokal, dan token MCP segera dicabut. Pengguna tidak dapat login melalui metode apa pun, tetapi diary historis tetap tersimpan sebagai arsip organisasi dan masih dapat diakses pihak berwenang.
6. **Viewer dengan akses terbatas:** Viewer yang hanya diberi cakupan `Branch: Medan` atau `Department: Sales` hanya dapat melihat daftar pegawai, Comparator Screen, hasil pencarian, dan ringkasan AI dalam batas cakupan tersebut; upaya membuka URL atau API di luar cakupan mengembalikan respons `403 Forbidden`.
7. **Administrator tanpa akses baca isi diary:** Administrator dapat melihat dashboard kepatuhan, status integrasi, dan log sistem, tetapi tidak dapat membuka isi teks diary pegawai, lampiran pribadi, atau hasil AI konten diary tanpa penetapan scope baca terpisah yang terekam di *security audit log*.

## 11. Business Rules

| Rule ID | Aturan Bisnis | Status |
|---|---|---|
| `BR-001` | Setiap pegawai hanya dapat memiliki maksimal **1 diary entry per tanggal kerja** `(user_id, entry_date)`. | `Confirmed Requirement` |
| `BR-002` | Siklus hidup diary terdiri dari 3 status: `Draft`, `Published`, dan `Locked`. Status `Draft` bersifat privat hanya bagi pemiliknya. | `Recommendation` |
| `BR-003` | Daylog otomatis berstatus `Locked` setelah melewati batas waktu perubahan (default **H+1 pukul 23:59** zona waktu organisasi). Pembukaan kunci oleh Admin wajib disertai alasan dan dicatat di audit log. | `Confirmed Requirement` |
| `BR-004` | Pengisian *backdate* di luar jendela toleransi default (H-1) memerlukan kebijakan organisasi yang diaktifkan atau penandaan sebagai *late submission*. | `Open Decision` |
| `BR-005` | Pegawai dengan status **Cuti**, **Hari Libur**, atau **Tidak Dijadwalkan Bekerja** dikecualikan dari pembagi (*denominator*) tingkat kepatuhan dan tidak menerima pengingat pengisian diary. | `Confirmed Requirement` |
| `BR-006` | Aktivitas dari *Data Integration API* disimpan terpisah sebagai *Activity Items*. Keberadaan aktivitas otomatis saja **tidak** mengubah status kepatuhan diary menjadi selesai. | `Confirmed Requirement` |
| `BR-007` | Pegawai dapat menyembunyikan *Activity Item* tertentu dari tampilan diary, namun item tersebut **tetap terlihat oleh atasan yang berwenang** dengan penanda visual *"Disembunyikan oleh pegawai"*. | `Confirmed Requirement` |
| `BR-008` | Aktivitas sistem yang tidak memiliki pemilik individual (misal laporan harian engineer per cabang) disimpan sebagai **Team/Branch Activity**, ditampilkan terpisah pada Comparator Screen, dan tidak menggunakan akun pegawai semu serta tidak masuk hitungan kepatuhan individu. | `Confirmed Requirement` |
| `BR-009` | Perubahan struktur pelaporan memberi **atasan baru akses baca terhadap riwayat diary historis bawahannya** dan mencabut akses atasan lama secara langsung. | `Confirmed Requirement` |
| `BR-010` | Pada Mode 1, **Nusawork** adalah *source of truth* data pegawai, struktur, cuti, dan presensi; autentikasi murni ditangani melalui **Google Sign-In (SSO)** atau **lokal NIK + password** yang dikelola Daylog. | `Confirmed Requirement` |
| `BR-011` | Seluruh keluaran AI wajib diberi label eksplisit sebagai hasil AI, memisahkan fakta sumber dari interpretasi, tidak boleh mengubah/mempublikasikan diary tanpa konfirmasi pengguna, dan dilarang menjadi dasar tunggal evaluasi kinerja atau tindakan disipliner. | `Confirmed Requirement` |
| `BR-012` | Pengacakan urutan anggota pada Comparator Screen menggunakan algoritma **Fisher–Yates** berbasis `seed` pada URL agar konsisten dalam satu sesi dan berubah saat sesi baru dibuka. | `Confirmed Requirement` |

## 12. User Journey & User Flow

### Ringkasan 14 Alur Pengguna Utama
1. **Login Pertama:** Pengguna membuka Daylog → memilih **Masuk dengan Google** (validasi email Workspace & pencocokan pegawai aktif) atau **Masuk dengan NIK & Password** (untuk login pertama via NIK, pengguna menetapkan password melalui tautan aktivasi/undangan aman) → diarahkan ke onboarding.
2. **Onboarding Pegawai:** Menampilkan profil tersinkronisasi dari Nusawork (nama, cabang, departemen, tim, atasan), pilihan template default departemen, pengaturan zona waktu/notifikasi, lalu masuk ke halaman *Today's Daylog*.
3. **Mengisi Daylog Harian:** Pengguna membuka editor hari ini → melihat template departemen & panel samping *Activity Items* (serta panel konteks 1 minggu ke depan untuk Sales) → menulis/menarik aktivitas → *autosave* berjalan otomatis → klik **Publikasikan**.
4. **Memulihkan Draft:** Saat koneksi terputus atau sesi habis, perubahan tersimpan di *local storage* dengan banner status offline/sesi habis → setelah koneksi pulih atau login ulang, sistem mendeteksi draft lokal lebih baru daripada server dan menampilkan tombol **Pulihkan Draft** atau **Bandingkan**.
5. **Mengisi Daylog Melalui Suara (Phase 2):** Klik ikon mikrofon → izin mikrofon dicek (jika ditolak, tampil panduan + fallback ketik manual) → rekam suara → unggah & transkripsi STT → tampil preview teks untuk disunting atau dirapikan AI → masukkan ke editor.
6. **Menggunakan AI Writing Assistant:** Pengguna klik **Rapikan dengan AI** atau **Buat Draft dari Aktivitas** → sistem kirim konteks terfilter ke AI → tampil preview berlabel *"Dihasilkan AI"* berdampingan dengan teks asli → pengguna pilih **Terapkan**, **Sunting**, atau **Tolak**.
7. **Melihat Aktivitas dari Integrasi:** Panel *Activity Items* menampilkan aktivitas harian (tiket, commit, prospek, work order) dengan tautan ke sistem sumber; pengguna bisa menarik ke diary, memberi catatan konteks, atau menyembunyikan item (dengan catatan tetap terlihat atasan).
8. **Melihat Daylog Tim:** Pengguna/Manager membuka menu **Tim** → memilih tim/departemen/cabang → melihat daftar atau tampilan mingguan per pegawai → klik entri untuk membaca detail, komentar, atau reaksi.
9. **Briefing Menggunakan Comparator Screen:** Lead tim membuka **Comparator Screen** → pilih tim (default tanggal: hari kerja sebelumnya & hari ini; urutan acak Fisher–Yates ber-seed di URL) → aktifkan **Mode Presentasi** → bagikan URL (opsional; penerima difilter RBAC) → tinjau baris pegawai & baris *Team/Branch Activity* → ekspor PDF/Excel bila perlu.
10. **Melihat Ringkasan Tim dari AI:** Dari halaman Tim atau Comparator Screen, Manager klik **Ringkas Briefing AI** → sistem memverifikasi hak akses lalu merangkum progres, rencana, dan blocker dengan sitasi ke diary sumber.
11. **Menghubungkan Asisten AI Eksternal via MCP (Phase 3):** Pengguna membuka Pengaturan Pribadi → **Koneksi MCP** → memulai alur OAuth dari klien AI (misal Claude) → memilih scope izin (*read/write*) → menyetujui otorisasi → token tercatat dan dapat dicabut kapan saja.
12. **Mengonfigurasi Integrasi Baru:** Admin membuka **Admin → Integrasi** → daftarkan sumber baru (misal CRM/Helpdesk) → pilih metode (REST Push / Webhook) → generate API Key/Client Credentials & Webhook Secret → atur aturan *identity mapping* → uji kirim event → pantau log & *failed queue*.
13. **Mengelola User & Hak Akses:** Admin membuka **Admin → Pengguna & Tim** → melihat hasil sinkronisasi Nusawork → menetapkan role (Member/Manager/Viewer/Admin), cakupan akses, keanggotaan tim lintas fungsi, atau delegasi atasan sementara.
14. **Mengubah Mode Identitas (Phase 3):** Admin membuka **Admin → Identitas** → pilih mode target → jalankan *dry-run mapping* untuk mendeteksi konflik identitas → konfirmasi migrasi dengan jendela pemeliharaan → sistem mencabut sesi lama dan memverifikasi integritas kepemilikan diary.

### Diagram Alur Kunci

#### Alur Pengisian Daylog, Autosave, Draft Recovery, & AI Writing Assistant
```mermaid
flowchart TD
    A["Buka Halaman Daylog Hari Ini"] --> B{"Ada Draft Lokal Lebih Baru?"}
    B -- "Ya" --> C["Tampilkan Banner Pemulihan Draft"]
    C --> D["Pulihkan ke Editor"]
    B -- "Tidak" --> E["Muat Entri Server & Panel Activity Items"]
    D --> F["Menulis / Tarik Aktivitas / Pakai AI Assistant"]
    E --> F
    F --> G{"Koneksi & Sesi Aktif?"}
    G -- "Ya" --> H["Autosave ke Server (Optimistic Version Check)"]
    G -- "Tidak" --> I["Simpan ke Local Storage + Indikator Offline"]
    H --> J{"Konflik Versi Terdeteksi?"}
    J -- "Ya" --> K["Dialog Resolusi Konflik (Bandingkan Versi)"]
    J -- "Tidak" --> L["Draft Tersimpan"]
    L --> M["Klik Publikasikan"]
    M --> N["Status Published + Catat Versi & Audit Log"]
```

#### Alur Briefing Comparator Screen & Penegakan RBAC
```mermaid
flowchart TD
    A["Buka Comparator Screen / Tautan Dibagikan"] --> B["Verifikasi Sesi & RBAC Scope di Server"]
    B --> C{"Pengguna Berhak Mengakses?"}
    C -- "Tidak" --> D["Tampilkan 403 Forbidden / Filter Baris Tidak Berhak"]
    C -- "Ya" --> E{"Ada Parameter Seed di URL?"}
    E -- "Ya" --> F["Urutkan Anggota dengan Fisher-Yates (Seed URL)"]
    E -- "Tidak" --> G["Generate Seed Baru & Update URL"]
    G --> F
    F --> H["Muat Matriks Tanggal (Default: Hari Kerja Lalu & Hari Ini)"]
    H --> I["Tampilkan 8 Status Sel + Baris Team/Branch Activity"]
    I --> J["Mode Presentasi / AI Summary / Ekspor PDF-Excel"]
```

## 13. User Stories & Acceptance Criteria

### US-01 — Autosave & Draft Recovery (`FR-DIARY-003`)
**As a** Pegawai, **I want** catatan diary saya tersimpan otomatis dan dapat dipulihkan jika internet putus atau sesi login habis, **So that** saya tidak pernah kehilangan tulisan pekerjaan harian saya.
- **Happy Path:** **Given** pegawai sedang mengetik di editor diary dengan koneksi aktif, **When** jeda mengetik mencapai 3 detik (atau tiap 15 detik), **Then** sistem menyimpan draft ke server secara otomatis dan menampilkan indikator *"Tersimpan pada HH:MM"*.
- **Edge Case (Offline/Sesi Habis):** **Given** pegawai sedang menulis diary dan koneksi terputus atau sesi login berakhir, **When** pegawai mengetik perubahan tambahan lalu login kembali, **Then** sistem menyimpan perubahan di penyimpanan lokal browser dan menawarkan pemulihan draft tanpa menimpa data server secara diam-diam.
- **Negative Path (Konflik Versi):** **Given** diary yang sama diubah dari perangkat lain sehingga nomor versi server meningkat, **When** perangkat pertama mencoba menyimpan perubahan lama, **Then** sistem menolak penimpaan otomatis dan menampilkan perbandingan versi untuk dipilih pengguna.

### US-02 — Briefing dengan Comparator Screen (`FR-COMP-001`, `FR-COMP-002`)
**As a** Manager, **I want** membuka tampilan matriks diary tim dengan urutan anggota acak yang konsisten via tautan dan menampilkan status cuti/libur/aktivitas tim, **So that** briefing harian berjalan objektif, cepat, dan adil.
- **Happy Path:** **Given** Manager membuka Comparator Screen untuk Tim Helpdesk pada hari Senin, **When** halaman dimuat tanpa parameter kustom, **Then** sistem menampilkan kolom hari kerja sebelumnya (Jumat) dan hari ini (Senin), mengacak urutan anggota dengan Fisher–Yates, menyimpan `seed` di URL, dan menampilkan baris terpisah untuk *Team/Branch Activity*.
- **Negative Path (Tautan Lintas Akses):** **Given** Manager membagikan URL Comparator Screen kepada Viewer yang hanya berhak melihat Cabang Medan, **When** Viewer membuka URL tersebut, **Then** sistem tetap menggunakan `seed` yang sama untuk urutan, tetapi hanya merender anggota Cabang Medan dan menyembunyikan anggota cabang lain tanpa membocorkan namanya.

### US-03 — Bantuan AI Writing Assistant (`FR-AI-001`)
**As a** Pegawai, **I want** merapikan catatan mentah atau menyusun draft diary dari aktivitas integrasi menggunakan AI, **So that** waktu administratif berkurang dan catatan lebih mudah dipahami saat briefing.
- **Happy Path:** **Given** pegawai memiliki 4 *Activity Items* dari Helpdesk pada hari ini, **When** pegawai mengklik **Buat Draft dengan AI**, **Then** sistem menghasilkan saran terstruktur (*Selesai, Sedang Dikerjakan, Rencana, Kendala*) dengan label *"Hasil AI"* yang dapat ditinjau, disunting, atau ditolak sebelum disimpan.
- **Negative Path (Layanan AI Gangguan):** **Given** penyedia layanan AI tidak dapat dijangkau atau kuota habis, **When** pegawai menekan tombol AI, **Then** sistem menampilkan pesan informatif bahwa layanan AI sedang tidak tersedia dan pegawai tetap dapat menulis/menyimpan diary secara manual tanpa hambatan.

### US-04 — Integrasi Aktivitas Eksternal & Privasi (`FR-INT-001`, `FR-INT-003`)
**As a** Pegawai Sales, **I want** melihat aktivitas CRM harian serta panel rencana kunjungan 1 minggu ke depan di samping editor diary, **So that** saya tidak perlu menyalin data berulang kali.
- **Happy Path:** **Given** sistem CRM mengirim aktivitas prospek melalui Data Integration API dengan `idempotency_key` valid, **When** pegawai Sales membuka diary tanggal terkait, **Then** aktivitas tampil sebagai *Activity Item* terpisah lengkap dengan tautan sumber, dan jadwal 1 minggu ke depan tampil di panel konteks *read-only*.
- **Edge Case (Duplikasi & Sembunyikan):** **Given** CRM mengirim ulang event dengan `(integration_source, external_id)` yang sama, **When** API memproses payload, **Then** sistem tidak membuat duplikat; dan jika pegawai menyembunyikan item tersebut, item tidak tampil di tampilan publik tim namun tetap terlihat oleh atasan dengan penanda *"Disembunyikan oleh pegawai"*.

### US-05 — Autentikasi & Penonaktifan Pegawai (`FR-AUTH-001`, `FR-AUTH-002`)
**As a** Administrator Keamanan, **I want** autentikasi hanya berjalan lewat Google SSO atau lokal NIK+password dan langsung memblokir pegawai yang berstatus keluar di Nusawork, **So that** tidak ada kredensial HRIS yang tersimpan lokal dan tidak ada akses tidak sah dari mantan pegawai.
- **Happy Path:** **Given** pegawai aktif terdaftar di Nusawork dengan email Google Workspace perusahaan, **When** pegawai login melalui Google Sign-In, **Then** sistem memvalidasi klaim `hd` domain perusahaan dan `email_verified`, mencocokkan ke `user_id` internal, dan membuat sesi aktif.
- **Negative Path (Pegawai Keluar):** **Given** status pegawai di Nusawork berubah menjadi nonaktif/keluar, **When** sinkronisasi selesai dan mantan pegawai mencoba login via Google SSO maupun lokal NIK+password, **Then** seluruh sesi aktif dicabut dan upaya login ditolak dengan pesan akun tidak aktif.

## 14. Functional Requirements

| Requirement ID | Module | Requirement | Business Value | Actor | Priority | Release | Business Rules | Acceptance Criteria | Dependencies | Requirement Status |
|---|---|---|---|---|---|---|---|---|---|---|
| `FR-DIARY-001` | Daylog Entry | CRUD diary entry harian (1 entri per pegawai per hari) dengan editor rich text tersanitasi, mode bebas/terstruktur, lampiran, tag, dan tautan eksternal | Standarisasi dokumentasi kerja harian | Member, Manager | P0 | MVP | `BR-001`, `BR-002` | Entri tersimpan unik per `(user_id, entry_date)`; HTML berbahaya dibersihkan | Auth, Org | `Confirmed` |
| `FR-DIARY-002` | Daylog Entry | Template diary yang dapat dikonfigurasi per departemen | Mempercepat pengisian sesuai karakter unit | Admin, Member | P1 | MVP | `BR-001` | Template departemen otomatis ditawarkan pada entri baru | Admin Settings | `Confirmed` |
| `FR-DIARY-003` | Daylog Entry | Autosave berkala, penyimpanan lokal offline, draft recovery, dan optimistic concurrency control | Mencegah kehilangan data dan penimpaan antar-perangkat | Member, Manager | P0 | MVP | `BR-002` | Lihat US-01; 0 kehilangan draft saat sesi habis/offline | Browser Storage | `Confirmed` |
| `FR-DIARY-004` | Daylog Entry | Riwayat versi setiap publikasi/suntingan, penguncian otomatis H+1, dan fitur unlock oleh Admin dengan alasan | Auditabilitas dan integritas catatan historis | Member, Admin | P0 | MVP | `BR-002`, `BR-003` | Setiap edit pasca-publish membuat snapshot versi; entri terkunci pasca H+1 | Audit Log | `Confirmed` |
| `FR-DIARY-005` | Daylog Entry | Komentar, reaksi emoji, dan `@mention` pada diary yang berhak diakses | Kolaborasi asinkron langsung pada konteks pekerjaan | Member, Manager | P1 | MVP | RBAC Scope | Mention memicu notifikasi hanya bagi pengguna yang berhak membaca entri | Notification, RBAC | `Confirmed` |
| `FR-DIARY-006` | Daylog Entry | Panel konteks eksternal *read-only* di samping editor (prospek baru, log aktivitas, rencana 1 minggu ke depan untuk Sales) | Paritas operasional tim Sales tanpa mencampur teks manual | Member (Sales) | P1 | MVP | `BR-006` | Panel memuat data eksternal 7 hari ke depan; tidak mengubah isi diary otomatis | Data Integration API | `Confirmed` |
| `FR-ORG-001` | Team & Org | Sinkronisasi pegawai, cabang, departemen, jabatan, hierarki atasan, cuti, dan presensi dari Nusawork | Sumber kebenaran struktur organisasi yang akurat | System, Admin | P0 | MVP | `BR-010` | Sinkronisasi terjadwal & manual mencatat log hasil dan menonaktifkan pegawai keluar | Nusawork API | `External Dependency` |
| `FR-ORG-002` | Team & Org | Pengelolaan tim kerja lintas fungsi (multi-tim), perpindahan unit, dan delegasi atasan sementara | Memisahkan grup briefing dari struktur formal | Admin, Manager | P0 | MVP | `BR-009` | 1 pegawai bisa di >1 tim; pergantian atasan langsung mengalihkan akses historis | RBAC | `Confirmed` |
| `FR-COMP-001` | Comparator | Matriks tanggal × anggota tim (default hari kerja lalu & hari ini, maks 8 kolom layar), 8 status sel visual/logis, dan baris terpisah Team/Branch Activity | Fitur utama briefing harian yang objektif | Manager, Member, Viewer | P0 | MVP | `BR-005`, `BR-008` | Lihat US-02; 8 kondisi status tampil akurat | Org, HRIS Leave | `Confirmed` |
| `FR-COMP-002` | Comparator | Pengacakan Fisher–Yates ber-seed di URL, opsi urutan manual/nama, mode presentasi fullscreen, dan ekspor PDF/Excel sesuai RBAC | Briefing adil dan siap dibagikan dengan aman | Manager, Viewer | P0 | MVP | `BR-012` | URL seed mereproduksi urutan; penerima difilter RBAC; ekspor menghormati scope | RBAC | `Confirmed` |
| `FR-SRCH-001` | Search & History | Pencarian kata kunci, pegawai, tanggal, tim, departemen, cabang, tag, sumber aktivitas, serta riwayat mingguan per pegawai | Menemukan progres dan histori kerja dengan cepat | Semua Role (sesuai scope) | P0 | MVP | RBAC Scope | Hasil tidak pernah membocorkan entri/snippet di luar hak akses | RBAC | `Confirmed` |
| `FR-SRCH-002` | Search & History | Pencarian semantik berbasis makna terhadap riwayat diary dalam cakupan akses | Penemuan informasi lintas istilah | Manager, Viewer, Member | P2 | Phase 3 | RBAC Scope | Pre-filtering RBAC dilakukan sebelum retrieval vektor | AI Infrastructure | `Recommendation` |
| `FR-DASH-001` | Dashboard | Dashboard kepatuhan (mengecualikan cuti/libur/off & memisahkan aktivitas integrasi), tren pengisian, kendala, dan statistik integrasi/aplikasi | Visibilitas operasional yang adil | Member, Manager, Admin | P1 | MVP | `BR-005`, `BR-006` | Rumus kepatuhan sesuai Bagian 9.5; tanpa metrik skor produktivitas tunggal | HRIS Leave, Integration | `Confirmed` |
| `FR-NOTIF-001` | Notification | Pengingat pengisian, pengingat draft/batas H+1, notifikasi mention/komentar, dan alert error integrasi via In-App & Email | Meningkatkan kepatuhan tanpa spam | Semua Role | P1 | MVP | `BR-005` | Tidak mengirim pengingat pada hari cuti/libur/sudah publish | Work Calendar | `Confirmed` |
| `FR-NOTIF-002` | Notification | Kanal notifikasi tambahan melalui Web Push (PWA) dan integrasi WhatsApp/Chat perusahaan | Menjangkau pegawai lapangan/mobile | Member, Manager | P2 | Phase 2 | `BR-005` | Pengguna dapat mengaktifkan/mematikan kanal per preferensi | External Chat/WA API | `Recommendation` |
| `FR-AI-001` | AI Features | AI Writing Assistant (rapikan teks, format 4 bagian, draft dari integrasi) & AI Summarization (pribadi, tim, briefing) dengan label & kontrol pengguna | Mengurangi waktu penulisan dan persiapan briefing | Member, Manager, Viewer | P1 | MVP | `BR-011` | Lihat US-03; wajib label AI; tidak pernah auto-publish | AI Gateway | `Confirmed` |
| `FR-AI-002` | AI Features | AI Comparator (bandingkan rencana vs realisasi, deteksi blocker/pekerjaan berulang) & AI Q&A bahasa alami berbasis RBAC | Insight proaktif terhadap risiko dan hambatan kerja | Manager, Viewer | P1 | Phase 2 | `BR-011` | Setiap jawaban menyertakan sitasi ke entri sumber dan mematuhi RBAC | AI Gateway, RBAC | `Recommendation` |
| `FR-VOICE-001` | Voice Input | Pengisian diary lewat mikrofon (STT Bahasa Indonesia & istilah Inggris), preview/edit, opsional rapikan AI, tanpa penyimpanan audio permanen | Memudahkan pegawai mobile/lapangan | Member, Manager | P1 | Phase 2 | Minimisasi Audio | Audio dihapus segera setelah transkripsi; fallback manual tersedia | STT Provider | `Recommendation` |
| `FR-MCP-001` | MCP | Server MCP terautentikasi OAuth per pengguna (tools read/write diary, search, activity, summary) dengan konfirmasi aksi tulis & audit log | Integrasi aman dengan asisten AI eksternal (misal Claude) | Member, Manager, Viewer | P2 | Phase 3 | Least Privilege | Scope OAuth ditegakkan; setiap pemanggilan tercatat; token dapat dicabut | OAuth Server, Audit | `Recommendation` |
| `FR-INT-001` | Data Integration | REST API Push & Incoming Webhook terautentikasi (API Key/OAuth client), idempotent, validasi skema, verifikasi signature, dan batch ingestion | Menggantikan penulisan langsung ke database | Sistem Eksternal, Admin | P0 | MVP | `BR-006`, `BR-008` | Duplikat `(source, external_id)` ditolak/di-upsert aman; invalid payload return 4xx | Identity Mapping | `Confirmed` |
| `FR-INT-002` | Data Integration | Scheduled Pull Connector untuk menarik aktivitas berkala dari sistem eksternal yang tidak mendukung push | Memperluas sumber integrasi (Git, Jira, dll.) | System, Admin | P1 | Phase 2 | `BR-006` | Connector berjalan terjadwal dengan retry & failed queue | External APIs | `Recommendation` |
| `FR-INT-003` | Data Integration | Identity mapping (External ID/NIK/Email), antrean review konflik, penanganan aktivitas terlambat, Team/Branch Activity, dan fitur replay event gagal | Keandalan dan konsistensi data integrasi | Admin, Member | P0 | MVP | `BR-007`, `BR-008` | Event tanpa pemetaan masuk antrean admin; replay berhasil memproses ulang event | Admin UI | `Confirmed` |
| `FR-AUTH-001` | Auth & Identity | Login melalui Google Sign-In (validasi `hd` & `email_verified`) serta lokal NIK + password (hashing aman, reset password, MFA opsional) | Autentikasi aman tanpa menyimpan password HRIS | Semua Role | P0 | MVP | `BR-010` | Lihat US-05; domain non-perusahaan ditolak kecuali diizinkan admin | Google OAuth | `Confirmed` |
| `FR-AUTH-002` | Auth & Identity | Manajemen sesi aman, logout global, pencabutan sesi otomatis saat pegawai dinonaktifkan, dan pencegahan kehilangan semua metode login | Mencegah akses tidak sah dan lockout pengguna | Semua Role, Admin | P0 | MVP | `BR-010` | Nonaktif pegawai mencabut seluruh sesi dalam < 5 menit pasca-sinkronisasi | Nusawork Sync | `Confirmed` |
| `FR-AUTH-003` | Auth & Identity | Dukungan Mode 3 (Standalone penuh) dan Mode 2 (External IdP: OIDC/SAML/SCIM) serta migrasi antar-mode identitas | Kemandirian produk untuk penggunaan non-Nusawork | Admin | P2 | Phase 2–3 | Identitas Internal Stabil | Perpindahan mode tidak memutus relasi `user_id` dengan diary historis | Settings, Audit | `Recommendation` |
| `FR-ADMIN-001` | Administration | Halaman pengaturan organisasi, kalender kerja/libur, batas edit H+1, template, notifikasi, kuota AI, integrasi, retensi data, dan monitoring log | Kendali operasional terpusat | Administrator | P0 | MVP | RBAC Admin | Setiap perubahan konfigurasi tercatat di security audit log | Audit Log | `Confirmed` |

## 15. Non-Functional Requirements

### 15.1. Security
- **Transport & Enkripsi:** Seluruh trafik wajib menggunakan **TLS 1.2/1.3** dengan verifikasi sertifikat penuh (menghapus praktik nonaktif SSL sistem lama). Data sensitif (kredensial integrasi, token OAuth, lampiran, backup database) dienkripsi *at rest* (minimal AES-256). `[Confirmed Requirement]`
- **Autentikasi & Password:** Password lokal NIK di-hash menggunakan algoritma modern tahan brute-force (**Argon2id** atau **bcrypt** dengan cost memadai). Kredensial/secret tidak pernah disimpan dalam *plaintext* atau repositori kode. `[Confirmed Requirement]`
- **Proteksi Aplikasi Web:** Sanitasi ketat HTML *rich text* di sisi server (allowlist tag aman) untuk mencegah XSS; proteksi CSRF; *parameterized query* untuk mencegah injection; verifikasi otorisasi per objek (anti-IDOR) pada setiap endpoint; *rate limiting* pada endpoint login, API integrasi, AI, dan MCP. `[Confirmed Requirement]`
- **Keamanan Unggahan Berkas:** Validasi tipe MIME & ekstensi (allowlist), batas ukuran berkas (rekomendasi maksimal 10 MB per berkas, 25 MB per entri), pemindaian malware bila tersedia, dan penyimpanan di *object storage* terpisah dengan URL bertanda tangan (*signed URL*) berumur pendek. `[Recommendation]`

### 15.2. Privacy & Compliance
- **Kepatuhan UU PDP (UU No. 27 Tahun 2022):** Menerapkan prinsip minimisasi data, pembatasan tujuan pemrosesan, kontrol akses ketat, dan mekanisme penanganan permintaan subjek data (akses, koreksi, dan retensi/penghapusan sesuai kebijakan ketenagakerjaan). `[Confirmed Requirement]`
- **Validasi Hukum Diperlukan:** Kebijakan retensi diary pegawai yang sudah keluar, dasar hukum pemrosesan teks/suara pegawai oleh penyedia AI/STT pihak ketiga, dan batasan transfer data lintas negara (*cross-border data transfer*) **wajib divalidasi oleh tim Legal/DPO perusahaan** sebelum aktivasi AI/Voice produksi. `[Open Decision]`

### 15.3. Performance & Scalability
Target berikut merupakan **usulan** dengan asumsi beban kerja *single-tenant* sebesar **500–2.000 pegawai aktif**, puncak akses bersamaan 200–400 pengguna saat jam briefing pagi (08:30–10:00 WIB) dan sore (16:30–17:30 WIB), serta hingga 20.000 *activity items* integrasi per hari. `[Assumption]` `[Recommendation]`

| Indikator | Target (P95) |
|---|---|
| Waktu respons halaman standar & API baca | ≤ 500 ms |
| Waktu penyimpanan/autosave diary | ≤ 400 ms |
| Kecepatan pencarian kata kunci (indeks penuh) | ≤ 1,0 detik |
| Waktu pemuatan Comparator Screen (20 anggota × 8 hari) | ≤ 1,5 detik |
| Waktu pemrosesan AI Writing / Summary (*first token / streaming*) | ≤ 3 detik (total selesai ≤ 15 detik) |
| Throughput Data Integration API (batch/webhook) | ≥ 100 event/detik tanpa memblokir UI |

### 15.4. Availability & Reliability
- **Availability Target:** ≥ 99,5% pada jam operasional kerja (rekomendasi ≥ 99,9% bulanan). `[Recommendation]`
- **Backup, RPO & RTO:** Backup database terenkripsi otomatis harian + *point-in-time recovery* (PITR), dengan target **RPO ≤ 15 menit** dan **RTO ≤ 2 jam**. `[Recommendation]`
- **Graceful Degradation:** Gangguan pada Nusawork, penyedia AI, layanan STT, atau sistem integrasi eksternal **tidak boleh** menghentikan kemampuan pegawai untuk menulis, menyimpan, dan membaca diary (sistem menampilkan banner status layanan terdampak dan menggunakan data cache struktur terakhir). `[Confirmed Requirement]`
- **Observability:** Metrik kesehatan API, tingkat error penyimpanan, antrean *failed integration events*, dan latensi AI wajib dipantau dengan alerting otomatis ke tim IT Ops. `[Confirmed Requirement]`

### 15.5. Usability & Accessibility
- **Responsif & Mobile-Friendly:** Seluruh fitur inti (pengisian diary, lihat aktivitas, Comparator Screen) dapat digunakan nyaman di desktop maupun ponsel (target dukungan PWA untuk *offline draft* di Phase 2). `[Confirmed Requirement]`
- **Accessibility:** Memenuhi standar **WCAG 2.1 Level AA** untuk kontras warna, navigasi keyboard pada editor & matriks, serta label *screen reader* (status warna di Comparator Screen wajib disertai ikon/teks agar ramah buta warna). `[Recommendation]`
- **UI States:** Setiap tampilan wajib menangani *loading state* (skeleton), *empty state* (panduan aksi), *error state* (pesan jelas + tombol coba lagi), dan *success state*. `[Confirmed Requirement]`

### 15.6. Auditability
Sistem memisahkan secara jelas **6 jenis log** agar tidak bercampur dan mudah diaudit: `[Confirmed Requirement]`

| Jenis Log | Isi Utama yang Dicatat | Hak Akses | Rekomendasi Retensi |
|---|---|---|---|
| Riwayat Versi Daylog | Snapshot konten, editor, timestamp, nomor versi | Pemilik + pihak berhak baca entri | Mengikuti retensi diary (default 3–5 tahun) |
| User Activity Log | Aksi buka Comparator, ekspor PDF/Excel, perubahan preferensi | Admin & Auditor | 1 tahun |
| Security Audit Log | Login berhasil/gagal, perubahan role/scope, unlock H+1, pencabutan sesi, perubahan pengaturan keamanan | Admin & Security Auditor (append-only / immutable) | Minimal 2–3 tahun |
| Integration Log | Request/response metadata, status sukses/gagal, error validasi, aksi replay | Admin Integrasi | 90 hari (ringkasan 1 tahun) |
| MCP Invocation Log | User, klien MCP, tool dipanggil, timestamp, status, ringkasan parameter | User (milik sendiri) & Admin | 1 tahun |
| AI Usage Log | User, jenis fitur AI, model/provider, jumlah token, status penerimaan (tanpa menyimpan konten sensitif mentah secara tidak perlu) | Admin (agregat & biaya) | 1 tahun |

**Larangan Pencatatan Log:** Password, token OAuth/API key, webhook secret, dan isi mentah data pribadi sensitif dilarang dicatat dalam log aplikasi maupun error trace. `[Confirmed Requirement]`

## 16. AI Features & Governance

### 16.1. Kapabilitas AI
1. **AI Writing Assistant (MVP):**
   - Merapikan catatan mentah dan memperbaiki tata bahasa tanpa mengubah makna faktual.
   - Menyusun catatan menjadi format terstruktur standar (*Selesai, Sedang Dikerjakan, Rencana, Kendala*).
   - Menghasilkan draft awal diary dari *Activity Items* integrasi pada tanggal terkait.
2. **AI Summarization (MVP):**
   - Ringkasan diary pribadi (harian/mingguan), ringkasan diary tim harian/mingguan, ringkasan siap pakai untuk briefing di Comparator Screen, serta ringkasan periode tertentu.
3. **AI Comparator (Phase 2):**
   - Membandingkan rencana pada hari kerja sebelumnya dengan realisasi hari ini, menyoroti pekerjaan tertunda (*carry-over*), mengidentifikasi *blocker* berulang, dan mendeteksi indikasi tugas yang terus berulang tanpa progres terdokumentasi.
4. **AI Question & Answer (Phase 2):**
   - Tanya-jawab bahasa alami terhadap riwayat diary dalam cakupan izin pengguna (misal: *"Apa saja kendala tim minggu ini?"*, *"Apa rencana tim sales minggu depan?"*).

### 16.2. AI Governance & Pengendalian Risiko `[Confirmed Requirement]`
- **Vendor-Agnostic (AI Gateway):** Seluruh panggilan model melalui lapisan abstraksi internal agar organisasi dapat mengganti atau mengombinasikan penyedia AI (cloud API maupun *self-hosted LLM*) tanpa mengubah logika bisnis aplikasi.
- **Privasi & Penyimpanan Pihak Ketiga:** Wajib menggunakan paket API enterprise/komersial dengan kebijakan **zero data training** dan retensi minimal/nol oleh penyedia AI. Data yang dikirim hanya seminimal mungkin (*data minimization*), dilengkapi *pre-processing* masking untuk pola sensitif (misal nomor kartu, token, password yang tidak sengaja tertempel).
- **Pre-Retrieval Authorization:** Pemeriksaan RBAC dan *data scope* wajib dilakukan di sisi server **sebelum** dokumen diary atau *Activity Items* dimasukkan ke dalam *prompt/context* model AI.
- **Pengendalian Halusinasi & Keterlacakan:** Hasil ringkasan, perbandingan, dan Q&A wajib menyertakan sitasi ke entri diary atau *Activity Item* sumber serta membedakan secara visual antara **Fakta dari Daylog** dan **Interpretasi/Sorotan AI**.
- **Perlindungan Prompt Injection:** Teks diary dan data eksternal integrasi dibungkus dengan delimiter terisolasi sebagai *untrusted data* pada *system prompt*, dan output AI yang mengandung aksi tulis tidak pernah dieksekusi otomatis tanpa konfirmasi eksplisit pengguna.
- **Human-in-the-Loop & Pelabelan:** Setiap keluaran AI wajib memiliki badge jelas **"Dihasilkan AI"**. Pengguna selalu dapat meninjau, menyunting, atau menolak hasil AI; AI tidak pernah mengubah atau mempublikasikan diary secara diam-diam.
- **Pengendalian Biaya:** Pembatasan kuota harian/bulanan per pengguna dan per organisasi, caching hasil ringkasan tim (invalidasi bila ada diary baru/berubah), serta pemantauan pemakaian token oleh Admin.
- **Batasan Etis:** Hasil analisis AI dilarang digunakan sebagai indikator tunggal penilaian kinerja maupun dasar tindakan disipliner terhadap pegawai.
- **Graceful Fallback:** Bila layanan AI tidak tersedia atau kuota habis, seluruh fitur non-AI tetap beroperasi normal 100%.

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

