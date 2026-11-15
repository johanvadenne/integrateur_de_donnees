/** Normalize API cron (5–7 fields) to 5-field Unix-style (min hour dom month dow), UTC. */
export function normalizeCronFive(expr: string): string | null {
	const parts = expr.trim().split(/\s+/);
	if (parts.length === 5) return parts.join(' ');
	if (parts.length === 6) return parts.slice(1).join(' ');
	if (parts.length === 7) return parts.slice(1, 6).join(' ');
	return null;
}

type Matcher = (n: number) => boolean;

function parsePart(part: string, min: number, max: number): Matcher {
	if (part === '*') {
		return (n) => n >= min && n <= max;
	}
	const matchers: Matcher[] = [];
	for (const chunk of part.split(',')) {
		const stepSplit = chunk.split('/');
		const base = stepSplit[0] ?? '*';
		const step = stepSplit.length > 1 ? Number(stepSplit[1]) : 1;
		if (!Number.isFinite(step) || step < 1) {
			throw new Error(`invalid step in ${part}`);
		}
		let from = min;
		let to = max;
		if (base === '*') {
			// */step
		} else if (base.includes('-')) {
			const [a, b] = base.split('-').map(Number);
			if (!Number.isFinite(a) || !Number.isFinite(b)) throw new Error(`invalid range ${base}`);
			from = a;
			to = b;
		} else {
			const v = Number(base);
			if (!Number.isFinite(v)) throw new Error(`invalid value ${base}`);
			from = v;
			to = v;
		}
		matchers.push((n) => {
			if (n < from || n > to) return false;
			return (n - from) % step === 0;
		});
	}
	return (n) => matchers.some((m) => m(n));
}

function domDowMatch(
	domPart: string,
	dowPart: string,
	dom: number,
	dow: number
): boolean {
	const domWild = domPart === '*';
	const dowWild = dowPart === '*';
	const domM = parsePart(domPart, 1, 31);
	const dowM = parsePart(dowPart, 0, 7);
	const dowNorm = dow === 7 ? 0 : dow;
	if (domWild && dowWild) return true;
	if (domWild) return dowM(dowNorm) || dowM(dow);
	if (dowWild) return domM(dom);
	return domM(dom) || dowM(dowNorm) || dowM(dow);
}

function matchesUtc(expr: string, d: Date): boolean {
	const five = normalizeCronFive(expr);
	if (!five) return false;
	const [minP, hourP, domP, monthP, dowP] = five.split(/\s+/);
	if (!minP || !hourP || !domP || !monthP || !dowP) return false;
	const minM = parsePart(minP, 0, 59);
	const hourM = parsePart(hourP, 0, 23);
	const monthM = parsePart(monthP, 1, 12);
	if (!minM(d.getUTCMinutes())) return false;
	if (!hourM(d.getUTCHours())) return false;
	if (!monthM(d.getUTCMonth() + 1)) return false;
	if (!domDowMatch(domP, dowP, d.getUTCDate(), d.getUTCDay())) return false;
	return true;
}

/** Occurrences in [rangeStart, rangeEnd] inclusive (UTC), one per matching minute. */
export function cronOccurrencesBetween(
	cronExpr: string,
	rangeStart: Date,
	rangeEnd: Date,
	opts?: { max?: number }
): Date[] {
	const max = opts?.max ?? 10_000;
	if (rangeEnd < rangeStart) return [];
	const out: Date[] = [];
	const t = new Date(rangeStart.getTime());
	t.setUTCSeconds(0, 0);
	while (t <= rangeEnd && out.length < max) {
		try {
			if (matchesUtc(cronExpr, t)) out.push(new Date(t.getTime()));
		} catch {
			return [];
		}
		t.setUTCMinutes(t.getUTCMinutes() + 1);
	}
	return out;
}

export function monthUtcRange(year: number, monthIndex: number): { start: Date; end: Date } {
	const start = new Date(Date.UTC(year, monthIndex, 1, 0, 0, 0, 0));
	const end = new Date(Date.UTC(year, monthIndex + 1, 0, 23, 59, 0, 0));
	return { start, end };
}

export function utcDayKey(d: Date): string {
	const y = d.getUTCFullYear();
	const m = String(d.getUTCMonth() + 1).padStart(2, '0');
	const day = String(d.getUTCDate()).padStart(2, '0');
	return `${y}-${m}-${day}`;
}

export function formatUtcTime(d: Date): string {
	const h = String(d.getUTCHours()).padStart(2, '0');
	const m = String(d.getUTCMinutes()).padStart(2, '0');
	return `${h}:${m}`;
}