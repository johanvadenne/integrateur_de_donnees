<script lang="ts">
	/** Cloche de notifications in-app (T-104) : polling 30 s, dropdown, marquage lu. */
	import { onDestroy, onMount } from 'svelte';

	import { api } from '$lib/api/client';
	import { t } from '$lib/i18n';

	interface InboxItem {
		id: string;
		kind: string;
		title: string;
		message: string;
		link: string | null;
		read: boolean;
		created_at: string;
	}

	let items = $state<InboxItem[]>([]);
	let unread = $state(0);
	let open = $state(false);
	let timer: ReturnType<typeof setInterval> | null = null;

	async function refresh() {
		try {
			const result = await api.get<{ items: InboxItem[]; unread: number }>('/api/notifications');
			items = result.items;
			unread = result.unread;
		} catch {
			/* silencieux : la cloche ne doit pas générer de bruit d'erreurs */
		}
	}

	onMount(() => {
		refresh();
		timer = setInterval(refresh, 30_000);
	});
	onDestroy(() => {
		if (timer) clearInterval(timer);
	});

	async function markAllRead() {
		await api.put('/api/notifications/read-all');
		await refresh();
	}

	async function openItem(item: InboxItem) {
		if (!item.read) await api.put(`/api/notifications/${item.id}/read`);
		open = false;
		await refresh();
	}
</script>

<div class="relative">
	<button
		class="relative rounded-lg border border-neutral-200 px-2.5 py-1.5 text-sm transition hover:bg-neutral-50"
		onclick={() => (open = !open)}
		title={$t('notif.title')}
	>
		🔔
		{#if unread > 0}
			<span
				class="absolute -top-1.5 -right-1.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-red-500 px-1 text-[10px] font-semibold text-white"
			>
				{unread > 9 ? '9+' : unread}
			</span>
		{/if}
	</button>

	{#if open}
		<!-- La cloche vit en bas du rail gauche : la bulle s'ouvre vers la
		     droite et vers le haut (comme le menu utilisateur), sinon elle
		     sortait de l'écran. -->
		<div
			class="absolute bottom-0 left-12 z-30 w-80 rounded-xl border border-neutral-200 bg-white shadow-lg"
		>
			<div class="flex items-center justify-between border-b border-neutral-100 px-3 py-2">
				<span class="text-xs font-medium tracking-wide text-neutral-500 uppercase">
					{$t('notif.title')}
				</span>
				{#if unread > 0}
					<button class="text-xs text-neutral-400 hover:text-neutral-600" onclick={markAllRead}>
						{$t('notif.mark_all')}
					</button>
				{/if}
			</div>
			{#if items.length === 0}
				<p class="p-4 text-center text-xs text-neutral-400">{$t('notif.empty')}</p>
			{:else}
				<ul class="max-h-80 overflow-auto">
					{#each items as item (item.id)}
						<li class="border-b border-neutral-50 last:border-0">
							<a
								href={item.link ?? '#'}
								class="block px-3 py-2 text-xs transition hover:bg-neutral-50 {item.read
									? 'opacity-60'
									: ''}"
								onclick={() => openItem(item)}
							>
								<span class="font-medium">{item.title}</span>
								<span class="mt-0.5 block text-neutral-500">{item.message}</span>
								<span class="mt-0.5 block text-[10px] text-neutral-400">
									{new Date(item.created_at).toLocaleString()}
								</span>
							</a>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	{/if}
</div>
