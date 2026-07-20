<script lang="ts">
	/**
	 * Palette de commandes (Ctrl+K) : recherche floue sur les templates du
	 * workspace + navigation entre espaces + actions rapides. Standard clavier.
	 */
	import { goto } from '$app/navigation';

	import { api } from '$lib/api/client';
	import type { Page, Project, Template } from '$lib/api/types';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';
	import { openTab } from '$lib/stores/tabs';

	interface Command {
		id: string;
		label: string;
		group: string;
		hint?: string;
		run: () => void;
	}

	let open = $state(false);
	let query = $state('');
	let selected = $state(0);
	let templates = $state<Template[]>([]);
	let loaded = false;
	let inputEl = $state<HTMLInputElement | null>(null);

	async function loadTemplates() {
		const ws = $currentWorkspace;
		if (!ws) return;
		const projects = await api.get<Page<Project>>(`/api/workspaces/${ws.id}/projects?per_page=100`);
		const lists = await Promise.all(
			projects.items.map((project) =>
				api
					.get<Page<Template>>(`/api/projects/${project.id}/templates?per_page=100`)
					.then((r) => r.items)
					.catch(() => [] as Template[])
			)
		);
		templates = lists.flat();
		loaded = true;
	}

	function openTemplate(template: Template) {
		openTab({ id: template.id, name: template.name });
		goto(`/studio/t/${template.id}`);
	}

	const navCommands = $derived<Command[]>([
		{
			id: 'nav-studio',
			label: $t('palette.go_studio'),
			group: $t('palette.navigation'),
			run: () => goto('/studio')
		},
		{
			id: 'nav-ops',
			label: $t('palette.go_ops'),
			group: $t('palette.navigation'),
			run: () => goto('/ops')
		},
		{
			id: 'nav-admin',
			label: $t('palette.go_admin'),
			group: $t('palette.navigation'),
			run: () => goto('/admin')
		},
		{
			id: 'act-new',
			label: $t('palette.new_template'),
			group: $t('palette.actions'),
			run: () => goto('/studio')
		}
	]);

	const commands = $derived.by<Command[]>(() => {
		const q = query.trim().toLowerCase();
		const templateCommands: Command[] = templates
			.filter((tpl) => !q || tpl.name.toLowerCase().includes(q))
			.slice(0, 8)
			.map((tpl) => ({
				id: `tpl-${tpl.id}`,
				label: tpl.name,
				group: $t('palette.templates'),
				hint: `v${tpl.current_version}`,
				run: () => openTemplate(tpl)
			}));
		const others = navCommands.filter((c) => !q || c.label.toLowerCase().includes(q));
		return [...templateCommands, ...others];
	});

	// Regroupement pour l'affichage (préserve l'ordre d'apparition des groupes)
	const groups = $derived.by(() => {
		const map = new Map<string, Command[]>();
		commands.forEach((command) => {
			if (!map.has(command.group)) map.set(command.group, []);
			map.get(command.group)!.push(command);
		});
		return [...map.entries()];
	});

	function flatIndex(command: Command): number {
		return commands.findIndex((c) => c.id === command.id);
	}

	async function show() {
		open = true;
		query = '';
		selected = 0;
		if (!loaded) await loadTemplates().catch(() => {});
		queueMicrotask(() => inputEl?.focus());
	}

	function hide() {
		open = false;
	}

	function runSelected() {
		const command = commands[selected];
		if (!command) return;
		hide();
		command.run();
	}

	function onWindowKeydown(event: KeyboardEvent) {
		if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
			event.preventDefault();
			if (open) hide();
			else show();
		}
	}

	function onPaletteKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape') {
			event.preventDefault();
			hide();
		} else if (event.key === 'ArrowDown') {
			event.preventDefault();
			selected = Math.min(selected + 1, commands.length - 1);
		} else if (event.key === 'ArrowUp') {
			event.preventDefault();
			selected = Math.max(selected - 1, 0);
		} else if (event.key === 'Enter') {
			event.preventDefault();
			runSelected();
		}
	}

	// La recherche fait glisser la sélection sur le premier résultat
	$effect(() => {
		void query;
		selected = 0;
	});
</script>

<svelte:window onkeydown={onWindowKeydown} />

{#if open}
	<div
		class="fixed inset-0 z-50 flex items-start justify-center bg-black/20 pt-[15vh]"
		role="button"
		tabindex="-1"
		onclick={hide}
		onkeydown={(e) => e.key === 'Escape' && hide()}
	>
		<div
			class="w-full max-w-lg overflow-hidden rounded-xl border border-neutral-200 bg-white shadow-2xl"
			role="dialog"
			aria-modal="true"
			tabindex="-1"
			onclick={(e) => e.stopPropagation()}
			onkeydown={onPaletteKeydown}
		>
			<input
				bind:this={inputEl}
				bind:value={query}
				placeholder={$t('palette.placeholder')}
				class="w-full border-b border-neutral-100 px-4 py-3 text-sm focus:outline-none"
			/>
			<div class="max-h-80 overflow-auto py-1">
				{#if commands.length === 0}
					<p class="px-4 py-6 text-center text-sm text-neutral-400">—</p>
				{:else}
					{#each groups as [group, list] (group)}
						<p
							class="px-4 pt-2 pb-1 text-[10px] font-semibold tracking-wide text-neutral-400 uppercase"
						>
							{group}
						</p>
						{#each list as command (command.id)}
							{@const index = flatIndex(command)}
							<button
								class="flex w-full items-center justify-between px-4 py-1.5 text-left text-sm {index ===
								selected
									? 'bg-neutral-100'
									: 'hover:bg-neutral-50'}"
								onclick={() => {
									hide();
									command.run();
								}}
								onmouseenter={() => (selected = index)}
							>
								<span class="truncate">{command.label}</span>
								{#if command.hint}
									<span class="ml-2 shrink-0 text-xs text-neutral-400">{command.hint}</span>
								{/if}
							</button>
						{/each}
					{/each}
				{/if}
			</div>
			<div
				class="flex items-center gap-3 border-t border-neutral-100 px-4 py-1.5 text-[10px] text-neutral-400"
			>
				<span>↑↓ naviguer</span>
				<span>⏎ ouvrir</span>
				<span>Échap fermer</span>
				<span class="ml-auto">Ctrl K</span>
			</div>
		</div>
	</div>
{/if}
