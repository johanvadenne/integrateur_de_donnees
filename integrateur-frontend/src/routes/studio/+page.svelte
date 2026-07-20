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

	let projects = $state<Project[]>([]);
	let selectedProject = $state<Project | null>(null);
	let templates = $state<Template[]>([]);
	let error = $state<string | null>(null);

	let projectModal = $state(false);
	let templateModal = $state(false);
	let copyProjectModal = $state(false);
	let copyTemplateModal = $state(false);
	let projectToCopy = $state<Project | null>(null);
	let templateToCopy = $state<Template | null>(null);
	let importInput = $state<HTMLInputElement | null>(null);

	async function loadProjects() {
		const ws = $currentWorkspace;
		if (!ws) return;
		const result = await api.get<Page<Project>>(`/api/workspaces/${ws.id}/projects?per_page=100`);
		projects = result.items;
		if (!selectedProject || !projects.some((p) => p.id === selectedProject?.id)) {
			selectedProject = projects[0] ?? null;
		}
	}

	async function loadTemplates() {
		if (!selectedProject) {
			templates = [];
			return;
		}
		const result = await api.get<Page<Template>>(
			`/api/projects/${selectedProject.id}/templates?per_page=100`
		);
		templates = result.items;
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

	function open(template: Template) {
		openTab({ id: template.id, name: template.name });
		goto(`/studio/t/${template.id}`);
	}

	async function removeTemplate(template: Template) {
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
	async function exportTemplate(template: Template) {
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

	function askCopyTemplate(template: Template) {
		templateToCopy = template;
		copyTemplateModal = true;
	}
</script>

<div class="flex h-full">
	<!-- Colonne projets -->
	<div class="flex w-60 shrink-0 flex-col border-r border-neutral-200 bg-white">
		<p class="px-3 pt-3 pb-1 text-xs font-medium tracking-wide text-neutral-400 uppercase">
			{$t('nav.projects')}
		</p>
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
						onclick={() => (selectedProject = project)}
					>
						{project.name}
					</button>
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
		<div class="border-t border-neutral-100 p-2">
			<!-- Bouton primaire : action de départ, doit se voir (retour test) -->
			<button
				class="w-full rounded-lg bg-indigo-600 px-2 py-2 text-sm font-medium text-white transition hover:bg-indigo-500"
				onclick={() => (projectModal = true)}
			>
				＋ {$t('modal.new_project')}
			</button>
		</div>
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
				<p
					class="rounded-xl border border-dashed border-neutral-300 p-10 text-center text-sm text-neutral-400"
				>
					{$t('templates.empty')}
				</p>
			{:else}
				<ul class="grid grid-cols-1 gap-2 sm:grid-cols-2 xl:grid-cols-3">
					{#each templates as template (template.id)}
						<li
							class="group flex items-center justify-between rounded-xl border border-neutral-200 bg-white px-4 py-3 transition hover:border-neutral-300"
						>
							<button class="min-w-0 flex-1 text-left" onclick={() => open(template)}>
								<p class="flex items-center gap-1.5 truncate text-sm font-medium">
									<span class="truncate">{template.name}</span>
									{#if template.published}
										<span
											class="shrink-0 rounded-full bg-emerald-100 px-1.5 text-[10px] font-medium text-emerald-700"
											title={$t('publish.badge')}
										>
											🌐 API
										</span>
									{/if}
								</p>
								<p class="text-xs text-neutral-400">
									v{template.current_version} · {new Date(template.updated_at).toLocaleDateString()}
								</p>
							</button>
							<div class="ml-2 hidden shrink-0 items-center gap-1 group-hover:flex">
								<button
									class="px-1 text-neutral-400 hover:text-neutral-700"
									title={$t('migrate.export')}
									onclick={() => exportTemplate(template)}
								>
									⬇
								</button>
								<button
									class="px-1 text-neutral-400 hover:text-neutral-700"
									title={$t('migrate.copy_to')}
									onclick={() => askCopyTemplate(template)}
								>
									⧉
								</button>
								<button
									class="px-1 text-neutral-300 hover:text-red-500"
									title={$t('common.delete')}
									onclick={() => removeTemplate(template)}
								>
									✕
								</button>
							</div>
						</li>
					{/each}
				</ul>
			{/if}
		{/if}
	</div>
</div>

<CreateProjectModal bind:open={projectModal} oncreated={onProjectCreated} />
<CreateTemplateModal bind:open={templateModal} projectId={selectedProject?.id} oncreated={open} />
<CopyProjectModal bind:open={copyProjectModal} project={projectToCopy} />
<CopyTemplateModal bind:open={copyTemplateModal} template={templateToCopy} />

<input
	bind:this={importInput}
	type="file"
	accept="application/json,.json"
	class="hidden"
	onchange={onImportFile}
/>
