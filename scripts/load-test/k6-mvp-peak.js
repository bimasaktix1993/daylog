import http from "k6/http";
import { check, sleep } from "k6";
import { Trend } from "k6/metrics";

const diarySaveDuration = new Trend("diary_save_duration", true);
const comparatorDuration = new Trend("comparator_duration", true);

export const options = {
  stages: [
    { duration: "1m", target: 200 },
    { duration: "3m", target: 400 },
    { duration: "1m", target: 0 },
  ],
  thresholds: {
    http_req_failed: ["rate<0.01"],
    diary_save_duration: ["p(95)<=400"],
    comparator_duration: ["p(95)<=1500"],
  },
};

const BASE_URL = __ENV.DAYLOG_BASE_URL || "http://127.0.0.1:8080";
const SESSION_COOKIE = __ENV.DAYLOG_SESSION_COOKIE || "";
const ENTRY_DATE = __ENV.DAYLOG_ENTRY_DATE || "2026-12-18";

function authHeaders() {
  const headers = {
    "Content-Type": "application/json",
    Origin: BASE_URL,
  };
  if (SESSION_COOKIE) {
    headers.Cookie = SESSION_COOKIE;
  }
  return headers;
}

export default function () {
  // 1. Diary autosave / update (Target P95 <= 400 ms)
  const savePayload = JSON.stringify({
    content_html: `<p>Load test update VU ${__VU} iter ${__ITER}</p>`,
    status: "draft",
  });
  const saveRes = http.put(`${BASE_URL}/api/v1/diaries/${ENTRY_DATE}`, savePayload, {
    headers: authHeaders(),
    tags: { endpoint: "diary_save" },
  });
  diarySaveDuration.add(saveRes.timings.duration);
  check(saveRes, {
    "diary save returns 200/201/409": (r) => [200, 201, 409].includes(r.status),
  });

  // 2. Comparator Screen 20 members x 8 days (Target P95 <= 1500 ms)
  const compRes = http.get(
    `${BASE_URL}/api/v1/comparator?days=8&limit=20&seed=42`,
    {
      headers: authHeaders(),
      tags: { endpoint: "comparator_20x8" },
    },
  );
  comparatorDuration.add(compRes.timings.duration);
  check(compRes, {
    "comparator returns 200": (r) => r.status === 200,
  });

  sleep(1);
}
