<script lang="ts">
	/** Journal d'audit du workspace (T-099) : liste paginée + export CSV. */
	import { api } from '$lib/api/client';
	import type { AuditEntry, Page } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { getAccessToken } from '$lib/stores/auth';
	import { currentWorkspace } from '$lib/stores/context';
	import { getBaseUrl } from '$lib/stores/instance';
	import { toast } from '$lib/stores/toast';

	let entries = $state<AuditEntry[]>([]);
	let total = $state(0);
	let page = $state(1);
	let error = $state<string | null>(null);

	const perPage = 30;
	const wsId = $derived($currentWorkspace?.id);

	$effect(() => {
		void page;
		if (wsId) load(wsId);
	});

	async function load(id: string) {
		error = null;
		try {
			const result = await api.get<Page<AuditEntry>>(
				`/api/workspaces/${id}/audit?page=${page}&per_page=${perPage}`
			);
			entries = result.items;
			total = result.total;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function exportCsv() {
		if (!wsId) return;
		try {
			const response = await fetch(
				`${getBaseUrl()}/api/workspaces/${wsId}/audit?format=csv&per_page=1000`,
				{ headers: { Authorization: `Bearer ${getAccessToken()}` } }
			);
			if (!response.ok) throw new Error(`HTTP ${response.status}`);
			const blob = await response.blob();
			const url = URL.createObjectURL(blob);
			const link = document.createElement('a');
			link.href = url;
			link.download = `audit-${new Date().toISOString().slice(0, 10)}.csv`;
			link.click();
			URL.revokeObjectURL(url);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	function summarize(details: Record<string, unknown>): string {
		const text = JSON.stringify(details);
		return text === '{}' ? '' : text.length > 80 ? `${text.slice(0, 80)}…` : text;
	}

	const pages = $derived(Math.max(1, Math.ceil(total / perPage)));
</script>

<div class="mx-auto max-w-5xl space-y-4">
	<div class="flex items-center justify-between">
		<div>
			<h1 class="text-xl font-semibold">{$t('nav.audit')}</h1>
			<p class="mt-0.5 text-sm text-neutral-500">{$t('audit.subtitle')}</p>
		</div>
		<button
			class="rounded-lg border border-neutral-300 px-3 py-1.5 text-sm transition hover:bg-neutral-50 disabled:opacity-40"
			disabled={entries.length === 0}
			onclick={exportCsv}
		>
			⇩ {$t('audit.export_csv')}
		</button>
	</div>

	{#if error}
		<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
	{/if}

	{#if entries.length === 0}
		<p
			class="rounded-xl border border-dashed border-neutral-300 p-8 text-center text-sm text-neutral-400"
		>
			{$t('audit.empty')}
		</p>
	{:else}
		<div class="overflow-x-auto rounded-xl border border-neutral-200 bg-white">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b border-neutral-100 text-left text-xs text-neutral-400 uppercase">
						<th class="px-4 py-2">{$t('audit.date')}</th>
						<th class="px-4 py-2">{$t('audit.user')}</th>
						<th class="px-4 py-2">{$t('audit.action')}</th>
						<th class="px-4 py-2">{$t('audit.resource')}</th>
						<th class="px-4 py-2">{$t('audit.details')}</th>
					</tr>
				</thead>
				<tbody>
					{#each entries as entry (entry.id)}
						<tr class="border-b border-neutral-50 hover:bg-neutral-50">
							<td class="px-4 py-2 whitespace-nowrap text-neutral-400">
								{new Date(entry.created_at).toLocaleString()}
							</td>
							<td class="px-4 py-2 text-neutral-500">{entry.user_email ?? '—'}</td>
							<td class="px-4 py-2">
								<span class="rounded bg-neutral-100 px-1.5 py-0.5 font-mono text-xs"
									>{entry.action}</span
								>
							</td>
							<td class="px-4 py-2 text-neutral-500">
								{entry.resource_type}{entry.resource_id
									? ` · ${entry.resource_id.slice(0, 8)}`
									: ''}
							</td>
							<td class="max-w-64 truncate px-4 py-2 font-mono text-xs text-neutral-400">
								{summarize(entry.details)}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>

		<div class="flex items-center justify-between text-sm text-neutral-500">
			<span>{total} {$t('exec.total')}</span>
			<div class="flex gap-2">
				<button
					class="rounded-lg border border-neutral-200 px-3 py-1 disabled:opacity-40"
					disabled={page <= 1}
					onclick={() => (page -= 1)}
				>
					←
				</button>
				<span class="py-1">{page} / {pages}</span>
				<button
					class="rounded-lg border border-neutral-200 px-3 py-1 disabled:opacity-40"
					disabled={page >= pages}
					onclick={() => (page += 1)}
				>
					→
				</button>
			</div>
		</div>
	{/if}
</div>
