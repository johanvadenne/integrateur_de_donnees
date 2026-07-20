<script lang="ts">
	/**
	 * Publication API d'un template (retour test) : URL stable
	 * POST /api/hooks/<slug> protégée par secret — les champs JSON du corps
	 * deviennent des variables ({{var.nom}}). S'appuie sur le trigger webhook.
	 */
	import { api } from '$lib/api/client';
	import { t } from '$lib/i18n';
	import { getBaseUrl } from '$lib/stores/instance';
	import { toast } from '$lib/stores/toast';
	import Modal from './Modal.svelte';

	interface WebhookTrigger {
		id: string;
		trigger_type: string;
		enabled: boolean;
		webhook_path: string | null;
		secret?: string;
		url?: string;
	}

	let {
		templateId,
		templateName,
		open = $bindable(false),
		onPublished
	}: {
		templateId: string;
		templateName: string;
		open?: boolean;
		onPublished?: (published: boolean) => void;
	} = $props();

	let webhook = $state<WebhookTrigger | null>(null);
	let slug = $state('');
	let secretOnce = $state<string | null>(null);
	let error = $state<string | null>(null);

	const apiBase = $derived(getBaseUrl() || location.origin);
	const hookUrl = $derived(
		webhook?.webhook_path ? `${apiBase}/api/hooks/${webhook.webhook_path}` : ''
	);

	function slugify(name: string): string {
		return (
			name
				.toLowerCase()
				.normalize('NFD')
				.replace(/[̀-ͯ]/g, '')
				.replace(/[^a-z0-9]+/g, '-')
				.replace(/^-+|-+$/g, '')
				.slice(0, 48) || 'pipeline'
		);
	}

	$effect(() => {
		if (open && templateId) load();
	});

	async function load() {
		error = null;
		try {
			const triggers = await api.get<WebhookTrigger[]>(`/api/templates/${templateId}/triggers`);
			webhook = triggers.find((tr) => tr.trigger_type === 'webhook') ?? null;
			if (!webhook && !slug) slug = slugify(templateName);
			onPublished?.(!!webhook?.enabled);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function publish() {
		error = null;
		try {
			const created = await api.post<WebhookTrigger>(`/api/templates/${templateId}/triggers`, {
				trigger_type: 'webhook',
				config: { path: slug.trim() }
			});
			secretOnce = created.secret ?? null;
			toast('success', $t('publish.done'));
			await load();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function toggle() {
		if (!webhook) return;
		try {
			await api.put(`/api/templates/${templateId}/triggers/${webhook.id}/toggle`);
			await load();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function unpublish() {
		if (!webhook || !confirm($t('publish.confirm_remove'))) return;
		try {
			await api.delete(`/api/templates/${templateId}/triggers/${webhook.id}`);
			secretOnce = null;
			toast('info', $t('publish.removed'));
			await load();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}
</script>

<Modal bind:open title={$t('publish.title')}>
	<p class="mb-3 text-xs text-neutral-500">{$t('publish.subtitle')}</p>

	{#if error}
		<p class="mb-3 rounded-lg bg-red-50 px-3 py-2 text-xs text-red-700">{error}</p>
	{/if}

	{#if webhook}
		<div class="space-y-2 text-sm">
			<p class="flex items-center gap-2">
				<span
					class="rounded-full px-2 py-0.5 text-xs font-medium {webhook.enabled
						? 'bg-green-100 text-green-700'
						: 'bg-neutral-100 text-neutral-500'}"
				>
					{webhook.enabled ? $t('publish.state_on') : $t('publish.state_off')}
				</span>
			</p>
			<p class="rounded-lg bg-neutral-50 px-3 py-2 font-mono text-xs break-all">
				POST {hookUrl}
			</p>
			{#if secretOnce}
				<div class="rounded-lg border border-amber-200 bg-amber-50 p-2 text-xs">
					<p class="font-medium text-amber-800">{$t('trig.webhook_secret_once')}</p>
					<p class="font-mono break-all">X-Webhook-Secret: {secretOnce}</p>
				</div>
			{/if}
			<p class="text-xs text-neutral-400">{$t('publish.params_hint')}</p>
			<pre class="overflow-x-auto rounded-lg bg-neutral-50 p-2 text-[10px] leading-relaxed">curl -X POST {hookUrl} \
  -H "X-Webhook-Secret: …" -H "Content-Type: application/json" \
  -d '&#123;"pays": "FR"&#125;'</pre>
			<div class="flex justify-end gap-2 pt-1">
				<button
					class="rounded-lg border border-neutral-300 px-3 py-1.5 text-xs hover:bg-neutral-50"
					onclick={toggle}
				>
					{webhook.enabled ? $t('publish.pause') : $t('publish.resume')}
				</button>
				<button
					class="rounded-lg border border-red-200 px-3 py-1.5 text-xs text-red-600 hover:bg-red-50"
					onclick={unpublish}
				>
					{$t('publish.remove')}
				</button>
			</div>
		</div>
	{:else}
		<div class="space-y-2 text-sm">
			<label class="block">
				<span class="mb-1 block text-xs text-neutral-600">{$t('publish.slug')}</span>
				<div class="flex items-center gap-1">
					<span class="shrink-0 font-mono text-xs text-neutral-400">/api/hooks/</span>
					<input
						type="text"
						bind:value={slug}
						class="min-w-0 flex-1 rounded-lg border border-neutral-300 px-2 py-1.5 font-mono text-xs focus:border-neutral-500 focus:outline-none"
					/>
				</div>
			</label>
			<button
				class="w-full rounded-lg bg-indigo-600 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-40"
				disabled={!slug.trim()}
				onclick={publish}
			>
				🌐 {$t('publish.action')}
			</button>
			<p class="text-xs text-neutral-400">{$t('publish.params_hint')}</p>
		</div>
	{/if}
</Modal>
