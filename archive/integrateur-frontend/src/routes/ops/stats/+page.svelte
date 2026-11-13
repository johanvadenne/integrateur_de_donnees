<script lang="ts">
	import { api } from '$lib/api/client';
	import { t } from '$lib/i18n';
	import { statusLabel } from '$lib/labels';
	import { currentWorkspace } from '$lib/stores/context';

	interface DayCount {
		day: string;
		status: string;
		count: number;
	}
	interface DurationDay {
		day: string;
		avg_ms: number | null;
		max_ms: number | null;
	}
	interface TopPipeline {
		template_id: string;
		name: string;
		executions: number;
		errors: number;
	}
	interface TopError {
		message: string;
		count: number;
	}

	let period = $state<'7d' | '30d' | '90d'>('30d');
	let series = $state<DayCount[]>([]);
	let byStatus = $state<Record<string, number>>({});
	let statusTotal = $state(0);
	let durations = $state<DurationDay[]>([]);
	let topPipelines = $state<TopPipeline[]>([]);
	let topErrors = $state<TopError[]>([]);
	let error = $state<string | null>(null);

	async function load() {
		const ws = $currentWorkspace;
		if (!ws) return;
		error = null;
		try {
			const q = `period=${period}`;
			const [executions, rate, duration, pipelines, errors] = await Promise.all([
				api.get<{ series: DayCount[] }>(`/api/workspaces/${ws.id}/stats/executions?${q}`),
				api.get<{ total: number; by_status: Record<string, number> }>(
					`/api/workspaces/${ws.id}/stats/success-rate?${q}`
				),
				api.get<{ series: DurationDay[] }>(`/api/workspaces/${ws.id}/stats/duration?${q}`),
				api.get<{ items: TopPipeline[] }>(`/api/workspaces/${ws.id}/stats/top-pipelines?${q}`),
				api.get<{ items: TopError[] }>(`/api/workspaces/${ws.id}/stats/top-errors?${q}`)
			]);
			series = executions.series;
			byStatus = rate.by_status;
			statusTotal = rate.total;
			durations = duration.series;
			topPipelines = pipelines.items;
			topErrors = errors.items;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	$effect(() => {
		void $currentWorkspace;
		void period;
		load();
	});

	const STATUS_COLORS: Record<string, string> = {
		success: '#22c55e',
		error: '#ef4444',
		cancelled: '#a3a3a3',
		running: '#3b82f6',
		queued: '#f59e0b'
	};

	/** Barres empilées par jour : { day, segments: [{status, count, y, h}] } */
	const dailyBars = $derived.by(() => {
		const days = new Map<string, { status: string; count: number }[]>();
		for (const point of series) {
			const list = days.get(point.day) ?? [];
			list.push({ status: point.status, count: point.count });
			days.set(point.day, list);
		}
		const entries = [...days.entries()].sort(([a], [b]) => a.localeCompare(b));
		const max = Math.max(1, ...entries.map(([, l]) => l.reduce((s, x) => s + x.count, 0)));
		return { entries, max };
	});

	const donut = $derived.by(() => {
		const radius = 40;
		const circumference = 2 * Math.PI * radius;
		let offset = 0;
		const segments = Object.entries(byStatus).map(([status, count]) => {
			const fraction = statusTotal > 0 ? count / statusTotal : 0;
			const segment = {
				status,
				count,
				color: STATUS_COLORS[status] ?? '#a3a3a3',
				dash: `${fraction * circumference} ${circumference}`,
				offset: -offset * circumference
			};
			offset += fraction;
			return segment;
		});
		return { radius, circumference, segments };
	});

	const successPct = $derived(
		statusTotal > 0 ? Math.round(((byStatus['success'] ?? 0) / statusTotal) * 100) : null
	);

	const maxDuration = $derived(Math.max(1, ...durations.map((d) => d.avg_ms ?? 0)));
	const maxPipeline = $derived(Math.max(1, ...topPipelines.map((p) => p.executions)));
</script>

<div class="mx-auto max-w-5xl space-y-4">
	<div class="flex items-center justify-between">
		<h1 class="text-xl font-semibold">{$t('nav.stats')}</h1>
		<div class="flex rounded-lg bg-neutral-100 p-0.5 text-xs">
			{#each ['7d', '30d', '90d'] as p (p)}
				<button
					class="rounded-md px-3 py-1 {period === p
						? 'bg-white font-medium shadow-sm'
						: 'text-neutral-500'}"
					onclick={() => (period = p as typeof period)}
				>
					{$t(`period.${p}`)}
				</button>
			{/each}
		</div>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	<div class="grid grid-cols-1 gap-4 lg:grid-cols-3">
		<!-- Exécutions par jour (barres empilées) -->
		<div class="rounded-xl border border-neutral-200 bg-white p-4 lg:col-span-2">
			<h2 class="mb-3 text-xs font-medium tracking-wide text-neutral-500 uppercase">
				{$t('stats.executions_per_day')}
			</h2>
			{#if dailyBars.entries.length === 0}
				<p class="py-8 text-center text-sm text-neutral-400">{$t('stats.no_data')}</p>
			{:else}
				<svg viewBox="0 0 {Math.max(300, dailyBars.entries.length * 28)} 140" class="w-full">
					{#each dailyBars.entries as [day, segments], i (day)}
						{@const totalDay = segments.reduce((s, x) => s + x.count, 0)}
						{#each segments as segment, j (segment.status)}
							{@const before = segments.slice(0, j).reduce((s, x) => s + x.count, 0)}
							<rect
								x={i * 28 + 4}
								y={120 - ((before + segment.count) / dailyBars.max) * 110}
								width="18"
								height={(segment.count / dailyBars.max) * 110}
								rx="2"
								fill={STATUS_COLORS[segment.status] ?? '#a3a3a3'}
							>
								<title>{day} — {statusLabel($t, segment.status)} : {segment.count}</title>
							</rect>
						{/each}
						<text
							x={i * 28 + 13}
							y="134"
							text-anchor="middle"
							class="fill-neutral-400"
							font-size="7"
						>
							{day.slice(5)}
						</text>
						<text
							x={i * 28 + 13}
							y={116 - (totalDay / dailyBars.max) * 110}
							text-anchor="middle"
							class="fill-neutral-500"
							font-size="8"
						>
							{totalDay}
						</text>
					{/each}
				</svg>
			{/if}
		</div>

		<!-- Taux de succès (donut) -->
		<div class="rounded-xl border border-neutral-200 bg-white p-4">
			<h2 class="mb-3 text-xs font-medium tracking-wide text-neutral-500 uppercase">
				{$t('stats.success_rate')}
			</h2>
			{#if statusTotal === 0}
				<p class="py-8 text-center text-sm text-neutral-400">{$t('stats.no_data')}</p>
			{:else}
				<div class="flex items-center gap-4">
					<svg viewBox="0 0 100 100" class="h-28 w-28 -rotate-90">
						{#each donut.segments as segment (segment.status)}
							<circle
								cx="50"
								cy="50"
								r={donut.radius}
								fill="none"
								stroke={segment.color}
								stroke-width="14"
								stroke-dasharray={segment.dash}
								stroke-dashoffset={segment.offset}
							/>
						{/each}
					</svg>
					<div class="space-y-1 text-xs">
						<p class="text-2xl font-semibold">{successPct}%</p>
						{#each donut.segments as segment (segment.status)}
							<p class="flex items-center gap-1.5">
								<span class="h-2 w-2 rounded-full" style="background:{segment.color}"></span>
								{statusLabel($t, segment.status)} : {segment.count}
							</p>
						{/each}
					</div>
				</div>
			{/if}
		</div>

		<!-- Durée moyenne -->
		<div class="rounded-xl border border-neutral-200 bg-white p-4">
			<h2 class="mb-3 text-xs font-medium tracking-wide text-neutral-500 uppercase">
				{$t('stats.avg_duration')}
			</h2>
			{#if durations.length === 0}
				<p class="py-8 text-center text-sm text-neutral-400">{$t('stats.no_data')}</p>
			{:else}
				<svg viewBox="0 0 {Math.max(200, durations.length * 24)} 110" class="w-full">
					{#each durations as point, i (point.day)}
						<rect
							x={i * 24 + 4}
							y={90 - ((point.avg_ms ?? 0) / maxDuration) * 80}
							width="14"
							height={((point.avg_ms ?? 0) / maxDuration) * 80}
							rx="2"
							class="fill-violet-400"
						>
							<title>{point.day} — moyenne {Math.round(point.avg_ms ?? 0)} ms</title>
						</rect>
						<text
							x={i * 24 + 11}
							y="102"
							text-anchor="middle"
							class="fill-neutral-400"
							font-size="7"
						>
							{point.day.slice(5)}
						</text>
					{/each}
				</svg>
			{/if}
		</div>

		<!-- Top pipelines -->
		<div class="rounded-xl border border-neutral-200 bg-white p-4">
			<h2 class="mb-3 text-xs font-medium tracking-wide text-neutral-500 uppercase">
				{$t('stats.top_pipelines')}
			</h2>
			{#if topPipelines.length === 0}
				<p class="py-8 text-center text-sm text-neutral-400">{$t('stats.no_data')}</p>
			{:else}
				<div class="space-y-2">
					{#each topPipelines as pipeline (pipeline.template_id)}
						<a href="/templates/{pipeline.template_id}" class="block text-xs hover:underline">
							<div class="mb-0.5 flex justify-between">
								<span class="truncate">{pipeline.name}</span>
								<span class="text-neutral-400">{pipeline.executions}</span>
							</div>
							<div class="h-2 rounded-full bg-neutral-100">
								<div
									class="h-2 rounded-full bg-sky-400"
									style="width:{(pipeline.executions / maxPipeline) * 100}%"
								></div>
							</div>
						</a>
					{/each}
				</div>
			{/if}
		</div>

		<!-- Top erreurs -->
		<div class="rounded-xl border border-neutral-200 bg-white p-4">
			<h2 class="mb-3 text-xs font-medium tracking-wide text-neutral-500 uppercase">
				{$t('stats.top_errors')}
			</h2>
			{#if topErrors.length === 0}
				<p class="py-8 text-center text-sm text-neutral-400">{$t('stats.no_errors')}</p>
			{:else}
				<ul class="space-y-1.5 text-xs">
					{#each topErrors as item, i (i)}
						<li class="flex justify-between gap-2">
							<span class="truncate text-red-700" title={item.message}>{item.message}</span>
							<span class="shrink-0 text-neutral-400">×{item.count}</span>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</div>
</div>
