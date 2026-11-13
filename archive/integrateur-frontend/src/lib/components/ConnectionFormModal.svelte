<script lang="ts">
	/**
	 * Création / édition d'une connexion (retour test 03) : formulaire guidé
	 * par type, avec bouton « Tester » AVANT enregistrement. En édition, les
	 * secrets ne sont pas renvoyés — laissés vides, ils sont conservés.
	 */
	import { api } from '$lib/api/client';
	import type { ConnectionInfo } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { toast } from '$lib/stores/toast';
	import Modal from './Modal.svelte';

	let {
		open = $bindable(false),
		wsId,
		connection = null,
		onSaved
	}: {
		open?: boolean;
		wsId: string;
		connection?: ConnectionInfo | null;
		onSaved?: () => void;
	} = $props();

	const isEdit = $derived(!!connection);

	let name = $state('');
	let connectorType = $state('postgresql');
	let capabilities = $state('both');
	let host = $state('localhost');
	let port = $state('5432');
	let database = $state('');
	let user = $state('');
	let password = $state('');
	let filePath = $state('in');
	let configJson = $state('{}');
	let credentialsJson = $state('{}');
	let error = $state<string | null>(null);
	let testState = $state<'idle' | 'pending' | { ok: boolean; message: string }>('idle');

	const DEFAULT_PORTS: Record<string, number> = {
		postgresql: 5432,
		mysql: 3306,
		sqlserver: 1433,
		mongodb: 27017,
		redis: 6379,
		ftp: 21,
		sftp: 22,
		imap: 993
	};
	const TYPE_LABELS: Record<string, string> = {
		postgresql: 'PostgreSQL',
		mysql: 'MySQL',
		sqlserver: 'SQL Server',
		mongodb: 'MongoDB',
		redis: 'Redis',
		graphql: 'GraphQL',
		airtable: 'Airtable',
		supabase: 'Supabase',
		baserow: 'Baserow',
		nocodb: 'NocoDB',
		snowflake: 'Snowflake',
		ftp: 'FTP',
		sftp: 'SFTP',
		imap: 'IMAP',
		telegram: 'Telegram',
		discord: 'Discord',
		http: 'API REST',
		file: 'Fichiers'
	};
	const JSON_TEMPLATES: Record<string, { config: string; credentials: string }> = {
		graphql: { config: '{ "url": "https://exemple.fr/graphql" }', credentials: '{}' },
		airtable: { config: '{ "base_id": "appXXXX" }', credentials: '{ "api_key": "pat…" }' },
		supabase: { config: '{ "url": "https://xxxx.supabase.co" }', credentials: '{ "api_key": "eyJ…" }' },
		baserow: { config: '{ "url": "https://api.baserow.io" }', credentials: '{ "token": "…" }' },
		nocodb: { config: '{ "url": "https://app.nocodb.com" }', credentials: '{ "token": "…" }' },
		snowflake: {
			config: '{ "url": "https://<compte>.snowflakecomputing.com", "database": "MA_BASE", "warehouse": "COMPUTE_WH" }',
			credentials: '{ "token": "…" }'
		},
		telegram: { config: '{}', credentials: '{ "token": "123456:ABC-…" }' },
		discord: { config: '{ "channel_id": "…" }', credentials: '{ "token": "bot-token" }' },
		http: { config: '{ "url": "https://api.exemple.fr" }', credentials: '{ "token": "optionnel" }' }
	};
	const DB_TYPES = ['postgresql', 'mysql', 'sqlserver', 'mongodb', 'redis', 'ftp', 'sftp', 'imap'];
	const HINT_TYPES = Object.keys(TYPE_LABELS);

	// (Ré)initialise le formulaire à chaque ouverture.
	$effect(() => {
		if (!open) return;
		error = null;
		testState = 'idle';
		if (connection) {
			const cfg = (connection.config ?? {}) as Record<string, unknown>;
			name = connection.name;
			connectorType = connection.connector_type;
			capabilities = connection.capabilities;
			host = String(cfg.host ?? 'localhost');
			port = String(cfg.port ?? DEFAULT_PORTS[connection.connector_type] ?? '');
			database = String(cfg.database ?? '');
			user = String(cfg.user ?? '');
			password = '';
			filePath = String(cfg.path ?? 'in');
			configJson = JSON.stringify(cfg, null, 2);
			credentialsJson = '{}';
		} else {
			name = '';
			connectorType = 'postgresql';
			capabilities = 'both';
			host = 'localhost';
			port = '5432';
			database = '';
			user = '';
			password = '';
			filePath = 'in';
			configJson = '{}';
			credentialsJson = '{}';
		}
	});

	function onTypeChange() {
		testState = 'idle';
		if (connectorType in DEFAULT_PORTS) port = String(DEFAULT_PORTS[connectorType]);
		const template = JSON_TEMPLATES[connectorType];
		if (template) {
			configJson = template.config;
			credentialsJson = template.credentials;
		}
		if (!name.trim() || Object.values(TYPE_LABELS).includes(name.trim())) {
			name = TYPE_LABELS[connectorType] ?? connectorType;
		}
	}

	/** Construit { config, credentials, credentialsProvided } depuis le formulaire. */
	function buildPayload(): { config: unknown; credentials: unknown; credentialsProvided: boolean } {
		if (DB_TYPES.includes(connectorType)) {
			return {
				config: { host, port: Number(port) || DEFAULT_PORTS[connectorType], database },
				credentials: { user, password },
				credentialsProvided: password.trim() !== '' || user.trim() !== ''
			};
		}
		if (connectorType === 'file') {
			return { config: { path: filePath.trim() || 'in' }, credentials: {}, credentialsProvided: false };
		}
		const config = JSON.parse(configJson || '{}');
		const credentials = JSON.parse(credentialsJson || '{}');
		const credentialsProvided = Object.keys(credentials as object).length > 0;
		return { config, credentials, credentialsProvided };
	}

	async function testConnection() {
		error = null;
		testState = 'pending';
		try {
			const { config, credentials } = buildPayload();
			// En édition, si aucun secret ressaisi, teste la connexion enregistrée.
			const res =
				isEdit && !buildPayload().credentialsProvided
					? await api.post<{ ok: boolean; message: string; duration_ms: number }>(
							`/api/workspaces/${wsId}/connections/${connection!.id}/test`
						)
					: await api.post<{ ok: boolean; message: string; duration_ms: number }>(
							`/api/workspaces/${wsId}/connections/test`,
							{ connector_type: connectorType, config, credentials }
						);
			testState = { ok: res.ok, message: `${res.message} (${res.duration_ms} ms)` };
		} catch (e) {
			testState = { ok: false, message: e instanceof Error ? e.message : String(e) };
		}
	}

	async function save() {
		error = null;
		if (!name.trim()) {
			error = $t('conn.name_required');
			return;
		}
		let payload: { config: unknown; credentials: unknown; credentialsProvided: boolean };
		try {
			payload = buildPayload();
		} catch (e) {
			error = `JSON invalide : ${e instanceof Error ? e.message : e}`;
			return;
		}
		try {
			if (isEdit) {
				const body: Record<string, unknown> = {
					name: name.trim(),
					config: payload.config,
					capabilities
				};
				if (payload.credentialsProvided) body.credentials = payload.credentials;
				await api.put(`/api/workspaces/${wsId}/connections/${connection!.id}`, body);
				toast('success', $t('conn.updated'));
			} else {
				await api.post(`/api/workspaces/${wsId}/connections`, {
					name: name.trim(),
					connector_type: connectorType,
					config: payload.config,
					credentials: payload.credentials,
					capabilities
				});
				toast('success', $t('conn.created'));
			}
			open = false;
			onSaved?.();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}
</script>

<Modal bind:open title={isEdit ? $t('conn.edit_title') : $t('conn.create_title')}>
	<div class="space-y-3 text-sm">
		<div class="grid grid-cols-2 gap-3">
			<label class="block">
				<span class="mb-1 block text-xs text-neutral-600">{$t('conn.name')}</span>
				<input
					type="text"
					bind:value={name}
					class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 focus:border-neutral-500 focus:outline-none"
				/>
			</label>
			<label class="block">
				<span class="mb-1 block text-xs text-neutral-600">{$t('conn.type')}</span>
				<select
					bind:value={connectorType}
					onchange={onTypeChange}
					disabled={isEdit}
					class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 disabled:bg-neutral-100 disabled:text-neutral-500"
				>
					{#each Object.entries(TYPE_LABELS) as [value, label] (value)}
						<option {value}>{label}</option>
					{/each}
				</select>
			</label>
		</div>

		<label class="block">
			<span class="mb-1 block text-xs text-neutral-600">{$t('conn.capabilities')}</span>
			<select
				bind:value={capabilities}
				class="w-full rounded-lg border border-neutral-300 px-2 py-1.5"
			>
				<option value="both">read + write</option>
				<option value="read">read</option>
				<option value="write">write</option>
			</select>
		</label>

		{#if HINT_TYPES.includes(connectorType)}
			<p class="rounded-lg bg-indigo-50 px-3 py-2 text-xs text-indigo-900">
				{$t(`connh.${connectorType}`)}
			</p>
		{/if}

		{#if connectorType === 'file'}
			<label class="block">
				<span class="mb-1 block text-xs text-neutral-600">{$t('conn.file_path')}</span>
				<input
					type="text"
					bind:value={filePath}
					placeholder="in"
					class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 font-mono"
				/>
				<span class="mt-1 block text-xs text-neutral-400">{$t('conn.file_hint')}</span>
			</label>
		{:else if DB_TYPES.includes(connectorType)}
			<div class="grid grid-cols-2 gap-3">
				<label class="block">
					<span class="mb-1 block text-xs text-neutral-600">{$t('conn.host')}</span>
					<input type="text" bind:value={host} class="w-full rounded-lg border border-neutral-300 px-2 py-1.5" />
				</label>
				<label class="block">
					<span class="mb-1 block text-xs text-neutral-600">{$t('conn.port')}</span>
					<input type="number" bind:value={port} class="w-full rounded-lg border border-neutral-300 px-2 py-1.5" />
				</label>
				<label class="block">
					<span class="mb-1 block text-xs text-neutral-600">{$t('conn.database')}</span>
					<input type="text" bind:value={database} class="w-full rounded-lg border border-neutral-300 px-2 py-1.5" />
				</label>
				<label class="block">
					<span class="mb-1 block text-xs text-neutral-600">{$t('conn.user')}</span>
					<input type="text" bind:value={user} class="w-full rounded-lg border border-neutral-300 px-2 py-1.5" />
				</label>
			</div>
			<label class="block">
				<span class="mb-1 block text-xs text-neutral-600">
					{$t('conn.password')}
					{#if isEdit}<span class="text-neutral-400">— {$t('conn.keep_secret')}</span>{/if}
				</span>
				<input type="password" bind:value={password} class="w-full rounded-lg border border-neutral-300 px-2 py-1.5" />
			</label>
		{:else}
			<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
				<label class="block">
					<span class="mb-1 block text-xs text-neutral-600">{$t('conn.config')}</span>
					<textarea bind:value={configJson} rows="3" spellcheck="false" class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 font-mono text-xs"></textarea>
				</label>
				<label class="block">
					<span class="mb-1 block text-xs text-neutral-600">
						{$t('conn.credentials')}
						{#if isEdit}<span class="text-neutral-400">— {$t('conn.keep_secret')}</span>{/if}
					</span>
					<textarea bind:value={credentialsJson} rows="3" spellcheck="false" class="w-full rounded-lg border border-neutral-300 px-2 py-1.5 font-mono text-xs"></textarea>
				</label>
			</div>
		{/if}

		{#if error}
			<p class="rounded-lg bg-red-50 px-3 py-2 text-xs text-red-700">{error}</p>
		{/if}
		{#if testState !== 'idle'}
			{#if testState === 'pending'}
				<p class="animate-pulse text-xs text-neutral-400">{$t('conn.testing')}</p>
			{:else}
				<p class="rounded-lg px-3 py-2 text-xs {testState.ok ? 'bg-green-50 text-green-700' : 'bg-red-50 text-red-700'}">
					{testState.ok ? '✓' : '✗'}
					{testState.message}
				</p>
			{/if}
		{/if}

		<div class="flex items-center justify-between gap-2 pt-1">
			<button
				class="rounded-lg border border-neutral-300 px-3 py-1.5 text-sm transition hover:bg-neutral-50"
				onclick={testConnection}
			>
				🔌 {$t('conn.test')}
			</button>
			<button
				class="rounded-lg bg-indigo-600 px-4 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500"
				onclick={save}
			>
				{isEdit ? $t('common.save') : $t('common.create')}
			</button>
		</div>
	</div>
</Modal>
