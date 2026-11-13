<script lang="ts">
	/** Accueil du Studio : parcourir les projets et ouvrir des templates en onglets. */
	import { goto } from '$app/navigation';

	import { api } from '$lib/api/client';
	import type { Page, Project, Template } from '$lib/api/types';
	import CopyProjectModal from '$lib/components/CopyProjectModal.svelte';
	import CopyTemplateModal from '$lib/components/CopyTemplateModal.svelte';
	import CreateProjectModal from '$lib/components/CreateProjectModal.svelte';
	import CreateTemplateModal from '$lib/components/CreateTemplateModal.svelte';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';
	import { openTab } from '$lib/stores/tabs';
	import { toast } from '$lib/stores/toast';

	// Vue tableau enrichie (retour test 05) : pipelines + statistiques d'exécution.
	interface PipelineRow {
		id: string;
		name: string;
		description: string | null;
		tags: string[];
		current_version: number;
		created_at: string;
		updated_at: string;
		published: boolean;
		total_executions: number;
		success_count: number;
		error_count: number;
		last_execution_at: string | null;
	}

	let projects = $state<Project[]>([]);
	let selectedProject = $state<Project | null>(null);
	let templates = $state<PipelineRow[]>([]);
	let error = $state<string | null>(null);

	// Colonnes affichables ; les 5 premières sont actives par défaut (retour 05).
	const COLUMNS = [
		{ key: 'created', labelKey: 'pipe.col_created', def: true },
		{ key: 'updated', labelKey: 'pipe.col_updated', def: true },
		{ key: 'status', labelKey: 'pipe.col_status', def: true },
		{ key: 'last_exec', labelKey: 'pipe.col_last_exec', def: true },
		{ key: 'total', labelKey: 'pipe.col_total', def: false },
		{ key: 'ok', labelKey: 'pipe.col_ok', def: false },
		{ key: 'ko', labelKey: 'pipe.col_ko', def: false },
		{ key: 'version', labelKey: 'pipe.col_version', def: false }
	] as const;
	type ColKey = (typeof COLUMNS)[number]['key'];

	function loadCols(): Record<ColKey, boolean> {
		const base = Object.fromEntries(COLUMNS.map((c) => [c.key, c.def])) as Record<ColKey, boolean>;
		try {
			const saved = JSON.parse(localStorage.getItem('studio_pipe_cols') ?? '{}');
			return { ...base, ...saved };
		} catch {
			return base;
		}
	}
	let cols = $state<Record<ColKey, boolean>>(loadCols());
	let colMenu = $state(false);
	function toggleCol(key: ColKey) {
		cols[key] = !cols[key];
		localStorage.setItem('studio_pipe_cols', JSON.stringify(cols));
	}
	const fmtDate = (s: string | null) => (s ? new Date(s).toLocaleDateString() : '—');
	const fmtDateTime = (s: string | null) => (s ? new Date(s).toLocaleString() : '—');

	let projectModal = $state(false);
	let templateModal = $state(false);
	let copyProjectModal = $state(false);
	let copyTemplateModal = $state(false);
	let projectToCopy = $state<Project | null>(null);
	let templateToCopy = $state<{ id: string; name: string } | null>(null);
	let importInput = $state<HTMLInputElement | null>(null);

	/** Nombre de pipelines par projet (audit UX : la colonne ne disait rien). */
	let pipelineCounts = $state<Record<string, number>>({});

	async function loadProjects() {
		const ws = $currentWorkspace;
		if (!ws) return;
		const result = await api.get<Page<Project>>(`/api/workspaces/${ws.id}/projects?per_page=100`);
		projects = result.items;
		if (!selectedProject || !projects.some((p) => p.id === selectedProject?.id)) {
			// On rouvre le dernier projet consulté plutôt que le premier de la
			// liste, qui était souvent un projet vide (audit UX).
			const remembered = localStorage.getItem(`studio_project:${ws.id}`);
			selectedProject = projects.find((p) => p.id === remembered) ?? projects[0] ?? null;
		}
		try {
			const all = await api.get<{ id: string; project_id: string }[]>(
				`/api/workspaces/${ws.id}/templates`
			);
			const counts: Record<string, number> = {};
			for (const tpl of all) counts[tpl.project_id] = (counts[tpl.project_id] ?? 0) + 1;
			pipelineCounts = counts;
		} catch {
			pipelineCounts = {};
		}
	}

	/** Sélection d'un projet — mémorisée par workspace. */
	function selectProject(project: Project) {
		selectedProject = project;
		const ws = $currentWorkspace;
		if (ws) localStorage.setItem(`studio_project:${ws.id}`, project.id);
	}

	async function loadTemplates() {
		if (!selectedProject) {
			templates = [];
			return;
		}
		templates = await api.get<PipelineRow[]>(
			`/api/projects/${selectedProject.id}/templates/overview`
		);
	}

	$effect(() => {
		void $currentWorkspace;
		loadProjects().catch((e) => (error = String(e.message ?? e)));
	});
	$effect(() => {
		void selectedProject;
		loadTemplates().catch((e) => (error = String(e.message ?? e)));
	});

	async function onProjectCreated(project: Project) {
		await loadProjects();
		selectedProject = projects.find((p) => p.id === project.id) ?? null;
	}

	function open(template: { id: string; name: string }) {
		openTab({ id: template.id, name: template.name });
		goto(`/studio/t/${template.id}`);
	}

	async function removeTemplate(template: PipelineRow) {
		if (!confirm(`${$t('templates.confirm_delete')} « ${template.name} »`)) return;
		try {
			await api.delete(`/api/templates/${template.id}`);
			toast('info', $t('templates.deleted'));
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
		await loadTemplates();
	}

	/** Exporte un template en fichier JSON téléchargeable. */
	async function exportTemplate(template: PipelineRow) {
		try {
			const doc = await api.get<Record<string, unknown>>(`/api/templates/${template.id}/export`);
			const blob = new Blob([JSON.stringify(doc, null, 2)], { type: 'application/json' });
			const url = URL.createObjectURL(blob);
			const link = document.createElement('a');
			link.href = url;
			link.download = `${template.name}.template.json`;
			link.click();
			URL.revokeObjectURL(url);
		} catch (e) {
			toast('error', e instanceof Error ? e.message : String(e));
		}
	}

	/** Importe un template depuis un fichier JSON dans le projet sélectionné. */
	async function onImportFile(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (!file || !selectedProject) return;
		try {
			const doc = JSON.parse(await file.text());
			// Refuser tout JSON qui n'est pas un export de template : avant, un
			// fichier invalide créait silencieusement un template vide.
			if (!doc?.content || !Array.isArray(doc.content.nodes)) {
				toast('error', $t('import.invalid'));
				return;
			}
			const res = await api.post<{ template: Template; missing_connections: string[] }>(
				`/api/projects/${selectedProject.id}/templates/import`,
				{
					name: doc.name ?? file.name.replace(/\.(template\.)?json$/i, ''),
					description: doc.description,
					tags: doc.tags ?? [],
					content: doc.content
				}
			);
			if (res.missing_connections?.length) {
				toast('info', `${$t('migrate.missing_connections')} ${res.missing_connections.join(', ')}`);
			}
			await loadTemplates();
			open(res.template);
		} catch (e) {
			toast('error', `${$t('import.failed')} : ${e instanceof Error ? e.message : e}`);
		}
	}

	function askCopyProject(project: Project) {
		projectToCopy = project;
		copyProjectModal = true;
	}

	function askCopyTemplate(template: PipelineRow) {
		templateToCopy = { id: template.id, name: template.name };
		copyTemplateModal = true;
	}
</script>

<div class="flex h-full">
	<!-- Colonne projets -->
	<div class="flex w-60 shrink-0 flex-col border-r border-neutral-200 bg-white">
		<div class="flex items-center justify-between px-3 pt-3 pb-1">
			<p class="text-xs font-medium tracking-wide text-neutral-400 uppercase">
				{$t('nav.projects')}
			</p>
			<!-- Création rapide, à côté du titre (retour test 05) -->
			<button
				class="rounded-md px-1.5 text-neutral-400 transition hover:bg-neutral-100 hover:text-neutral-700"
				title={$t('modal.new_project')}
				aria-label={$t('modal.new_project')}
				onclick={() => (projectModal = true)}
			>
				＋
			</button>
		</div>
		<div class="flex-1 overflow-auto p-2">
			{#each projects as project (project.id)}
				<div
					class="group mb-0.5 flex items-center rounded-lg pr-1 transition {selectedProject?.id ===
					project.id
						? 'bg-neutral-100'
						: 'hover:bg-neutral-50'}"
				>
					<button
						class="min-w-0 flex-1 truncate px-3 py-1.5 text-left text-sm {selectedProject?.id ===
						project.id
							? 'font-medium'
							: 'text-neutral-600'}"
						onclick={() => selectProject(project)}
					>
						{project.name}
					</button>
					{#if pipelineCounts[project.id]}
						<span class="shrink-0 px-1 text-xs text-neutral-400">
							{pipelineCounts[project.id]}
						</span>
					{/if}
					<button
						class="hidden shrink-0 px-1 text-neutral-400 group-hover:block hover:text-neutral-700"
						title={$t('migrate.copy_project')}
						onclick={() => askCopyProject(project)}
					>
						⧉
					</button>
				</div>
			{/each}
		</div>
		{#if projects.length === 0}
			<div class="border-t border-neutral-100 p-2">
				<!-- Amorçage seulement : ensuite le « + » du titre suffit (audit UX) -->
				<button
					class="w-full rounded-lg bg-indigo-600 px-2 py-2 text-sm font-medium text-white transition hover:bg-indigo-500"
					onclick={() => (projectModal = true)}
				>
					＋ {$t('modal.new_project')}
				</button>
			</div>
		{/if}
	</div>

	<!-- Templates du projet -->
	<div class="flex-1 overflow-auto p-6">
		{#if error}
			<p class="mb-3 rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
		{/if}

		{#if !selectedProject}
			<p
				class="rounded-xl border border-dashed border-neutral-300 p-10 text-center text-sm text-neutral-400"
			>
				{$t('studio.no_project')}
			</p>
		{:else}
			<div class="mb-4 flex items-center justify-between">
				<h1 class="text-lg font-semibold">{selectedProject.name}</h1>
				<div class="flex gap-2">
					<!-- Choix des colonnes du tableau (retour test 05) -->
					<div class="relative">
						<button
							class="rounded-lg border border-neutral-300 px-3 py-1.5 text-sm transition hover:bg-neutral-100"
							onclick={() => (colMenu = !colMenu)}
						>
							{$t('pipe.columns')} ▾
						</button>
						{#if colMenu}
							<!-- svelte-ignore a11y_click_events_have_key_events -->
							<!-- svelte-ignore a11y_no_static_element_interactions -->
							<div class="fixed inset-0 z-10" onclick={() => (colMenu = false)}></div>
							<div
								class="absolute right-0 z-20 mt-1 w-52 rounded-lg border border-neutral-200 bg-white p-1 shadow-lg"
							>
								{#each COLUMNS as col (col.key)}
									<label
										class="flex cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-sm hover:bg-neutral-50"
									>
										<input
											type="checkbox"
											checked={cols[col.key]}
											onchange={() => toggleCol(col.key)}
										/>
										{$t(col.labelKey)}
									</label>
								{/each}
							</div>
						{/if}
					</div>
					<button
						class="rounded-lg border border-neutral-300 px-3 py-1.5 text-sm transition hover:bg-neutral-100"
						onclick={() => importInput?.click()}
					>
						⬆ {$t('migrate.import')}
					</button>
					<button
						class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500"
						onclick={() => (templateModal = true)}
					>
						＋ {$t('modal.new_template')}
					</button>
				</div>
			</div>

			{#if templates.length === 0}
				<!-- État vide utile : le message seul laissait sans prise (audit UX) -->
				<div
					class="flex flex-col items-center gap-3 rounded-xl border border-dashed border-neutral-300 p-10 text-center"
				>
					<p class="text-sm text-neutral-400">{$t('templates.empty')}</p>
					<button
						class="rounded-lg bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition hover:bg-indigo-500"
						onclick={() => (templateModal = true)}
					>
						＋ {$t('modal.new_template')}
					</button>
				</div>
			{:else}
				<div class="overflow-x-auto rounded-xl border border-neutral-200 bg-white">
					<table class="w-full text-sm">
						<thead>
							<tr class="border-b border-neutral-100 text-left text-xs text-neutral-400 uppercase">
								<th class="px-4 py-2">{$t('pipe.col_name')}</th>
								{#if cols.created}<th class="px-4 py-2">{$t('pipe.col_created')}</th>{/if}
								{#if cols.updated}<th class="px-4 py-2">{$t('pipe.col_updated')}</th>{/if}
								{#if cols.status}<th class="px-4 py-2">{$t('pipe.col_status')}</th>{/if}
								{#if cols.last_exec}<th class="px-4 py-2">{$t('pipe.col_last_exec')}</th>{/if}
								{#if cols.total}<th class="px-4 py-2 text-right">{$t('pipe.col_total')}</th>{/if}
								{#if cols.ok}<th class="px-4 py-2 text-right">{$t('pipe.col_ok')}</th>{/if}
								{#if cols.ko}<th class="px-4 py-2 text-right">{$t('pipe.col_ko')}</th>{/if}
								{#if cols.version}<th class="px-4 py-2 text-right">{$t('pipe.col_version')}</th
									>{/if}
								<th class="px-4 py-2"></th>
							</tr>
						</thead>
						<tbody>
							{#each templates as template (template.id)}
								<tr class="group border-b border-neutral-50 hover:bg-neutral-50">
									<td class="px-4 py-2">
										<button
											class="flex items-center gap-1.5 text-left font-medium hover:underline"
											onclick={() => open(template)}
										>
											<span class="truncate">{template.name}</span>
											{#if template.published}
												<span
													class="shrink-0 rounded-full bg-emerald-100 px-1.5 text-xs font-medium text-emerald-700"
													title={$t('publish.badge')}
												>
													API
												</span>
											{/if}
										</button>
									</td>
									{#if cols.created}
										<td class="px-4 py-2 text-neutral-500">{fmtDate(template.created_at)}</td>
									{/if}
									{#if cols.updated}
										<td class="px-4 py-2 text-neutral-500">{fmtDate(template.updated_at)}</td>
									{/if}
									{#if cols.status}
										<td class="px-4 py-2">
											{#if template.current_version > 0}
												<span class="text-emerald-600">● {$t('pipe.executable')}</span>
											{:else}
												<span class="text-neutral-400">○ {$t('pipe.draft')}</span>
											{/if}
										</td>
									{/if}
									{#if cols.last_exec}
										<td class="px-4 py-2 text-neutral-500">
											{fmtDateTime(template.last_execution_at)}
										</td>
									{/if}
									{#if cols.total}
										<td class="px-4 py-2 text-right text-neutral-500"
											>{template.total_executions}</td
										>
									{/if}
									{#if cols.ok}
										<td class="px-4 py-2 text-right text-emerald-600">{template.success_count}</td>
									{/if}
									{#if cols.ko}
										<td
											class="px-4 py-2 text-right {template.error_count > 0
												? 'text-red-600'
												: 'text-neutral-400'}"
										>
											{template.error_count}
										</td>
									{/if}
									{#if cols.version}
										<td class="px-4 py-2 text-right">
											<a
												href="/studio/t/{template.id}"
												class="text-indigo-600 hover:underline"
												title={$t('pipe.versions_hint')}
												onclick={(e) => {
													e.preventDefault();
													open(template);
												}}
											>
												v{template.current_version}
											</a>
										</td>
									{/if}
									<td class="px-4 py-2">
										<div
											class="flex items-center justify-end gap-1 opacity-0 group-hover:opacity-100"
										>
											<button
												class="px-1 text-neutral-400 hover:text-neutral-700"
												title={$t('migrate.export')}
												onclick={() => exportTemplate(template)}>⬇</button
											>
											<button
												class="px-1 text-neutral-400 hover:text-neutral-700"
												title={$t('migrate.copy_to')}
												onclick={() => askCopyTemplate(template)}>⧉</button
											>
											<button
												class="px-1 text-neutral-300 hover:text-red-500"
												title={$t('common.delete')}
												onclick={() => removeTemplate(template)}>✕</button
											>
										</div>
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		{/if}
	</div>
</div>

<CreateProjectModal bind:open={projectModal} oncreated={onProjectCreated} />
<CreateTemplateModal bind:open={templateModal} projectId={selectedProject?.id} oncreated={open} />
<CopyProjectModal bind:open={copyProjectModal} project={projectToCopy} />
<CopyTemplateModal bind:open={copyTemplateModal} template={templateToCopy as unknown as Template} />

<input
	bind:this={importInput}
	type="file"
	accept="application/json,.json"
	class="hidden"
	onchange={onImportFile}
/>
