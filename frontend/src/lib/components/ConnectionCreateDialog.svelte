<script lang="ts">
	import { ApiError, apiFetch } from '#lib/api/client.js';
	import { pickHostDir } from '#lib/api/pickHostDir.js';
	import type { Connection, ConnectionType } from '#lib/api/types.js';
	import PathBrowser from '#lib/components/PathBrowser.svelte';

	type Props = {
		open: boolean;
		environmentId: string;
		oncreated: (connection: Connection) => void;
		onclose: () => void;
	};

	let { open, environmentId, oncreated, onclose }: Props = $props();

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
	let busy = $state(false);
	let error = $state<string | null>(null);
	let browseOpen = $state(false);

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

	async function submit(e: Event) {
		e.preventDefault();
		busy = true;
		error = null;
		try {
			const config: Record<string, unknown> =
				connectorType === 'file'
					? { root_path: rootPath.trim() }
					: { host: host.trim(), port };
			if (connectorType === 'sftp') {
				if (hostFingerprint.trim()) config.host_fingerprint = hostFingerprint.trim();
				if (allowInsecure) config.allow_insecure_host_key = true;
			}
			if (connectorType === 'ftp' && allowPlaintext) config.allow_plaintext = true;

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
				{ method: 'POST', body: JSON.stringify(body) }
			);
			name = '';
			host = '';
			user = '';
			password = '';
			rootPath = '';
			oncreated(created);
			onclose();
		} catch (err) {
			error = err instanceof Error ? err.message : String(err);
		} finally {
			busy = false;
		}
	}
</script>

{#if open}
	<div class="backdrop" role="presentation" onclick={onclose}></div>
	<div class="dialog" role="dialog" aria-label="Nouveau connecteur">
		<header>
			<strong>Nouveau connecteur</strong>
			<button type="button" class="x" aria-label="Fermer" onclick={onclose}>×</button>
		</header>
		{#if error}
			<p class="err">{error}</p>
		{/if}
		<form onsubmit={submit}>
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
					<div class="row">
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
					<input type="text" required bind:value={user} placeholder="Utilisateur" autocomplete="off" />
				</label>
				<label>
					Mot de passe
					<input type="password" bind:value={password} placeholder="Mot de passe" autocomplete="new-password" />
				</label>
				{#if connectorType === 'sftp'}
					<label class="check">
						<input type="checkbox" bind:checked={allowInsecure} />
						Clé hôte non vérifiée
					</label>
				{:else}
					<label class="check">
						<input type="checkbox" bind:checked={allowPlaintext} />
						FTP en clair
					</label>
				{/if}
			{/if}
			<footer>
				<button type="button" onclick={onclose}>Annuler</button>
				<button type="submit" class="primary" disabled={busy}
					>{busy ? 'Création…' : 'Créer'}</button
				>
			</footer>
		</form>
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
{/if}

<style>
	.backdrop {
		position: fixed;
		inset: 0;
		background: rgba(20, 32, 28, 0.35);
		z-index: 50;
	}

	.dialog {
		position: fixed;
		z-index: 51;
		top: 50%;
		left: 50%;
		transform: translate(-50%, -50%);
		width: min(26rem, calc(100vw - 2rem));
		max-height: calc(100vh - 2rem);
		overflow: auto;
		display: grid;
		gap: 0.75rem;
		padding: 1rem;
		border: 1px solid var(--line);
		border-radius: 14px;
		background: #fffdf8;
		box-shadow: var(--shadow);
	}

	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}

	.x {
		border: 0;
		background: transparent;
		font-size: 1.3rem;
		cursor: pointer;
		color: var(--ink-muted);
	}

	.err {
		margin: 0;
		color: var(--danger);
		font-size: 0.88rem;
	}

	form {
		display: grid;
		gap: 0.65rem;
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
		gap: 0.45rem;
	}

	input,
	select {
		border: 1px solid var(--line);
		border-radius: 8px;
		padding: 0.45rem 0.55rem;
		background: white;
		color: var(--ink);
		font: inherit;
		height: 2.2rem;
		box-sizing: border-box;
	}

	.row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.35rem;
	}

	.row button {
		border: 1px solid var(--line);
		border-radius: 8px;
		background: transparent;
		padding: 0 0.7rem;
		cursor: pointer;
		white-space: nowrap;
	}

	footer {
		display: flex;
		justify-content: flex-end;
		gap: 0.45rem;
		margin-top: 0.25rem;
	}

	footer button {
		border: 1px solid var(--line);
		border-radius: 999px;
		padding: 0.45rem 0.85rem;
		background: transparent;
		cursor: pointer;
	}

	.primary {
		border: 0 !important;
		background: var(--accent) !important;
		color: #f7fff9;
		font-weight: 600;
	}
</style>
