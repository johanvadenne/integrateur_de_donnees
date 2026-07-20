<script lang="ts">
	/** Vue d'ensemble opérationnelle : quoi de cassé, quoi en cours, tendance. */
	import { onDestroy, onMount } from 'svelte';

	import { api } from '$lib/api/client';
	import type { Page } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';
	import { toast } from '$lib/stores/toast';

	interface WsExecution {
		id: string;
		template_id: string;
		template_name: string;
		status: string;
		trigger_type: string;
		error_message: string | null;
		duration_ms: number | null;
		created_at: string;
	}

	let failures = $state<WsExecution[]>([]);
	let running = $state<WsExecution[]>([]);
	let successRate = $state<number | null>(null);
	let total7d = $state(0);
	let timer: ReturnType<typeof setInterval> | null = null;

	async function load() {
		const ws = $currentWorkspace;
		if (!ws) return;
		try {
			const [failed, active, rate] = await Promise.all([
				api.get<Page<WsExecution>>(`/api/workspaces/${ws.id}/executions?status=error&per_page=8`),
				api.get<Page<WsExecution>>(`/api/workspaces/${ws.id}/executions?status=running&per_page=8`),
				api.get<{ total: number; by_status: Record<string, number> }>(
					`/api/workspaces/${ws.id}/stats/success-rate?period=7d`
				)
			]);
			failures = failed.items;
			running = active.items;
			total7d = rate.total;
			successRate =
				rate.total > 0 ? Math.round(((rate.by_status['success'] ?? 0) / rate.total) * 100) : null;
		} catch {
			/* le polling réessaiera */
		}
	}

	onMount(() => {
		load();
		timer = setInterval(load, 10_000); // supervision = données vivantes
	});
	onDestroy(() => {
		if (timer) clearInterval(timer);
	});
	$effect(() => {
		void $currentWorkspace;
		load();
	});

	async function resume(execution: WsExecution) {
		await api.post(`/api/executions/${execution.id}/resume`, {});
		toast('info', $t('ops.resumed'));
		await load();
	}
</script>

<div class="mx-auto max-w-5xl space-y-4">
	<!-- Tuiles d'état -->
	<div class="grid grid-cols-3 gap-4">
		<div class="rounded-xl border border-neutral-200 bg-white p-4">
			<p class="text-xs text-neutral-400 uppercase">{$t('ops.running_now')}</p>
			<p class="mt-1 text-3xl font-semibold {running.length > 0 ? 'text-blue-600' : ''}">
				{running.length}
			</p>
		</div>
		<div class="rounded-xl border border-neutral-200 bg-white p-4">
			<p class="text-xs text-neutral-400 uppercase">{$t('ops.recent_failures')}</p>
			<p class="mt-1 text-3xl font-semibold {failures.length > 0 ? 'text-red-600' : ''}">
				{failures.length}
			</p>
		</div>
		<div class="rounded-xl border border-neutral-200 bg-white p-4">
			<p class="text-xs text-neutral-400 uppercase">{$t('ops.success_7d')}</p>
			<p class="mt-1 text-3xl font-semibold">
				{successRate != null ? `${successRate}%` : '—'}
				<span class="text-sm font-normal text-neutral-400">/ {total7d}</span>
			</p>
		</div>
	</div>

	<!-- Échecs à traiter -->
	<div class="rounded-xl border border-neutral-200 bg-white">
		<p class="border-b border-neutral-100 px-4 py-2 text-xs font-medium text-neutral-500 uppercase">
			{$t('ops.failures_title')}
		</p>
		{#if failures.length === 0}
			<p class="p-6 text-center text-sm text-neutral-400">{$t('ops.no_failures')} 🎉</p>
		{:else}
			<ul class="divide-y divide-neutral-50">
				{#each failures as failure (failure.id)}
					<li class="flex items-center gap-3 px-4 py-2 text-sm">
						<a
							href="/studio/t/{failure.template_id}"
							class="min-w-0 flex-1 truncate hover:underline"
						>
							<span class="font-medium">{failure.template_name}</span>
							<span class="ml-2 text-xs text-red-600">{failure.error_message}</span>
						</a>
						<span class="shrink-0 text-xs text-neutral-400">
							{failure.trigger_type} · {new Date(failure.created_at).toLocaleString()}
						</span>
						<button
							class="shrink-0 rounded-lg border border-neutral-200 px-2.5 py-1 text-xs transition hover:bg-neutral-50"
							onclick={() => resume(failure)}
						>
							↻ {$t('editor.resume_short')}
						</button>
					</li>
				{/each}
			</ul>
		{/if}
	</div>

	<!-- En cours -->
	{#if running.length > 0}
		<div class="rounded-xl border border-neutral-200 bg-white">
			<p
				class="border-b border-neutral-100 px-4 py-2 text-xs font-medium text-neutral-500 uppercase"
			>
				{$t('ops.running_title')}
			</p>
			<ul class="divide-y divide-neutral-50">
				{#each running as execution (execution.id)}
					<li class="flex items-center gap-3 px-4 py-2 text-sm">
						<span class="h-2 w-2 animate-pulse rounded-full bg-blue-500"></span>
						<a
							href="/studio/t/{execution.template_id}"
							class="min-w-0 flex-1 truncate hover:underline"
						>
							{execution.template_name}
						</a>
						<span class="text-xs text-neutral-400">
							{new Date(execution.created_at).toLocaleTimeString()}
						</span>
					</li>
				{/each}
			</ul>
		</div>
	{/if}
</div>
