import type { ReactNode } from "react";

export function LoadingState({ message = "Memuat data..." }: { message?: string }) {
  return (
    <div role="status" aria-live="polite" className="state-box state-loading">
      <span className="spinner" aria-hidden="true" />
      <span>{message}</span>
    </div>
  );
}

export function EmptyState({
  title,
  description,
  action,
}: {
  title: string;
  description: string;
  action?: ReactNode;
}) {
  return (
    <section role="region" aria-label={title} className="state-box state-empty">
      <h2>{title}</h2>
      <p>{description}</p>
      {action}
    </section>
  );
}

export function ErrorState({
  title = "Terjadi Kesalahan",
  message,
  onRetry,
}: {
  title?: string;
  message: string;
  onRetry?: () => void;
}) {
  return (
    <div role="alert" className="state-box state-error">
      <strong>{title}</strong>
      <p>{message}</p>
      {onRetry && (
        <button type="button" onClick={onRetry} className="btn-secondary">
          Coba Lagi
        </button>
      )}
    </div>
  );
}

export function SuccessState({ message }: { message: string }) {
  return (
    <div role="status" aria-live="polite" className="state-box state-success">
      {message}
    </div>
  );
}
