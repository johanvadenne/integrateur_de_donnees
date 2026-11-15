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
	let database = $state('');
	let redisDb = $state(0);
	let ssl = $state('prefer');
	let baseUrl = $state('');
	let httpAuth = $state<
		'none' | 'bearer' | 'basic' | 'api_key' | 'oauth2_client_credentials'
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
	let azureAccount = $state('');
	let azureContainer = $state('');
	let azureEndpoint = $state('');
	let azureAccountKey = $state('');
	let oracleService = $state('');
	let oracleSid = $state('');
	let gcsBucket = $state('');
	let gcsProject = $state('');
	let serviceAccountJson = $state('');
	let sfAccount = $state('');
	let sfWarehouse = $state('');
	let sfDatabase = $state('');
	let sfSchema = $state('');
	let bqProject = $state('');
	let bqDataset = $state('');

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
		else if (connectorType === 'postgresql') port = 5432;
		else if (connectorType === 'mysql') port = 3306;
		else if (connectorType === 'sqlserver' || connectorType === 'azure_sql') port = 1433;
		else if (connectorType === 'imap') port = 993;
		else if (connectorType === 'smtp') port = 587;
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

	function summary(conn: Connection): string {
		if (conn.connector_type === 'file') {
			return `FICHIER · ${conn.config.root_path ?? '—'}`;
		}
		if (conn.connector_type === 'sqlite') {
			return `SQLITE · ${conn.config.path ?? '—'}`;
		}
		if (conn.connector_type === 'duckdb') {
			return `DUCKDB · ${conn.config.path ?? '—'}`;
		}
		if (conn.connector_type === 'postgresql') {
			return `POSTGRES · ${conn.config.host}:${conn.config.port ?? 5432}/${conn.config.database ?? '—'}`;
		}
		if (conn.connector_type === 'mysql') {
			return `MYSQL · ${conn.config.host}:${conn.config.port ?? 3306}/${conn.config.database ?? '—'}`;
		}
		if (conn.connector_type === 'sqlserver') {
			return `MSSQL · ${conn.config.host}:${conn.config.port ?? 1433}/${conn.config.database ?? '—'}`;
		}
		if (conn.connector_type === 'mongodb') {
			return `MONGO · ${conn.config.host}:${conn.config.port ?? 27017}/${conn.config.database ?? '—'}`;
		}
		if (conn.connector_type === 'redis') {
			return `REDIS · ${conn.config.host}:${conn.config.port ?? 6379}/${conn.config.db ?? 0}`;
		}
		if (conn.connector_type === 'elasticsearch') {
			return `ES · ${conn.config.host}:${conn.config.port ?? 9200}`;
		}
		if (conn.connector_type === 'http') {
			return `HTTP · ${conn.config.base_url ?? '—'} (${conn.config.auth ?? 'none'})`;
		}
		if (conn.connector_type === 's3') {
			return `S3 · ${conn.config.bucket ?? '—'} (${conn.config.region ?? 'us-east-1'})`;
		}
		if (conn.connector_type === 'azure_blob') {
			const cfg = conn.config as { account?: string; container?: string };
			return `AZURE BLOB · ${cfg.account ?? '—'}/${cfg.container ?? '—'}`;
		}
		if (conn.connector_type === 'azure_sql') {
			return `AZURE SQL · ${conn.config.host}:${conn.config.port ?? 1433}/${conn.config.database ?? '—'}`;
		}
		if (conn.connector_type === 'oracle') {
			return `ORACLE · ${conn.config.host}:${conn.config.port ?? 1521}/${conn.config.service_name ?? conn.config.sid ?? '—'}`;
		}
		if (conn.connector_type === 'gcs') {
			return `GCS · ${conn.config.bucket ?? '—'}`;
		}
		if (conn.connector_type === 'snowflake') {
			return `SNOWFLAKE · ${conn.config.account ?? conn.config.host ?? '—'}`;
		}
		if (conn.connector_type === 'bigquery') {
			return `BQ · ${conn.config.project_id ?? '—'}/${conn.config.dataset ?? '—'}`;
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
					: connectorType === 'sqlite' || connectorType === 'duckdb'
						? { path: rootPath.trim() }
						: connectorType === 's3'
							? {
									bucket: s3Bucket.trim(),
									region: s3Region.trim() || 'us-east-1',
									...(s3Endpoint.trim() ? { endpoint: s3Endpoint.trim() } : {}),
									...(s3ForcePath ? { force_path_style: true } : {})
								}
							: connectorType === 'azure_blob'
								? {
										account: azureAccount.trim(),
										container: azureContainer.trim(),
										...(azureEndpoint.trim() ? { endpoint: azureEndpoint.trim() } : {})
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
			if (connectorType === 'http' && httpAuth === 'oauth2_client_credentials') {
				config.token_url = tokenUrl.trim();
				config.client_id = clientId.trim();
				if (oauthScope.trim()) config.scope = oauthScope.trim();
			}
			if (
				connectorType === 'postgresql' ||
				connectorType === 'mysql' ||
				connectorType === 'sqlserver' ||
				connectorType === 'azure_sql'
			) {
				config.database = database.trim();
				config.ssl = ssl;
			}
			if (connectorType === 'oracle') {
				if (oracleService.trim()) config.service_name = oracleService.trim();
				else if (oracleSid.trim()) config.sid = oracleSid.trim();
				config.ssl = ssl;
			}
			if (connectorType === 'mongodb' && database.trim()) {
				config.database = database.trim();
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
			if (connectorType === 'ftp' && allowPlaintext) {
				config.allow_plaintext = true;
			}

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
			} else if (connectorType === 'azure_blob') {
				body.credentials = { account_key: azureAccountKey.trim() };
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
				} else if (httpAuth === 'oauth2_client_credentials') {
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
					<option value="postgresql">PostgreSQL</option>
					<option value="mysql">MySQL</option>
					<option value="sqlite">SQLite</option>
					<option value="sqlserver">SQL Server</option>
					<option value="duckdb">DuckDB</option>
					<option value="oracle">Oracle</option>
					<option value="snowflake">Snowflake</option>
					<option value="bigquery">BigQuery</option>
					<option value="s3">S3 / MinIO</option>
					<option value="azure_blob">Azure Blob</option>
					<option value="azure_sql">Azure SQL</option>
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
					<option value="dynamodb">DynamoDB</option>
					<option value="gremlin">Gremlin</option>
					<option value="redshift">Redshift</option>
					<option value="databricks">Databricks</option>
					<option value="athena">Athena</option>
					<option value="salesforce">Salesforce</option>
					<option value="hubspot">HubSpot</option>
					<option value="slack">Slack</option>
					<option value="imap">IMAP</option>
					<option value="smtp">SMTP</option>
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
			{:else if connectorType === 'sqlite' || connectorType === 'duckdb'}
				<label>
					Fichier DB
					<div class="path-row">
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
					Project ID
					<input type="text" bind:value={gcsProject} />
				</label>
				<label>
					Service account JSON
					<textarea required bind:value={serviceAccountJson} rows="3"></textarea>
				</label>
			{:else if connectorType === 'snowflake'}
				<label>
					Account
					<input type="text" required bind:value={sfAccount} />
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
					<textarea required bind:value={serviceAccountJson} rows="3"></textarea>
				</label>
			{:else if connectorType === 'azure_blob'}
				<label>
					Compte
					<input type="text" required bind:value={azureAccount} placeholder="storageaccount" />
				</label>
				<label>
					Container
					<input type="text" required bind:value={azureContainer} placeholder="mon-container" />
				</label>
				<label>
					Endpoint (optionnel)
					<input type="url" bind:value={azureEndpoint} placeholder="https://….blob.core.windows.net" />
				</label>
				<label>
					account_key
					<input type="password" required bind:value={azureAccountKey} autocomplete="off" />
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
					</select>
				</label>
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
				{:else if httpAuth === 'oauth2_client_credentials'}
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
						<input type="password" required bind:value={clientSecret} autocomplete="off" />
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
				{#if connectorType === 'postgresql' || connectorType === 'mysql' || connectorType === 'sqlserver' || connectorType === 'azure_sql' || connectorType === 'mongodb' || connectorType === 'cassandra'}
					<label>
						Base / keyspace
						<input
							type="text"
							required={connectorType === 'postgresql' ||
								connectorType === 'mysql' ||
								connectorType === 'sqlserver' ||
								connectorType === 'azure_sql'}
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
						required={connectorType !== 'redis' && connectorType !== 'mongodb'}
						bind:value={user}
						autocomplete="off"
						placeholder={connectorType === 'redis' || connectorType === 'mongodb'
							? 'Optionnel'
							: 'Utilisateur'}
					/>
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
				{#if connectorType === 'postgresql' || connectorType === 'mysql' || connectorType === 'sqlserver' || connectorType === 'azure_sql' || connectorType === 'elasticsearch' || connectorType === 'opensearch' || connectorType === 'oracle'}
					<label>
						SSL
						<select bind:value={ssl}>
							<option value="prefer">prefer</option>
							<option value="require">require</option>
							<option value="disable">disable</option>
						</select>
					</label>
				{:else if connectorType === 'sftp'}
					<label>
						Empreinte hôte (SHA256)
						<input type="text" bind:value={hostFingerprint} placeholder="Empreinte SHA256" />
					</label>
					<label class="check">
						<input type="checkbox" bind:checked={allowInsecure} />
						Accepter la clé hôte non vérifiée (dev)
					</label>
				{:else if connectorType === 'ftp'}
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
