<script lang="ts">
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';

	import {
		FORMATS_BY_CONNECTOR,
		FORMAT_LABELS,
		READ_ONLY_FORMATS,
		formatIsWriteSupported,
		type FormatId
	} from '#lib/editor/formats.js';
	import { user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';

	onMount(() => {
		if (!$user) {
			goto('/login');
			return;
		}
		if (!$environment) {
			goto('/onboarding');
		}
	});

	const CONNECTOR_IDS = [
		'file',
		'ftp',
		'sftp',
		's3',
		'gcs',
		'postgresql',
		'mysql',
		'sqlite',
		'sqlserver',
		'duckdb',
		'oracle',
		'snowflake',
		'bigquery',
		'mongodb',
		'redis',
		'elasticsearch',
		'opensearch',
		'http',
		'graphql',
		'kafka',
		'rabbitmq',
		'cassandra',
		'neo4j'
	] as const;

	const CONNECTOR_LABELS: Record<(typeof CONNECTOR_IDS)[number], string> = {
		file: 'Fichier',
		ftp: 'FTP',
		sftp: 'SFTP',
		s3: 'S3 / MinIO',
		gcs: 'GCS',
		postgresql: 'PostgreSQL',
		mysql: 'MySQL',
		sqlite: 'SQLite',
		sqlserver: 'SQL Server',
		duckdb: 'DuckDB',
		oracle: 'Oracle',
		snowflake: 'Snowflake',
		bigquery: 'BigQuery',
		mongodb: 'MongoDB',
		redis: 'Redis',
		elasticsearch: 'Elasticsearch',
		opensearch: 'OpenSearch',
		http: 'HTTP / REST',
		graphql: 'GraphQL',
		kafka: 'Kafka',
		rabbitmq: 'RabbitMQ',
		cassandra: 'Cassandra',
		neo4j: 'Neo4j'
	};

	const formatIds = $derived(Object.keys(FORMAT_LABELS) as FormatId[]);

	function connectorSupportSummary(connectorId: (typeof CONNECTOR_IDS)[number]): string {
		const formats = FORMATS_BY_CONNECTOR[connectorId] ?? [];
		if (formats.length > 0) {
			return formats.map((id) => FORMAT_LABELS[id]).join(' · ');
		}
		switch (connectorId) {
			case 'postgresql':
			case 'mysql':
			case 'sqlite':
			case 'sqlserver':
			case 'duckdb':
			case 'oracle':
			case 'snowflake':
			case 'bigquery':
				return 'SQL — table / query · INSERT';
			case 'mongodb':
				return 'NoSQL — collection · find · insert';
			case 'redis':
				return 'NoSQL — keys / hgetall / get · set / rpush';
			case 'elasticsearch':
			case 'opensearch':
				return 'Search — index · search · bulk';
			case 'http':
				return 'HTTP — GET JSON · POST/PUT/PATCH array (+ OAuth2 CC)';
			case 'graphql':
				return 'GraphQL — query / mutation → tabular';
			case 'kafka':
				return 'Messaging — topic · poll · produce';
			case 'rabbitmq':
				return 'Messaging — queue · consume · publish';
			case 'cassandra':
				return 'NoSQL — CQL SELECT / INSERT';
			case 'neo4j':
				return 'Graphe — Cypher lecture / UNWIND write';
			default:
				return '—';
		}
	}

	function formatIsReadOnly(id: FormatId): boolean {
		return READ_ONLY_FORMATS.has(id) || !formatIsWriteSupported(id);
	}
</script>

{#if $user && $environment}
	<div class="page">
		<header class="head">
			<h1>Documentation</h1>
		</header>

		<section class="block" aria-labelledby="connecteurs-title">
			<h2 id="connecteurs-title">Connecteurs</h2>
			<ul class="list">
				{#each CONNECTOR_IDS as id (id)}
					<li>
						<div class="row">
							<span class="name">{CONNECTOR_LABELS[id]}</span>
							<span class="id">{id}</span>
						</div>
						<p class="detail">{connectorSupportSummary(id)}</p>
					</li>
				{/each}
			</ul>
		</section>

		<section class="block" aria-labelledby="formats-title">
			<h2 id="formats-title">Formats</h2>
			<ul class="list formats">
				{#each formatIds as id (id)}
					<li>
						<div class="row">
							<span class="name">{FORMAT_LABELS[id]}</span>
							<span class="id">{id}</span>
						</div>
						{#if formatIsReadOnly(id)}
							<span class="badge">Lecture seule</span>
						{/if}
					</li>
				{/each}
			</ul>
		</section>
	</div>
{/if}

<style>
	.page {
		position: absolute;
		inset: 0;
		overflow: auto;
		background: var(--paper);
		padding: 1.5rem clamp(1rem, 3vw, 2rem) 2.5rem;
	}

	.head {
		margin: 0 0 1.5rem;
		max-width: 44rem;
	}

	h1 {
		font-family: var(--font-display);
		font-size: 1.6rem;
		letter-spacing: -0.03em;
		margin: 0;
		color: var(--ink);
	}

	.block {
		margin: 0 0 1.75rem;
		max-width: 44rem;
	}

	h2 {
		font-family: var(--font-display);
		font-size: 1.15rem;
		letter-spacing: -0.02em;
		margin: 0 0 0.75rem;
		color: var(--ink);
	}

	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.65rem;
	}

	.list li {
		padding: 0.85rem 1rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--surface);
	}

	.formats li {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.75rem;
		flex-wrap: wrap;
	}

	.row {
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
		flex-wrap: wrap;
	}

	.name {
		font-weight: 600;
		color: var(--ink);
	}

	.id {
		font-size: 0.82rem;
		color: var(--ink-muted);
		font-family: ui-monospace, 'Cascadia Code', 'Source Code Pro', Menlo, monospace;
	}

	.detail {
		margin: 0.35rem 0 0;
		font-size: 0.9rem;
		line-height: 1.4;
		color: var(--ink-muted);
	}

	.badge {
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		font-weight: 600;
		padding: 0.25rem 0.5rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--ink-muted) 14%, var(--surface));
		color: var(--ink-muted);
		border: 1px solid var(--line);
		white-space: nowrap;
	}
</style>
