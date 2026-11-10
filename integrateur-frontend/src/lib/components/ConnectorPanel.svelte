<script lang="ts">
	/**
	 * Configuration guidée d'un nœud connecteur (retour test 03) : choix d'une
	 * connexion (ou création), puis lecture / écriture. La détection de schéma
	 * (tables, vues, procédures, colonnes) préremplit les menus — la saisie
	 * manuelle reste possible en dernier recours. L1 = partie LECTURE.
	 *
	 * Chaque service a son profil : clé de config pour la table (`table`,
	 * `collection`, `table_id`…), clé de requête, sources proposées.
	 */
	import { api } from '$lib/api/client';
	import type { ConnectionInfo } from '$lib/api/types';
	import type { PipelineNode } from '$lib/editor/rete';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';
	import ConnectionFormModal from './ConnectionFormModal.svelte';

	// `section` (retour test 05) : n'affiche qu'un sous-onglet à la fois.
	// 'all' = tout empilé (compat panneau latéral).
	let {
		node,
		onChange,
		section = 'all'
	}: {
		node: PipelineNode;
		onChange: () => void;
		section?: 'all' | 'connection' | 'io' | 'mapping';
	} = $props();

	const showConn = $derived(section === 'all' || section === 'connection');
	const showIo = $derived(section === 'all' || section === 'io');
	const showMap = $derived(section === 'all' || section === 'mapping');

	interface Column {
		name: string;
		type: string;
		nullable: boolean;
	}
	interface TableDef {
		name: string;
		id?: number;
		columns: Column[];
	}
	interface Schema {
		tables: TableDef[];
		views: TableDef[];
		procedures: { name: string }[];
	}

	interface Profile {
		tableKey: string;
		queryKey?: string;
		sources: ('table' | 'view' | 'query')[];
		/** Les tables s'adressent par id numérique (Baserow). */
		byId?: boolean;
	}
	const PROFILES: Record<string, Profile> = {
		postgresql: { tableKey: 'table', queryKey: 'query', sources: ['table', 'view', 'query'] },
		mysql: { tableKey: 'table', queryKey: 'query', sources: ['table', 'view', 'query'] },
		sqlite: { tableKey: 'table', queryKey: 'query', sources: ['table', 'view', 'query'] },
		sqlserver: { tableKey: 'table', queryKey: 'query', sources: ['table', 'view', 'query'] },
		mongodb: { tableKey: 'collection', sources: ['table'] },
		airtable: { tableKey: 'table', sources: ['table'] },
		supabase: { tableKey: 'table', sources: ['table'] },
		baserow: { tableKey: 'table_id', sources: ['table'], byId: true },
		nocodb: { tableKey: 'table', sources: ['table'] },
		snowflake: { tableKey: 'table', queryKey: 'statement', sources: ['query'] }
	};

	const serviceType = $derived(node.nodeType.replace('connector/', ''));
	const profile = $derived(PROFILES[serviceType] ?? PROFILES.postgresql);

	// Retour test 06 : requêtes avant/après et vidage de table — moteurs SQL
	// dont le connecteur les implémente.
	const SIDE_SQL_SERVICES = ['postgresql', 'mysql', 'sqlite'];
	const supportsSideSql = $derived(SIDE_SQL_SERVICES.includes(serviceType));

	let connections = $state<ConnectionInfo[]>([]);
	let schema = $state<Schema | null>(null);
	let introspectState = $state<'idle' | 'loading' | 'unavailable'>('idle');
	let introspectMsg = $state('');
	let formOpen = $state(false);

	// `node.config` vient de rete (objet brut, non réactif) : `rev` versionne
	// chaque écriture pour que l'instantané `cfg` — et tout ce qui en dérive —
	// se recalcule après un set().
	let rev = $state(0);
	const cfg = $derived.by((): Record<string, unknown> => {
		void rev;
		return { ...node.config };
	});

	const wsId = $derived($currentWorkspace?.id);
	const connId = $derived((cfg.connection_id as string) ?? '');
	const selectedConn = $derived(connections.find((c) => c.id === connId) ?? null);
	const capability = $derived(selectedConn?.capabilities ?? 'both');
	const operation = $derived((cfg.operation as string) ?? 'read');
	const manualMode = $derived(!!cfg.__manual);

	// Source de lecture : mémorisée (métadonnée __source) sinon déduite.
	const readSource = $derived.by((): string => {
		const saved = cfg.__source as string | undefined;
		if (saved && profile.sources.includes(saved as Profile['sources'][number])) return saved;
		if (profile.queryKey && cfg[profile.queryKey]) return 'query';
		return profile.sources[0];
	});

	const tableValue = $derived(String(cfg[profile.tableKey] ?? ''));

	function set(key: string, value: unknown) {
		if (value === undefined || value === '' || value === null) delete node.config[key];
		else node.config[key] = value;
		rev += 1;
		onChange();
	}

	async function loadConnections(ws: string) {
		const all = await api.get<ConnectionInfo[]>(`/api/workspaces/${ws}/connections`);
		connections = all.filter((c) => c.connector_type === serviceType);
	}

	$effect(() => {
		if (wsId) loadConnections(wsId).catch(() => (connections = []));
	});

	// Détection du schéma quand une connexion est choisie.
	$effect(() => {
		const ws = wsId;
		const id = connId;
		schema = null;
		introspectMsg = '';
		if (!ws || !id) {
			introspectState = 'idle';
			return;
		}
		introspectState = 'loading';
		api
			.post<{ ok: boolean; message: string; schema: Schema }>(
				`/api/workspaces/${ws}/connections/${id}/introspect`
			)
			.then((res) => {
				if (res.ok) {
					schema = res.schema;
					introspectState = 'idle';
				} else {
					introspectState = 'unavailable';
					introspectMsg = res.message;
				}
			})
			.catch((e) => {
				introspectState = 'unavailable';
				introspectMsg = e instanceof Error ? e.message : String(e);
			});
	});

	/** Valeur d'option d'une table (id numérique pour Baserow, sinon nom). */
	function tableOption(table: TableDef): string {
		return profile.byId ? String(table.id ?? '') : table.name;
	}

	// Colonnes détectées EN DIRECT pour la table courante (introspection).
	const liveColumns = $derived.by((): Column[] => {
		if (!schema || !tableValue) return [];
		const all = [...schema.tables, ...schema.views];
		const match = all.find((tbl) => tableOption(tbl) === tableValue);
		return match?.columns ?? [];
	});

	// Schéma FIGÉ dans le nœud (retour test 04) : immuable après création. Un
	// ajout de colonnes en base n'est répercuté qu'au « Rafraîchir le schéma ».
	type FrozenSchema = { table: string; columns: Column[] };
	const frozen = $derived((cfg.__schema as FrozenSchema | undefined) ?? null);
	// Colonnes de référence = figées si dispo, sinon direct (1re configuration).
	const currentColumns = $derived<Column[]>(
		frozen && frozen.table === tableValue ? frozen.columns : liveColumns
	);

	// Fige le schéma la 1re fois qu'une table est choisie (ou si elle change).
	$effect(() => {
		const cols = liveColumns;
		if (cols.length > 0 && tableValue && frozen?.table !== tableValue) {
			node.config.__schema = { table: tableValue, columns: cols };
			rev += 1;
			onChange();
		}
	});

	// Colonnes apparues en base depuis le figeage → ignorées jusqu'au rafraîchi.
	const addedColumns = $derived(
		frozen && frozen.table === tableValue
			? liveColumns.filter((c) => !frozen.columns.some((f) => f.name === c.name)).map((c) => c.name)
			: []
	);

	function refreshSchema() {
		if (!tableValue || liveColumns.length === 0) return;
		node.config.__schema = { table: tableValue, columns: liveColumns };
		delete node.config.columns; // la sélection peut ne plus être valide
		rev += 1;
		onChange();
	}

	// Colonnes à lire (config.columns) ; absent = toutes.
	const selectedColumns = $derived((cfg.columns as string[] | undefined) ?? null);
	function toggleColumn(name: string, on: boolean) {
		const all = currentColumns.map((c) => c.name);
		const base = selectedColumns ?? all;
		const next = on ? [...new Set([...base, name])] : base.filter((c) => c !== name);
		// Tout coché → on retire config.columns (= toutes les colonnes).
		set('columns', next.length >= all.length ? undefined : next);
	}
	function isColumnRead(name: string): boolean {
		return selectedColumns === null || selectedColumns.includes(name);
	}

	function pickSource(value: string) {
		node.config.__source = value;
		if (value === 'query' && profile.queryKey) {
			set(profile.tableKey, undefined);
			set(profile.queryKey, cfg[profile.queryKey] ?? 'SELECT * FROM ');
		} else {
			if (profile.queryKey) set(profile.queryKey, undefined);
			set(profile.tableKey, cfg[profile.tableKey] ?? '');
		}
	}

	function onConnectionSaved() {
		if (wsId) loadConnections(wsId);
	}

	const sourceLabels: Record<string, string> = $derived({
		table: $t('cx.src_table'),
		view: $t('cx.src_view'),
		query: $t('cx.src_query')
	});

	// --- Écriture (L2) : destination table / procédure stockée / requête ---
	// Procédure + requête libre : moteur v1 = PostgreSQL uniquement.
	const writeTargets = $derived.by((): string[] =>
		serviceType === 'postgresql' ? ['table', 'procedure', 'query'] : ['table']
	);
	const writeTarget = $derived.by((): string => {
		const saved = cfg.__write_target as string | undefined;
		if (saved && writeTargets.includes(saved)) return saved;
		if (cfg.procedure) return 'procedure';
		if (cfg.statement) return 'query';
		return 'table';
	});
	const targetLabels: Record<string, string> = $derived({
		table: $t('cx.src_table'),
		procedure: $t('cx.tgt_procedure'),
		query: $t('cx.src_query')
	});

	/** Change de destination en nettoyant les clés des autres destinations. */
	function pickWriteTarget(value: string) {
		node.config.__write_target = value;
		if (value !== 'procedure') {
			delete node.config.procedure;
			delete node.config.proc_args;
		}
		if (value !== 'query') delete node.config.statement;
		if (value !== 'table') {
			delete node.config[profile.tableKey];
			delete node.config.mapping;
			delete node.config.mode;
			delete node.config.conflict_key;
		}
		set('operation', 'write');
	}

	type MapEntry = { column: string; from: string; value: unknown };
	const mapping = $derived((cfg.mapping as MapEntry[] | undefined) ?? []);
	const mappingActive = $derived(mapping.length > 0);

	/** Active le mapping en préremplissant colonne ← champ de même nom. */
	function enableMapping() {
		node.config.mapping = currentColumns.map((c) => ({
			column: c.name,
			from: 'field',
			value: c.name
		}));
		set('operation', 'write');
	}

	function mapEntry(column: string): MapEntry | undefined {
		return mapping.find((m) => m.column === column);
	}

	function setMapEntry(column: string, from: string | null, value?: unknown) {
		const list = mapping.filter((m) => m.column !== column);
		if (from) list.push({ column, from, value: value ?? '' });
		const order = currentColumns.map((c) => c.name);
		list.sort((a, b) => order.indexOf(a.column) - order.indexOf(b.column));
		node.config.mapping = list;
		set('operation', 'write');
	}

	/** Constante saisie : nombre / booléen si la forme s'y prête, sinon texte. */
	function coerce(raw: string): unknown {
		const trimmed = raw.trim();
		if (trimmed === '') return '';
		if (trimmed === 'true') return true;
		if (trimmed === 'false') return false;
		if (!Number.isNaN(Number(trimmed))) return Number(trimmed);
		return raw;
	}

	// Procédures dédupliquées (les surcharges partagent le nom)
	const procedures = $derived([...new Set((schema?.procedures ?? []).map((p) => p.name))]);

	type ProcArg = { from: string; value: unknown };
	const procArgs = $derived((cfg.proc_args as ProcArg[] | undefined) ?? []);

	function setProcArg(index: number, from: string, value: unknown) {
		const list = [...procArgs];
		list[index] = { from, value };
		node.config.proc_args = list;
		set('operation', 'write');
	}
	function addProcArg() {
		node.config.proc_args = [...procArgs, { from: 'field', value: '' }];
		set('operation', 'write');
	}
	function removeProcArg(index: number) {
		node.config.proc_args = procArgs.filter((_, i) => i !== index);
		set('operation', 'write');
	}
</script>

<div class="space-y-3 text-xs">
	<!-- Connexion : sélectionner une existante ou en créer une -->
	{#if showConn}
		<div>
			<span class="mb-1 block text-neutral-600">{$t('cx.connection')}</span>
			<div class="flex gap-1">
				<select
					value={connId}
					onchange={(e) => set('connection_id', e.currentTarget.value)}
					class="min-w-0 flex-1 rounded-lg border border-neutral-200 px-2 py-1.5 focus:border-neutral-400 focus:outline-none"
				>
					<option value="">{$t('cx.pick_connection')}</option>
					{#each connections as connection (connection.id)}
						<option value={connection.id}>{connection.name}</option>
					{/each}
				</select>
				<button
					class="shrink-0 rounded-lg border border-neutral-200 px-2 py-1.5 text-neutral-600 transition hover:bg-neutral-50"
					title={$t('cx.new_connection')}
					onclick={() => (formOpen = true)}
				>
					＋
				</button>
			</div>
			{#if connections.length === 0}
				<p class="mt-1 text-neutral-400">{$t('cx.no_connection')}</p>
			{/if}
		</div>
	{/if}

	{#if (showIo || showMap) && !connId}
		<p class="text-neutral-400">{$t('cx.pick_connection_first')}</p>
	{/if}

	{#if connId}
		{#if showIo}
			{#if introspectState === 'loading'}
				<p class="animate-pulse text-neutral-400">{$t('cx.detecting')}</p>
			{:else if introspectState === 'unavailable'}
				<p class="rounded-lg bg-amber-50 px-2 py-1.5 text-amber-800" title={introspectMsg}>
					{$t('cx.no_schema')} — {$t('cx.manual_fallback')}
				</p>
			{/if}

			<!-- Lecture / écriture selon la capacité de la connexion -->
			<div>
				<span class="mb-1 block text-neutral-600">{$t('cx.mode')}</span>
				<div class="flex overflow-hidden rounded-lg border border-neutral-200">
					{#if capability !== 'write'}
						<button
							class="flex-1 px-2 py-1.5 transition {operation === 'read'
								? 'bg-indigo-600 text-white'
								: 'hover:bg-neutral-50'}"
							onclick={() => set('operation', 'read')}
						>
							{$t('cx.read')}
						</button>
					{/if}
					{#if capability !== 'read'}
						<button
							class="flex-1 px-2 py-1.5 transition {operation === 'write'
								? 'bg-indigo-600 text-white'
								: 'hover:bg-neutral-50'}"
							onclick={() => set('operation', 'write')}
						>
							{$t('cx.write')}
						</button>
					{/if}
				</div>
			</div>

			{#if operation === 'read'}
				{#if profile.sources.length > 1}
					<div>
						<span class="mb-1 block text-neutral-600">{$t('cx.read_source')}</span>
						<div class="flex gap-1">
							{#each profile.sources as value (value)}
								<button
									class="flex-1 rounded-lg border px-2 py-1 transition {readSource === value
										? 'border-indigo-400 bg-indigo-50 text-indigo-700'
										: 'border-neutral-200 hover:bg-neutral-50'}"
									onclick={() => pickSource(value)}
								>
									{sourceLabels[value]}
								</button>
							{/each}
						</div>
					</div>
				{/if}

				{#if readSource === 'query' && profile.queryKey}
					<label class="block">
						<span class="mb-1 block text-neutral-600">{$t('cx.query')}</span>
						<textarea
							rows="3"
							spellcheck="false"
							value={String(cfg[profile.queryKey] ?? '')}
							onchange={(e) => set(profile.queryKey ?? 'query', e.currentTarget.value)}
							class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono focus:border-neutral-400 focus:outline-none"
						></textarea>
					</label>
				{:else}
					<!-- Table ou vue : menu si schéma détecté, sinon saisie manuelle -->
					<label class="block">
						<span class="mb-1 block text-neutral-600">
							{readSource === 'view' ? $t('cx.src_view') : $t('cx.src_table')}
						</span>
						{#if schema && !manualMode}
							{@const options = readSource === 'view' ? schema.views : schema.tables}
							<select
								value={tableValue}
								onchange={(e) => {
									const raw = e.currentTarget.value;
									set(profile.tableKey, profile.byId && raw ? Number(raw) : raw);
								}}
								class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 focus:border-neutral-400 focus:outline-none"
							>
								<option value="">{$t('cx.pick')}</option>
								{#each options as tbl (tableOption(tbl))}
									<option value={tableOption(tbl)}>{tbl.name} ({tbl.columns.length})</option>
								{/each}
							</select>
						{:else}
							<input
								type="text"
								value={tableValue}
								onchange={(e) => set(profile.tableKey, e.currentTarget.value)}
								class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono focus:border-neutral-400 focus:outline-none"
							/>
						{/if}
					</label>

					<!-- Colonnes à lire : choix depuis le schéma FIGÉ (immuable) -->
					{#if currentColumns.length > 0}
						<div class="space-y-1.5 rounded-lg border border-neutral-100 bg-neutral-50 p-2">
							<div class="flex items-center justify-between">
								<p class="text-xs font-medium tracking-wide text-neutral-400 uppercase">
									{$t('cx.read_columns')} ({(selectedColumns ?? currentColumns.map((c) => c.name))
										.length}/{currentColumns.length})
								</p>
								<button
									class="text-xs text-neutral-400 underline hover:text-neutral-600"
									title={$t('cx.refresh_schema_hint')}
									onclick={refreshSchema}
								>
									↻ {$t('cx.refresh_schema')}
								</button>
							</div>
							<div class="flex flex-wrap gap-1">
								{#each currentColumns as col (col.name)}
									<label
										class="flex items-center gap-1 rounded bg-white px-1.5 py-0.5 text-xs {isColumnRead(
											col.name
										)
											? 'text-neutral-700'
											: 'text-neutral-300'}"
										title={col.type}
									>
										<input
											type="checkbox"
											checked={isColumnRead(col.name)}
											onchange={(e) => toggleColumn(col.name, e.currentTarget.checked)}
										/>
										{col.name}
										<span class="text-neutral-400">{col.type}</span>
									</label>
								{/each}
							</div>
							{#if addedColumns.length > 0}
								<p class="rounded bg-amber-50 px-2 py-1 text-xs text-amber-800">
									{addedColumns.length}
									{$t('cx.schema_stale')}
								</p>
							{/if}
						</div>
					{/if}
				{/if}

				<label class="flex items-center gap-1.5 text-neutral-400">
					<input
						type="number"
						min="1"
						value={cfg.limit ? String(cfg.limit) : ''}
						placeholder="1000"
						onchange={(e) =>
							set('limit', e.currentTarget.value ? Number(e.currentTarget.value) : undefined)}
						class="w-24 rounded-lg border border-neutral-200 px-2 py-1"
					/>
					{$t('cx.limit')}
				</label>
			{:else}
				<!-- Écriture (L2) : table, procédure stockée ou requête libre -->
				{#if writeTargets.length > 1}
					<div>
						<span class="mb-1 block text-neutral-600">{$t('cx.write_target')}</span>
						<div class="flex gap-1">
							{#each writeTargets as value (value)}
								<button
									class="flex-1 rounded-lg border px-2 py-1 transition {writeTarget === value
										? 'border-indigo-400 bg-indigo-50 text-indigo-700'
										: 'border-neutral-200 hover:bg-neutral-50'}"
									onclick={() => pickWriteTarget(value)}
								>
									{targetLabels[value]}
								</button>
							{/each}
						</div>
					</div>
				{/if}

				{#if writeTarget === 'table'}
					<label class="block">
						<span class="mb-1 block text-neutral-600">{$t('cx.src_table')}</span>
						{#if schema && !manualMode}
							<select
								value={tableValue}
								onchange={(e) => {
									const raw = e.currentTarget.value;
									set(profile.tableKey, profile.byId && raw ? Number(raw) : raw);
								}}
								class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 focus:border-neutral-400 focus:outline-none"
							>
								<option value="">{$t('cx.pick')}</option>
								{#each schema.tables as tbl (tableOption(tbl))}
									<option value={tableOption(tbl)}>{tbl.name}</option>
								{/each}
							</select>
						{:else}
							<input
								type="text"
								value={tableValue}
								onchange={(e) => set(profile.tableKey, e.currentTarget.value)}
								class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono focus:border-neutral-400 focus:outline-none"
							/>
						{/if}
					</label>

					<div class="grid grid-cols-2 gap-2">
						<label class="block">
							<span class="mb-1 block text-neutral-600">{$t('cx.write_mode')}</span>
							<select
								value={String(cfg.mode ?? 'insert')}
								onchange={(e) => set('mode', e.currentTarget.value)}
								class="w-full rounded-lg border border-neutral-200 px-2 py-1.5"
							>
								<option value="insert">insert</option>
								<option value="upsert">upsert</option>
							</select>
						</label>
						{#if String(cfg.mode ?? 'insert') === 'upsert'}
							<label class="block">
								<span class="mb-1 block text-neutral-600">{$t('cx.conflict_key')}</span>
								{#if currentColumns.length > 0}
									<select
										value={String(cfg.conflict_key ?? '')}
										onchange={(e) => set('conflict_key', e.currentTarget.value)}
										class="w-full rounded-lg border border-neutral-200 px-2 py-1.5"
									>
										<option value="">{$t('cx.pick')}</option>
										{#each currentColumns as col (col.name)}
											<option value={col.name}>{col.name}</option>
										{/each}
									</select>
								{:else}
									<input
										type="text"
										value={String(cfg.conflict_key ?? '')}
										onchange={(e) => set('conflict_key', e.currentTarget.value)}
										class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
									/>
								{/if}
							</label>
						{/if}
					</div>

					<!-- Vidage de la table avant insertion (retour test 06) -->
					{#if supportsSideSql}
						<label class="flex items-center gap-2 text-neutral-700">
							<input
								type="checkbox"
								checked={cfg.truncate === true}
								onchange={(e) => set('truncate', e.currentTarget.checked ? true : undefined)}
							/>
							{$t('cx.truncate')}
						</label>
						{#if cfg.truncate === true}
							<p class="rounded-lg bg-amber-50 px-2 py-1.5 text-amber-800">
								{$t('cx.truncate_hint')}
							</p>
						{/if}
					{/if}
				{:else if writeTarget === 'procedure'}
					<label class="block">
						<span class="mb-1 block text-neutral-600">{$t('cx.tgt_procedure')}</span>
						{#if procedures.length > 0 && !manualMode}
							<select
								value={String(cfg.procedure ?? '')}
								onchange={(e) => set('procedure', e.currentTarget.value)}
								class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 focus:border-neutral-400 focus:outline-none"
							>
								<option value="">{$t('cx.pick')}</option>
								{#each procedures as name (name)}
									<option value={name}>{name}</option>
								{/each}
							</select>
						{:else}
							<input
								type="text"
								value={String(cfg.procedure ?? '')}
								onchange={(e) => set('procedure', e.currentTarget.value)}
								class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono focus:border-neutral-400 focus:outline-none"
							/>
						{/if}
					</label>
					<p class="text-neutral-400">{$t('cx.proc_per_row')}</p>
					<div class="space-y-1">
						<div class="flex items-center justify-between">
							<span class="text-neutral-600">{$t('cx.proc_args')}</span>
							<button
								class="rounded-lg border border-neutral-200 px-2 py-0.5 transition hover:bg-neutral-50"
								onclick={addProcArg}
							>
								＋
							</button>
						</div>
						{#each procArgs as arg, index (index)}
							<div class="flex items-center gap-1">
								<span class="w-6 shrink-0 text-neutral-400">${index + 1}</span>
								<select
									value={arg.from}
									onchange={(e) => setProcArg(index, e.currentTarget.value, arg.value)}
									class="w-24 shrink-0 rounded-lg border border-neutral-200 px-1 py-1"
								>
									<option value="field">{$t('cx.map_field')}</option>
									<option value="const">{$t('cx.map_const')}</option>
								</select>
								<input
									type="text"
									value={String(arg.value ?? '')}
									onchange={(e) =>
										setProcArg(
											index,
											arg.from,
											arg.from === 'const' ? coerce(e.currentTarget.value) : e.currentTarget.value
										)}
									class="min-w-0 flex-1 rounded-lg border border-neutral-200 px-2 py-1 font-mono"
									placeholder={arg.from === 'field' ? $t('cx.map_field_ph') : $t('cx.map_const_ph')}
								/>
								<button
									class="shrink-0 text-neutral-300 hover:text-red-500"
									onclick={() => removeProcArg(index)}
								>
									✕
								</button>
							</div>
						{/each}
					</div>
				{:else}
					<label class="block">
						<span class="mb-1 block text-neutral-600">{$t('cx.query')}</span>
						<textarea
							rows="3"
							spellcheck="false"
							value={String(cfg.statement ?? '')}
							onchange={(e) => set('statement', e.currentTarget.value)}
							class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono focus:border-neutral-400 focus:outline-none"
						></textarea>
					</label>
					<p class="text-neutral-400">{$t('cx.write_query_hint')}</p>
				{/if}
			{/if}

			<!-- Requêtes exécutées avant / après l'opération du nœud (retour test 06) -->
			{#if supportsSideSql}
				<div class="space-y-1.5 rounded-lg border border-neutral-100 bg-neutral-50 p-2">
					<p class="text-xs font-medium tracking-wide text-neutral-400 uppercase">
						{$t('cx.side_sql')}
					</p>
					<label class="block">
						<span class="mb-1 block text-neutral-600">{$t('cx.pre_sql')}</span>
						<textarea
							rows="2"
							spellcheck="false"
							value={String(cfg.pre_sql ?? '')}
							onchange={(e) => set('pre_sql', e.currentTarget.value)}
							class="w-full rounded-lg border border-neutral-200 bg-white px-2 py-1.5 font-mono focus:border-neutral-400 focus:outline-none"
						></textarea>
					</label>
					<label class="block">
						<span class="mb-1 block text-neutral-600">{$t('cx.post_sql')}</span>
						<textarea
							rows="2"
							spellcheck="false"
							value={String(cfg.post_sql ?? '')}
							onchange={(e) => set('post_sql', e.currentTarget.value)}
							class="w-full rounded-lg border border-neutral-200 bg-white px-2 py-1.5 font-mono focus:border-neutral-400 focus:outline-none"
						></textarea>
					</label>
					<p class="text-neutral-400">{$t('cx.side_sql_hint')}</p>
				</div>
			{/if}

			{#if schema}
				<button
					class="text-xs text-neutral-400 underline hover:text-neutral-600"
					onclick={() => set('__manual', manualMode ? undefined : true)}
				>
					{manualMode ? $t('cx.use_detection') : $t('cx.use_manual')}
				</button>
			{/if}
		{/if}
		{#if showMap}
			{#if operation === 'write' && writeTarget === 'table'}
				<!-- Association des colonnes : automatique ou mappée -->
				{#if currentColumns.length > 0}
					{#if !mappingActive}
						<div class="flex items-center justify-between gap-2">
							<p class="text-neutral-400">{$t('cx.map_auto')}</p>
							<button
								class="shrink-0 rounded-lg border border-neutral-200 px-2 py-1 transition hover:bg-neutral-50"
								onclick={enableMapping}
							>
								{$t('cx.map_custom')}
							</button>
						</div>
					{:else}
						<div class="space-y-1 rounded-lg border border-neutral-100 bg-neutral-50 p-2">
							<div class="mb-1 flex items-center justify-between">
								<p class="text-xs font-medium tracking-wide text-neutral-400 uppercase">
									{$t('cx.mapping')}
								</p>
								<button
									class="text-xs text-neutral-400 underline hover:text-neutral-600"
									onclick={() => set('mapping', undefined)}
								>
									{$t('cx.map_reset')}
								</button>
							</div>
							{#each currentColumns as col (col.name)}
								{@const entry = mapEntry(col.name)}
								<div class="flex items-center gap-1">
									<span class="w-20 shrink-0 truncate font-mono" title="{col.name} : {col.type}">
										{col.name}
									</span>
									<select
										value={entry?.from ?? ''}
										onchange={(e) => {
											const from = e.currentTarget.value || null;
											setMapEntry(col.name, from, from === 'field' ? col.name : '');
										}}
										class="w-24 shrink-0 rounded-lg border border-neutral-200 bg-white px-1 py-1"
									>
										<option value="">{$t('cx.map_ignore')}</option>
										<option value="field">{$t('cx.map_field')}</option>
										<option value="const">{$t('cx.map_const')}</option>
									</select>
									{#if entry}
										<input
											type="text"
											value={String(entry.value ?? '')}
											onchange={(e) =>
												setMapEntry(
													col.name,
													entry.from,
													entry.from === 'const'
														? coerce(e.currentTarget.value)
														: e.currentTarget.value
												)}
											class="min-w-0 flex-1 rounded-lg border border-neutral-200 bg-white px-2 py-1 font-mono"
											placeholder={entry.from === 'field'
												? $t('cx.map_field_ph')
												: $t('cx.map_const_ph')}
										/>
									{/if}
								</div>
							{/each}
						</div>
					{/if}
				{/if}
			{:else}
				<p class="text-neutral-400">{$t('cx.mapping_hint')}</p>
			{/if}
		{/if}
	{/if}
</div>

{#if wsId}
	<ConnectionFormModal bind:open={formOpen} {wsId} onSaved={onConnectionSaved} />
{/if}
