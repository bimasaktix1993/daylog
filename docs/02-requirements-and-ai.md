# Product Requirements Document (PRD) — Daylog (Bagian 10–16)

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
