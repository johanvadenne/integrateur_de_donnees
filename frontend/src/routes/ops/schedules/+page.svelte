<script lang="ts">
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import {
		cronOccurrencesBetween,
		formatUtcTime,
		monthUtcRange,
		utcDayKey
	} from '#lib/schedules/cronOccurrences.js';
	import { user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';

	type ScheduleRow = {
		id: string;
		flow_id: string;
		flow_name: string;
		cron_expr: string;
		enabled: boolean;
		next_run_at?: string | null;
		last_run_at?: string | null;
	};

	type ViewMode = 'list' | 'calendar';

	type DayOccurrence = {
		scheduleId: string;
		flowId: string;
		flowName: string;
		at: Date;
		enabled: boolean;
		isApiNext: boolean;
	};

	type CalCell = {
		key: string;
		inMonth: boolean;
		day: number;
	};

	const WEEKDAYS = ['Lun', 'Mar', 'Mer', 'Jeu', 'Ven', 'Sam', 'Dim'];

	let items = $state<ScheduleRow[]>([]);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let enabledFilter = $state<'all' | 'on' | 'off'>('all');
	let viewMode = $state<ViewMode>('list');
	let calYear = $state(new Date().getUTCFullYear());
	let calMonth = $state(new Date().getUTCMonth());

	function formatWhen(iso?: string | null): string {
		if (!iso) return '—';
		try {
			return new Date(iso).toLocaleString();
		} catch {
			return iso;
		}
	}

	function monthLabel(year: number, month: number): string {
		return new Date(Date.UTC(year, month, 1)).toLocaleString(undefined, {
			month: 'long',
			year: 'numeric',
			timeZone: 'UTC'
		});
	}

	function shiftMonth(delta: number) {
		let m = calMonth + delta;
		let y = calYear;
		while (m < 0) {
			m += 12;
			y -= 1;
		}
		while (m > 11) {
			m -= 12;
			y += 1;
		}
		calMonth = m;
		calYear = y;
	}

	function goTodayMonth() {
		const now = new Date();
		calYear = now.getUTCFullYear();
		calMonth = now.getUTCMonth();
	}

	const calendarWeeks = $derived.by((): CalCell[][] => {
		const first = new Date(Date.UTC(calYear, calMonth, 1));
		const jsDow = first.getUTCDay();
		const mondayFirst = (jsDow + 6) % 7;
		const gridStart = new Date(Date.UTC(calYear, calMonth, 1 - mondayFirst));
		const weeks: CalCell[][] = [];
		let cursor = new Date(gridStart.getTime());
		for (let w = 0; w < 6; w++) {
			const row: CalCell[] = [];
			for (let d = 0; d < 7; d++) {
				const key = utcDayKey(cursor);
				row.push({
					key,
					inMonth: cursor.getUTCMonth() === calMonth,
					day: cursor.getUTCDate()
				});
				cursor = new Date(cursor.getTime() + 86_400_000);
			}
			weeks.push(row);
			const last = row[6];
			if (last && !last.inMonth && w >= 4) break;
		}
		return weeks;
	});

	const occurrencesByDay = $derived.by((): Map<string, DayOccurrence[]> => {
		const { start, end } = monthUtcRange(calYear, calMonth);
		const map = new Map<string, DayOccurrence[]>();
		for (const row of items) {
			let occ: Date[];
			try {
				occ = cronOccurrencesBetween(row.cron_expr, start, end, { max: 5000 });
			} catch {
				occ = [];
			}
			const nextAt = row.next_run_at ? new Date(row.next_run_at) : null;
			for (const at of occ) {
				const key = utcDayKey(at);
				const list = map.get(key) ?? [];
				const isApiNext =
					nextAt !== null &&
					at.getUTCFullYear() === nextAt.getUTCFullYear() &&
					at.getUTCMonth() === nextAt.getUTCMonth() &&
					at.getUTCDate() === nextAt.getUTCDate() &&
					at.getUTCHours() === nextAt.getUTCHours() &&
					at.getUTCMinutes() === nextAt.getUTCMinutes();
				list.push({
					scheduleId: row.id,
					flowId: row.flow_id,
					flowName: row.flow_name,
					at,
					enabled: row.enabled,
					isApiNext
				});
				map.set(key, list);
			}
		}
		for (const [, list] of map) {
			list.sort((a, b) => a.at.getTime() - b.at.getTime());
		}
		return map;
	});

	async function loadList() {
		if (!$environment) return;
		busy = true;
		error = null;
		try {
			const q = new URLSearchParams();
			if (enabledFilter === 'on') q.set('enabled', 'true');
			if (enabledFilter === 'off') q.set('enabled', 'false');
			const qs = q.toString();
			const res = await apiFetch<{ schedules: ScheduleRow[] }>(
				`/api/environments/${$environment.id}/schedules${qs ? `?${qs}` : ''}`
			);
			items = res.schedules ?? [];
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	async function toggleEnabled(row: ScheduleRow) {
		if (!$environment) return;
		busy = true;
		error = null;
		try {
			await apiFetch(`/api/environments/${$environment.id}/schedules/${row.id}`, {
				method: 'PATCH',
				body: JSON.stringify({ enabled: !row.enabled })
			});
			await loadList();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			busy = false;
		}
	}

	async function removeSchedule(row: ScheduleRow) {
		if (!$environment) return;
		if (!confirm(`Supprimer la planif « ${row.flow_name} » ?`)) return;
		busy = true;
		error = null;
		try {
			await apiFetch(`/api/environments/${$environment.id}/schedules/${row.id}`, {
				method: 'DELETE'
			});
			await loadList();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			busy = false;
		}
	}

	onMount(() => {
		if (!$user) {
			goto('/login');
			return;
		}
		if (!$environment) {
			goto('/onboarding');
			return;
		}
		void loadList();
	});
</script>

{#if $user && $environment}
	<div class="page">
		<header class="head">
			<div>
				<h1>Planifications</h1>
				<p class="sub">Schedules CRON de l’environnement ({$environment.name})</p>
			</div>
			<nav class="ops-nav" aria-label="Ops">
				<a href="/ops/executions">Exécutions</a>
				<span aria-current="page">Schedules</span>
				<a href="/ops/webhook-events">Webhooks</a>
				<a href="/ops/schema-registry">Schema Registry</a>
				<a href="/ops/alerts">Alertes</a>
			</nav>
		</header>

		{#if error}
			<p class="err" role="alert">{error}</p>
		{/if}

		<div class="toolbar">
			<div class="view-toggle" role="group" aria-label="Vue">
				<button
					type="button"
					class:active={viewMode === 'list'}
					disabled={busy}
					onclick={() => (viewMode = 'list')}>Liste</button
				>
				<button
					type="button"
					class:active={viewMode === 'calendar'}
					disabled={busy}
					onclick={() => (viewMode = 'calendar')}>Calendrier</button
				>
			</div>
			<label>
				État
				<select
					bind:value={enabledFilter}
					onchange={() => void loadList()}
					disabled={busy}
				>
					<option value="all">Tous</option>
					<option value="on">Actifs</option>
					<option value="off">En pause</option>
				</select>
			</label>
			<button type="button" class="ghost" disabled={busy} onclick={() => void loadList()}
				>Actualiser</button
			>
		</div>

		{#if viewMode === 'list'}
			<table class="grid">
				<thead>
					<tr>
						<th>Flux</th>
						<th>Cron</th>
						<th>Prochain</th>
						<th>Dernier</th>
						<th>État</th>
						<th></th>
					</tr>
				</thead>
				<tbody>
					{#each items as row (row.id)}
						<tr>
							<td>
								<a href={`/flows/${row.flow_id}`}>{row.flow_name}</a>
							</td>
							<td><code>{row.cron_expr}</code></td>
							<td>{formatWhen(row.next_run_at)}</td>
							<td>{formatWhen(row.last_run_at)}</td>
							<td>{row.enabled ? 'Actif' : 'Pause'}</td>
							<td class="actions">
								<button
									type="button"
									class="ghost"
									disabled={busy}
									onclick={() => void toggleEnabled(row)}
								>
									{row.enabled ? 'Pause' : 'Activer'}
								</button>
								<a
									class="ghost"
									href={`/ops/executions?trigger=schedule&flow_id=${row.flow_id}`}
									>Exécutions</a
								>
								<button
									type="button"
									class="ghost danger"
									disabled={busy}
									onclick={() => void removeSchedule(row)}>Suppr.</button
								>
							</td>
						</tr>
					{:else}
						<tr>
							<td colspan="6">{busy ? 'Chargement…' : 'Aucun schedule'}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		{:else}
			<div class="cal-wrap">
				<div class="cal-head">
					<button type="button" class="ghost" aria-label="Mois précédent" onclick={() => shiftMonth(-1)}
						>‹</button
					>
					<h2 class="cal-title">{monthLabel(calYear, calMonth)} <span class="utc">UTC</span></h2>
					<button type="button" class="ghost" aria-label="Mois suivant" onclick={() => shiftMonth(1)}
						>›</button
					>
					<button type="button" class="ghost" onclick={goTodayMonth}>Aujourd’hui</button>
				</div>

				<div class="cal-grid" role="grid" aria-label="Calendrier mensuel des schedules">
					{#each WEEKDAYS as wd}
						<div class="cal-dow" role="columnheader">{wd}</div>
					{/each}
					{#each calendarWeeks as week}
						{#each week as cell}
							{@const occ = occurrencesByDay.get(cell.key) ?? []}
							<div
								class="cal-cell"
								class:muted={!cell.inMonth}
								role="gridcell"
								aria-label={cell.key}
							>
								<span class="cal-day">{cell.day}</span>
								<ul class="cal-occ" aria-label="Occurrences">
									{#each occ as o (o.scheduleId + o.at.toISOString())}
										<li class:paused={!o.enabled} class:next-api={o.isApiNext}>
											<span class="occ-time" title="UTC">{formatUtcTime(o.at)}</span>
											<a href={`/flows/${o.flowId}`} title={o.flowName}>{o.flowName}</a>
										</li>
									{/each}
								</ul>
							</div>
						{/each}
					{/each}
				</div>

				<table class="grid summary">
					<caption class="sr-only">Prochain et dernier run (API)</caption>
					<thead>
						<tr>
							<th>Flux</th>
							<th>Prochain (API)</th>
							<th>Dernier (API)</th>
							<th>État</th>
							<th></th>
						</tr>
					</thead>
					<tbody>
						{#each items as row (row.id)}
							<tr>
								<td>
									<a href={`/flows/${row.flow_id}`}>{row.flow_name}</a>
									<div class="cron-hint"><code>{row.cron_expr}</code></div>
								</td>
								<td>{formatWhen(row.next_run_at)}</td>
								<td>{formatWhen(row.last_run_at)}</td>
								<td>{row.enabled ? 'Actif' : 'Pause'}</td>
								<td class="actions">
									<button
										type="button"
										class="ghost"
										disabled={busy}
										onclick={() => void toggleEnabled(row)}
									>
										{row.enabled ? 'Pause' : 'Activer'}
									</button>
									<a
										class="ghost"
										href={`/ops/executions?trigger=schedule&flow_id=${row.flow_id}`}
										>Exécutions</a
									>
									<button
										type="button"
										class="ghost danger"
										disabled={busy}
										onclick={() => void removeSchedule(row)}>Suppr.</button
									>
								</td>
							</tr>
						{:else}
							<tr>
								<td colspan="5">{busy ? 'Chargement…' : 'Aucun schedule'}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</div>
{/if}

<style>
	.page {
		padding: 1.25rem 1.5rem 2rem;
		max-width: 1100px;
	}
	.head {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		align-items: flex-start;
		margin-bottom: 1rem;
	}
	h1 {
		margin: 0;
		font-size: 1.35rem;
	}
	.sub {
		margin: 0.25rem 0 0;
		opacity: 0.7;
		font-size: 0.9rem;
	}
	.ops-nav {
		display: flex;
		gap: 0.75rem;
		align-items: center;
		font-size: 0.9rem;
	}
	.ops-nav a {
		color: inherit;
	}
	.toolbar {
		display: flex;
		gap: 0.75rem;
		align-items: end;
		flex-wrap: wrap;
		margin-bottom: 0.75rem;
	}
	.toolbar label {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		font-size: 0.85rem;
	}
	.view-toggle {
		display: inline-flex;
		border: 1px solid color-mix(in oklab, currentColor 25%, transparent);
		border-radius: 4px;
		overflow: hidden;
	}
	.view-toggle button {
		border: none;
		background: transparent;
		padding: 0.35rem 0.65rem;
		cursor: pointer;
		font: inherit;
		color: inherit;
	}
	.view-toggle button.active {
		background: color-mix(in oklab, currentColor 12%, transparent);
		font-weight: 600;
	}
	.grid {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.9rem;
	}
	.grid th,
	.grid td {
		text-align: left;
		padding: 0.5rem 0.4rem;
		border-bottom: 1px solid color-mix(in oklab, currentColor 15%, transparent);
	}
	.summary {
		margin-top: 1.25rem;
	}
	.cron-hint {
		font-size: 0.8rem;
		opacity: 0.75;
		margin-top: 0.15rem;
	}
	.actions {
		display: flex;
		gap: 0.4rem;
		flex-wrap: wrap;
	}
	.ghost {
		background: transparent;
		border: 1px solid color-mix(in oklab, currentColor 25%, transparent);
		border-radius: 4px;
		padding: 0.2rem 0.45rem;
		cursor: pointer;
		color: inherit;
		text-decoration: none;
		font: inherit;
	}
	.danger {
		color: #b42318;
	}
	.err {
		color: #b42318;
	}
	.cal-wrap {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
	}
	.cal-head {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.cal-title {
		margin: 0;
		font-size: 1.05rem;
		font-weight: 600;
		flex: 1;
		text-align: center;
		min-width: 10rem;
	}
	.utc {
		font-size: 0.75rem;
		font-weight: 400;
		opacity: 0.6;
	}
	.cal-grid {
		display: grid;
		grid-template-columns: repeat(7, minmax(0, 1fr));
		gap: 1px;
		background: color-mix(in oklab, currentColor 12%, transparent);
		border: 1px solid color-mix(in oklab, currentColor 15%, transparent);
		border-radius: 4px;
		overflow: hidden;
	}
	.cal-dow {
		background: color-mix(in oklab, currentColor 8%, transparent);
		padding: 0.35rem 0.4rem;
		font-size: 0.75rem;
		font-weight: 600;
		text-align: center;
	}
	.cal-cell {
		background: var(--cal-bg, Canvas);
		min-height: 5.5rem;
		padding: 0.25rem 0.3rem;
		font-size: 0.78rem;
		vertical-align: top;
	}
	.cal-cell.muted {
		opacity: 0.45;
	}
	.cal-day {
		font-weight: 600;
		font-size: 0.8rem;
	}
	.cal-occ {
		list-style: none;
		margin: 0.2rem 0 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.15rem;
		max-height: 4.5rem;
		overflow: auto;
	}
	.cal-occ li {
		display: flex;
		gap: 0.25rem;
		align-items: baseline;
		line-height: 1.2;
	}
	.cal-occ li.paused {
		opacity: 0.55;
	}
	.cal-occ li.next-api {
		outline: 1px solid color-mix(in oklab, #2563eb 55%, transparent);
		border-radius: 2px;
		padding: 0 2px;
	}
	.occ-time {
		font-variant-numeric: tabular-nums;
		opacity: 0.75;
		flex-shrink: 0;
	}
	.cal-occ a {
		color: inherit;
		text-decoration: none;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.cal-occ a:hover {
		text-decoration: underline;
	}
	.sr-only {
		position: absolute;
		width: 1px;
		height: 1px;
		padding: 0;
		margin: -1px;
		overflow: hidden;
		clip: rect(0, 0, 0, 0);
		border: 0;
	}
</style>