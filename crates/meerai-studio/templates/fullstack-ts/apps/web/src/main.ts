import type { HealthResponse } from '@{{package_name}}/shared';

const statusEl = document.getElementById('status');

async function loadHealth(): Promise<void> {
  if (!statusEl) return;
  try {
    const res = await fetch('/api/health');
    if (!res.ok) {
      statusEl.textContent = `API error: ${res.status}`;
      return;
    }
    const data = (await res.json()) as HealthResponse;
    statusEl.textContent = `API ${data.status} (${data.service})`;
  } catch (err) {
    statusEl.textContent = `API unreachable: ${err instanceof Error ? err.message : String(err)}`;
  }
}

void loadHealth();
