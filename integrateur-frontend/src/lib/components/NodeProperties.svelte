<script lang="ts">
	/** Panel de propriétés (T-089) : configuration du nœud sélectionné. */
	import { api } from '$lib/api/client';
	import {
		CONNECTOR_SERVICES,
		nodeDefOrFallback,
		TABULAR_CONNECTORS,
		type FieldDef
	} from '$lib/editor/catalog';
	import type { PipelineNode } from '$lib/editor/rete';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';
	import CodeEditor from './CodeEditor.svelte';
	import ConnectorPanel from './ConnectorPanel.svelte';

	type RunNodeOpts = { mode: 'upto' | 'pinned' | 'custom'; rows?: unknown[] };

	let {
		node,
		onRemove,
		onChange,
		breakpoint = false,
		onToggleBreakpoint,
		pinnedInput = null,
		onRunNode,
		onChangeType,
		currentTemplateId = null
	}: {
		node: PipelineNode;
		onRemove: () => void;
		onChange: () => void;
		breakpoint?: boolean;
		onToggleBreakpoint?: () => void;
		/** Jeu de données mémorisé par « Jusqu'ici » (entrée reçue par le nœud). */
		pinnedInput?: { rows: unknown[]; at: string } | null;
		/** Exécution du nœud (3 modes) — absent = fonctionnalité masquée. */
		onRunNode?: (opts: RunNodeOpts) => void;
		/** Nœud Connexion : changement de service (retour test). */
		onChangeType?: (type: string) => void;
		/** Id du template en cours d'édition (exclu du sélecteur de sous-pipeline). */
		currentTemplateId?: string | null;
	} = $props();

	const def = $derived(nodeDefOrFallback(node.nodeType));
	let jsonErrors = $state<Record<string, boolean>>({});

	// Nœud Connexion : le service se choisit ici (bibliothèque = 1 seul nœud).
	const isService = $derived(CONNECTOR_SERVICES.includes(node.nodeType));
	// Connecteur tabulaire → panneau guidé (connexion + lecture/écriture).
	const isTabular = $derived(TABULAR_CONNECTORS.has(node.nodeType));

	// Sous-pipeline : sélecteur des templates du workspace (retour test —
	// remplace la saisie manuelle de l'id).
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

	// Jeu de données personnalisé (mode custom) : pré-rempli avec les données
	// mémorisées si présentes, sinon un gabarit.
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

	// Bouton Enregistrer (retour test) : force le commit des champs en cours
	// d'édition (blur) + retour visuel. Les modifs restent en brouillon local
	// jusqu'à « Publier ».
	let applied = $state(false);
	function applyNode() {
		(document.activeElement as HTMLElement | null)?.blur?.();
		onChange();
		applied = true;
		setTimeout(() => (applied = false), 1500);
	}

	// Versionnage du nœud (retour test) : sa config à travers les versions
	// publiées du template, restaurable.
	interface NodeRevision {
		version: number;
		config: Record<string, unknown>;
	}
	let historyOpen = $state(false);
	let revisions = $state<NodeRevision[]>([]);
	let historyLoading = $state(false);

	async function toggleHistory() {
		historyOpen = !historyOpen;
		if (!historyOpen || revisions.length > 0 || !currentTemplateId) return;
		historyLoading = true;
		try {
			const meta = await api.get<{ items: { version_number: number }[] }>(
				`/api/templates/${currentTemplateId}/versions?per_page=10`
			);
			const found: NodeRevision[] = [];
			for (const entry of meta.items) {
				const version = await api.get<{ version_number: number; content: unknown }>(
					`/api/templates/${currentTemplateId}/versions/${entry.version_number}`
				);
				const nodes = (version.content as { nodes?: { id: string; config?: unknown }[] })?.nodes;
				const match = nodes?.find((n) => n.id === node.id);
				if (!match) continue;
				const config = (match.config ?? {}) as Record<string, unknown>;
				// Dédoublonne les versions consécutives identiques
				if (
					found.length === 0 ||
					JSON.stringify(found[found.length - 1].config) !== JSON.stringify(config)
				) {
					found.push({ version: version.version_number, config });
				}
			}
			revisions = found;
		} catch {
			revisions = [];
		} finally {
			historyLoading = false;
		}
	}

	function restoreRevision(revision: NodeRevision) {
		node.config = JSON.parse(JSON.stringify(revision.config));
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
</script>

<div class="flex h-full w-72 flex-col border-l border-neutral-200 bg-white">
	<div class="flex items-start justify-between border-b border-neutral-100 p-3">
		<div class="min-w-0">
			<p class="truncate text-sm font-medium">{def.label}</p>
			<p class="truncate font-mono text-[10px] text-neutral-400">{node.nodeType} · {node.id}</p>
		</div>
		{#if onToggleBreakpoint}
			<button
				class="shrink-0 rounded-lg border px-2 py-1 text-xs transition {breakpoint
					? 'border-red-300 bg-red-50 text-red-700'
					: 'border-neutral-200 text-neutral-500 hover:bg-neutral-50'}"
				title="Point d'arrêt (debug)"
				onclick={onToggleBreakpoint}
			>
				● {$t('debug.breakpoint')}
			</button>
		{/if}
	</div>

	<div class="flex-1 space-y-3 overflow-auto p-3">
		{#key node.id}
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

			{#if isTabular}
				<!-- Panneau guidé : connexion + lecture/écriture (retour test 03) -->
				<ConnectorPanel {node} {onChange} />
			{:else}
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
							<span class="text-[10px] text-red-600">JSON invalide</span>
						{/if}
					{:else if field.kind === 'textarea'}
						<textarea
							rows={3}
							spellcheck="false"
							placeholder={field.placeholder}
							class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono text-[11px] focus:border-neutral-400 focus:outline-none"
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
							class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono text-[11px] focus:border-neutral-400 focus:outline-none"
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

			<!-- Exécution du nœud : jusqu'ici / données mémorisées / jeu personnalisé -->
			{#if onRunNode}
				<div class="border-t border-neutral-100 pt-3">
					<p class="mb-2 text-[10px] font-semibold tracking-wide text-neutral-400 uppercase">
						{$t('run_node.title')}
					</p>
					<div class="space-y-1.5 text-xs">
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
							title={pinnedInput
								? `${pinnedInput.rows.length} ${$t('run_node.rows_pinned')} ${new Date(pinnedInput.at).toLocaleString()}`
								: $t('run_node.no_pinned')}
							onclick={() => onRunNode?.({ mode: 'pinned' })}
						>
							▶ {$t('run_node.pinned')}
							{#if pinnedInput}
								<span class="font-normal text-neutral-400">({pinnedInput.rows.length})</span>
							{/if}
						</button>
						{#if pinnedInput}
							<p class="text-[10px] text-neutral-400">
								{pinnedInput.rows.length}
								{$t('run_node.rows_pinned')}
								{new Date(pinnedInput.at).toLocaleString()}
							</p>
						{:else}
							<p class="text-[10px] text-neutral-400">{$t('run_node.no_pinned')}</p>
						{/if}
						<button
							class="w-full rounded-lg border border-neutral-200 py-1.5 transition hover:bg-neutral-50"
							onclick={openCustom}
						>
							{customOpen ? '▾' : '▸'}
							{$t('run_node.custom')}
						</button>
						{#if customOpen}
							<textarea
								rows={6}
								spellcheck="false"
								bind:value={customJson}
								class="w-full rounded-lg border px-2 py-1.5 font-mono text-[11px] focus:outline-none {customError
									? 'border-red-300'
									: 'border-neutral-200 focus:border-neutral-400'}"
							></textarea>
							{#if customError}
								<p class="text-[10px] text-red-600">{$t('run_node.invalid_json')}</p>
							{/if}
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

			<!-- Gestion d'erreur (T-089 / spec §19.1) -->
			<div class="border-t border-neutral-100 pt-3">
				<p class="mb-2 text-[10px] font-semibold tracking-wide text-neutral-400 uppercase">
					En cas d'erreur
				</p>
				<div class="grid grid-cols-2 gap-2 text-xs">
					<label>
						<span class="mb-1 block text-neutral-600">Comportement</span>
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
						<span class="mb-1 block text-neutral-600">Retries</span>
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
		{/key}
	</div>

	<div class="space-y-2 border-t border-neutral-100 p-3">
		<!-- Enregistrer (retour test) : commit visuel des champs en cours -->
		<button
			class="w-full rounded-lg py-1.5 text-xs font-medium text-white transition {applied
				? 'bg-emerald-600'
				: 'bg-indigo-600 hover:bg-indigo-500'}"
			onclick={applyNode}
		>
			{applied ? `✓ ${$t('node.applied')}` : $t('node.apply')}
		</button>

		<!-- Versionnage du nœud (retour test) -->
		{#if currentTemplateId}
			<button
				class="w-full rounded-lg border border-neutral-200 py-1.5 text-xs text-neutral-600 transition hover:bg-neutral-50"
				onclick={toggleHistory}
			>
				{historyOpen ? '▾' : '▸'}
				{$t('node.history')}
			</button>
			{#if historyOpen}
				{#if historyLoading}
					<p class="text-center text-[10px] text-neutral-400">…</p>
				{:else if revisions.length === 0}
					<p class="text-center text-[10px] text-neutral-400">{$t('node.history_empty')}</p>
				{:else}
					<ul class="max-h-40 space-y-1 overflow-auto">
						{#each revisions as revision (revision.version)}
							<li
								class="flex items-center gap-2 rounded-lg border border-neutral-200 px-2 py-1 text-[10px]"
							>
								<span class="shrink-0 font-medium">v{revision.version}</span>
								<span class="min-w-0 flex-1 truncate font-mono text-neutral-400">
									{JSON.stringify(revision.config)}
								</span>
								<button
									class="shrink-0 text-indigo-600 hover:underline"
									onclick={() => restoreRevision(revision)}
								>
									{$t('node.restore')}
								</button>
							</li>
						{/each}
					</ul>
				{/if}
			{/if}
		{/if}

		<button
			class="w-full rounded-lg border border-red-200 py-1.5 text-xs text-red-600 transition hover:bg-red-50"
			onclick={onRemove}
		>
			Supprimer le nœud
		</button>
	</div>
</div>
