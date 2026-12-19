use thiserror::Error;

use crate::rbac::{
    authorize, AccessDenied, DenyReason, DiaryResource, Operation, ResourceTarget, Subject,
};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CsrfError {
    #[error("missing or disallowed request Origin/Referer")]
    InvalidOrigin,
    #[error("missing or mismatched CSRF token")]
    TokenMismatch,
}

const ALLOWED_TAGS: &[&str] = &[
    "p",
    "br",
    "strong",
    "b",
    "em",
    "i",
    "u",
    "ul",
    "ol",
    "li",
    "blockquote",
    "code",
    "pre",
    "h1",
    "h2",
    "h3",
    "a",
];

const BLOCKED_CONTENT_TAGS: &[&str] = &["script", "style", "iframe", "object", "embed", "svg"];

/// Strict server-side rich-text HTML sanitizer (PRD Section 15.1) using an explicit
/// tag and attribute allowlist to prevent stored/reflected XSS.
pub fn sanitize_rich_text_html(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'<' {
            let Some(close_rel) = input[i..].find('>') else {
                output.push_str("&lt;");
                i += 1;
                continue;
            };
            let close_idx = i + close_rel;
            let raw_tag = input[i + 1..close_idx].trim();

            if raw_tag.is_empty() {
                i = close_idx + 1;
                continue;
            }

            let is_closing = raw_tag.starts_with('/');
            let is_self_closing = raw_tag.ends_with('/');
            let tag_body = raw_tag.trim_start_matches('/').trim_end_matches('/').trim();

            let mut parts = tag_body.splitn(2, |c: char| c.is_whitespace());
            let tag_name = parts.next().unwrap_or("").to_ascii_lowercase();
            let rest_attrs = parts.next().unwrap_or("");

            // Drop blocked tags along with their inner content.
            if !is_closing && BLOCKED_CONTENT_TAGS.contains(&tag_name.as_str()) {
                let end_marker = format!("</{tag_name}>");
                let lower_tail = input[close_idx + 1..].to_ascii_lowercase();
                if let Some(end_pos) = lower_tail.find(&end_marker) {
                    i = close_idx + 1 + end_pos + end_marker.len();
                } else {
                    i = close_idx + 1;
                }
                continue;
            }

            if ALLOWED_TAGS.contains(&tag_name.as_str()) {
                if is_closing {
                    output.push_str(&format!("</{tag_name}>"));
                } else if tag_name == "a" {
                    if let Some(safe_href) = extract_safe_href(rest_attrs) {
                        output.push_str(&format!(r#"<a href="{safe_href}">"#));
                    } else {
                        output.push_str("<a>");
                    }
                } else if tag_name == "br" || is_self_closing {
                    output.push_str(&format!("<{tag_name} />"));
                } else {
                    output.push_str(&format!("<{tag_name}>"));
                }
            }

            i = close_idx + 1;
        } else {
            let next_lt = input[i..].find('<').map(|rel| i + rel).unwrap_or(len);
            output.push_str(&input[i..next_lt]);
            i = next_lt;
        }
    }

    output
}

fn extract_safe_href(attrs: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let href_pos = lower.find("href=")?;
    let after_eq = attrs[href_pos + 5..].trim_start();
    let (quote, rest) = if let Some(stripped) = after_eq.strip_prefix('"') {
        (Some('"'), stripped)
    } else if let Some(stripped) = after_eq.strip_prefix('\'') {
        (Some('\''), stripped)
    } else {
        (None, after_eq)
    };

    let raw_value = match quote {
        Some(q) => rest.split(q).next().unwrap_or(""),
        None => rest.split_whitespace().next().unwrap_or(""),
    }
    .trim();

    let lower_val = raw_value.to_ascii_lowercase();
    if lower_val.starts_with("https://")
        || lower_val.starts_with("http://")
        || lower_val.starts_with("mailto:")
    {
        Some(raw_value.replace('"', "&quot;"))
    } else {
        None
    }
}

/// Validates CSRF protection for state-changing HTTP requests using both strict Origin
/// allowlisting and double-submit token comparison (PRD Section 15.1).
pub fn validate_csrf_request(
    method: &str,
    origin_header: Option<&str>,
    cookie_csrf_token: Option<&str>,
    header_csrf_token: Option<&str>,
    allowed_origins: &[&str],
) -> Result<(), CsrfError> {
    if matches!(
        method.to_ascii_uppercase().as_str(),
        "GET" | "HEAD" | "OPTIONS"
    ) {
        return Ok(());
    }

    let origin = origin_header
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(CsrfError::InvalidOrigin)?;

    if !allowed_origins.contains(&origin) {
        return Err(CsrfError::InvalidOrigin);
    }

    let cookie_tok = cookie_csrf_token
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(CsrfError::TokenMismatch)?;
    let header_tok = header_csrf_token
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(CsrfError::TokenMismatch)?;

    if !constant_time_eq(cookie_tok.as_bytes(), header_tok.as_bytes()) {
        return Err(CsrfError::TokenMismatch);
    }

    Ok(())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Pre-retrieval RBAC filter for Comparator, Search, Export, and AI contexts.
/// Guarantees zero leakage of out-of-scope entries, other users' drafts, or diary content
/// to pure System Administrators (Scenario 7).
pub fn pre_filter_authorized_diaries<'a, T>(
    subject: &Subject,
    operation: Operation,
    candidates: &'a [(T, DiaryResource)],
) -> Vec<&'a (T, DiaryResource)> {
    candidates
        .iter()
        .filter(|(_, diary)| {
            authorize(subject, operation, &ResourceTarget::Diary(diary.clone())).is_ok()
        })
        .collect()
}

/// Uniform anti-IDOR object-level authorization guard (PRD Edge Case #18).
/// Always returns HTTP `403 Forbidden` whether the target does not exist or is out of scope,
/// preventing resource existence enumeration.
pub fn enforce_idor_guard(
    subject: &Subject,
    operation: Operation,
    target: Option<&DiaryResource>,
) -> Result<(), AccessDenied> {
    match target {
        Some(diary) => authorize(subject, operation, &ResourceTarget::Diary(diary.clone())),
        None => Err(AccessDenied::forbidden(DenyReason::OutOfScope)),
    }
}

/// Canonical production Content-Security-Policy header aligned with Nginx & Caddy configs.
pub const fn build_production_csp_header() -> &'static str {
    "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; font-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'; upgrade-insecure-requests"
}
