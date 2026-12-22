import type { ActivityItemDto } from "../../api/diary";

interface ActivitySidebarProps {
  activities: ActivityItemDto[];
  onPullActivity: (title: string) => void;
  onHideActivity: (id: string) => void;
}

export function ActivitySidebar({
  activities,
  onPullActivity,
  onHideActivity,
}: ActivitySidebarProps) {
  return (
    <section className="card" aria-label="Activity Items">
      <h2>Activity Items</h2>
      {activities.length === 0 ? (
        <p>Belum ada aktivitas integrasi hari ini.</p>
      ) : (
        <ul>
          {activities
            .filter((a) => !a.is_hidden_by_user)
            .map((item) => (
              <li key={item.id}>
                <strong>{item.title}</strong>
                {item.is_late && <span> (Diterima terlambat)</span>}
                <div className="action-row">
                  <button
                    type="button"
                    className="btn-secondary"
                    onClick={() => onPullActivity(item.title)}
                  >
                    Tarik ke Diary
                  </button>
                  <button
                    type="button"
                    className="btn-secondary"
                    onClick={() => onHideActivity(item.id)}
                  >
                    Sembunyikan
                  </button>
                </div>
              </li>
            ))}
        </ul>
      )}
    </section>
  );
}
