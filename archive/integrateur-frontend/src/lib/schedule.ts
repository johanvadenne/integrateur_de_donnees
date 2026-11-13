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
function utcToLocal(
	h: number,
	m: number,
	weekday: number | null
): { h: number; m: number; dow: number } {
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
	// Un ou plusieurs jours de semaine (un type de planification peut en lister
	// plusieurs : « 1,3 » = lundi et mercredi).
	const days = dow.split(',').map(num);
	if (hr !== null && m !== null && days.length > 0 && days.every((d) => d !== null)) {
		const converted = (days as number[]).map((d) => utcToLocal(hr, m, d % 7));
		const names = converted.map((l) => t(`sched.day_${l.dow}`)).join(', ');
		const first = converted[0];
		return `${t('sched.every_week')} ${names} ${t('sched.at_time')} ${pad(first.h)}:${pad(first.m)}`;
	}
	return expr;
}

// ---------------------------------------------------------------------------
// Types de planification = JOURS seulement (retour test 05)
// ---------------------------------------------------------------------------
// Un « type de planification » ne dit plus QUAND dans la journée, seulement
// QUELS JOURS : il est stocké comme un cron dont la minute et l'heure sont des
// remplisseurs (`0 0`) — seuls les 3 derniers champs comptent, exprimés en
// jours LOCAUX. L'heure est choisie à la création de la planification, et c'est
// la combinaison des deux qui produit le cron UTC envoyé au serveur.

/** Décalage local→UTC en jours (-1, 0 ou +1) pour une heure locale donnée. */
function dayShift(time: string): number {
	const [h, m] = (time || '00:00').split(':').map((x) => parseInt(x, 10) || 0);
	const now = new Date();
	const d = new Date(now.getFullYear(), now.getMonth(), now.getDate(), h, m);
	const delta = (d.getUTCDay() - d.getDay() + 7) % 7;
	return delta === 6 ? -1 : delta; // 6 = la veille en UTC
}

/** Les 3 champs « jours » (jour-du-mois, mois, jour-de-semaine) d'un cron. */
export function cronDays(expr: string): string {
	const parts = expr.trim().split(/\s+/);
	return parts.length === 5 ? parts.slice(2).join(' ') : '* * *';
}

/** Motif de jours (local) + heure locale → cron 5 champs en UTC. */
export function cronFromDaysAndTime(days: string, time: string): string {
	const [h, m] = (time || '00:00').split(':').map((x) => parseInt(x, 10) || 0);
	const now = new Date();
	const local = new Date(now.getFullYear(), now.getMonth(), now.getDate(), h, m);
	const shift = dayShift(time);
	const [dom, mon, dow] = days.trim().split(/\s+/);

	// Le décalage de fuseau peut faire basculer l'exécution au jour UTC voisin.
	const shiftDow = (field: string): string =>
		field === '*'
			? field
			: field
					.split(',')
					.map((d) => String(((((parseInt(d, 10) || 0) + shift) % 7) + 7) % 7))
					.join(',');
	// Jour du mois : décalage modulo 31 (approximation assumée pour les mois courts).
	const shiftDom = (field: string): string =>
		field === '*'
			? field
			: field
					.split(',')
					.map((d) => String((((((parseInt(d, 10) || 1) - 1 + shift) % 31) + 31) % 31) + 1))
					.join(',');

	return `${local.getUTCMinutes()} ${local.getUTCHours()} ${shiftDom(dom)} ${mon} ${shiftDow(dow)}`;
}

/** Texte lisible d'un motif de jours, sans heure (« Chaque lundi, mercredi »). */
export function daysToText(days: string, t: (k: string) => string): string {
	const [dom, mon, dow] = days.trim().split(/\s+/);
	if (mon !== '*') return days;
	if (dom !== '*' && dow === '*') return `${t('sched.days_month_prefix')} ${dom}`;
	if (dom !== '*') return days;
	if (dow === '*') return t('sched.every_day');
	const names = dow
		.split(',')
		.map((d) => t(`sched.day_${(((parseInt(d, 10) || 0) % 7) + 7) % 7}`))
		.join(', ');
	return `${t('sched.every_week')} ${names}`;
}
