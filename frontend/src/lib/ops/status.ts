import type { ExecutionStatus } from '#lib/api/types.js';

const LABELS: Record<ExecutionStatus, string> = {
	queued: 'En file',
	running: 'En cours',
	succeeded: 'OK',
	failed: 'Échec',
	cancelled: 'Annulé'
};

export function statusLabel(status: string): string {
	return LABELS[status as ExecutionStatus] ?? status;
}

export function isTerminal(status: string): boolean {
	return status === 'succeeded' || status === 'failed' || status === 'cancelled';
}

export function formatDuration(started: string | null, finished: string | null): string {
	if (!started) return '—';
	const a = Date.parse(started);
	const b = finished ? Date.parse(finished) : Date.now();
	if (!Number.isFinite(a) || !Number.isFinite(b) || b < a) return '—';
	const ms = b - a;
	if (ms < 1000) return `${ms} ms`;
	const s = Math.round(ms / 1000);
	if (s < 60) return `${s} s`;
	const m = Math.floor(s / 60);
	const r = s % 60;
	return `${m} min ${r} s`;
}

export function formatWhen(iso: string | null | undefined): string {
	if (!iso) return '—';
	const d = new Date(iso);
	if (!Number.isFinite(d.getTime())) return '—';
	return d.toLocaleString('fr-FR', {
		day: '2-digit',
		month: '2-digit',
		hour: '2-digit',
		minute: '2-digit',
		second: '2-digit'
	});
}
