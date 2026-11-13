<script lang="ts">
	/**
	 * Constructeur d'horaire convivial (Phase 6) : produit un `spec`
	 * { trigger_type, config } prêt pour l'API triggers, sans écrire de cron à
	 * la main. Mode « Personnalisé » pour les experts, « Une seule fois » pour
	 * une exécution ponctuelle.
	 */
	import { t } from '$lib/i18n';
	import { buildCron, cronToText, WEEKDAYS } from '$lib/schedule';

	type Spec = { trigger_type: 'cron' | 'once'; config: Record<string, unknown> };

	let { spec = $bindable(), initial }: { spec?: Spec; initial?: Spec } = $props();

	let mode = $state('daily');
	let minute = $state(0);
	let time = $state('09:00');
	let weekday = $state(1);
	let expression = $state('0 */6 * * *');
	let runAt = $state('');

	function toLocalInput(d: Date): string {
		const p = (n: number) => String(n).padStart(2, '0');
		return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
	}

	// Pré-remplissage à l'édition : cron → mode personnalisé, once → ponctuel.
	$effect(() => {
		if (!initial) return;
		if (initial.trigger_type === 'once') {
			mode = 'once';
			const raw = String(initial.config.run_at ?? '');
			if (raw) runAt = toLocalInput(new Date(raw));
		} else {
			mode = 'custom';
			expression = String(initial.config.expression ?? expression);
		}
	});

	const cronExpr = $derived(buildCron(mode, { minute, time, weekday, expression }));

	// Publie le spec vers le parent à chaque changement.
	$effect(() => {
		spec =
			mode === 'once'
				? { trigger_type: 'once', config: { run_at: runAt ? new Date(runAt).toISOString() : '' } }
				: { trigger_type: 'cron', config: { expression: cronExpr } };
	});

	const modes = ['hourly', 'daily', 'weekly', 'custom', 'once'];
</script>

<div class="space-y-2 text-sm">
	<select
		bind:value={mode}
		class="w-full rounded-lg border border-neutral-300 px-2 py-1.5"
		aria-label={$t('sched.frequency')}
	>
		{#each modes as m (m)}
			<option value={m}>{$t(`sched.mode_${m}`)}</option>
		{/each}
	</select>

	{#if mode === 'hourly'}
		<label class="flex items-center gap-2 text-neutral-600">
			{$t('sched.at_minute')}
			<input
				type="number"
				min="0"
				max="59"
				bind:value={minute}
				class="w-20 rounded-lg border border-neutral-300 px-2 py-1.5"
			/>
		</label>
	{:else if mode === 'daily'}
		<label class="flex items-center gap-2 text-neutral-600">
			{$t('sched.at_time')}
			<input
				type="time"
				bind:value={time}
				class="rounded-lg border border-neutral-300 px-2 py-1.5"
			/>
		</label>
	{:else if mode === 'weekly'}
		<div class="flex items-center gap-2 text-neutral-600">
			<select bind:value={weekday} class="rounded-lg border border-neutral-300 px-2 py-1.5">
				{#each WEEKDAYS as d (d)}
					<option value={d}>{$t(`sched.day_${d}`)}</option>
				{/each}
			</select>
			{$t('sched.at_time')}
			<input
				type="time"
				bind:value={time}
				class="rounded-lg border border-neutral-300 px-2 py-1.5"
			/>
		</div>
	{:else if mode === 'custom'}
		<input
			type="text"
			bind:value={expression}
			placeholder="0 */6 * * *"
			class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 font-mono"
		/>
		<p class="text-xs text-neutral-400">{$t('trig.cron_hint')}</p>
	{:else}
		<input
			type="datetime-local"
			bind:value={runAt}
			class="w-full rounded-lg border border-neutral-300 px-2 py-1.5"
		/>
	{/if}

	<p class="text-xs text-neutral-500">
		{#if mode === 'once'}
			{$t('sched.once_summary')}
			{runAt ? new Date(runAt).toLocaleString() : '—'}
		{:else}
			{cronToText(cronExpr, $t)}
			<span class="font-mono text-neutral-400">({cronExpr})</span>
		{/if}
	</p>
</div>
