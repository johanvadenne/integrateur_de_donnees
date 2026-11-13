<script lang="ts">
	/**
	 * Choix des JOURS d'un type de planification (retour test 05) : un type dit
	 * seulement QUELS JOURS le pipeline tourne — l'heure est demandée plus tard,
	 * au moment de créer la planification. Produit les 3 champs « jours » d'un
	 * cron (jour-du-mois, mois, jour-de-semaine), en jours locaux.
	 */
	import { t } from '$lib/i18n';
	import { daysToText, WEEKDAYS } from '$lib/schedule';

	let { days = $bindable('* * *') }: { days?: string } = $props();

	let mode = $state<'every' | 'weekly' | 'monthly'>('every');
	let weekdays = $state<number[]>([1]);
	let dayOfMonth = $state(1);

	function toggleDay(day: number) {
		weekdays = weekdays.includes(day) ? weekdays.filter((d) => d !== day) : [...weekdays, day];
	}

	$effect(() => {
		if (mode === 'every') days = '* * *';
		else if (mode === 'monthly') days = `${dayOfMonth} * *`;
		else {
			const list = [...weekdays].sort((a, b) => a - b);
			days = `* * ${list.length ? list.join(',') : '1'}`;
		}
	});

	const modes: { id: 'every' | 'weekly' | 'monthly'; key: string }[] = [
		{ id: 'every', key: 'sched.days_every' },
		{ id: 'weekly', key: 'sched.days_weekly' },
		{ id: 'monthly', key: 'sched.days_monthly' }
	];
</script>

<div class="space-y-2 text-sm">
	<div class="flex gap-1">
		{#each modes as m (m.id)}
			<button
				class="flex-1 rounded-lg border px-2 py-1.5 transition {mode === m.id
					? 'border-indigo-400 bg-indigo-50 text-indigo-700'
					: 'border-neutral-200 hover:bg-neutral-50'}"
				onclick={() => (mode = m.id)}
			>
				{$t(m.key)}
			</button>
		{/each}
	</div>

	{#if mode === 'weekly'}
		<div class="flex flex-wrap gap-1">
			{#each WEEKDAYS as day (day)}
				<button
					class="rounded-lg border px-2 py-1 text-xs transition {weekdays.includes(day)
						? 'border-indigo-400 bg-indigo-600 text-white'
						: 'border-neutral-200 text-neutral-600 hover:bg-neutral-50'}"
					onclick={() => toggleDay(day)}
				>
					{$t(`sched.day_${day}`)}
				</button>
			{/each}
		</div>
	{:else if mode === 'monthly'}
		<label class="flex items-center gap-2 text-neutral-600">
			{$t('sched.days_month_prefix')}
			<input
				type="number"
				min="1"
				max="31"
				bind:value={dayOfMonth}
				class="w-20 rounded-lg border border-neutral-300 px-2 py-1.5"
			/>
		</label>
	{/if}

	<p class="text-xs text-neutral-500">
		{daysToText(days, $t)}
		<span class="text-neutral-400">— {$t('sched.days_no_time')}</span>
	</p>
</div>
