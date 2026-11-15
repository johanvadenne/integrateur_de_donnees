<script lang="ts">
	import type { Connection } from '#lib/api/types.js';
	import {
		FORMAT_LABELS,
		formatIsReadSupported,
		formatIsWriteSupported,
		formatNeedsFixedWidths,
		formatNeedsHtmlTableIndex,
		formatNeedsSeparators,
		formatNeedsSheet,
		formatNeedsXmlRowTag,
		formatsForConnector,
		type FormatId
	} from '../formats';
	import type { FieldDef, FieldType } from './types';
	import { FIELD_TYPE_LABELS } from './types';

	type SourceTab = 'connexion' | 'champs';
	type TargetTab = 'connexion' | 'colonnes' | 'assignation';
	type FieldMapping = { source: string; target: string };
	type SepKey = 'comma' | 'semicolon' | 'colon' | 'tab' | 'pipe' | 'newline';

	const FIELD_TYPES: { value: FieldType; label: string }[] = [
		{ value: 'string', label: 'Texte' },
		{ value: 'integer', label: 'Entier' },
		{ value: 'number', label: 'Nombre' },
		{ value: 'boolean', label: 'Bool' },
		{ value: 'date', label: 'Date' }
	];

	const SEP_OPTIONS: { value: SepKey; label: string }[] = [
		{ value: 'comma', label: ',' },
		{ value: 'semicolon', label: ';' },
		{ value: 'colon', label: ':' },
		{ value: 'tab', label: 'Tab' },
		{ value: 'pipe', label: '|' },
		{ value: 'newline', label: '↵' }
	];

	let {
		mode,
		allowModeSwitch = false,
		connections = [],
		connectionId = $bindable(''),
		path = $bindable(''),
		format = $bindable('csv'),
		separators = $bindable(['semicolon', 'newline'] as SepKey[]),
		sheet = $bindable(''),
		sheets = $bindable([] as string[]),
		xmlRowTag = $bindable('row'),
		fixedWidths = $bindable(''),
		htmlTableIndex = $bindable('0'),
		table = $bindable(''),
		query = $bindable(''),
		limit = $bindable('1000'),
		truncate = $bindable(false),
		/** FT-66…72 : mode connecteur (unload/copy, bulk, batch, dedupe…) */
		connectorMode = $bindable(''),
		s3Path = $bindable(''),
		iamRole = $bindable(''),
		eosMode = $bindable('none'),
		mongoDatabase = $bindable(''),
		collection = $bindable(''),
		filter = $bindable('{}'),
		graphqlSubscription = $bindable(false),
		redisOperation = $bindable('keys'),
		redisKey = $bindable(''),
		redisPattern = $bindable('*'),
		esIndex = $bindable(''),
		httpMethod = $bindable('GET'),
		itemsPath = $bindable(''),
		paginationMode = $bindable('none'),
		pageParam = $bindable('offset'),
		cursorPath = $bindable('next_cursor'),
		maxPages = $bindable('10'),
		schemaFields = $bindable([] as FieldDef[]),
		incomingFields = [] as FieldDef[],
		fieldMappings = $bindable([] as FieldMapping[]),
		fieldsBusy = false,
		fieldsError = null as string | null,
		onPersist,
		onModeChange,
		onCreateConnection,
		onBrowsePath,
		onPickSheets,
		onFormatChange,
		onLoadFields,
		onGraphqlIntrospect,
		onAddField,
		onUpdateField,
		onRemoveField,
		onAutoMapExact,
		onAutoMapApprox,
		onClearMappings,
		onAssign,
		onClearMapping,
		onIncomingDragStart,
		onIncomingDragEnd,
		onTargetDrop,
		dragSourceField = null as string | null
	}: {
		mode: 'source' | 'target';
		/** FT-06 : bascule lecture/écriture sur le nœud Connexion. */
		allowModeSwitch?: boolean;
		connections?: Connection[];
		connectionId?: string;
		path?: string;
		format?: string;
		separators?: SepKey[];
		sheet?: string;
		sheets?: string[];
		xmlRowTag?: string;
		fixedWidths?: string;
		htmlTableIndex?: string;
		table?: string;
		query?: string;
		limit?: string;
		truncate?: boolean;
		connectorMode?: string;
		s3Path?: string;
		iamRole?: string;
		eosMode?: string;
		mongoDatabase?: string;
		collection?: string;
		filter?: string;
		graphqlSubscription?: boolean;
		redisOperation?: string;
		redisKey?: string;
		redisPattern?: string;
		esIndex?: string;
		httpMethod?: string;
		itemsPath?: string;
		paginationMode?: string;
		pageParam?: string;
		cursorPath?: string;
		maxPages?: string;
		schemaFields?: FieldDef[];
		incomingFields?: FieldDef[];
		fieldMappings?: FieldMapping[];
		fieldsBusy?: boolean;
		fieldsError?: string | null;
		onPersist: () => void;
		onModeChange?: (mode: 'read' | 'write') => void;
		onCreateConnection: () => void;
		onBrowsePath: () => void;
		onPickSheets?: () => void;
		onFormatChange?: () => void;
		onLoadFields: () => void | Promise<void>;
		onGraphqlIntrospect?: () => void | Promise<void>;
		onAddField: () => void;
		onUpdateField: (index: number, patch: Partial<FieldDef>) => void;
		onRemoveField: (index: number) => void;
		onAutoMapExact: () => void;
		onAutoMapApprox: () => void;
		onClearMappings: () => void;
		onAssign: (source: string, target: string) => void;
		onClearMapping: (target: string) => void;
		onIncomingDragStart: (e: DragEvent, name: string) => void;
		onIncomingDragEnd: () => void;
		onTargetDrop: (e: DragEvent, target: string) => void;
		dragSourceField?: string | null;
	} = $props();

	let sourceTab = $state<SourceTab>('connexion');
	let targetTab = $state<TargetTab>('connexion');

	const selectedConn = $derived(connections.find((c) => c.id === connectionId));
	/** Id présent mais absent du catalogue (ex. flux de campagne / UUID fantôme). */
	const orphanConnection = $derived(!!connectionId.trim() && !selectedConn);
	const isSql = $derived(
		selectedConn?.connector_type === 'postgresql' ||
			selectedConn?.connector_type === 'mysql' ||
			selectedConn?.connector_type === 'sqlite' ||
			selectedConn?.connector_type === 'sqlserver' ||
			selectedConn?.connector_type === 'azure_sql' ||
			selectedConn?.connector_type === 'duckdb' ||
			selectedConn?.connector_type === 'oracle' ||
			selectedConn?.connector_type === 'snowflake' ||
			selectedConn?.connector_type === 'bigquery' ||
			selectedConn?.connector_type === 'redshift' ||
			selectedConn?.connector_type === 'databricks' ||
			selectedConn?.connector_type === 'athena'
	);
	const isMongo = $derived(selectedConn?.connector_type === 'mongodb');
	const isRedis = $derived(selectedConn?.connector_type === 'redis');
	const isElastic = $derived(
		selectedConn?.connector_type === 'elasticsearch' ||
			selectedConn?.connector_type === 'opensearch'
	);
	const isHttp = $derived(selectedConn?.connector_type === 'http');
	const isGraphql = $derived(selectedConn?.connector_type === 'graphql');
	const isKafka = $derived(selectedConn?.connector_type === 'kafka');
	const isRabbit = $derived(selectedConn?.connector_type === 'rabbitmq');
	const isCassandra = $derived(selectedConn?.connector_type === 'cassandra');
	const isNeo4j = $derived(selectedConn?.connector_type === 'neo4j');
	const isSaasCrm = $derived(
		selectedConn?.connector_type === 'salesforce' ||
			selectedConn?.connector_type === 'hubspot' ||
			selectedConn?.connector_type === 'slack' ||
			selectedConn?.connector_type === 'dynamodb' ||
			selectedConn?.connector_type === 'gremlin' ||
			selectedConn?.connector_type === 'imap' ||
			selectedConn?.connector_type === 'smtp'
	);
	const isImap = $derived(selectedConn?.connector_type === 'imap');
	const isSmtp = $derived(selectedConn?.connector_type === 'smtp');
	const isRedshift = $derived(selectedConn?.connector_type === 'redshift');
	const isDatabricks = $derived(selectedConn?.connector_type === 'databricks');
	const isStructured = $derived(
		isSql ||
			isMongo ||
			isRedis ||
			isElastic ||
			isHttp ||
			isGraphql ||
			isKafka ||
			isRabbit ||
			isCassandra ||
			isNeo4j ||
			isSaasCrm
	);

	$effect(() => {
		if (
			isHttp &&
			mode === 'target' &&
			httpMethod !== 'POST' &&
			httpMethod !== 'PUT' &&
			httpMethod !== 'PATCH'
		) {
			httpMethod = 'POST';
		}
	});
	const availableFormats = $derived.by(() => {
		const all = formatsForConnector(selectedConn?.connector_type);
		if (mode === 'target') return all.filter((f) => formatIsWriteSupported(f));
		return all.filter((f) => formatIsReadSupported(f));
	});

	function mappingCount(sourceName: string): number {
		return fieldMappings.filter((m) => m.source === sourceName).length;
	}

	function mappedSourceFor(targetName: string): string | null {
		return fieldMappings.find((m) => m.target === targetName)?.source ?? null;
	}

	function sourceField(name: string): FieldDef | undefined {
		return incomingFields.find((f) => f.name === name);
	}

	function toggleSep(sep: SepKey) {
		if (separators.includes(sep)) {
			separators = separators.filter((s) => s !== sep);
		} else {
			separators = [...separators, sep];
		}
		onPersist();
	}

	function onConnectionChange() {
		schemaFields = [];
		const allowed = formatsForConnector(
			connections.find((c) => c.id === connectionId)?.connector_type
		);
		if (allowed.length === 0) {
			format = 'csv';
		} else if (!allowed.includes(format as FormatId)) {
			format = allowed[0];
		}
		onPersist();
	}

	const canRead = $derived(
		!!selectedConn &&
			(isSql
				? !!(table.trim() || (mode === 'source' && query.trim()))
				: isMongo
					? !!collection.trim()
					: isRedis
						? mode === 'source'
							? redisOperation === 'keys' || !!redisKey.trim()
							: !!redisKey.trim()
						: isElastic
							? !!esIndex.trim()
							: isHttp
								? !!path.trim()
								: isGraphql
									? !!query.trim()
									: isKafka
										? !!table.trim() || !!path.trim()
										: isRabbit
											? !!table.trim() || !!path.trim()
											: isCassandra
												? !!(query.trim() || table.trim())
												: isNeo4j
													? !!query.trim()
													: isImap
														? mode === 'source'
														: isSmtp
															? !!(path.trim() && table.trim())
															: isSaasCrm
																? !!(table.trim() || query.trim() || path.trim())
																: !!path.trim())
	);
</script>

<div class="panel-layout">
	<nav class="panel-tabs-vert" role="tablist" aria-label={mode === 'source' ? 'Source' : 'Cible'}>
		{#if mode === 'source'}
			<button
				type="button"
				role="tab"
				aria-selected={sourceTab === 'connexion'}
				class:active={sourceTab === 'connexion'}
				onclick={() => (sourceTab = 'connexion')}>Connexion</button
			>
			<button
				type="button"
				role="tab"
				aria-selected={sourceTab === 'champs'}
				class:active={sourceTab === 'champs'}
				onclick={() => {
					sourceTab = 'champs';
					if (canRead) void onLoadFields();
				}}>Champs</button
			>
		{:else}
			<button
				type="button"
				role="tab"
				aria-selected={targetTab === 'connexion'}
				class:active={targetTab === 'connexion'}
				onclick={() => (targetTab = 'connexion')}>Connexion</button
			>
			<button
				type="button"
				role="tab"
				aria-selected={targetTab === 'colonnes'}
				class:active={targetTab === 'colonnes'}
				onclick={() => {
					targetTab = 'colonnes';
					if (canRead) void onLoadFields();
				}}>Colonnes</button
			>
			<button
				type="button"
				role="tab"
				aria-selected={targetTab === 'assignation'}
				class:active={targetTab === 'assignation'}
				onclick={() => (targetTab = 'assignation')}>Assignation</button
			>
		{/if}
	</nav>
	<div class="panel-main">
		{#if (mode === 'source' && sourceTab === 'connexion') || (mode === 'target' && targetTab === 'connexion')}
			{#if allowModeSwitch && onModeChange}
				<label>
					Mode
					<select
						class="compact"
						value={mode === 'source' ? 'read' : 'write'}
						onchange={(e) => {
							const v = (e.currentTarget as HTMLSelectElement).value;
							onModeChange(v === 'write' ? 'write' : 'read');
						}}
					>
						<option value="read">Lecture</option>
						<option value="write">Écriture</option>
					</select>
				</label>
			{/if}
			<label>
				Connecteur
				<div class="conn-row">
					<!-- value contrôlée (pas bind) : un id orphelin ne doit pas être écrasé par le <select>. -->
					<select
						class="compact"
						class:invalid={orphanConnection}
						value={selectedConn ? connectionId : ''}
						onchange={(e) => {
							connectionId = (e.currentTarget as HTMLSelectElement).value;
							onConnectionChange();
						}}
					>
						<option value="">Choisir…</option>
						{#each connections as conn}
							<option value={conn.id}>{conn.name}</option>
						{/each}
					</select>
					<button
						type="button"
						class="create-conn"
						title="Créer"
						aria-label="Créer"
						onclick={onCreateConnection}>+</button
					>
				</div>
			</label>
			{#if orphanConnection}
				<p class="conn-warn" role="status">Ce connecteur n’existe plus — choisissez-en un autre.</p>
			{/if}
			{#if selectedConn}
				{#if isSql}
					<label>
						Table
						<input
							type="text"
							placeholder="public.clients"
							bind:value={table}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						/>
					</label>
					{#if mode === 'source'}
						<label>
							Query (SELECT)
							<textarea
								rows="3"
								placeholder="SELECT * FROM … (optionnel)"
								bind:value={query}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							></textarea>
						</label>
						<label>
							Limit
							<input
								type="number"
								min="1"
								bind:value={limit}
								onblur={onPersist}
							/>
						</label>
					{:else}
						<label class="check">
							<input type="checkbox" bind:checked={truncate} onchange={onPersist} />
							TRUNCATE avant INSERT
						</label>
					{/if}
					{#if isRedshift}
						<label>
							Mode Redshift
							<select class="compact" bind:value={connectorMode} onchange={onPersist}>
								<option value="">SQL direct</option>
								<option value="unload">UNLOAD → S3 (source)</option>
								<option value="copy">COPY depuis S3 (cible)</option>
							</select>
						</label>
						{#if connectorMode === 'unload' || connectorMode === 'copy'}
							<label>
								s3_path
								<input
									type="text"
									placeholder="s3://bucket/prefix/"
									bind:value={s3Path}
									onblur={onPersist}
								/>
							</label>
							<label>
								iam_role
								<input
									type="text"
									placeholder="arn:aws:iam::…:role/…"
									bind:value={iamRole}
									onblur={onPersist}
								/>
							</label>
						{/if}
					{/if}
					{#if isDatabricks && mode === 'source'}
						<p class="hint">Unity Catalog : browse via API connexion (catalogs/schemas/tables).</p>
					{/if}
					{#if selectedConn?.connector_type === 'athena' && mode === 'target'}
						<p class="hint">Cible Athena = CTAS (CREATE TABLE AS) vers Parquet S3.</p>
					{/if}
				{:else if isSaasCrm}
					{#if isImap && mode === 'source'}
						<label>
							Limite messages
							<input type="number" min="1" bind:value={limit} onblur={onPersist} />
						</label>
					{:else if isSmtp && mode === 'target'}
						<label>
							De (from)
							<input
								type="text"
								placeholder="no-reply@example.com"
								bind:value={path}
								onblur={onPersist}
							/>
						</label>
						<label>
							À (to)
							<input
								type="text"
								placeholder="dest@example.com"
								bind:value={table}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							/>
						</label>
						<label>
							Objet (optionnel)
							<input
								type="text"
								placeholder="Sujet"
								bind:value={query}
								onblur={onPersist}
							/>
						</label>
					{:else}
						<label>
							Object / channel
							<input
								type="text"
								placeholder="Account / contacts / C123"
								bind:value={table}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							/>
						</label>
						{#if mode === 'source'}
							<label>
								Query / SOQL
								<textarea rows="2" bind:value={query} onblur={onPersist}></textarea>
							</label>
						{/if}
					{/if}
					{#if selectedConn?.connector_type === 'salesforce' || selectedConn?.connector_type === 'hubspot'}
						<label>
							Mode API
							<select class="compact" bind:value={connectorMode} onchange={onPersist}>
								<option value="">REST</option>
								<option value="bulk">Bulk / batch</option>
							</select>
						</label>
					{/if}
				{:else if isMongo}
					<label>
						Database
						<input
							type="text"
							placeholder="app"
							bind:value={mongoDatabase}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						/>
					</label>
					<label>
						Collection
						<input
							type="text"
							placeholder="clients"
							bind:value={collection}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						/>
					</label>
					{#if mode === 'source'}
						<label>
							Filtre JSON
							<textarea
								rows="2"
								placeholder={'{}'}
								bind:value={filter}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							></textarea>
						</label>
						<label>
							Limit
							<input type="number" min="1" bind:value={limit} onblur={onPersist} />
						</label>
					{/if}
				{:else if isRedis}
					<label>
						Opération
						<select
							class="compact"
							bind:value={redisOperation}
							onchange={() => {
								schemaFields = [];
								onPersist();
							}}
						>
							{#if mode === 'source'}
								<option value="keys">keys</option>
								<option value="hgetall">hgetall</option>
								<option value="lrange">lrange</option>
								<option value="get">get</option>
							{:else}
								<option value="set">set</option>
								<option value="rpush">rpush</option>
							{/if}
						</select>
					</label>
					{#if mode === 'source' && redisOperation === 'keys'}
						<label>
							Pattern
							<input
								type="text"
								placeholder="*"
								bind:value={redisPattern}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							/>
						</label>
					{:else}
						<label>
							Key
							<input
								type="text"
								placeholder="my:key"
								bind:value={redisKey}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							/>
						</label>
					{/if}
				{:else if isElastic}
					<label>
						Index
						<input
							type="text"
							placeholder="clients"
							bind:value={esIndex}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						/>
					</label>
					{#if mode === 'source'}
						<label>
							Query JSON
							<textarea
								rows="3"
								placeholder={'{"match_all":{}}'}
								bind:value={query}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							></textarea>
						</label>
						<label>
							Limit
							<input type="number" min="1" bind:value={limit} onblur={onPersist} />
						</label>
					{:else}
						<label class="check">
							<input type="checkbox" bind:checked={truncate} onchange={onPersist} />
							Vider l’index avant (delete_by_query)
						</label>
					{/if}
				{:else if isHttp}
					{#if mode === 'target'}
						<label>
							Méthode
							<select
								class="compact"
								bind:value={httpMethod}
								onchange={() => {
									schemaFields = [];
									onPersist();
								}}
							>
								<option value="POST">POST</option>
								<option value="PUT">PUT</option>
								<option value="PATCH">PATCH</option>
							</select>
						</label>
					{/if}
					<label>
						Path
						<input
							type="text"
							placeholder="/v1/items"
							bind:value={path}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						/>
					</label>
					{#if mode === 'source'}
						<label>
							items_path
							<input
								type="text"
								placeholder="data (optionnel)"
								bind:value={itemsPath}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							/>
						</label>
						<label>
							Limit
							<input type="number" min="1" bind:value={limit} onblur={onPersist} />
						</label>
						<label>
							Pagination
							<select class="compact" bind:value={paginationMode} onchange={onPersist}>
								<option value="none">none</option>
								<option value="offset">offset</option>
								<option value="cursor">cursor</option>
								<option value="link_header">link_header</option>
							</select>
						</label>
						{#if paginationMode !== 'none'}
							<label>
								page_param
								<input type="text" bind:value={pageParam} onblur={onPersist} />
							</label>
							{#if paginationMode === 'cursor'}
								<label>
									cursor_path
									<input type="text" bind:value={cursorPath} onblur={onPersist} />
								</label>
							{/if}
							<label>
								max_pages
								<input type="number" min="1" max="100" bind:value={maxPages} onblur={onPersist} />
							</label>
						{/if}
					{/if}
				{:else if isGraphql}
					<div class="query-block">
						<label>
							{mode === 'target' ? 'Mutation' : 'Query'}
							<textarea
								rows="4"
								placeholder={mode === 'target'
									? 'mutation($row: [String!]!) { … }'
									: graphqlSubscription && mode === 'source'
										? 'subscription { onEvent { … } }'
										: 'query { items { id name } }'}
								bind:value={query}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							></textarea>
						</label>
						{#if mode === 'source' && onGraphqlIntrospect}
							<button
								type="button"
								class="ghost-btn introspect-btn"
								disabled={fieldsBusy || !selectedConn}
								title="Introspection du schéma GraphQL"
								aria-label="Introspection GraphQL"
								onclick={() => void onGraphqlIntrospect()}
							>
								{fieldsBusy ? '…' : 'Introspect'}
							</button>
						{/if}
					</div>
					{#if mode === 'source'}
						<label class="check">
							<input
								type="checkbox"
								bind:checked={graphqlSubscription}
								onchange={onPersist}
							/>
							Subscription (WebSocket graphql-ws)
						</label>
						<label>
							Variables JSON
							<textarea
								rows="2"
							placeholder={'{}'}
							bind:value={filter}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							></textarea>
						</label>
						<label>
							items_path
							<input
								type="text"
								placeholder="items"
								bind:value={itemsPath}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							/>
						</label>
						<label>
							Limit
							<input type="number" min="1" bind:value={limit} onblur={onPersist} />
						</label>
					{/if}
				{:else if isKafka}
					<label>
						Topic
						<input
							type="text"
							placeholder="events"
							bind:value={table}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						/>
					</label>
					{#if mode === 'source'}
						<label>
							Max messages
							<input type="number" min="1" bind:value={limit} onblur={onPersist} />
						</label>
					{/if}
					<label>
						EOS (FT-72)
						<select class="compact" bind:value={eosMode} onchange={onPersist}>
							<option value="none">none</option>
							<option value="dedupe">dedupe (clé / offset TTL)</option>
						</select>
					</label>
				{:else if isRabbit}
					<label>
						Queue / routing_key
						<input
							type="text"
							placeholder="jobs"
							bind:value={table}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						/>
					</label>
					{#if mode === 'source'}
						<label>
							Max messages
							<input type="number" min="1" bind:value={limit} onblur={onPersist} />
						</label>
					{/if}
				{:else if isCassandra}
					<label>
						Table (ks.table)
						<input
							type="text"
							placeholder="ks.table"
							bind:value={table}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						/>
					</label>
					{#if mode === 'source'}
						<label>
							CQL (optionnel)
							<textarea
								rows="3"
								placeholder="SELECT * FROM ks.table LIMIT 100"
								bind:value={query}
								onblur={() => {
									schemaFields = [];
									onPersist();
								}}
							></textarea>
						</label>
						<label>
							Limit
							<input type="number" min="1" bind:value={limit} onblur={onPersist} />
						</label>
					{/if}
				{:else if isNeo4j}
					<label>
						Cypher
						<textarea
							rows="4"
							placeholder={mode === 'source'
								? 'MATCH (n) RETURN n LIMIT 100'
								: 'UNWIND $rows AS row CREATE (n:Row) SET n += row'}
							bind:value={query}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						></textarea>
					</label>
					{#if mode === 'source'}
						<label>
							Limit
							<input type="number" min="1" bind:value={limit} onblur={onPersist} />
						</label>
					{/if}
				{:else}
				<label>
					Chemin
					<div class="conn-row">
						<input
							type="text"
							bind:value={path}
							onblur={() => {
								schemaFields = [];
								onPersist();
							}}
						/>
						<button
							type="button"
							class="ghost-btn"
							onclick={onBrowsePath}
							title="Parcourir"
							aria-label="Parcourir">…</button
						>
					</div>
				</label>
				<label>
					Format
					<select
						class="compact"
						bind:value={format}
						onchange={() => {
							onPersist();
							onFormatChange?.();
						}}
						disabled={availableFormats.length === 0}
					>
						{#each availableFormats as fmt}
							<option value={fmt}>{FORMAT_LABELS[fmt]}</option>
						{/each}
					</select>
				</label>
				{#if formatNeedsSheet(format)}
					<div class="sheet-row">
						<span class="sheet-label">Feuilles</span>
						<span class="sheet-summary" title={sheets.length ? sheets.join(', ') : sheet || '1ʳᵉ'}>
							{#if sheets.length >= 2}
								{sheets.length} sélectionnées
							{:else if sheets.length === 1}
								{sheets[0]}
							{:else if sheet.trim()}
								{sheet.trim()}
							{:else}
								1ʳᵉ
							{/if}
						</span>
						{#if onPickSheets}
							<button type="button" class="ghost-btn" onclick={onPickSheets}>Choisir</button>
						{/if}
					</div>
				{/if}
				{#if formatNeedsXmlRowTag(format)}
					<label>
						Balise ligne
						<input
							type="text"
							placeholder="row"
							bind:value={xmlRowTag}
							onblur={onPersist}
						/>
					</label>
				{/if}
				{#if formatNeedsFixedWidths(format)}
					<label>
						Largeurs
						<input
							type="text"
							placeholder="10,20,15"
							bind:value={fixedWidths}
							onblur={onPersist}
						/>
					</label>
				{/if}
				{#if formatNeedsHtmlTableIndex(format)}
					<label>
						Table #
						<input
							type="number"
							min="0"
							step="1"
							bind:value={htmlTableIndex}
							onblur={onPersist}
						/>
					</label>
				{/if}
				{#if mode === 'target' && !formatIsWriteSupported(format)}
					<p class="fields-error">Format lecture seule — choisissez un autre format pour écrire.</p>
				{/if}
				{#if formatNeedsSeparators(format)}
					<fieldset class="seps">
						<legend>Séparateurs</legend>
						<div class="sep-grid">
							{#each SEP_OPTIONS as sep}
								<label class="sep-check">
									<input
										type="checkbox"
										checked={separators.includes(sep.value)}
										onchange={() => toggleSep(sep.value)}
									/>
									<span>{sep.label}</span>
								</label>
							{/each}
						</div>
					</fieldset>
				{/if}
				{/if}
			{/if}
		{:else if mode === 'source' && sourceTab === 'champs'}
			<div class="fields-head">
				<button
					type="button"
					class="ghost-btn"
					disabled={fieldsBusy || !canRead}
					title={canRead
						? isStructured
							? 'Charger le schéma'
							: 'Charger le schéma depuis le fichier'
						: isStructured
							? 'Connecteur et paramètres requis'
							: 'Connecteur et chemin requis'}
					aria-label={canRead
						? isStructured
							? 'Charger le schéma'
							: 'Charger le schéma depuis le fichier'
						: isStructured
							? 'Connecteur et paramètres requis'
							: 'Connecteur et chemin requis'}
					onclick={() => void onLoadFields()}>{fieldsBusy ? '…' : 'Lire'}</button
				>
				<button
					type="button"
					class="ghost-btn"
					title="Ajouter une colonne"
					aria-label="Ajouter une colonne"
					onclick={onAddField}>+ Champ</button
				>
			</div>
			{#if fieldsError}
				<p class="fields-error">{fieldsError}</p>
			{/if}
			{#if schemaFields.length > 0}
				<ul class="fields-list">
					{#each schemaFields as field, i}
						<li>
							<span class="idx">{i + 1}</span>
							<input
								type="text"
								value={field.name}
								oninput={(e) =>
									onUpdateField(i, { name: (e.currentTarget as HTMLInputElement).value })}
								onblur={onPersist}
							/>
							<select
								class="ftype"
								value={field.type}
								onchange={(e) =>
									onUpdateField(i, {
										type: (e.currentTarget as HTMLSelectElement).value as FieldType
									})}
							>
								{#each FIELD_TYPES as t}
									<option value={t.value}>{t.label}</option>
								{/each}
							</select>
							<button
								type="button"
								class="unlink"
								aria-label="Retirer"
								onclick={() => onRemoveField(i)}>×</button
							>
						</li>
					{/each}
				</ul>
			{:else if !fieldsBusy}
				<p class="fields-meta">Aucune colonne.</p>
			{/if}
		{:else if mode === 'target' && targetTab === 'colonnes'}
			<div class="fields-head">
				<button
					type="button"
					class="ghost-btn"
					disabled={fieldsBusy || !canRead}
					title={canRead
						? isStructured
							? 'Charger le schéma'
							: 'Charger le schéma depuis le fichier'
						: isStructured
							? 'Connecteur et paramètres requis'
							: 'Connecteur et chemin requis'}
					aria-label={canRead
						? isStructured
							? 'Charger le schéma'
							: 'Charger le schéma depuis le fichier'
						: isStructured
							? 'Connecteur et paramètres requis'
							: 'Connecteur et chemin requis'}
					onclick={() => void onLoadFields()}>{fieldsBusy ? '…' : 'Lire'}</button
				>
				<button
					type="button"
					class="ghost-btn"
					title="Ajouter une colonne"
					aria-label="Ajouter une colonne"
					onclick={onAddField}>+ Champ</button
				>
			</div>
			{#if fieldsError}
				<p class="fields-error">{fieldsError}</p>
			{/if}
			{#if schemaFields.length > 0}
				<ul class="fields-list">
					{#each schemaFields as field, i}
						<li>
							<span class="idx">{i + 1}</span>
							<input
								type="text"
								value={field.name}
								oninput={(e) =>
									onUpdateField(i, { name: (e.currentTarget as HTMLInputElement).value })}
								onblur={onPersist}
							/>
							<select
								class="ftype"
								value={field.type}
								onchange={(e) =>
									onUpdateField(i, {
										type: (e.currentTarget as HTMLSelectElement).value as FieldType
									})}
							>
								{#each FIELD_TYPES as t}
									<option value={t.value}>{t.label}</option>
								{/each}
							</select>
							<button
								type="button"
								class="unlink"
								aria-label="Retirer"
								onclick={() => onRemoveField(i)}>×</button
							>
						</li>
					{/each}
				</ul>
			{:else if !fieldsBusy}
				<p class="fields-meta">Aucune colonne.</p>
			{/if}
		{:else if mode === 'target' && targetTab === 'assignation'}
			<div class="map-actions">
				<button type="button" class="ghost-btn" onclick={onAutoMapExact}>Exact</button>
				<button type="button" class="ghost-btn" onclick={onAutoMapApprox}>Approx.</button>
				<button type="button" class="ghost-btn" onclick={onClearMappings}>Effacer</button>
			</div>
			{#if incomingFields.length === 0}
				<p class="fields-meta">Reliez une source.</p>
			{:else if schemaFields.length === 0}
				<p class="fields-meta">Colonnes cible manquantes.</p>
			{:else}
				<div class="map-board">
					<section class="map-col">
						<h3>Entrants</h3>
						<ul class="map-list">
							{#each incomingFields as field}
								{@const uses = mappingCount(field.name)}
								<li
									class="map-chip"
									class:used={uses > 0}
									draggable="true"
									ondragstart={(e) => onIncomingDragStart(e, field.name)}
									ondragend={onIncomingDragEnd}
								>
									<span class="fname" title={field.name}>{field.name}</span>
									<span class="ftype-ro">
										{FIELD_TYPE_LABELS[field.type] ?? field.type}
										{#if uses > 0}
											· {uses}×
										{/if}
									</span>
								</li>
							{/each}
						</ul>
					</section>
					<section class="map-col">
						<h3>Cible</h3>
						<ul class="map-list">
							{#each schemaFields as field}
								{@const mapped = mappedSourceFor(field.name)}
								{@const src = mapped ? sourceField(mapped) : undefined}
								<li
									class="map-drop"
									class:filled={!!mapped}
									class:over={dragSourceField !== null}
									ondragover={(e) => {
										e.preventDefault();
										if (e.dataTransfer) e.dataTransfer.dropEffect = 'link';
									}}
									ondrop={(e) => onTargetDrop(e, field.name)}
								>
									<div class="drop-target">
										<span class="fname" title={field.name}>{field.name}</span>
										<span class="ftype-ro">{FIELD_TYPE_LABELS[field.type] ?? field.type}</span>
									</div>
									{#if mapped}
										<div class="drop-source">
											<span class="map-pair" title={mapped}>
												{mapped}
												<span class="ftype-ro"
													>· {FIELD_TYPE_LABELS[src?.type ?? 'string'] ?? src?.type}</span
												>
											</span>
											<button
												type="button"
												class="unlink"
												aria-label="Retirer"
												onclick={() => onClearMapping(field.name)}>×</button
											>
										</div>
									{/if}
								</li>
							{/each}
						</ul>
					</section>
				</div>
			{/if}
		{/if}
	</div>
</div>

<style>
	.panel-layout {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.55rem;
		min-height: 0;
		align-items: stretch;
	}
	.panel-main {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		min-width: 0;
		min-height: 0;
	}
	.panel-tabs-vert {
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		padding: 0.15rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: color-mix(in srgb, var(--paper-deep) 35%, white);
		align-self: start;
		min-width: 6.5rem;
	}
	.panel-tabs-vert button {
		border: 0;
		background: transparent;
		border-radius: 8px;
		padding: 0.4rem 0.45rem;
		cursor: pointer;
		font-size: 0.78rem;
		font-weight: 650;
		color: var(--ink-muted);
		text-align: left;
	}
	.panel-tabs-vert button.active {
		background: #fffdf8;
		color: var(--ink);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 30%, var(--line));
	}
	label {
		display: grid;
		gap: 0.3rem;
		font-size: 0.82rem;
		color: var(--ink-muted);
		max-width: 34rem;
	}
	.conn-row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.35rem;
		align-items: center;
	}
	.query-block {
		display: grid;
		gap: 0.35rem;
		max-width: 34rem;
	}
	.introspect-btn {
		justify-self: start;
	}
	select.invalid {
		border-color: color-mix(in srgb, var(--danger) 55%, var(--line));
		color: var(--danger);
	}
	.conn-warn {
		margin: -0.15rem 0 0;
		font-size: 0.78rem;
		color: var(--danger);
		max-width: 34rem;
	}
	input,
	select,
	textarea {
		width: 100%;
		border: 1px solid var(--line);
		border-radius: 8px;
		padding: 0.4rem 0.55rem;
		font: inherit;
		background: #fff;
		color: var(--ink);
		box-sizing: border-box;
	}
	textarea {
		resize: vertical;
		min-height: 3.5rem;
	}
	label.check {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		max-width: 34rem;
	}
	label.check input {
		width: auto;
	}
	select.compact {
		padding: 0.35rem 0.45rem;
	}
	.hint {
		margin: 0.25rem 0 0.5rem;
		font-size: 0.8rem;
		color: var(--ink-muted);
		max-width: 34rem;
	}
	.sheet-row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem 0.55rem;
		max-width: 34rem;
	}
	.sheet-label {
		font-size: 0.78rem;
		color: var(--ink-muted);
		min-width: 4.5rem;
	}
	.sheet-summary {
		flex: 1 1 8rem;
		min-width: 0;
		font-size: 0.88rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.create-conn,
	.ghost-btn {
		border: 1px solid var(--line);
		background: #fff;
		border-radius: 8px;
		padding: 0.3rem 0.5rem;
		cursor: pointer;
		font: inherit;
	}
	.ghost-btn:disabled {
		opacity: 1;
		cursor: not-allowed;
		color: color-mix(in srgb, var(--ink-muted) 90%, var(--line));
		border-color: color-mix(in srgb, var(--line) 85%, transparent);
		background: color-mix(in srgb, var(--paper-deep) 35%, #fff);
	}
	.fields-head,
	.map-actions {
		display: flex;
		gap: 0.35rem;
		flex-wrap: wrap;
	}
	.fields-meta,
	.fields-error {
		margin: 0;
		font-size: 0.8rem;
	}
	.fields-error {
		color: var(--danger, #b42318);
	}
	.fields-list,
	.map-list {
		list-style: none;
		margin: 0;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: 10px;
		overflow: auto;
		max-height: 14rem;
		background: #fff;
	}
	.fields-list li {
		display: grid;
		grid-template-columns: 1.6rem minmax(0, 1fr) auto auto;
		gap: 0.35rem;
		align-items: center;
		padding: 0.35rem 0.5rem;
		border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
	}
	.idx {
		color: var(--ink-muted);
		font-size: 0.72rem;
	}
	.ftype {
		min-width: 5.5rem;
	}
	.unlink {
		border: 0;
		background: transparent;
		cursor: pointer;
		font-size: 1.1rem;
		color: var(--ink-muted);
	}
	.seps {
		margin: 0;
		padding: 0.55rem 0.65rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		max-width: 34rem;
	}
	.sep-grid {
		display: flex;
		flex-wrap: wrap;
		gap: 0.45rem 0.85rem;
	}
	.sep-check {
		display: inline-flex !important;
		align-items: center;
		gap: 0.4rem;
		grid-template-columns: none !important;
		max-width: none;
		font-size: 0.82rem;
		color: var(--ink);
	}
	.map-board {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.65rem;
		min-height: 10rem;
	}
	.map-col h3 {
		margin: 0 0 0.35rem;
		font-size: 0.75rem;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--ink-muted);
	}
	.map-chip,
	.map-drop {
		padding: 0.4rem 0.55rem;
		border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
		font-size: 0.82rem;
	}
	.map-chip {
		display: flex;
		justify-content: space-between;
		gap: 0.35rem;
		cursor: grab;
	}
	.map-chip.used {
		background: color-mix(in srgb, var(--accent) 8%, white);
	}
	.map-drop.filled {
		background: color-mix(in srgb, var(--accent) 6%, white);
	}
	.map-drop.over {
		outline: 1px dashed var(--accent);
	}
	.fname {
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.ftype-ro {
		font-size: 0.72rem;
		color: var(--ink-muted);
	}
	.drop-target {
		display: flex;
		justify-content: space-between;
		gap: 0.35rem;
	}
	.drop-source {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.35rem;
		margin-top: 0.25rem;
		font-size: 0.78rem;
		color: var(--ink-muted);
	}
	.map-pair {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
