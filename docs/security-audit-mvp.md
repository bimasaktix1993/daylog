# MVP Security & IDOR/RBAC Audit Checklist (PRD Bag. 15 & Bag. 31)

## 1. XSS Protection (Rich-Text Sanitization & CSP)
- **Server-side allowlist sanitizer:** `daylog_core::security::sanitize_rich_text_html` menghapus tag berbahaya (`<script>`, `<iframe>`, `<style>`, `<object>`, `<embed>`, `<svg>`), atribut event handler (`on*`), serta protokol `javascript:`/`vbscript:`/`data:`, sambil mempertahankan tag rich-text aman (`<p>`, `<strong>`, `<em>`, `<ul>`, `<ol>`, `<li>`, `<a href="https://...">`).
- **CSP Production Header:** `daylog_core::security::build_production_csp_header` selaras 1-ke-1 dengan `deploy/nginx/daylog.conf` dan `deploy/caddy/Caddyfile`:
  - `default-src 'self'`, `script-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`, `base-uri 'self'`, `form-action 'self'`, `upgrade-insecure-requests`, tanpa `unsafe-eval`.

## 2. CSRF Protection
- `daylog_core::security::validate_csrf_request` memvalidasi:
  - Metode baca aman (`GET`, `HEAD`, `OPTIONS`) diizinkan tanpa token CSRF.
  - Metode mutasi (`POST`, `PUT`, `PATCH`, `DELETE`) wajib menyertakan header `Origin` dalam allowlist dan kecocokan *constant-time* antara cookie token CSRF dan header token CSRF.

## 3. Anti-IDOR & RBAC Pre-Filtering (Comparator, Search, Export, AI)
- **Anti-enumeration (`403 Forbidden` seragam):** `daylog_core::security::enforce_idor_guard` selalu mengembalikan HTTP `403` baik untuk entri di luar cakupan RBAC maupun ID yang tidak ada (PRD Edge Case #18).
- **Pre-retrieval RBAC filter:** `daylog_core::security::pre_filter_authorized_diaries` memastikan:
  - Draft milik pegawai lain **tidak pernah** bocor ke Comparator, Search, Export, maupun konteks AI.
  - Viewer/Manager cabang/departemen hanya melihat baris dalam cakupan resminya.
  - Administrator sistem murni (Skenario 7) tidak dapat membaca konten diary pegawai tanpa peran Viewer/Manager terpisah.

## 4. Transport, Auth, & Secrets
- Nginx & Caddy menegakkan **TLS 1.2/1.3** + HSTS (`max-age=63072000; includeSubDomains; preload`) dan rate limiting terpisah untuk `/api/v1/auth/login`, `/api/v1/ai/`, serta `/api/`.
- Password lokal NIK di-hash dengan **Argon2id**, Google SSO memvalidasi klaim `hd`, dan tidak ada kredensial/secret yang disimpan di repositori atau dicatat dalam log aplikasi.

## 5. Automated Security Regression Tests
- `crates/daylog-core/tests/security_idor_rbac_regression.rs` (4 tes: XSS sanitizer, CSRF validator, IDOR & RBAC pre-filter leakage, CSP header) — diverifikasi **RED → GREEN** dan lulus 100%.
- `crates/daylog-core/tests/rbac_and_audit.rs` (12 tes skenario RBAC 1–7 + audit redaction) — lulus 100%.
- `web/e2e/mvp-critical-flows.spec.ts` menguji blokade `403` pada akses tidak sah `/admin/settings` oleh akun `member`.
