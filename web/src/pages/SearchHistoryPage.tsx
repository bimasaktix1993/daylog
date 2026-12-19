import { useState, type FormEvent } from "react";
import { EmptyState } from "../components/StateViews";

interface SearchHit {
  entry_id: string;
  entry_date: string;
  snippet: string;
}

export function SearchHistoryPage({ mode }: { mode: "search" | "history" }) {
  const [query, setQuery] = useState("");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [results, setResults] = useState<SearchHit[]>([]);

  async function handleSearch(e: FormEvent) {
    e.preventDefault();
    const params = new URLSearchParams();
    if (query) params.set("q", query);
    if (from) params.set("from", from);
    if (to) params.set("to", to);
    const res = await fetch(`/api/v1/search?${params.toString()}`, { credentials: "include" });
    if (res.ok) {
      const data = (await res.json()) as { items?: SearchHit[] };
      setResults(data.items ?? []);
    }
  }

  const title = mode === "history" ? "Riwayat Saya" : "Pencarian";

  return (
    <section className="page-container">
      <h1>{title}</h1>

      <form onSubmit={handleSearch} className="action-row">
        <input
          aria-label="Kata kunci"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Cari catatan..."
        />
        <input
          aria-label="Dari tanggal"
          type="date"
          value={from}
          onChange={(e) => setFrom(e.target.value)}
        />
        <input
          aria-label="Sampai tanggal"
          type="date"
          value={to}
          onChange={(e) => setTo(e.target.value)}
        />
        <button type="submit" className="btn-primary">
          Cari
        </button>
      </form>

      {results.length === 0 ? (
        <EmptyState
          title="Belum ada hasil"
          description={
            mode === "history"
              ? "Riwayat harian dan mingguan pribadi Anda akan tampil di sini."
              : "Gunakan filter kata kunci atau tanggal untuk menelusuri Daylog sesuai hak akses Anda."
          }
        />
      ) : (
        <ul>
          {results.map((hit) => (
            <li key={hit.entry_id}>
              <strong>{hit.entry_date}</strong>: {hit.snippet}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
