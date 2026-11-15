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
	let database = $state('');
	let redisDb = $state(0);
	let ssl = $state('prefer');
	let baseUrl = $state('');
	let httpAuth = $state<
		| 'none'
		| 'bearer'
		| 'basic'
		| 'api_key'
		| 'oauth2_client_credentials'
		| 'oauth2_authorization_code'
	>('none');
	let testPath = $state('/');
	let apiKeyHeader = $state('X-Api-Key');
	let token = $state('');
	let apiKey = $state('');
	let tokenUrl = $state('');
	let clientId = $state('');
	let clientSecret = $state('');
	let oauthScope = $state('');
	let s3Bucket = $state('');
	let s3Region = $state('us-east-1');
	let s3Endpoint = $state('');
	let s3ForcePath = $state(false);
	let s3AccessKey = $state('');
	let s3SecretKey = $state('');
	let oracleService = $state('');
	let oracleSid = $state('');
	let authorizeUrl = $state('');
	let redirectUri = $state('http://127.0.0.1:8080/api/oauth/callback');
	let gcsBucket = $state('');
	let gcsProject = $state('');
	let serviceAccountJson = $state('');
	let sfAccount = $state('');
	let sfWarehouse = $state('');
	let sfDatabase = $state('');
	let sfSchema = $state('');
	let bqProject = $state('');
	let bqDataset = $state('');
	let httpPresets = $state<
		{ slug: string; label: string; base_url: string; auth: string; test_path?: string }[]
	>([]);
	let busy = $state(false);
	let error = $state<string | null>(null);
	let browseOpen = $state(false);

	const needsUser = $derived(
		connectorType !== 'file' &&
			connectorType !== 'sqlite' &&
			connectorType !== 'duckdb' &&
			connectorType !== 'http' &&
			connectorType !== 's3' &&
			connectorType !== 'gcs' &&
			connectorType !== 'bigquery' &&
			connectorType !== 'redis' &&
			connectorType !== 'mongodb'
	);

	$effect(() => {
		if (!open) return;
		void apiFetch<{ presets: typeof httpPresets }>('/api/http-presets')
			.then((r) => {
				httpPresets = r.presets ?? [];
			})
			.catch(() => {
				httpPresets = [];
			});
	});

	function applyPreset(slug: string) {
		const p = httpPresets.find((x) => x.slug === slug);
		if (!p) return;
		connectorType = 'http';
		baseUrl = p.base_url;
		httpAuth = (p.auth as typeof httpAuth) || 'none';
		testPath = p.test_path || '/';
		if (!name.trim()) name = p.label;
	}

	function onTypeChange() {
		if (connectorType === 'ftp') port = 21;
		else if (connectorType === 'sftp') port = 22;
		else if (connectorType === 'postgresql') port = 5432;
		else if (connectorType === 'mysql') port = 3306;
		else if (connectorType === 'sqlserver') port = 1433;
		else if (connectorType === 'oracle') port = 1521;
		else if (connectorType === 'mongodb') port = 27017;
		else if (connectorType === 'redis') port = 6379;
		else if (connectorType === 'elasticsearch' || connectorType === 'opensearch') port = 9200;
		else if (connectorType === 'kafka') port = 9092;
		else if (connectorType === 'rabbitmq') port = 5672;
		else if (connectorType === 'cassandra') port = 9042;
		else if (connectorType === 'neo4j') port = 7687;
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
					: connectorType === 'sqlite' || connectorType === 'duckdb'
						? { path: rootPath.trim() }
						: connectorType === 's3'
							? {
									bucket: s3Bucket.trim(),
									region: s3Region.trim() || 'us-east-1',
									...(s3Endpoint.trim() ? { endpoint: s3Endpoint.trim() } : {}),
									...(s3ForcePath ? { force_path_style: true } : {})
								}
							: connectorType === 'gcs'
								? {
										bucket: gcsBucket.trim(),
										...(gcsProject.trim() ? { project_id: gcsProject.trim() } : {})
									}
								: connectorType === 'snowflake'
									? {
											account: sfAccount.trim(),
											...(sfWarehouse.trim() ? { warehouse: sfWarehouse.trim() } : {}),
											...(sfDatabase.trim() ? { database: sfDatabase.trim() } : {}),
											...(sfSchema.trim() ? { schema: sfSchema.trim() } : {})
										}
									: connectorType === 'bigquery'
										? {
												project_id: bqProject.trim(),
												...(bqDataset.trim() ? { dataset: bqDataset.trim() } : {})
											}
										: connectorType === 'http'
											? {
													base_url: baseUrl.trim(),
													auth: httpAuth,
													test_path: testPath.trim() || '/'
												}
											: connectorType === 'graphql'
												? { endpoint: baseUrl.trim() }
												: connectorType === 'kafka'
													? {
															brokers: `${host.trim()}:${port}`,
															host: host.trim(),
															port
														}
													: { host: host.trim(), port };
			if (connectorType === 'http' && httpAuth === 'api_key') {
				config.api_key_header = apiKeyHeader.trim() || 'X-Api-Key';
			}
			if (
				connectorType === 'http' &&
				(httpAuth === 'oauth2_client_credentials' ||
					httpAuth === 'oauth2_authorization_code')
			) {
				config.token_url = tokenUrl.trim();
				config.client_id = clientId.trim();
				if (oauthScope.trim()) config.scope = oauthScope.trim();
			}
			if (connectorType === 'http' && httpAuth === 'oauth2_authorization_code') {
				config.authorize_url = authorizeUrl.trim();
				config.redirect_uri = redirectUri.trim();
			}
			if (
				connectorType === 'postgresql' ||
				connectorType === 'mysql' ||
				connectorType === 'sqlserver' ||
				connectorType === 'mongodb'
			) {
				if (database.trim()) config.database = database.trim();
				if (
					connectorType === 'postgresql' ||
					connectorType === 'mysql' ||
					connectorType === 'sqlserver'
				) {
					config.database = database.trim();
					config.ssl = ssl;
				}
			}
			if (connectorType === 'oracle') {
				if (oracleService.trim()) config.service_name = oracleService.trim();
				else if (oracleSid.trim()) config.sid = oracleSid.trim();
				config.ssl = ssl;
			}
			if (connectorType === 'redis') config.db = redisDb;
			if (connectorType === 'elasticsearch' || connectorType === 'opensearch')
				config.ssl = ssl;
			if (connectorType === 'rabbitmq') config.vhost = '/';
			if (connectorType === 'cassandra' && database.trim()) config.keyspace = database.trim();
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
			if (connectorType === 's3') {
				body.credentials = {
					access_key: s3AccessKey.trim(),
					secret_key: s3SecretKey
				};
			} else if (connectorType === 'gcs' || connectorType === 'bigquery') {
				body.credentials = { service_account_json: serviceAccountJson.trim() };
			} else if (connectorType === 'graphql') {
				if (token.trim()) body.credentials = { token: token.trim() };
			} else if (connectorType === 'http') {
				if (httpAuth === 'bearer' && token.trim()) {
					body.credentials = { token: token.trim() };
				} else if (httpAuth === 'basic') {
					body.credentials = { user: user.trim(), password };
				} else if (httpAuth === 'api_key' && apiKey.trim()) {
					body.credentials = { api_key: apiKey.trim() };
				} else if (
					httpAuth === 'oauth2_client_credentials' ||
					httpAuth === 'oauth2_authorization_code'
				) {
					body.credentials = { client_secret: clientSecret };
				}
			} else if (
				connectorType !== 'file' &&
				connectorType !== 'sqlite' &&
				connectorType !== 'duckdb'
			) {
				const creds: Record<string, string> = { password };
				if (user.trim()) creds.user = user.trim();
				body.credentials = creds;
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
			database = '';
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
					<option value="postgresql">PostgreSQL</option>
					<option value="mysql">MySQL</option>
					<option value="sqlite">SQLite</option>
					<option value="sqlserver">SQL Server</option>
					<option value="duckdb">DuckDB</option>
					<option value="oracle">Oracle</option>
					<option value="snowflake">Snowflake</option>
					<option value="bigquery">BigQuery</option>
					<option value="s3">S3 / MinIO</option>
					<option value="gcs">GCS</option>
					<option value="mongodb">MongoDB</option>
					<option value="redis">Redis</option>
					<option value="elasticsearch">Elasticsearch</option>
					<option value="opensearch">OpenSearch</option>
					<option value="http">HTTP / REST</option>
					<option value="graphql">GraphQL</option>
					<option value="kafka">Kafka</option>
					<option value="rabbitmq">RabbitMQ</option>
					<option value="cassandra">Cassandra</option>
					<option value="neo4j">Neo4j</option>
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
			{:else if connectorType === 'sqlite' || connectorType === 'duckdb'}
				<label>
					Fichier DB
					<div class="row">
						<input
							type="text"
							required
							bind:value={rootPath}
							placeholder={connectorType === 'duckdb'
								? '/chemin/absolu.duckdb'
								: '/chemin/absolu.db'}
						/>
						<button type="button" onclick={browseRootFolder}>Parcourir</button>
					</div>
				</label>
			{:else if connectorType === 'gcs'}
				<label>
					Bucket
					<input type="text" required bind:value={gcsBucket} />
				</label>
				<label>
					Project ID (optionnel)
					<input type="text" bind:value={gcsProject} />
				</label>
				<label>
					Service account JSON
					<textarea required bind:value={serviceAccountJson} rows="4"></textarea>
				</label>
			{:else if connectorType === 'snowflake'}
				<label>
					Account
					<input type="text" required bind:value={sfAccount} placeholder="xy12345" />
				</label>
				<label>
					Warehouse
					<input type="text" bind:value={sfWarehouse} />
				</label>
				<label>
					Database
					<input type="text" bind:value={sfDatabase} />
				</label>
				<label>
					Schema
					<input type="text" bind:value={sfSchema} />
				</label>
				<label>
					Utilisateur
					<input type="text" required bind:value={user} autocomplete="off" />
				</label>
				<label>
					Mot de passe
					<input type="password" required bind:value={password} autocomplete="new-password" />
				</label>
			{:else if connectorType === 'bigquery'}
				<label>
					Project ID
					<input type="text" required bind:value={bqProject} />
				</label>
				<label>
					Dataset
					<input type="text" bind:value={bqDataset} />
				</label>
				<label>
					Service account JSON
					<textarea required bind:value={serviceAccountJson} rows="4"></textarea>
				</label>
			{:else if connectorType === 's3'}
				<label>
					Bucket
					<input type="text" required bind:value={s3Bucket} placeholder="mon-bucket" />
				</label>
				<label>
					Région
					<input type="text" required bind:value={s3Region} placeholder="us-east-1" />
				</label>
				<label>
					Endpoint (optionnel)
					<input
						type="url"
						bind:value={s3Endpoint}
						placeholder="https://minio.example.com"
					/>
				</label>
				<label class="check">
					<input type="checkbox" bind:checked={s3ForcePath} />
					force_path_style
				</label>
				<label>
					Access key
					<input type="text" required bind:value={s3AccessKey} autocomplete="off" />
				</label>
				<label>
					Secret key
					<input type="password" required bind:value={s3SecretKey} autocomplete="off" />
				</label>
			{:else if connectorType === 'graphql'}
				<label>
					Endpoint
					<input
						type="url"
						required
						bind:value={baseUrl}
						placeholder="https://api.example.com/graphql"
					/>
				</label>
				<label>
					Bearer token (optionnel)
					<input type="password" bind:value={token} autocomplete="off" />
				</label>
			{:else if connectorType === 'http'}
				<label>
					Base URL
					<input
						type="url"
						required
						bind:value={baseUrl}
						placeholder="https://api.example.com"
					/>
				</label>
				<label>
					Auth
					<select bind:value={httpAuth}>
						<option value="none">none</option>
						<option value="bearer">bearer</option>
						<option value="basic">basic</option>
						<option value="api_key">api_key</option>
						<option value="oauth2_client_credentials">oauth2_client_credentials</option>
						<option value="oauth2_authorization_code">oauth2_authorization_code</option>
					</select>
				</label>
				{#if httpPresets.length}
					<label>
						Preset SaaS
						<select
							onchange={(e) => applyPreset((e.currentTarget as HTMLSelectElement).value)}
						>
							<option value="">—</option>
							{#each httpPresets as p (p.slug)}
								<option value={p.slug}>{p.label}</option>
							{/each}
						</select>
					</label>
				{/if}
				{#if httpAuth === 'bearer'}
					<label>
						Token
						<input type="password" required bind:value={token} autocomplete="off" />
					</label>
				{:else if httpAuth === 'basic'}
					<label>
						Utilisateur
						<input type="text" required bind:value={user} autocomplete="off" />
					</label>
					<label>
						Mot de passe
						<input type="password" bind:value={password} autocomplete="new-password" />
					</label>
				{:else if httpAuth === 'api_key'}
					<label>
						Header
						<input type="text" bind:value={apiKeyHeader} placeholder="X-Api-Key" />
					</label>
					<label>
						Clé
						<input type="password" required bind:value={apiKey} autocomplete="off" />
					</label>
				{:else if httpAuth === 'oauth2_client_credentials' || httpAuth === 'oauth2_authorization_code'}
					{#if httpAuth === 'oauth2_authorization_code'}
						<label>
							Authorize URL
							<input type="url" required bind:value={authorizeUrl} />
						</label>
						<label>
							Redirect URI
							<input type="url" required bind:value={redirectUri} />
						</label>
					{/if}
					<label>
						Token URL
						<input type="url" required bind:value={tokenUrl} placeholder="https://…/token" />
					</label>
					<label>
						Client ID
						<input type="text" required bind:value={clientId} autocomplete="off" />
					</label>
					<label>
						Client secret
						<input type="password" bind:value={clientSecret} autocomplete="off" />
					</label>
					<label>
						Scope (optionnel)
						<input type="text" bind:value={oauthScope} />
					</label>
				{/if}
				<label>
					Test path
					<input type="text" bind:value={testPath} placeholder="/" />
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
				{#if connectorType === 'postgresql' || connectorType === 'mysql' || connectorType === 'sqlserver' || connectorType === 'mongodb'}
					<label>
						Base
						<input
							type="text"
							required={connectorType === 'postgresql' ||
								connectorType === 'mysql' ||
								connectorType === 'sqlserver'}
							bind:value={database}
							placeholder="Nom de la base"
						/>
					</label>
				{/if}
				{#if connectorType === 'oracle'}
					<label>
						Service name
						<input type="text" bind:value={oracleService} placeholder="ORCLPDB1" />
					</label>
					<label>
						SID (si pas de service)
						<input type="text" bind:value={oracleSid} placeholder="ORCL" />
					</label>
				{/if}
				{#if connectorType === 'redis'}
					<label>
						DB
						<input type="number" bind:value={redisDb} min="0" max="255" />
					</label>
				{/if}
				<label>
					Utilisateur
					<input
						type="text"
						required={needsUser}
						bind:value={user}
						placeholder={connectorType === 'redis' || connectorType === 'mongodb'
							? 'Optionnel'
							: 'Utilisateur'}
						autocomplete="off"
					/>
				</label>
				<label>
					Mot de passe
					<input type="password" bind:value={password} placeholder="Mot de passe" autocomplete="new-password" />
				</label>
				{#if connectorType === 'postgresql' || connectorType === 'mysql' || connectorType === 'sqlserver' || connectorType === 'elasticsearch' || connectorType === 'opensearch' || connectorType === 'oracle'}
					<label>
						SSL
						<select bind:value={ssl}>
							<option value="prefer">prefer</option>
							<option value="require">require</option>
							<option value="disable">disable</option>
						</select>
					</label>
				{:else if connectorType === 'sftp'}
					<label class="check">
						<input type="checkbox" bind:checked={allowInsecure} />
						Clé hôte non vérifiée
					</label>
				{:else if connectorType === 'ftp'}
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
		title={connectorType === 'sqlite'
			? 'Choisir le fichier SQLite'
			: connectorType === 'duckdb'
				? 'Choisir le fichier DuckDB'
				: 'Choisir le dossier racine'}
		allowFiles={connectorType === 'sqlite' || connectorType === 'duckdb'}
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
