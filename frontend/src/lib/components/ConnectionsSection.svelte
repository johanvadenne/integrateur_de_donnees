<script lang="ts">
	import { ApiError, apiFetch } from '#lib/api/client.js';
	import { pickHostDir } from '#lib/api/pickHostDir.js';
	import type { Connection, ConnectionTestResult, ConnectionType } from '#lib/api/types.js';
	import PathBrowser from '#lib/components/PathBrowser.svelte';

	type Props = {
		environmentId: string;
		startCreate?: boolean;
		oncreated?: (connection: Connection) => void;
		selectedId?: string | null;
		onselect?: (connection: Connection | null) => void;
	};

	let {
		environmentId,
		startCreate = false,
		oncreated,
		selectedId = null,
		onselect
	}: Props = $props();

	let connections = $state<Connection[]>([]);
	let error = $state<string | null>(null);
	let message = $state<string | null>(null);
	let busy = $state(false);
	let testingId = $state<string | null>(null);
	let showCreate = $state(startCreate);
	let browseOpen = $state(false);

	let name = $state('');
	let connectorType = $state<ConnectionType>('sftp');
	let host = $state('');
	let port = $state(22);
	let user = $state('');
	let password = $state('');
	let hostFingerprint = $state('');
	let allowInsecure = $state(true);
	let allowPlaintext = $state(false);
	let rootPath = $state('');

	$effect(() => {
		void load();
	});

	$effect(() => {
		if (startCreate) showCreate = true;
	});

	async function load() {
		error = null;
		try {
			connections = await apiFetch<Connection[]>(
				`/api/environments/${environmentId}/connections`
			);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	function onTypeChange() {
		if (connectorType === 'ftp') port = 21;
		else if (connectorType === 'sftp') port = 22;
	}

	async function browseRootFolder() {
		error = null;
		try {
			const path = await pickHostDir(environmentId);
			if (path) rootPath = path;
		} catch (err) {
			if (
				err instanceof ApiError &&
				/explorateur système indisponible/i.test(err.message)
			) {
				browseOpen = true;
				return;
			}
			error = err instanceof Error ? err.message : String(err);
		}
	}

	function summary(conn: Connection): string {
		if (conn.connector_type === 'file') {
			return `FICHIER · ${conn.config.root_path ?? '—'}`;
		}
		return `${conn.connector_type.toUpperCase()} · ${conn.config.host}:${conn.config.port ?? '—'}`;
	}

	async function create(e: Event) {
		e.preventDefault();
		busy = true;
		error = null;
		message = null;
		try {
			const config: Record<string, unknown> =
				connectorType === 'file'
					? { root_path: rootPath.trim() }
					: { host: host.trim(), port };

			if (connectorType === 'sftp') {
				if (hostFingerprint.trim()) config.host_fingerprint = hostFingerprint.trim();
				if (allowInsecure) config.allow_insecure_host_key = true;
			}
			if (connectorType === 'ftp' && allowPlaintext) {
				config.allow_plaintext = true;
			}

			const body: Record<string, unknown> = {
				name: name.trim(),
				connector_type: connectorType,
				config
			};
			if (connectorType !== 'file') {
				body.credentials = { user: user.trim(), password };
			}

			const created = await apiFetch<Connection>(
				`/api/environments/${environmentId}/connections`,
				{
					method: 'POST',
					body: JSON.stringify(body)
				}
			);
			name = '';
			host = '';
			user = '';
			password = '';
			hostFingerprint = '';
			rootPath = '';
			showCreate = false;
			message = 'Connexion créée.';
			await load();
			oncreated?.(created);
			onselect?.(created);
		} catch (err) {
			error = err instanceof Error ? err.message : String(err);
		} finally {
			busy = false;
		}
	}

	async function test(id: string, e: MouseEvent) {
		e.stopPropagation();
		testingId = id;
		error = null;
		message = null;
		try {
			const result = await apiFetch<ConnectionTestResult>(
				`/api/environments/${environmentId}/connections/${id}/test`,
				{ method: 'POST' }
			);
			message = result.ok
				? `OK — ${result.message} (${result.duration_ms} ms)`
				: `Échec — ${result.message}`;
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : String(err);
		} finally {
			testingId = null;
		}
	}

	async function remove(id: string, e: MouseEvent) {
		e.stopPropagation();
		error = null;
		try {
			await apiFetch(`/api/environments/${environmentId}/connections/${id}`, {
				method: 'DELETE'
			});
			if (selectedId === id) onselect?.(null);
			await load();
		} catch (err) {
			error = err instanceof Error ? err.message : String(err);
		}
	}
</script>

<div class="wrap">
	<div class="head">
		<h1>Connecteurs</h1>
		<button type="button" class="primary" onclick={() => (showCreate = !showCreate)}>
			{showCreate ? 'Fermer' : '+ Connexion'}
		</button>
	</div>

	{#if error}
		<p class="banner-error" role="alert">{error}</p>
	{/if}
	{#if message}
		<p class="banner-ok">{message}</p>
	{/if}

	{#if showCreate}
		<form class="create" onsubmit={create}>
			<h2>Nouvelle connexion</h2>
			<label>
				Nom
				<input type="text" required bind:value={name} placeholder="Nom connecteur" />
			</label>
			<label>
				Type
				<select bind:value={connectorType} onchange={onTypeChange}>
					<option value="sftp">SFTP</option>
					<option value="ftp">FTP</option>
					<option value="file">Fichier local</option>
				</select>
			</label>
			{#if connectorType === 'file'}
				<label>
					Dossier racine
					<div class="path-row">
						<input type="text" required bind:value={rootPath} placeholder="Chemin du dossier" />
						<button type="button" onclick={browseRootFolder}>Parcourir</button>
					</div>
				</label>
			{:else}
				<label>
					Hôte
					<input type="text" required bind:value={host} placeholder="Adresse hôte" />
				</label>
				<label>
					Port
					<input type="number" required bind:value={port} min="1" max="65535" />
				</label>
				<label>
					Utilisateur
					<input type="text" required bind:value={user} autocomplete="off" placeholder="Utilisateur" />
				</label>
				<label>
					Mot de passe
					<input
						type="password"
						bind:value={password}
						autocomplete="new-password"
						placeholder="Mot de passe"
					/>
				</label>
				{#if connectorType === 'sftp'}
					<label>
						Empreinte hôte (SHA256)
						<input type="text" bind:value={hostFingerprint} placeholder="Empreinte SHA256" />
					</label>
					<label class="check">
						<input type="checkbox" bind:checked={allowInsecure} />
						Accepter la clé hôte non vérifiée (dev)
					</label>
				{:else}
					<label class="check">
						<input type="checkbox" bind:checked={allowPlaintext} />
						Autoriser FTP en clair (réseau de confiance)
					</label>
				{/if}
			{/if}
			<button type="submit" disabled={busy}>{busy ? 'Création…' : 'Créer'}</button>
		</form>
	{/if}

	{#if connections.length === 0}
		<p class="muted">Aucune connexion.</p>
	{:else}
		<ul class="cards">
			{#each connections as conn}
				<li class:active={selectedId === conn.id}>
					<div
						class="card-row"
						role="button"
						tabindex="0"
						onclick={() => onselect?.(conn)}
						onkeydown={(e) => {
							if (e.key === 'Enter' || e.key === ' ') {
								e.preventDefault();
								onselect?.(conn);
							}
						}}
					>
						<span class="card-text">
							<strong>{conn.name}</strong>
							<span class="meta">{summary(conn)}</span>
						</span>
						<span class="row-actions">
							<button
								type="button"
								disabled={testingId === conn.id}
								onclick={(e) => test(conn.id, e)}
							>
								{testingId === conn.id ? 'Test…' : 'Tester'}
							</button>
							<button type="button" class="danger" onclick={(e) => remove(conn.id, e)}
								>Supprimer</button
							>
						</span>
					</div>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<PathBrowser
	open={browseOpen}
	{environmentId}
	mode="host-dirs"
	title="Choisir le dossier racine"
	allowFiles={false}
	onselect={(p) => {
		rootPath = p;
	}}
	onclose={() => (browseOpen = false)}
/>

<style>
	.head {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
		align-items: center;
		margin-bottom: 1rem;
	}

	h1 {
		font-family: var(--font-display);
		font-size: 1.6rem;
		letter-spacing: -0.03em;
		margin: 0;
	}

	h2 {
		margin: 0 0 0.75rem;
		font-size: 1.05rem;
		font-family: var(--font-display);
	}

	.muted {
		margin: 0.5rem 0 0;
		color: var(--ink-muted);
		line-height: 1.45;
	}

	.primary {
		border: 0;
		border-radius: 999px;
		padding: 0.5rem 0.95rem;
		background: var(--accent);
		color: #f7fff9;
		font-weight: 600;
		cursor: pointer;
	}

	.banner-error,
	.banner-ok {
		margin: 0 0 0.85rem;
		padding: 0.55rem 0.85rem;
		border-radius: 10px;
	}

	.banner-error {
		background: color-mix(in srgb, var(--danger) 12%, white);
		color: var(--danger);
	}

	.banner-ok {
		background: color-mix(in srgb, var(--accent) 12%, white);
		color: var(--accent-hover);
	}

	.create {
		display: grid;
		gap: 0.65rem;
		max-width: 28rem;
		margin-bottom: 1.5rem;
		padding: 1rem;
		border: 1px solid var(--line);
		border-radius: 14px;
		background: #fffdf8;
	}

	label {
		display: grid;
		gap: 0.3rem;
		font-size: 0.88rem;
		color: var(--ink-muted);
	}

	label.check {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	.path-row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.35rem;
	}

	.path-row button {
		border: 1px solid var(--line);
		border-radius: 10px;
		background: transparent;
		padding: 0 0.75rem;
		cursor: pointer;
	}

	input,
	select {
		border: 1px solid var(--line);
		border-radius: 10px;
		padding: 0.55rem 0.75rem;
		background: white;
		color: var(--ink);
		font: inherit;
		height: 2.35rem;
		box-sizing: border-box;
		width: 100%;
	}

	button[type='submit'] {
		justify-self: start;
		border: 0;
		border-radius: 999px;
		padding: 0.55rem 1rem;
		background: var(--accent);
		color: #f7fff9;
		font-weight: 600;
		cursor: pointer;
	}

	.cards {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.55rem;
		width: 100%;
		max-width: none;
	}

	.cards li {
		margin: 0;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--surface);
		overflow: hidden;
	}

	.cards li.active {
		border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 25%, transparent);
	}

	.card-row {
		width: 100%;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.75rem;
		align-items: center;
		border: 0;
		background: transparent;
		text-align: left;
		cursor: pointer;
		padding: 0.85rem 1rem;
		color: inherit;
		font: inherit;
	}

	.card-row:hover {
		background: color-mix(in srgb, var(--accent) 6%, transparent);
	}

	.card-text {
		display: grid;
		gap: 0.2rem;
		min-width: 0;
	}

	.meta {
		color: var(--ink-muted);
		font-size: 0.9rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.row-actions {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		flex-shrink: 0;
	}

	.row-actions button {
		border: 1px solid var(--line);
		background: #fffdf8;
		border-radius: 999px;
		padding: 0.4rem 0.75rem;
		cursor: pointer;
	}

	.danger {
		border-color: color-mix(in srgb, var(--danger) 40%, var(--line)) !important;
		color: var(--danger);
	}
</style>
