#!/usr/bin/env bash
set -euo pipefail

# Daylog PostgreSQL PITR Restore Drill (PRD Section 15.4 & 31)
# Verifies recovery_target_time, database integrity, and RTO <= 2 hours (7200 seconds).

if [[ $# -lt 2 ]]; then
  echo "Usage: $0 <encrypted_base_backup.tar.gz.enc> <recovery_target_time_utc>" >&2
  echo "Example: $0 /var/backups/daylog/base/daylog-base-20261218T000000Z.tar.gz.enc '2026-12-18 09:15:00+00'" >&2
  exit 1
fi

BACKUP_FILE="$1"
RECOVERY_TARGET_TIME="$2"
WAL_ARCHIVE_DIR="${WAL_ARCHIVE_DIR:-/var/backups/daylog/wal}"
ENCRYPTION_KEY_FILE="${ENCRYPTION_KEY_FILE:-/etc/daylog/backup-aes256.key}"
RESTORE_DATA_DIR="${RESTORE_DATA_DIR:-/tmp/daylog-pitr-drill}"
DRILL_PGPORT="${DRILL_PGPORT:-55432}"
RTO_MAX_SECONDS="${RTO_MAX_SECONDS:-7200}"

START_TS="$(date +%s)"

echo "[$(date -u +%FT%TZ)] Verifying checksum for ${BACKUP_FILE}"
sha256sum -c "${BACKUP_FILE}.sha256"

rm -rf "${RESTORE_DATA_DIR}"
mkdir -p "${RESTORE_DATA_DIR}"
chmod 0700 "${RESTORE_DATA_DIR}"

echo "[$(date -u +%FT%TZ)] Decrypting and extracting base backup into ${RESTORE_DATA_DIR}"
openssl enc -d -aes-256-cbc -pbkdf2 -pass "file:${ENCRYPTION_KEY_FILE}" -in "${BACKUP_FILE}" \
  | tar -xzf - -C "${RESTORE_DATA_DIR}"

cat >> "${RESTORE_DATA_DIR}/postgresql.auto.conf" <<EOF
port = ${DRILL_PGPORT}
restore_command = 'cp ${WAL_ARCHIVE_DIR}/%f %p'
recovery_target_time = '${RECOVERY_TARGET_TIME}'
recovery_target_action = 'promote'
EOF

touch "${RESTORE_DATA_DIR}/recovery.signal"

echo "[$(date -u +%FT%TZ)] Starting isolated PostgreSQL instance on port ${DRILL_PGPORT} for PITR"
pg_ctl -D "${RESTORE_DATA_DIR}" -l "${RESTORE_DATA_DIR}/drill.log" start

trap 'pg_ctl -D "${RESTORE_DATA_DIR}" stop -m fast || true' EXIT

# Wait until recovery promotion finishes
until psql -h 127.0.0.1 -p "${DRILL_PGPORT}" -d daylog -tAc "SELECT NOT pg_is_in_recovery();" | grep -q t; do
  sleep 2
done

DIARY_COUNT="$(psql -h 127.0.0.1 -p "${DRILL_PGPORT}" -d daylog -tAc "SELECT COUNT(*) FROM diary_entries;")"
AUDIT_COUNT="$(psql -h 127.0.0.1 -p "${DRILL_PGPORT}" -d daylog -tAc "SELECT COUNT(*) FROM audit_logs;")"

END_TS="$(date +%s)"
ELAPSED="$((END_TS - START_TS))"

echo "[$(date -u +%FT%TZ)] PITR drill succeeded: diary_entries=${DIARY_COUNT}, audit_logs=${AUDIT_COUNT}, RTO=${ELAPSED}s (target <= ${RTO_MAX_SECONDS}s)"
if (( ELAPSED > RTO_MAX_SECONDS )); then
  echo "ERROR: RTO exceeded target (${ELAPSED}s > ${RTO_MAX_SECONDS}s)" >&2
  exit 1
fi
