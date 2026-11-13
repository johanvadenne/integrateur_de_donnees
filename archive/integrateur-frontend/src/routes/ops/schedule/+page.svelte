<script lang="ts">
	/**
	 * Planification (Phase 6) : vue d'ensemble des tâches programmées du
	 * workspace (cron récurrents + exécutions ponctuelles). Créer / activer /
	 * éditer / supprimer, sans écrire de cron à la main. S'appuie sur les
	 * triggers existants (endpoints par template).
	 */
	import { api } from '$lib/api/client';
	import Modal from '$lib/components/Modal.svelte';
	import ScheduleBuilder from '$lib/components/ScheduleBuilder.svelte';
	import SchedulePresetBuilder from '$lib/components/SchedulePresetBuilder.svelte';
	import { t } from '$lib/i18n';
	import { cronDays, cronFromDaysAndTime, cronToText, daysToText } from '$lib/schedule';
	import { currentWorkspace } from '$lib/stores/context';
	import { toast } from '$lib/stores/toast';

	interface Schedule {
		id: string;
		template_id: string;
		template_name: string;
		project_name: string;
		trigger_type: 'cron' | 'once';
		enabled: boolean;
		config: Record<string, unknown>;
		next_run_at: string | null;
		last_fired_at: string | null;
		created_at: string;
	}
	interface WsTemplate {
		id: string;
		name: string;
		project_id: string;
		project_name: string;
	}
	interface Preset {
		id: string;
		name: string;
		expression: string;
	}
	type Spec = { trigger_type: 'cron' | 'once'; config: Record<string, unknown> };

	let schedules = $state<Schedule[]>([]);
	let templates = $state<WsTemplate[]>([]);
	let presets = $state<Preset[]>([]);
	let error = $state<string | null>(null);

	let creating = $state(false);
	let newTemplateId = $state('');
	let newSpec = $state<Spec>({ trigger_type: 'cron', config: {} });
	/** Type de planification choisi ('' = personnalisé → builder). */
	let presetId = $state('');

	// Onglets : planifications actives / types réutilisables (retour test 04)
	let tab = $state<'schedules' | 'presets'>('schedules');
	let presetName = $state('');
	/** Retour test 05 : un type ne porte que des JOURS (3 champs cron). */
	let presetDays = $state('* * *');
	/** Heure choisie ici, à la planification — le type n'en contient pas. */
	let newTime = $state('09:00');

	const effectiveSpec = $derived.by((): Spec => {
		const preset = presets.find((p) => p.id === presetId);
		return preset
			? {
					trigger_type: 'cron',
					config: { expression: cronFromDaysAndTime(cronDays(preset.expression), newTime) }
				}
			: newSpec;
	});

	let editing = $state<Schedule | null>(null);
	let editOpen = $state(false);
	let editSpec = $state<Spec>({ trigger_type: 'cron', config: {} });

	const wsId = $derived($currentWorkspace?.id);

	$effect(() => {
		if (wsId) load(wsId);
	});

	async function load(id: string) {
		error = null;
		try {
			[schedules, templates, presets] = await Promise.all([
				api.get<Schedule[]>(`/api/workspaces/${id}/schedules`),
				api.get<WsTemplate[]>(`/api/workspaces/${id}/templates`),
				api.get<Preset[]>(`/api/workspaces/${id}/schedule-presets`)
			]);
			if (!newTemplateId && templates.length > 0) newTemplateId = templates[0].id;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function createPreset() {
		if (!wsId || !presetName.trim()) return;
		try {
			// Minute/heure = remplisseurs : seuls les jours comptent dans un type.
			await api.post(`/api/workspaces/${wsId}/schedule-presets`, {
				name: presetName.trim(),
				expression: `0 0 ${presetDays}`
			});
			presetName = '';
			toast('success', $t('sched.preset_created'));
			await load(wsId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function removePreset(preset: Preset) {
		if (!wsId || !confirm($t('sched.preset_confirm_remove'))) return;
		try {
			await api.delete(`/api/workspaces/${wsId}/schedule-presets/${preset.id}`);
			if (presetId === preset.id) presetId = '';
			toast('info', $t('sched.preset_deleted'));
			await load(wsId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	function describe(s: Schedule): string {
		if (s.trigger_type === 'once') {
			const raw = s.config.run_at as string | undefined;
			return `${$t('sched.once_summary')} ${raw ? new Date(raw).toLocaleString() : '—'}`;
		}
		return cronToText(String(s.config.expression ?? ''), $t);
	}

	async function create() {
		if (!newTemplateId) return;
		try {
			await api.post(`/api/templates/${newTemplateId}/triggers`, effectiveSpec);
			creating = false;
			toast('success', $t('sched.created'));
			if (wsId) await load(wsId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function toggle(s: Schedule) {
		try {
			await api.put(`/api/templates/${s.template_id}/triggers/${s.id}/toggle`);
			if (wsId) await load(wsId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	function openEdit(s: Schedule) {
		editing = s;
		editOpen = true;
	}

	async function saveEdit() {
		if (!editing) return;
		try {
			await api.put(`/api/templates/${editing.template_id}/triggers/${editing.id}`, {
				config: editSpec.config
			});
			editOpen = false;
			editing = null;
			toast('success', $t('sched.updated'));
			if (wsId) await load(wsId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	async function remove(s: Schedule) {
		if (!confirm($t('sched.confirm_remove'))) return;
		try {
			await api.delete(`/api/templates/${s.template_id}/triggers/${s.id}`);
			toast('info', $t('sched.removed'));
			if (wsId) await load(wsId);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}
</script>

<div class="mx-auto max-w-5xl space-y-4">
	<div class="flex items-start justify-between">
		<div>
			<h1 class="text-xl font-semibold">{$t('nav.schedule')}</h1>
			<p class="mt-0.5 text-sm text-neutral-500">{$t('sched.subtitle')}</p>
		</div>
		{#if tab === 'schedules'}
			<button
				class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500"
				onclick={() => (creating = !creating)}
			>
				{creating ? $t('common.close') : `+ ${$t('sched.new')}`}
			</button>
		{/if}
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	<!-- Onglets : planifications actives / types de planification réutilisables -->
	<div class="flex gap-1 rounded-lg bg-neutral-100 p-0.5 text-sm">
		<button
			class="flex-1 rounded-md px-3 py-1.5 transition {tab === 'schedules'
				? 'bg-white font-medium shadow-sm'
				: 'text-neutral-500'}"
			onclick={() => (tab = 'schedules')}
		>
			{$t('sched.tab_schedules')} ({schedules.length})
		</button>
		<button
			class="flex-1 rounded-md px-3 py-1.5 transition {tab === 'presets'
				? 'bg-white font-medium shadow-sm'
				: 'text-neutral-500'}"
			onclick={() => (tab = 'presets')}
		>
			{$t('sched.tab_presets')} ({presets.length})
		</button>
	</div>

	{#if tab === 'schedules'}
		{#if creating}
			<div class="space-y-3 rounded-xl border border-neutral-200 bg-white p-4">
				<label class="block text-sm">
					<span class="mb-1 block text-neutral-600">{$t('sched.pipeline')}</span>
					{#if templates.length === 0}
						<p class="text-sm text-neutral-400">{$t('sched.no_templates')}</p>
					{:else}
						<select
							bind:value={newTemplateId}
							class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 text-sm"
						>
							{#each templates as tpl (tpl.id)}
								<option value={tpl.id}>{tpl.project_name} / {tpl.name}</option>
							{/each}
						</select>
					{/if}
				</label>
				<label class="block text-sm">
					<span class="mb-1 block text-neutral-600">{$t('sched.preset_pick')}</span>
					<select
						bind:value={presetId}
						class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 text-sm"
					>
						<option value="">{$t('sched.preset_custom')}</option>
						{#each presets as preset (preset.id)}
							<option value={preset.id}>{preset.name}</option>
						{/each}
					</select>
				</label>
				{#if presetId}
					<!-- Le type donne les jours, l'heure se choisit ici (retour test 05) -->
					<label class="flex items-center gap-2 text-sm text-neutral-600">
						{$t('sched.at_time')}
						<input
							type="time"
							bind:value={newTime}
							class="rounded-lg border border-neutral-300 bg-white px-2 py-1.5"
						/>
					</label>
					<p class="text-xs text-neutral-500">
						{cronToText(String(effectiveSpec.config.expression ?? ''), $t)}
						<span class="font-mono text-neutral-400">({effectiveSpec.config.expression})</span>
					</p>
				{:else}
					<ScheduleBuilder bind:spec={newSpec} />
				{/if}
				<button
					class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-40"
					disabled={!newTemplateId}
					onclick={create}
				>
					{$t('sched.create')}
				</button>
			</div>
		{/if}

		<div class="overflow-hidden rounded-xl border border-neutral-200 bg-white">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b border-neutral-100 text-left text-xs text-neutral-400 uppercase">
						<th class="px-4 py-2">{$t('sched.pipeline')}</th>
						<th class="px-4 py-2">{$t('sched.when')}</th>
						<th class="px-4 py-2">{$t('sched.next_run')}</th>
						<th class="px-4 py-2">{$t('sched.last_run')}</th>
						<th class="px-4 py-2"></th>
					</tr>
				</thead>
				<tbody>
					{#each schedules as s (s.id)}
						<tr class="border-b border-neutral-50 {s.enabled ? '' : 'opacity-50'}">
							<td class="px-4 py-2">
								<p class="font-medium">{s.template_name}</p>
								<p class="text-xs text-neutral-400">{s.project_name}</p>
							</td>
							<td class="px-4 py-2">
								<span
									class="mr-1 rounded px-1.5 py-0.5 text-xs font-medium tracking-wide uppercase {s.trigger_type ===
									'once'
										? 'bg-violet-100 text-violet-700'
										: 'bg-sky-100 text-sky-700'}"
								>
									{s.trigger_type === 'once' ? $t('sched.tag_once') : $t('sched.tag_cron')}
								</span>
								{describe(s)}
							</td>
							<td class="px-4 py-2 text-xs text-neutral-500">
								{s.next_run_at ? new Date(s.next_run_at).toLocaleString() : '—'}
							</td>
							<td class="px-4 py-2 text-xs text-neutral-400">
								{s.last_fired_at ? new Date(s.last_fired_at).toLocaleString() : '—'}
							</td>
							<td class="px-4 py-2">
								<div class="flex items-center justify-end gap-2">
									<button
										class="h-3.5 w-7 shrink-0 rounded-full transition {s.enabled
											? 'bg-green-500'
											: 'bg-neutral-300'}"
										title={$t('sched.toggle')}
										onclick={() => toggle(s)}
									>
										<span
											class="block h-2.5 w-2.5 rounded-full bg-white transition {s.enabled
												? 'translate-x-4'
												: 'translate-x-0.5'}"
										></span>
									</button>
									<button
										class="rounded-lg border border-neutral-200 px-2 py-1 text-sm text-neutral-600 transition hover:bg-neutral-50 hover:text-neutral-900"
										title={$t('common.edit')}
										onclick={() => openEdit(s)}>✎</button
									>
									<button
										class="rounded-lg border border-neutral-200 px-2 py-1 text-sm text-neutral-400 transition hover:border-red-200 hover:bg-red-50 hover:text-red-600"
										title={$t('common.delete')}
										onclick={() => remove(s)}>✕</button
									>
								</div>
							</td>
						</tr>
					{:else}
						<tr>
							<td colspan="5" class="px-4 py-8 text-center text-sm text-neutral-400">
								{$t('sched.empty')}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else}
		<!-- Onglet « Types de planification » : liste + création, toujours visible -->
		<p class="text-sm text-neutral-500">{$t('sched.presets_help')}</p>
		<div class="overflow-hidden rounded-xl border border-neutral-200 bg-white">
			<ul class="divide-y divide-neutral-50">
				{#each presets as preset (preset.id)}
					<li class="flex items-center gap-2 px-4 py-2.5 text-sm">
						<span class="min-w-0 flex-1 truncate font-medium">{preset.name}</span>
						<span class="text-xs text-neutral-500">
							{daysToText(cronDays(preset.expression), $t)}
						</span>
						<button
							class="text-neutral-300 hover:text-red-500"
							title={$t('common.delete')}
							onclick={() => removePreset(preset)}
						>
							✕
						</button>
					</li>
				{:else}
					<li class="px-4 py-6 text-center text-sm text-neutral-400">{$t('sched.preset_empty')}</li>
				{/each}
			</ul>
		</div>
		<div class="space-y-2 rounded-xl border border-neutral-200 bg-white p-4">
			<p class="text-sm font-medium">{$t('sched.preset_create')}</p>
			<input
				type="text"
				bind:value={presetName}
				placeholder={$t('sched.preset_name')}
				class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 text-sm"
			/>
			<SchedulePresetBuilder bind:days={presetDays} />
			<button
				class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-40"
				disabled={!presetName.trim()}
				onclick={createPreset}
			>
				{$t('sched.preset_create')}
			</button>
		</div>
	{/if}
</div>

<Modal bind:open={editOpen} title={$t('sched.edit_title')}>
	{#if editing}
		<p class="mb-3 text-sm text-neutral-500">{editing.project_name} / {editing.template_name}</p>
		<ScheduleBuilder
			bind:spec={editSpec}
			initial={{ trigger_type: editing.trigger_type, config: editing.config }}
		/>
		<div class="mt-4 flex justify-end gap-2">
			<button
				class="rounded-lg border border-neutral-300 px-3 py-1.5 text-sm hover:bg-neutral-50"
				onclick={() => {
					editOpen = false;
					editing = null;
				}}>{$t('common.cancel')}</button
			>
			<button
				class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white hover:bg-indigo-500"
				onclick={saveEdit}>{$t('common.save')}</button
			>
		</div>
	{/if}
</Modal>
