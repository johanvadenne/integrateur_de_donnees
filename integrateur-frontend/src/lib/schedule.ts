/**
 * Aide à la planification (Phase 6) : traduit les choix conviviaux
 * (toutes les heures / chaque jour / chaque semaine) en expression cron 5
 * champs, et l'inverse pour l'affichage. Repli transparent sur l'expression
 * brute pour tout ce qui ne rentre pas dans un motif simple.
 *
 * Fuseaux : le scheduler serveur évalue les crons en UTC. Les heures saisies
 * et affichées ici sont LOCALES — converties local→UTC à la construction et
 * UTC→local au rendu (le jour de semaine est décalé si la conversion franchit
 * minuit). Décalage figé à la date du jour : un cron UTC dérive d'une heure
 * locale au changement d'heure été/hiver, compromis classique des crons UTC.
 */

/** Jours cron (0 = dimanche). */
export const WEEKDAYS = [1, 2, 3, 4, 5, 6, 0];

const pad = (n: number) => String(n).padStart(2, '0');

export interface CronFields {
	minute: number;
	time: string; // "HH:MM" locale
	weekday: number; // 0-6, 0 = dimanche (local)
	expression: string; // mode personnalisé (UTC, brut)
}

/** Heure/jour locaux → équivalents UTC (jour décalé si minuit est franchi). */
function localToUtc(time: string, weekday: number | null): { h: number; m: number; dow: number } {
	const [h, m] = (time || '00:00').split(':').map((x) => parseInt(x, 10) || 0);
	const now = new Date();
	const d = new Date(now.getFullYear(), now.getMonth(), now.getDate(), h, m);
	if (weekday !== null) d.setDate(d.getDate() + ((weekday - d.getDay() + 7) % 7));
	return { h: d.getUTCHours(), m: d.getUTCMinutes(), dow: d.getUTCDay() };
}

/** Heure/jour UTC (champs cron) → équivalents locaux pour l'affichage. */
function utcToLocal(h: number, m: number, weekday: number | null): { h: number; m: number; dow: number } {
	const now = new Date();
	const d = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate(), h, m));
	if (weekday !== null) d.setUTCDate(d.getUTCDate() + ((weekday - d.getUTCDay() + 7) % 7));
	return { h: d.getHours(), m: d.getMinutes(), dow: d.getDay() };
}

/** Construit une expression cron 5 champs (UTC) depuis un mode convivial. */
export function buildCron(mode: string, f: CronFields): string {
	switch (mode) {
		case 'hourly':
			return `${f.minute || 0} * * * *`;
		case 'daily': {
			const u = localToUtc(f.time, null);
			return `${u.m} ${u.h} * * *`;
		}
		case 'weekly': {
			const u = localToUtc(f.time, f.weekday);
			return `${u.m} ${u.h} * * ${u.dow}`;
		}
		default:
			return f.expression;
	}
}

/**
 * Rend une expression cron (UTC) en texte lisible en heure locale (avec le
 * traducteur `t`), ou renvoie l'expression brute si elle ne correspond à
 * aucun motif connu.
 */
export function cronToText(expr: string, t: (k: string) => string): string {
	const parts = expr.trim().split(/\s+/);
	if (parts.length !== 5) return expr;
	const [mi, h, dom, mon, dow] = parts;
	const num = (s: string) => (/^\d+$/.test(s) ? parseInt(s, 10) : null);
	if (dom !== '*' || mon !== '*') return expr;

	const m = num(mi);
	if (h === '*' && m !== null && dow === '*') return `${t('sched.every_hour')} ${pad(m)}`;
	const hr = num(h);
	if (hr !== null && m !== null && dow === '*') {
		const l = utcToLocal(hr, m, null);
		return `${t('sched.every_day')} ${t('sched.at_time')} ${pad(l.h)}:${pad(l.m)}`;
	}
	const d = num(dow);
	if (hr !== null && m !== null && d !== null) {
		const l = utcToLocal(hr, m, d % 7);
		return `${t('sched.every_week')} ${t(`sched.day_${l.dow}`)} ${t('sched.at_time')} ${pad(l.h)}:${pad(l.m)}`;
	}
	return expr;
}
