import { useMutation, useQuery } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { queryKeys } from "../api/queryClient";
import { EnsureQueryProvider } from "../api/QueryProvider";
import { EmptyState } from "../components/StateViews";

interface SearchHit {
  entry_id: string;
  entry_date: string;
  snippet: string;
}

interface SearchRequest {
  query: string;
  from: string;
  to: string;
  semantic: boolean;
}

interface AiFact {
  source_id: string;
  entry_date: string;
  owner_name: string;
  excerpt: string;
}

interface AiCitation {
  source_id: string;
  entry_date: string;
  owner_name: string;
}

interface AiQaResult {
  label: string;
  facts: AiFact[];
  interpretation: string;
  citations: AiCitation[];
}

async function runSearchRequest(req: SearchRequest): Promise<SearchHit[]> {
  if (req.semantic) {
    const res = await fetch("/api/v1/search/semantic", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "include",
      body: JSON.stringify({ query: req.query, limit: 20 }),
    });
    if (!res.ok) return [];
    const data = (await res.json()) as { items?: SearchHit[] };
    return data.items ?? [];
  }

  const params = new URLSearchParams();
  if (req.query) params.set("q", req.query);
  if (req.from) params.set("from", req.from);
  if (req.to) params.set("to", req.to);
  const res = await fetch(`/api/v1/search?${params.toString()}`, { credentials: "include" });
  if (!res.ok) return [];
  const data = (await res.json()) as { items?: SearchHit[] };
  return data.items ?? [];
}

function SearchHistoryPageContent({ mode }: { mode: "search" | "history" }) {
  const [activeTab, setActiveTab] = useState<"keyword" | "ai_qa">("keyword");
  const [query, setQuery] = useState("");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [useSemantic, setUseSemantic] = useState(false);
  const [submittedSearch, setSubmittedSearch] = useState<SearchRequest | null>(null);

  const [question, setQuestion] = useState("");

  const searchQuery = useQuery({
    queryKey: submittedSearch
      ? queryKeys.search(submittedSearch)
      : ["search", "idle"],
    queryFn: () =>
      submittedSearch ? runSearchRequest(submittedSearch) : Promise.resolve([]),
    enabled: submittedSearch !== null,
  });

  const qaMutation = useMutation({
    mutationFn: async (payload: {
      question: string;
      from: string;
      to: string;
    }): Promise<AiQaResult> => {
      const res = await fetch("/api/v1/ai/qa", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify(payload),
      });
      if (!res.ok) {
        throw new Error("Layanan AI Q&A sedang tidak tersedia.");
      }
      return (await res.json()) as AiQaResult;
    },
  });

  function handleSearch(e: FormEvent) {
    e.preventDefault();
    const nextRequest: SearchRequest = {
      query,
      from,
      to,
      semantic: useSemantic,
    };
    const isSame =
      submittedSearch !== null &&
      submittedSearch.query === nextRequest.query &&
      submittedSearch.from === nextRequest.from &&
      submittedSearch.to === nextRequest.to &&
      submittedSearch.semantic === nextRequest.semantic;

    if (isSame) {
      void searchQuery.refetch();
    } else {
      setSubmittedSearch(nextRequest);
    }
  }

  function handleAskAi(e: FormEvent) {
    e.preventDefault();
    const today = new Date().toISOString().slice(0, 10);
    qaMutation.mutate({
      question,
      from: from || today,
      to: to || today,
    });
  }

  const results = searchQuery.data ?? [];
  const qaResult = qaMutation.data ?? null;
  const qaError = qaMutation.error instanceof Error ? qaMutation.error.message : null;
  const title = mode === "history" ? "Riwayat Saya" : "Pencarian";

  return (
    <section className="page-container">
      <h1>{title}</h1>

      {mode === "search" && (
        <div role="tablist" aria-label="Mode Pencarian" className="action-row">
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "keyword"}
            className={activeTab === "keyword" ? "btn-primary" : "btn-secondary"}
            onClick={() => setActiveTab("keyword")}
          >
            Kata Kunci
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "ai_qa"}
            className={activeTab === "ai_qa" ? "btn-primary" : "btn-secondary"}
            onClick={() => setActiveTab("ai_qa")}
          >
            AI Q&amp;A
          </button>
        </div>
      )}

      {mode === "history" || activeTab === "keyword" ? (
        <>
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
            <label className="inline-flex items-center gap-1.5 text-sm text-slate-700">
              <input
                type="checkbox"
                checked={useSemantic}
                onChange={(e) => setUseSemantic(e.target.checked)}
              />{" "}
              Pencarian Semantik (Hybrid)
            </label>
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
            <ul className="space-y-2">
              {results.map((hit) => (
                <li key={hit.entry_id} className="card">
                  <strong>{hit.entry_date}</strong>: {hit.snippet}
                </li>
              ))}
            </ul>
          )}
        </>
      ) : (
        <div>
          <form onSubmit={handleAskAi} className="action-row">
            <input
              aria-label="Pertanyaan bahasa alami"
              value={question}
              onChange={(e) => setQuestion(e.target.value)}
              placeholder="Misal: Apa blocker utama minggu ini?"
            />
            <button type="submit" className="btn-primary">
              Tanya AI
            </button>
          </form>

          {qaError && (
            <div role="alert" className="state-box state-error">
              {qaError}
            </div>
          )}

          {qaResult && (
            <div className="ai-qa-result">
              <div className="state-box state-success">
                <h2>Fakta dari Entri Sumber</h2>
                <ul>
                  {qaResult.facts.map((fact) => (
                    <li key={fact.source_id}>
                      <strong>
                        {fact.entry_date} — {fact.owner_name}
                      </strong>
                      : {fact.excerpt}
                    </li>
                  ))}
                </ul>
              </div>

              <div className="ai-preview-box">
                <span className="ai-badge">{qaResult.label}</span>
                <h2>Interpretasi AI</h2>
                <p>{qaResult.interpretation}</p>
                <h3>Sitasi Sumber</h3>
                <ul>
                  {qaResult.citations.map((cit) => (
                    <li key={cit.source_id}>
                      {cit.entry_date} — {cit.owner_name} ({cit.source_id})
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}

export function SearchHistoryPage({ mode }: { mode: "search" | "history" }) {
  return (
    <EnsureQueryProvider>
      <SearchHistoryPageContent mode={mode} />
    </EnsureQueryProvider>
  );
}
