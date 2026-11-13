<script lang="ts">
	/**
	 * Configuration du nœud (tiroir bas). Retour test 05 : sous-onglets
	 * verticaux — Connexion / Lecture-Écriture / Mapping (connecteurs) puis
	 * Paramètres. Plus de bouton « Supprimer » ni « Historique » ici.
	 * Retour test 06 : la colonne d'onglets passe à GAUCHE du contenu.
	 */
	import {
		CONNECTOR_SERVICES,
		nodeDefOrFallback,
		TABULAR_CONNECTORS,
		type FieldDef
	} from '$lib/editor/catalog';
	import type { PipelineNode } from '$lib/editor/rete';
	import { t } from '$lib/i18n';
	import { api } from '$lib/api/client';
	import { currentWorkspace } from '$lib/stores/context';
	import CodeEditor from './CodeEditor.svelte';
	import ConnectorPanel from './ConnectorPanel.svelte';

	type RunNodeOpts = { mode: 'upto' | 'pinned' | 'custom'; rows?: unknown[] };

	let {
		node,
		onChange,
		pinnedInput = null,
		onRunNode,
		onChangeType,
		currentTemplateId = null,
		layout = 'bottom'
	}: {
		node: PipelineNode;
		onChange: () => void;
		pinnedInput?: { rows: unknown[]; at: string } | null;
		onRunNode?: (opts: RunNodeOpts) => void;
		onChangeType?: (type: string) => void;
		currentTemplateId?: string | null;
		layout?: 'side' | 'bottom';
	} = $props();

	const def = $derived(nodeDefOrFallback(node.nodeType));
	let jsonErrors = $state<Record<string, boolean>>({});

	const isService = $derived(CONNECTOR_SERVICES.includes(node.nodeType));
	const isTabular = $derived(TABULAR_CONNECTORS.has(node.nodeType));

	// Sous-onglets verticaux : connecteurs = connexion/io/mapping/paramètres,
	// sinon uniquement paramètres.
	type SubTab = 'connection' | 'io' | 'mapping' | 'params';
	const tabs = $derived<SubTab[]>(
		isTabular ? ['connection', 'io', 'mapping', 'params'] : ['params']
	);
	let subtab = $state<SubTab>('params');
	// Réinitialise l'onglet quand on change de nœud.
	$effect(() => {
		void node.id;
		subtab = isTabular ? 'connection' : 'params';
	});

	// Sous-pipeline : sélecteur des templates du workspace.
	interface WsTemplate {
		id: string;
		name: string;
		project_name: string;
	}
	let wsTemplates = $state<WsTemplate[]>([]);
	$effect(() => {
		const ws = $currentWorkspace?.id;
		if (ws && node.nodeType === 'pipeline/call') {
			api.get<WsTemplate[]>(`/api/workspaces/${ws}/templates`).then(
				(list) => (wsTemplates = list.filter((tpl) => tpl.id !== currentTemplateId)),
				() => (wsTemplates = [])
			);
		}
	});

	// Jeu de données personnalisé (mode custom).
	let customOpen = $state(false);
	let customJson = $state('');
	let customError = $state(false);

	function openCustom() {
		if (!customOpen && !customJson) {
			customJson = pinnedInput
				? JSON.stringify(pinnedInput.rows, null, 2)
				: '[\n  { "exemple": 1 }\n]';
		}
		customOpen = !customOpen;
	}

	function runCustom() {
		customError = false;
		try {
			const rows = JSON.parse(customJson);
			if (!Array.isArray(rows)) throw new Error('tableau attendu');
			onRunNode?.({ mode: 'custom', rows });
		} catch {
			customError = true;
		}
	}

	function fieldValue(field: FieldDef): string {
		const value = node.config[field.key];
		if (value === undefined || value === null) return '';
		if (field.kind === 'json') return JSON.stringify(value, null, 2);
		return String(value);
	}

	function setField(field: FieldDef, raw: string) {
		jsonErrors[field.key] = false;
		if (raw === '') {
			delete node.config[field.key];
		} else if (field.kind === 'number') {
			const parsed = Number(raw);
			if (!Number.isNaN(parsed)) node.config[field.key] = parsed;
		} else if (field.kind === 'json') {
			try {
				node.config[field.key] = JSON.parse(raw);
			} catch {
				jsonErrors[field.key] = true;
				return;
			}
		} else {
			node.config[field.key] = raw;
		}
		onChange();
	}

	function errorHandling(): Record<string, unknown> {
		if (!node.errorHandling) node.errorHandling = {};
		return node.errorHandling;
	}
	function setOnError(value: string) {
		if (value === 'stop') delete errorHandling().on_error;
		else errorHandling().on_error = value;
		onChange();
	}
	function setRetry(value: string) {
		const parsed = Number(value);
		if (!value || Number.isNaN(parsed) || parsed <= 0) delete errorHandling().retry_count;
		else errorHandling().retry_count = parsed;
		onChange();
	}

	const tabLabel: Record<SubTab, string> = {
		connection: 'cfg.tab_connection',
		io: 'cfg.tab_io',
		mapping: 'cfg.tab_mapping',
		params: 'cfg.tab_params'
	};
</script>

{#snippet fieldsBlock()}
	{#if isService && onChangeType}
		<label class="block text-xs">
			<span class="mb-1 block text-neutral-600">{$t('node.service')}</span>
			<select
				value={node.nodeType}
				onchange={(e) => onChangeType?.(e.currentTarget.value)}
				class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 focus:border-neutral-400 focus:outline-none"
			>
				{#each CONNECTOR_SERVICES as service (service)}
					<option value={service}>{nodeDefOrFallback(service).label}</option>
				{/each}
			</select>
		</label>
	{/if}

	{#if !isTabular}
		{#each def.fields as field (field.key)}
			<label class="block text-xs">
				<span class="mb-1 block text-neutral-600">{field.label}</span>
				{#if node.nodeType === 'pipeline/call' && field.key === 'template_id'}
					<select
						value={fieldValue(field)}
						onchange={(e) => setField(field, e.currentTarget.value)}
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 focus:border-neutral-400 focus:outline-none"
					>
						<option value="">{$t('node.pick_template')}</option>
						{#each wsTemplates as tpl (tpl.id)}
							<option value={tpl.id}>{tpl.project_name} / {tpl.name}</option>
						{/each}
					</select>
				{:else if field.kind === 'select'}
					<select
						value={fieldValue(field)}
						onchange={(e) => setField(field, e.currentTarget.value)}
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 focus:border-neutral-400 focus:outline-none"
					>
						{#each field.options ?? [] as option (option)}
							<option value={option}>{option === '' ? '(auto)' : option}</option>
						{/each}
					</select>
				{:else if field.kind === 'code' || field.kind === 'json'}
					<CodeEditor
						language={field.kind === 'json' ? 'json' : 'javascript'}
						value={fieldValue(field)}
						placeholder={field.placeholder}
						invalid={jsonErrors[field.key]}
						onCommit={(v) => setField(field, v)}
					/>
					{#if jsonErrors[field.key]}
						<span class="text-xs text-red-600">JSON invalide</span>
					{/if}
				{:else if field.kind === 'textarea'}
					<textarea
						rows={3}
						spellcheck="false"
						placeholder={field.placeholder}
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono text-xs focus:border-neutral-400 focus:outline-none"
						value={fieldValue(field)}
						onchange={(e) => setField(field, e.currentTarget.value)}
					></textarea>
				{:else if field.kind === 'number'}
					<input
						type="number"
						placeholder={field.placeholder}
						value={fieldValue(field)}
						onchange={(e) => setField(field, e.currentTarget.value)}
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 focus:border-neutral-400 focus:outline-none"
					/>
				{:else}
					<input
						type="text"
						placeholder={field.placeholder}
						value={fieldValue(field)}
						onchange={(e) => setField(field, e.currentTarget.value)}
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 focus:border-neutral-400 focus:outline-none"
					/>
				{/if}
			</label>
		{/each}

		{#if def.fields.length === 0}
			<label class="block text-xs">
				<span class="mb-1 block text-neutral-600">Config (JSON)</span>
				<textarea
					rows={6}
					spellcheck="false"
					class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono text-xs focus:border-neutral-400 focus:outline-none"
					value={JSON.stringify(node.config, null, 2)}
					onchange={(e) => {
						try {
							node.config = JSON.parse(e.currentTarget.value);
							onChange();
						} catch {
							/* garder la saisie */
						}
					}}
				></textarea>
			</label>
		{/if}
	{/if}

	<!-- Gestion d'erreur (T-089 / spec §19.1) -->
	<div class="border-t border-neutral-100 pt-3">
		<p class="mb-2 text-xs font-semibold tracking-wide text-neutral-400 uppercase">
			{$t('node.on_error')}
		</p>
		<div class="grid grid-cols-2 gap-2 text-xs">
			<label>
				<span class="mb-1 block text-neutral-600">{$t('node.behavior')}</span>
				<select
					value={String(node.errorHandling?.on_error ?? 'stop')}
					onchange={(e) => setOnError(e.currentTarget.value)}
					class="w-full rounded-lg border border-neutral-200 px-2 py-1.5"
				>
					<option value="stop">stop</option>
					<option value="continue">continue</option>
				</select>
			</label>
			<label>
				<span class="mb-1 block text-neutral-600">{$t('node.retries')}</span>
				<input
					type="number"
					min="0"
					value={String(node.errorHandling?.retry_count ?? '')}
					onchange={(e) => setRetry(e.currentTarget.value)}
					class="w-full rounded-lg border border-neutral-200 px-2 py-1.5"
				/>
			</label>
		</div>
	</div>

	<!-- Exécution du nœud : jusqu'ici / mémorisé / personnalisé -->
	{#if onRunNode}
		<div class="border-t border-neutral-100 pt-3 text-xs">
			<p class="mb-2 font-semibold tracking-wide text-neutral-400 uppercase">
				{$t('run_node.title')}
			</p>
			<div class="space-y-1.5">
				<button
					class="w-full rounded-lg border border-neutral-200 py-1.5 font-medium transition hover:bg-neutral-50"
					title={$t('run_node.upto_hint')}
					onclick={() => onRunNode?.({ mode: 'upto' })}
				>
					▶ {$t('run_node.upto')}
				</button>
				<button
					class="w-full rounded-lg border border-neutral-200 py-1.5 font-medium transition hover:bg-neutral-50 disabled:opacity-40"
					disabled={!pinnedInput}
					onclick={() => onRunNode?.({ mode: 'pinned' })}
				>
					▶ {$t('run_node.pinned')}
					{#if pinnedInput}<span class="font-normal text-neutral-400"
							>({pinnedInput.rows.length})</span
						>{/if}
				</button>
				<button
					class="w-full rounded-lg border border-neutral-200 py-1.5 transition hover:bg-neutral-50"
					onclick={openCustom}
				>
					{customOpen ? '▾' : '▸'}
					{$t('run_node.custom')}
				</button>
				{#if customOpen}
					<textarea
						rows={5}
						spellcheck="false"
						bind:value={customJson}
						class="w-full rounded-lg border px-2 py-1.5 font-mono focus:outline-none {customError
							? 'border-red-300'
							: 'border-neutral-200 focus:border-neutral-400'}"
					></textarea>
					{#if customError}<p class="text-red-600">{$t('run_node.invalid_json')}</p>{/if}
					<button
						class="w-full rounded-lg bg-indigo-600 py-1.5 font-medium text-white transition hover:bg-indigo-500"
						onclick={runCustom}
					>
						▶ {$t('run_node.run_custom')}
					</button>
				{/if}
			</div>
		</div>
	{/if}
{/snippet}

<div
	class="flex h-full flex-col bg-white {layout === 'side'
		? 'w-72 border-l border-neutral-200'
		: 'w-full'}"
>
	<div class="border-b border-neutral-100 px-3 py-2">
		<p class="truncate text-sm font-medium">{def.label}</p>
		<p class="truncate font-mono text-xs text-neutral-400">{node.nodeType} · {node.id}</p>
	</div>

	<!-- Sous-onglets verticaux à gauche + contenu à droite (retour test 06) -->
	<div class="flex min-h-0 flex-1">
		{#if tabs.length > 1}
			<div
				class="flex w-32 shrink-0 flex-col gap-1 border-r border-neutral-100 bg-neutral-50/50 p-2"
			>
				{#each tabs as tabKey (tabKey)}
					<button
						class="rounded-lg px-2 py-1.5 text-left text-xs transition {subtab === tabKey
							? 'bg-indigo-600 font-medium text-white'
							: 'text-neutral-600 hover:bg-neutral-100'}"
						onclick={() => (subtab = tabKey)}
					>
						{$t(tabLabel[tabKey])}
					</button>
				{/each}
			</div>
		{/if}

		<div class="min-w-0 flex-1 space-y-3 overflow-auto p-4">
			{#key node.id + subtab}
				{#if subtab === 'connection'}
					<ConnectorPanel {node} {onChange} section="connection" />
				{:else if subtab === 'io'}
					<ConnectorPanel {node} {onChange} section="io" />
				{:else if subtab === 'mapping'}
					<ConnectorPanel {node} {onChange} section="mapping" />
				{:else}
					{@render fieldsBlock()}
				{/if}
			{/key}
		</div>
	</div>
</div>
