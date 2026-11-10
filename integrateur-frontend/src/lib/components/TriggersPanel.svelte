<script lang="ts">
	/** Gestion des triggers d'un template (T-113) : liste, création, toggle. */
	import { api } from '$lib/api/client';
	import type { ConnectionInfo } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { triggerLabel } from '$lib/labels';
	import { currentWorkspace } from '$lib/stores/context';
	import { toast } from '$lib/stores/toast';

	interface Trigger {
		id: string;
		trigger_type: string;
		enabled: boolean;
		config: Record<string, unknown>;
		webhook_path: string | null;
		next_run_at: string | null;
		last_fired_at: string | null;
		secret?: string;
		url?: string;
	}

	let { templateId }: { templateId: string } = $props();

	let triggers = $state<Trigger[]>([]);
	let connections = $state<ConnectionInfo[]>([]);
	let creating = $state(false);
	let error = $state<string | null>(null);
	/** Secret webhook affiché une seule fois après création */
	let newWebhook = $state<{ url: string; secret: string } | null>(null);

	/** Sources des triggers connecteurs → type(s) de connexion attendu(s). */
	const WATCH_SOURCES: Record<string, string[]> = {
		ftp: ['ftp'],
		sftp: ['sftp'],
		imap: ['imap'],
		gmail: ['google'],
		google_drive: ['google'],
		telegram: ['telegram'],
		discord: ['discord']
	};

	let form = $state({
		trigger_type: 'cron',
		expression: '0 */6 * * *',
		path: 'in/incoming',
		pattern: '*.csv',
		channel: 'pipeline_events',
		source: 'ftp',
		connection_id: '',
		watch_path: '/',
		watch_pattern: '*',
		mailbox: 'INBOX',
		folder_id: '',
		channel_id: '',
		poll_interval_s: 60
	});

	async function load() {
		try {
			triggers = await api.get<Trigger[]>(`/api/templates/${templateId}/triggers`);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	$effect(() => {
		if (templateId) load();
	});

	// Connexions du workspace (sélecteur des triggers connecteurs)
	$effect(() => {
		const ws = $currentWorkspace?.id;
		if (ws && creating) {
			api.get<ConnectionInfo[]>(`/api/workspaces/${ws}/connections`).then(
				(list) => (connections = list),
				() => (connections = [])
			);
		}
	});

	/** Connexions compatibles avec la source choisie (repli : toutes). */
	const sourceConnections = $derived.by(() => {
		const wanted = WATCH_SOURCES[form.source] ?? [];
		const matching = connections.filter((c) => wanted.includes(c.connector_type));
		return matching.length > 0 ? matching : connections;
	});

	function configFor(): Record<string, unknown> {
		switch (form.trigger_type) {
			case 'cron':
				return { expression: form.expression };
			case 'file_watcher':
				return { path: form.path, pattern: form.pattern };
			case 'db_listen':
				return { channel: form.channel };
			case 'connector_watch': {
				const config: Record<string, unknown> = {
					source: form.source,
					connection_id: form.connection_id,
					poll_interval_s: form.poll_interval_s
				};
				if (form.source === 'ftp' || form.source === 'sftp') {
					config.path = form.watch_path;
					config.pattern = form.watch_pattern;
				} else if (form.source === 'imap') {
					config.mailbox = form.mailbox;
				} else if (form.source === 'google_drive' && form.folder_id.trim()) {
					config.folder_id = form.folder_id.trim();
				} else if (form.source === 'discord') {
					config.channel_id = form.channel_id;
				}
				return config;
			}
			default:
				return {};
		}
	}

	async function create() {
		error = null;
		newWebhook = null;
		try {
			const created = await api.post<Trigger>(`/api/templates/${templateId}/triggers`, {
				trigger_type: form.trigger_type,
				config: configFor()
			});
			if (created.secret && created.url) {
				newWebhook = { url: created.url, secret: created.secret };
			}
			creating = false;
			toast('success', $t('trig.created'));
			await load();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function toggle(trigger: Trigger) {
		await api.put(`/api/templates/${templateId}/triggers/${trigger.id}/toggle`);
		await load();
	}

	async function remove(trigger: Trigger) {
		await api.delete(`/api/templates/${templateId}/triggers/${trigger.id}`);
		toast('info', $t('trig.deleted'));
		await load();
	}

	function describe(trigger: Trigger): string {
		const config = trigger.config;
		switch (trigger.trigger_type) {
			case 'cron':
				return String(config.expression ?? '');
			case 'webhook':
				return `/api/hooks/${trigger.webhook_path}`;
			case 'file_watcher':
				return `${config.path}/${config.pattern ?? '*'}`;
			case 'db_listen':
				return `NOTIFY ${config.channel}`;
			case 'connector_watch': {
				const detail =
					config.source === 'ftp' || config.source === 'sftp'
						? `${config.path ?? '/'}/${config.pattern ?? '*'}`
						: config.source === 'imap'
							? String(config.mailbox ?? 'INBOX')
							: config.source === 'discord'
								? `#${config.channel_id}`
								: '';
				return `${config.source}${detail ? ` · ${detail}` : ''} · ${config.poll_interval_s ?? 60}s`;
			}
			default:
				return '';
		}
	}
</script>

<div class="space-y-2">
	<div class="flex items-center justify-between">
		<h2 class="text-xs font-medium tracking-wide text-neutral-500 uppercase">
			{$t('trig.title')}
		</h2>
		<button
			class="rounded-lg border border-neutral-200 px-2 py-1 text-xs transition hover:bg-neutral-50"
			onclick={() => (creating = !creating)}
		>
			{creating ? '×' : `+ ${$t('trig.add')}`}
		</button>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-2 py-1.5 text-xs text-red-700">{error}</p>
	{/if}

	{#if newWebhook}
		<div class="space-y-1 rounded-lg border border-amber-200 bg-amber-50 p-2 text-xs">
			<p class="font-medium text-amber-800">{$t('trig.webhook_secret_once')}</p>
			<p class="font-mono break-all">POST {newWebhook.url}</p>
			<p class="font-mono break-all">X-Webhook-Secret: {newWebhook.secret}</p>
		</div>
	{/if}

	{#if creating}
		<div class="space-y-2 rounded-lg border border-neutral-200 bg-white p-2 text-xs">
			<select
				bind:value={form.trigger_type}
				class="w-full rounded-lg border border-neutral-200 px-2 py-1.5"
			>
				<option value="cron">CRON</option>
				<option value="webhook">Webhook</option>
				<option value="file_watcher">File watcher</option>
				<option value="db_listen">PostgreSQL NOTIFY</option>
				<option value="connector_watch">{$t('trig.watch')}</option>
			</select>

			{#if form.trigger_type === 'cron'}
				<input
					type="text"
					bind:value={form.expression}
					placeholder="0 */6 * * *"
					class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
				/>
				<p class="text-neutral-400">{$t('trig.cron_hint')}</p>
			{:else if form.trigger_type === 'file_watcher'}
				<input
					type="text"
					bind:value={form.path}
					placeholder="in/incoming"
					class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
				/>
				<input
					type="text"
					bind:value={form.pattern}
					placeholder="*.csv"
					class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
				/>
			{:else if form.trigger_type === 'db_listen'}
				<input
					type="text"
					bind:value={form.channel}
					placeholder="pipeline_events"
					class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
				/>
			{:else if form.trigger_type === 'connector_watch'}
				<select
					bind:value={form.source}
					class="w-full rounded-lg border border-neutral-200 px-2 py-1.5"
				>
					<option value="ftp">FTP — {$t('trig.watch_files')}</option>
					<option value="sftp">SFTP — {$t('trig.watch_files')}</option>
					<option value="google_drive">Google Drive — {$t('trig.watch_files')}</option>
					<option value="imap">IMAP — {$t('trig.watch_mail')}</option>
					<option value="gmail">Gmail — {$t('trig.watch_mail')}</option>
					<option value="telegram">Telegram — {$t('trig.watch_messages')}</option>
					<option value="discord">Discord — {$t('trig.watch_messages')}</option>
				</select>
				<select
					bind:value={form.connection_id}
					class="w-full rounded-lg border border-neutral-200 px-2 py-1.5"
				>
					<option value="">{$t('trig.watch_connection')}</option>
					{#each sourceConnections as connection (connection.id)}
						<option value={connection.id}>
							{connection.name} ({connection.connector_type})
						</option>
					{/each}
				</select>
				{#if form.source === 'ftp' || form.source === 'sftp'}
					<input
						type="text"
						bind:value={form.watch_path}
						placeholder="/incoming"
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
					/>
					<input
						type="text"
						bind:value={form.watch_pattern}
						placeholder="*.csv"
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
					/>
				{:else if form.source === 'imap'}
					<input
						type="text"
						bind:value={form.mailbox}
						placeholder="INBOX"
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
					/>
				{:else if form.source === 'google_drive'}
					<input
						type="text"
						bind:value={form.folder_id}
						placeholder={$t('trig.watch_folder')}
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
					/>
				{:else if form.source === 'discord'}
					<input
						type="text"
						bind:value={form.channel_id}
						placeholder="channel_id"
						class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 font-mono"
					/>
				{/if}
				<label class="flex items-center gap-2 text-neutral-500">
					{$t('trig.watch_interval')}
					<input
						type="number"
						min="15"
						max="3600"
						bind:value={form.poll_interval_s}
						class="w-20 rounded-lg border border-neutral-200 px-2 py-1"
					/>
					s
				</label>
				<p class="text-neutral-400">{$t('trig.watch_hint')}</p>
			{:else}
				<p class="text-neutral-400">{$t('trig.webhook_hint')}</p>
			{/if}

			<button
				class="w-full rounded-lg bg-indigo-600 py-1.5 font-medium text-white transition hover:bg-indigo-500"
				onclick={create}
			>
				{$t('trig.create')}
			</button>
		</div>
	{/if}

	{#if triggers.length === 0 && !creating}
		<p class="text-xs text-neutral-400">{$t('trig.empty')}</p>
	{:else}
		<ul class="space-y-1">
			{#each triggers as trigger (trigger.id)}
				<li
					class="flex items-center gap-2 rounded-lg border border-neutral-200 bg-white px-2 py-1.5 text-xs {trigger.enabled
						? ''
						: 'opacity-50'}"
				>
					<button
						class="h-3.5 w-7 shrink-0 rounded-full transition {trigger.enabled
							? 'bg-green-500'
							: 'bg-neutral-300'}"
						title={$t('trig.toggle')}
						onclick={() => toggle(trigger)}
					>
						<span
							class="block h-2.5 w-2.5 rounded-full bg-white transition {trigger.enabled
								? 'translate-x-4'
								: 'translate-x-0.5'}"
						></span>
					</button>
					<span class="font-medium">{triggerLabel($t, trigger.trigger_type)}</span>
					<span
						class="min-w-0 flex-1 truncate font-mono text-neutral-500"
						title={describe(trigger)}
					>
						{describe(trigger)}
					</span>
					{#if trigger.next_run_at && trigger.enabled}
						<span class="shrink-0 text-neutral-400" title={$t('trig.next_run')}>
							→ {new Date(trigger.next_run_at).toLocaleTimeString()}
						</span>
					{/if}
					<button
						class="shrink-0 text-neutral-300 transition hover:text-red-500"
						title={$t('trig.delete')}
						onclick={() => remove(trigger)}
					>
						✕
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</div>
