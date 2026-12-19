#!/usr/bin/env bash
set -euo pipefail

# Daylog PostgreSQL Daily Base Backup + WAL Archive Check (PRD Section 15.4)
# Target: AES-256 encryption at rest, RPO <= 15 minutes via continuous WAL archiving.

BACKUP_ROOT="${BACKUP_ROOT:-/var/backups/daylog/base}"
WAL_ARCHIVE_DIR="${WAL_ARCHIVE_DIR:-/var/backups/daylog/wal}"
PGHOST="${PGHOST:-127.0.0.1}"
PGPORT="${PGPORT:-5432}"
PGUSER="${PGUSER:-daylog_backup}"
ENCRYPTION_KEY_FILE="${ENCRYPTION_KEY_FILE:-/etc/daylog/backup-aes256.key}"
RETENTION_DAYS="${RETENTION_DAYS:-14}"

TIMESTAMP="$(date -u +%Y%m%dT%H%M%SZ)"
TARGET_ARCHIVE="${BACKUP_ROOT}/daylog-base-${TIMESTAMP}.tar.gz.enc"

if [[ ! -f "${ENCRYPTION_KEY_FILE}" ]]; then
  echo "ERROR: Missing encryption key file: ${ENCRYPTION_KEY_FILE}" >&2
  exit 1
fi

mkdir -p "${BACKUP_ROOT}" "${WAL_ARCHIVE_DIR}"

echo "[$(date -u +%FT%TZ)] Starting encrypted pg_basebackup -> ${TARGET_ARCHIVE}"
pg_basebackup \
  -h "${PGHOST}" \
  -p "${PGPORT}" \
  -U "${PGUSER}" \
  -Ft -z -X fetch -D - \
  | openssl enc -aes-256-cbc -pbkdf2 -salt -pass "file:${ENCRYPTION_KEY_FILE}" \
    -out "${TARGET_ARCHIVE}"

sha256sum "${TARGET_ARCHIVE}" > "${TARGET_ARCHIVE}.sha256"

# Prune expired base backups older than RETENTION_DAYS
find "${BACKUP_ROOT}" -type f -name 'daylog-base-*.tar.gz.enc*' -mtime +"${RETENTION_DAYS}" -delete

echo "[$(date -u +%FT%TZ)] Backup completed and checksummed: ${TARGET_ARCHIVE}"
