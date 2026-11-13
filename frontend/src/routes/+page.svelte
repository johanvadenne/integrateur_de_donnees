<script lang="ts">
	import { goto, preloadCode } from '$app/navigation';
	import { onMount } from 'svelte';

	import { apiFetch } from '#lib/api/client.js';
	import type {
		BranchNode,
		Connection,
		EnvironmentTree,
		Flow,
		FolderNode,
		ProjectNode
	} from '#lib/api/types.js';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import ConnectionsSection from '#lib/components/ConnectionsSection.svelte';
	import { user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';
	import { cacheFlow, openFlows, warmFlowEditor } from '#lib/stores/openFlows.js';
	import { loadStudioUi, saveStudioUi } from '#lib/stores/studioUi.js';

	type SidebarTab = 'projects' | 'connectors';

	type ModalKind =
		| 'branch'
		| 'project'
		| 'folder'
		| 'flow'
		| 'rename-project'
		| 'rename-folder'
		| 'rename-flow'
		| null;
	type MenuTarget =
		| { type: 'project'; id: string; name: string }
		| { type: 'folder'; id: string; name: string }
		| { type: 'flow'; id: string; name: string; folderId: string }
		| null;

	type ConfirmState = {
		title: string;
		message: string;
		confirmLabel: string;
		action: () => Promise<void>;
	} | null;

	let tree = $state<EnvironmentTree | null>(null);
	let error = $state<string | null>(null);
	let selectedBranchId = $state('');
	let selectedProjectId = $state('');
	let selectedFolderId = $state('');
	let expandedProjects = $state<Record<string, boolean>>({});
	let folderFlows = $state<Flow[]>([]);
	let flowsBusy = $state(false);

	let modal = $state<ModalKind>(null);
	let modalName = $state('');
	let modalDescription = $state('');
	let modalError = $state<string | null>(null);
	let modalBusy = $state(false);
	let renameTargetId = $state('');
	let folderParentProjectId = $state('');
	let flowParentFolderId = $state('');

	let menu = $state<MenuTarget>(null);
	let menuPos = $state({ top: 0, left: 0 });
	let confirmDialog = $state<ConfirmState>(null);
	let confirmBusy = $state(false);
	let sidebarTab = $state<SidebarTab>('projects');
	let connections = $state<Connection[]>([]);
	let selectedConnectionId = $state<string | null>(null);
	let connectorsCreateOpen = $state(false);

	const CREATE_VALUE = '__create_branch__';
	const selectedConnection = $derived(
		connections.find((c) => c.id === selectedConnectionId) ?? null
	);

	const selectedBranch = $derived(
		tree?.branches.find((b) => b.id === selectedBranchId) ?? null
	);
	const projects = $derived(selectedBranch?.projects ?? []);
	const selectedProject = $derived(
		projects.find((p) => p.id === selectedProjectId) ?? null
	);
	const selectedFolder = $derived(
		selectedProject?.folders.find((f) => f.id === selectedFolderId) ?? null
	);

	function formatDate(value: string): string {
		try {
			return new Date(value).toLocaleString('fr-FR', {
				dateStyle: 'medium',
				timeStyle: 'short'
			});
		} catch {
			return value;
		}
	}

	onMount(() => {
		if (!$user) {
			goto('/login');
			return;
		}
		if (!$environment) {
			goto('/onboarding');
			return;
		}
		restoreStudioUi();
		void (async () => {
			await loadTree();
			await loadConnections();
			void warmFlowEditor();
		})();
		const onDocClick = () => {
			menu = null;
		};
		window.addEventListener('click', onDocClick);
		return () => window.removeEventListener('click', onDocClick);
	});

	function restoreStudioUi() {
		if (!$environment) return;
		const saved = loadStudioUi($environment.id);
		if (!saved) return;
		selectedBranchId = saved.branchId;
		selectedProjectId = saved.projectId;
		selectedFolderId = saved.folderId;
		expandedProjects = { ...saved.expandedProjects };
		sidebarTab = saved.sidebarTab;
	}

	function persistStudioUi() {
		if (!$environment) return;
		saveStudioUi($environment.id, {
			branchId: selectedBranchId,
			projectId: selectedProjectId,
			folderId: selectedFolderId,
			expandedProjects,
			sidebarTab
		});
	}

	function pickBranch(branches: BranchNode[], preferBranchId?: string) {
		const branch =
			branches.find((b) => b.id === preferBranchId) ??
			branches.find((b) => b.id === selectedBranchId) ??
			branches[0] ??
			null;
		selectedBranchId = branch?.id ?? '';
		return branch;
	}

	function applySelection(
		branches: BranchNode[],
		opts?: { preferBranchId?: string; preferProjectId?: string; selectProject?: boolean }
	) {
		const branch = pickBranch(branches, opts?.preferBranchId);
		const preferProject = opts?.preferProjectId ?? selectedProjectId;
		if (preferProject && branch?.projects.some((p) => p.id === preferProject)) {
			selectedProjectId = preferProject;
		} else if (opts?.selectProject) {
			selectedProjectId = branch?.projects[0]?.id ?? '';
		} else if (!branch?.projects.some((p) => p.id === selectedProjectId)) {
			selectedProjectId = '';
			selectedFolderId = '';
		}
		if (selectedFolderId) {
			const project = branch?.projects.find((p) => p.id === selectedProjectId);
			if (!project?.folders.some((f) => f.id === selectedFolderId)) {
				selectedFolderId = '';
			}
		}
	}

	async function loadTree(preferBranchId?: string, preferProjectId?: string) {
		if (!$environment) return;
		error = null;
		try {
			tree = await apiFetch<EnvironmentTree>(`/api/environments/${$environment.id}/tree`);
			applySelection(tree.branches, {
				preferBranchId: preferBranchId ?? selectedBranchId,
				preferProjectId: preferProjectId ?? (selectedProjectId || undefined)
			});
			persistStudioUi();
			if (selectedFolderId) {
				await loadFolderFlows(selectedFolderId);
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function loadConnections() {
		if (!$environment) return;
		try {
			connections = await apiFetch<Connection[]>(
				`/api/environments/${$environment.id}/connections`
			);
		} catch {
			connections = [];
		}
	}

	function openConnectorsTab(create = false) {
		sidebarTab = 'connectors';
		connectorsCreateOpen = create;
		menu = null;
		persistStudioUi();
	}

	function onBranchChange(event: Event) {
		const select = event.currentTarget as HTMLSelectElement;
		const value = select.value;
		if (value === CREATE_VALUE) {
			select.value = selectedBranchId;
			openModal('branch');
			return;
		}
		selectedBranchId = value;
		selectedProjectId = '';
		selectedFolderId = '';
		folderFlows = [];
		persistStudioUi();
	}

	function openModal(kind: Exclude<ModalKind, null>, currentName = '', description = '') {
		if (kind === 'branch' && tree?.role !== 'admin') {
			error = 'Seul un administrateur peut créer une branche.';
			return;
		}
		if (kind === 'project' && !selectedBranch?.can_write) return;
		if (kind === 'folder') {
			const parent =
				projects.find((p) => p.id === folderParentProjectId) ?? selectedProject;
			if (!parent?.can_write) return;
		}
		if (kind === 'flow') {
			const folderId = flowParentFolderId || selectedFolderId;
			const folder = selectedProject?.folders.find((f) => f.id === folderId);
			if (!folder?.can_write) return;
		}
		modal = kind;
		modalName = currentName;
		modalDescription = description;
		modalError = null;
	}

	function openCreateFolder(project: ProjectNode) {
		selectedProjectId = project.id;
		selectedFolderId = '';
		folderParentProjectId = project.id;
		expandedProjects = { ...expandedProjects, [project.id]: true };
		menu = null;
		persistStudioUi();
		openModal('folder');
	}

	function openCreateFlow(folder: FolderNode) {
		selectedFolderId = folder.id;
		flowParentFolderId = folder.id;
		menu = null;
		persistStudioUi();
		openModal('flow');
	}

	function closeModal() {
		modal = null;
		modalName = '';
		modalDescription = '';
		modalError = null;
		renameTargetId = '';
		folderParentProjectId = '';
		flowParentFolderId = '';
	}

	function modalTitle(): string {
		switch (modal) {
			case 'branch':
				return 'Nouvelle branche';
			case 'project':
				return 'Nouveau projet';
			case 'folder':
				return 'Nouveau dossier';
			case 'flow':
				return 'Nouveau flux';
			case 'rename-project':
				return 'Renommer le projet';
			case 'rename-folder':
				return 'Renommer le dossier';
			case 'rename-flow':
				return 'Renommer le flux';
			default:
				return '';
		}
	}

	function modalLead(): string {
		switch (modal) {
			case 'branch':
				return 'La branche regroupera vos projets.';
			case 'project':
				return 'Le projet appartiendra à la branche sélectionnée.';
			case 'folder':
				return 'Le dossier appartiendra au projet sélectionné.';
			case 'flow':
				return 'Le flux appartiendra au dossier sélectionné.';
			default:
				return '';
		}
	}

	function openFlow(flow: Flow | { id: string; name: string }) {
		openFlows.open(flow);
		if ('graph' in flow) {
			cacheFlow(flow);
		}
		void warmFlowEditor();
		void preloadCode('/flows/[id]');
		persistStudioUi();
		void goto(`/flows/${flow.id}`);
	}

	async function loadFolderFlows(folderId: string) {
		flowsBusy = true;
		try {
			folderFlows = await apiFetch<Flow[]>(`/api/folders/${folderId}/flows`);
			for (const flow of folderFlows) {
				cacheFlow(flow);
			}
			if (folderFlows.length > 0) {
				void warmFlowEditor();
				void preloadCode('/flows/[id]');
			}
		} catch (e) {
			folderFlows = [];
			error = e instanceof Error ? e.message : String(e);
		} finally {
			flowsBusy = false;
		}
	}

	async function submitModal(event: SubmitEvent) {
		event.preventDefault();
		if (!$environment || !modal) return;
		modalBusy = true;
		modalError = null;
		const name = modalName.trim();
		try {
			if (modal === 'branch') {
				const created = await apiFetch<{ id: string }>(
					`/api/environments/${$environment.id}/branches`,
					{ method: 'POST', body: JSON.stringify({ name }) }
				);
				closeModal();
				await loadTree(created.id);
			} else if (modal === 'project' && selectedBranch) {
				const created = await apiFetch<{ id: string }>(
					`/api/branches/${selectedBranch.id}/projects`,
					{
						method: 'POST',
						body: JSON.stringify({
							name,
							description: modalDescription.trim()
						})
					}
				);
				closeModal();
				expandedProjects = { ...expandedProjects, [created.id]: true };
				selectedFolderId = '';
				await loadTree(selectedBranch.id, created.id);
			} else if (modal === 'folder') {
				const parentId = folderParentProjectId || selectedProjectId;
				if (!parentId) throw new Error('Projet parent manquant');
				const created = await apiFetch<{ id: string }>(
					`/api/projects/${parentId}/folders`,
					{
						method: 'POST',
						body: JSON.stringify({
							name,
							description: modalDescription.trim()
						})
					}
				);
				closeModal();
				expandedProjects = { ...expandedProjects, [parentId]: true };
				selectedProjectId = parentId;
				selectedFolderId = created.id;
				await loadTree(selectedBranchId, parentId);
			} else if (modal === 'rename-project') {
				await apiFetch(`/api/projects/${renameTargetId}`, {
					method: 'PUT',
					body: JSON.stringify({ name })
				});
				closeModal();
				await loadTree(selectedBranchId, renameTargetId);
			} else if (modal === 'rename-folder') {
				await apiFetch(`/api/folders/${renameTargetId}`, {
					method: 'PUT',
					body: JSON.stringify({ name })
				});
				closeModal();
				await loadTree(selectedBranchId, selectedProjectId);
			} else if (modal === 'rename-flow') {
				await apiFetch(`/api/flows/${renameTargetId}`, {
					method: 'PUT',
					body: JSON.stringify({ name })
				});
				closeModal();
				if (selectedFolderId) await loadFolderFlows(selectedFolderId);
			} else if (modal === 'flow') {
				const folderId = flowParentFolderId || selectedFolderId;
				if (!folderId) throw new Error('Dossier parent manquant');
				const created = await apiFetch<Flow>(`/api/folders/${folderId}/flows`, {
					method: 'POST',
					body: JSON.stringify({
						name,
						description: modalDescription.trim()
					})
				});
				closeModal();
				selectedFolderId = folderId;
				await loadFolderFlows(folderId);
				openFlow(created);
			}
		} catch (e) {
			modalError = e instanceof Error ? e.message : String(e);
		} finally {
			modalBusy = false;
		}
	}

	function placeMenu(event: MouseEvent, itemCount = 2) {
		const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
		const menuWidth = 180;
		const menuHeight = itemCount * 40 + 8;
		let left = rect.right - menuWidth;
		let top = rect.bottom + 4;
		if (left < 8) left = 8;
		if (top + menuHeight > window.innerHeight - 8) {
			top = rect.top - menuHeight - 4;
		}
		menuPos = { top, left };
	}

	function toggleProjectMenu(event: MouseEvent, project: ProjectNode) {
		event.stopPropagation();
		if (menu?.type === 'project' && menu.id === project.id) {
			menu = null;
			return;
		}
		placeMenu(event, 3);
		menu = { type: 'project', id: project.id, name: project.name };
	}

	function toggleFolderMenu(event: MouseEvent, folder: FolderNode) {
		event.stopPropagation();
		if (menu?.type === 'folder' && menu.id === folder.id) {
			menu = null;
			return;
		}
		placeMenu(event, 3);
		menu = { type: 'folder', id: folder.id, name: folder.name };
	}

	function startCreateFolderFromMenu() {
		const current = menu;
		if (!current || current.type !== 'project') return;
		const project = projects.find((p) => p.id === current.id);
		if (!project) return;
		openCreateFolder(project);
	}

	function startCreateFlowFromMenu() {
		const current = menu;
		if (!current || current.type !== 'folder') return;
		const folder = selectedProject?.folders.find((f) => f.id === current.id)
			?? projects.flatMap((p) => p.folders).find((f) => f.id === current.id);
		if (!folder) return;
		const project =
			projects.find((p) => p.folders.some((f) => f.id === folder.id)) ?? selectedProject;
		if (project) {
			selectedProjectId = project.id;
			expandedProjects = { ...expandedProjects, [project.id]: true };
		}
		openCreateFlow(folder);
	}

	function startRename() {
		if (!menu) return;
		renameTargetId = menu.id;
		const kind =
			menu.type === 'project'
				? 'rename-project'
				: menu.type === 'folder'
					? 'rename-folder'
					: 'rename-flow';
		openModal(kind, menu.name);
		menu = null;
	}

	function askConfirm(state: ConfirmState) {
		confirmDialog = state;
	}

	async function runConfirm() {
		if (!confirmDialog) return;
		confirmBusy = true;
		try {
			await confirmDialog.action();
			confirmDialog = null;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			confirmDialog = null;
		} finally {
			confirmBusy = false;
		}
	}

	function removeTarget() {
		if (!menu) return;
		const target = menu;
		menu = null;
		const label =
			target.type === 'project' ? 'projet' : target.type === 'folder' ? 'dossier' : 'flux';
		askConfirm({
			title: `Supprimer le ${label}`,
			message: `Supprimer « ${target.name} » ? Cette action est définitive.`,
			confirmLabel: 'Supprimer',
			action: async () => {
				if (target.type === 'flow') {
					await apiFetch(`/api/flows/${target.id}`, { method: 'DELETE' });
					await loadFolderFlows(target.folderId);
					return;
				}
				const path =
					target.type === 'project'
						? `/api/projects/${target.id}`
						: `/api/folders/${target.id}`;
				await apiFetch(path, { method: 'DELETE' });
				if (target.type === 'folder' && selectedFolderId === target.id) {
					selectedFolderId = '';
					folderFlows = [];
				}
				const preferProject =
					target.type === 'project' && selectedProjectId === target.id
						? undefined
						: selectedProjectId;
				await loadTree(selectedBranchId, preferProject);
			}
		});
	}

	function toggleFlowMenu(event: MouseEvent, flow: Flow) {
		event.stopPropagation();
		if (menu?.type === 'flow' && menu.id === flow.id) {
			menu = null;
			return;
		}
		placeMenu(event, 4);
		menu = { type: 'flow', id: flow.id, name: flow.name, folderId: flow.folder_id };
	}

	function uniqueCopyName(base: string, existing: string[]): string {
		const names = new Set(existing.map((n) => n.toLowerCase()));
		const stem = base.trim() || 'Flux';
		let candidate = `${stem} (copie)`;
		let i = 2;
		while (names.has(candidate.toLowerCase())) {
			candidate = `${stem} (copie ${i})`;
			i += 1;
		}
		return candidate;
	}

	async function duplicateFlowFromMenu() {
		if (!menu || menu.type !== 'flow') return;
		const target = menu;
		menu = null;
		error = null;
		try {
			const source = await apiFetch<Flow>(`/api/flows/${target.id}`);
			const existing = folderFlows
				.filter((f) => f.folder_id === target.folderId)
				.map((f) => f.name);
			const created = await apiFetch<Flow>(`/api/folders/${target.folderId}/flows`, {
				method: 'POST',
				body: JSON.stringify({
					name: uniqueCopyName(source.name, existing),
					description: source.description,
					graph: source.graph
				})
			});
			await loadFolderFlows(target.folderId);
			openFlow({ id: created.id, name: created.name });
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	function selectProject(project: ProjectNode) {
		sidebarTab = 'projects';
		selectedProjectId = project.id;
		selectedFolderId = '';
		folderFlows = [];
		menu = null;
		persistStudioUi();
	}

	function toggleExpand(event: MouseEvent, projectId: string) {
		event.stopPropagation();
		expandedProjects = {
			...expandedProjects,
			[projectId]: !expandedProjects[projectId]
		};
		persistStudioUi();
	}

	function selectFolder(project: ProjectNode, folder: FolderNode) {
		sidebarTab = 'projects';
		selectedProjectId = project.id;
		selectedFolderId = folder.id;
		expandedProjects = { ...expandedProjects, [project.id]: true };
		menu = null;
		persistStudioUi();
		void loadFolderFlows(folder.id);
	}

</script>

{#if $user && $environment}
	<div class="app">
		{#if error}
			<p class="banner-error" role="alert">{error}</p>
		{/if}

		<div class="workspace">
			<aside class="sidebar">
				<div class="sidebar-top">
					<label class="branch-select">
						<span>Branche</span>
						<select value={selectedBranchId} onchange={onBranchChange}>
							{#if !tree || tree.branches.length === 0}
								<option value="">Aucune branche</option>
							{/if}
							{#each tree?.branches ?? [] as branch}
								<option value={branch.id}>{branch.name}</option>
							{/each}
							{#if tree?.role === 'admin'}
								<option value={CREATE_VALUE}>＋ Créer une branche…</option>
							{/if}
						</select>
					</label>

					<div class="sidebar-tabs" role="tablist" aria-label="Navigation latérale">
						<button
							type="button"
							role="tab"
							aria-selected={sidebarTab === 'projects'}
							class:active={sidebarTab === 'projects'}
							onclick={() => {
								sidebarTab = 'projects';
								persistStudioUi();
							}}
						>
							Projets
						</button>
						<button
							type="button"
							role="tab"
							aria-selected={sidebarTab === 'connectors'}
							class:active={sidebarTab === 'connectors'}
							onclick={() => openConnectorsTab(false)}
						>
							Connecteurs
						</button>
					</div>

					{#if sidebarTab === 'projects'}
						<div class="sidebar-head">
							<h2>Projets</h2>
							{#if selectedBranch?.can_write}
								<button
									type="button"
									class="add"
									onclick={() => openModal('project')}
									title="Nouveau projet"
									aria-label="Nouveau projet">+</button
								>
							{/if}
						</div>
					{:else}
						<div class="sidebar-head">
							<h2>Connecteurs</h2>
							<button
								type="button"
								class="add"
								onclick={() => openConnectorsTab(true)}
								title="Nouvelle connexion"
								aria-label="Nouvelle connexion">+</button
							>
						</div>
					{/if}
				</div>

				<div class="sidebar-body">
					{#if sidebarTab === 'connectors'}
						{#if connections.length === 0}
							<div class="empty-block">
								<p class="muted">Aucune connexion.</p>
								<button type="button" class="empty-cta" onclick={() => openConnectorsTab(true)}
									>Nouvelle connexion</button
								>
							</div>
						{:else}
							<ul class="connector-list">
								{#each connections as conn}
									<li>
										<button
											type="button"
											class="connector-btn"
											class:active={selectedConnectionId === conn.id}
											onclick={() => {
												selectedConnectionId = conn.id;
												sidebarTab = 'connectors';
											}}
										>
											<strong>{conn.name}</strong>
											<span>
												{#if conn.connector_type === 'file'}
													FICHIER · {conn.config.root_path ?? '—'}
												{:else}
													{conn.connector_type.toUpperCase()} · {conn.config.host}
												{/if}
											</span>
										</button>
									</li>
								{/each}
							</ul>
						{/if}
					{:else if !selectedBranch}
						<p class="muted">Sélectionnez une branche.</p>
					{:else if projects.length === 0}
						<p class="muted">Aucun projet dans cette branche.</p>
					{:else}
						<ul class="project-list">
							{#each projects as project}
								{@const open = expandedProjects[project.id] ?? false}
								<li class="project-item">
									<div class="project-row" class:active={project.id === selectedProjectId && !selectedFolderId}>
										<button
											type="button"
											class="chevron"
											aria-label={open ? 'Replier' : 'Déplier'}
											onclick={(e) => toggleExpand(e, project.id)}
										>
											{open ? '▾' : '▸'}
										</button>
										<button
											type="button"
											class="project-btn"
											onclick={() => selectProject(project)}
										>
											{project.name}
										</button>
										{#if project.can_write}
											<button
												type="button"
												class="dots"
												aria-label="Actions projet"
												onclick={(e) => toggleProjectMenu(e, project)}
											>
												⋯
											</button>
										{/if}
									</div>

									{#if open}
										<ul class="folder-list">
											{#each project.folders as folder}
												<li>
													<div
														class="folder-row"
														class:active={selectedFolderId === folder.id}
													>
														<button
															type="button"
															class="folder-btn"
															onclick={() => selectFolder(project, folder)}
														>
															{folder.name}
														</button>
														{#if folder.can_write}
															<button
																type="button"
																class="dots"
																aria-label="Actions dossier"
																onclick={(e) => toggleFolderMenu(e, folder)}
															>
																⋯
															</button>
														{/if}
													</div>
												</li>
											{/each}
										</ul>
									{/if}
								</li>
							{/each}
						</ul>
					{/if}
				</div>
			</aside>

			<section class="main">
				{#if sidebarTab === 'connectors' && $environment}
					<div class="detail-layout connectors-main">
						<div class="detail-body">
							<ConnectionsSection
								environmentId={$environment.id}
								startCreate={connectorsCreateOpen}
								selectedId={selectedConnectionId}
								onselect={(c) => {
									selectedConnectionId = c?.id ?? null;
								}}
								oncreated={async (c) => {
									await loadConnections();
									selectedConnectionId = c.id;
									connectorsCreateOpen = false;
								}}
							/>
						</div>
						{#if selectedConnection}
							<aside class="meta-panel">
								<h2>Connexion</h2>
								<dl>
									<div>
										<dt>Nom</dt>
										<dd>{selectedConnection.name}</dd>
									</div>
									<div>
										<dt>Type</dt>
										<dd>
											{selectedConnection.connector_type === 'file'
												? 'Fichier local'
												: selectedConnection.connector_type.toUpperCase()}
										</dd>
									</div>
									{#if selectedConnection.connector_type === 'file'}
										<div>
											<dt>Dossier racine</dt>
											<dd>{selectedConnection.config.root_path ?? '—'}</dd>
										</div>
									{:else}
										<div>
											<dt>Hôte</dt>
											<dd>
												{selectedConnection.config.host}:{selectedConnection.config.port ?? '—'}
											</dd>
										</div>
										<div>
											<dt>Identifiants</dt>
											<dd>
												{selectedConnection.has_credentials ? 'Configurés' : 'Absents'}
											</dd>
										</div>
									{/if}
								</dl>
							</aside>
						{/if}
					</div>
				{:else if selectedFolder && selectedProject}
					<div class="detail-layout">
						<div class="detail-body">
							<div class="main-head">
								<div>
									<p class="crumb">{selectedProject.name}</p>
									<h1>{selectedFolder.name}</h1>
								</div>
								{#if selectedFolder.can_write}
									<button type="button" onclick={() => openCreateFlow(selectedFolder)}
										>+ Flux</button
									>
								{/if}
							</div>
							{#if flowsBusy}
								<p class="muted">Chargement des flux…</p>
							{:else if folderFlows.length === 0}
								<p class="muted">Aucun flux. Créez-en un pour commencer.</p>
							{:else}
								<ul class="folder-cards">
									{#each folderFlows as flow}
										<li class="list-card" class:writeable={selectedFolder.can_write}>
											<button
												type="button"
												class="list-card-main"
												onclick={() => openFlow(flow)}
											>
												<strong
													>{flow.name}{#if flow.published}
														<span class="pub-tag" title="Publié">· publié</span
														>{/if}</strong
												>
												<span>
													{flow.description?.trim()
														? flow.description
														: 'Sans description'}
												</span>
											</button>
											{#if selectedFolder.can_write}
												<button
													type="button"
													class="dots"
													aria-label="Actions flux"
													onclick={(e) => toggleFlowMenu(e, flow)}
												>
													⋯
												</button>
											{/if}
										</li>
									{/each}
								</ul>
							{/if}
						</div>
						<aside class="meta-panel">
							<h2>Dossier</h2>
							<dl>
								<div>
									<dt>Description</dt>
									<dd>
										{selectedFolder.description?.trim()
											? selectedFolder.description
											: 'Aucune description'}
									</dd>
								</div>
								<div>
									<dt>Créé le</dt>
									<dd>{formatDate(selectedFolder.created_at)}</dd>
								</div>
								<div>
									<dt>Créé par</dt>
									<dd>{selectedFolder.created_by_name}</dd>
								</div>
								<div>
									<dt>Projet parent</dt>
									<dd>{selectedProject.name}</dd>
								</div>
								<div>
									<dt>Flux</dt>
									<dd>{folderFlows.length}</dd>
								</div>
							</dl>
						</aside>
					</div>
				{:else if selectedProject}
					<div class="detail-layout">
						<div class="detail-body">
							<div class="main-head">
								<h1>{selectedProject.name}</h1>
							</div>
							{#if selectedProject.folders.length === 0}
								<div class="empty-block">
									<p class="muted">Aucun dossier.</p>
									{#if selectedProject.can_write}
										<button
											type="button"
											class="empty-cta"
											onclick={() => openCreateFolder(selectedProject)}>+ Dossier</button
										>
									{/if}
								</div>
							{:else}
								<ul class="folder-cards">
									{#each selectedProject.folders as folder}
										<li class="list-card" class:writeable={folder.can_write}>
											<button
												type="button"
												class="list-card-main"
												onclick={() => selectFolder(selectedProject, folder)}
											>
												<strong>{folder.name}</strong>
												<span>
													{folder.description?.trim()
														? folder.description
														: 'Sans description'}
												</span>
											</button>
											{#if folder.can_write}
												<button
													type="button"
													class="dots"
													aria-label="Actions dossier"
													onclick={(e) => toggleFolderMenu(e, folder)}
												>
													⋯
												</button>
											{/if}
										</li>
									{/each}
								</ul>
							{/if}
						</div>
						<aside class="meta-panel">
							<h2>Projet</h2>
							<dl>
								<div>
									<dt>Description</dt>
									<dd>
										{selectedProject.description?.trim()
											? selectedProject.description
											: 'Aucune description'}
									</dd>
								</div>
								<div>
									<dt>Créé le</dt>
									<dd>{formatDate(selectedProject.created_at)}</dd>
								</div>
								<div>
									<dt>Créé par</dt>
									<dd>{selectedProject.created_by_name}</dd>
								</div>
								<div>
									<dt>Dossiers</dt>
									<dd>{selectedProject.folder_count}</dd>
								</div>
								<div>
									<dt>Flux</dt>
									<dd>{selectedProject.flow_count ?? 0}</dd>
								</div>
							</dl>
						</aside>
					</div>
				{:else}
					<div class="board">
						<div class="main-head">
							<div>
								<p class="crumb">{$environment.name}</p>
								<h1>Projets</h1>
							</div>
							{#if selectedBranch?.can_write}
								<button type="button" onclick={() => openModal('project')}>+ Projet</button>
							{/if}
						</div>
						{#if projects.length === 0}
							<p class="muted">Aucun projet sur cette branche.</p>
						{:else}
							<ul class="board-grid">
								{#each projects as project}
									<li>
										<button
											type="button"
											class="board-card"
											onclick={() => selectProject(project)}
										>
											<strong>{project.name}</strong>
											<span
												>{project.folder_count} dossier{project.folder_count === 1
													? ''
													: 's'} · {project.flow_count ?? 0} flux</span
											>
										</button>
									</li>
								{/each}
							</ul>
						{/if}
					</div>
				{/if}
			</section>
		</div>
	</div>

	{#if menu}
		<div
			class="menu floating"
			role="menu"
			style:top="{menuPos.top}px"
			style:left="{menuPos.left}px"
			onclick={(e) => e.stopPropagation()}
		>
			{#if menu.type === 'project'}
				<button type="button" role="menuitem" onclick={startCreateFolderFromMenu}
					>Créer un dossier</button
				>
			{/if}
			{#if menu.type === 'folder'}
				<button type="button" role="menuitem" onclick={startCreateFlowFromMenu}
					>Créer un flux</button
				>
			{/if}
			{#if menu.type === 'flow'}
				<button
					type="button"
					role="menuitem"
					onclick={() => {
						const target = menu;
						if (!target || target.type !== 'flow') return;
						menu = null;
						openFlow({ id: target.id, name: target.name });
					}}>Ouvrir</button
				>
				<button type="button" role="menuitem" onclick={() => void duplicateFlowFromMenu()}
					>Dupliquer</button
				>
			{/if}
			<button type="button" role="menuitem" onclick={startRename}>Renommer</button>
			<button type="button" role="menuitem" class="danger" onclick={removeTarget}
				>Supprimer</button
			>
		</div>
	{/if}

	<ConfirmDialog
		open={!!confirmDialog}
		title={confirmDialog?.title ?? ''}
		message={confirmDialog?.message ?? ''}
		confirmLabel={confirmBusy ? '…' : (confirmDialog?.confirmLabel ?? 'Confirmer')}
		danger
		onconfirm={() => {
			if (!confirmBusy) void runConfirm();
		}}
		oncancel={() => {
			if (!confirmBusy) confirmDialog = null;
		}}
	/>

	{#if modal}
		<div class="modal-backdrop" role="presentation" onclick={closeModal}>
			<div
				class="modal"
				role="dialog"
				aria-modal="true"
				aria-labelledby="modal-title"
				onclick={(e) => e.stopPropagation()}
			>
				<h2 id="modal-title">{modalTitle()}</h2>
				{#if modalLead()}
					<p class="modal-lead">{modalLead()}</p>
				{/if}
				<form onsubmit={submitModal}>
					<label>
						<span>Nom</span>
						<input type="text" required bind:value={modalName} autofocus />
					</label>
					{#if modal === 'project' || modal === 'folder' || modal === 'flow'}
						<label>
							<span>Description</span>
							<textarea
								rows="3"
								bind:value={modalDescription}
								placeholder="Optionnel"
							></textarea>
						</label>
					{/if}
					{#if modalError}
						<p class="error" role="alert">{modalError}</p>
					{/if}
					<div class="modal-actions">
						<button type="button" class="ghost" onclick={closeModal}>Annuler</button>
						<button type="submit" disabled={modalBusy}>
							{modalBusy
								? 'Enregistrement…'
								: modal?.startsWith('rename')
									? 'Enregistrer'
									: 'Créer'}
						</button>
					</div>
				</form>
			</div>
		</div>
	{/if}
{/if}

<style>
	.app {
		position: absolute;
		inset: 0;
		width: 100%;
		display: flex;
		flex-direction: column;
		overflow: hidden;
		background: var(--paper);
	}

	.main-head button,
	.modal-actions button {
		border: 1px solid var(--line);
		background: var(--surface);
		border-radius: 999px;
		padding: 0.5rem 0.9rem;
		cursor: pointer;
	}

	.ghost {
		background: transparent !important;
	}

	.banner-error {
		margin: 0;
		padding: 0.55rem 1.25rem;
		background: color-mix(in srgb, var(--danger) 12%, white);
		color: var(--danger);
	}

	.workspace {
		flex: 1;
		display: grid;
		grid-template-columns: minmax(15rem, 19rem) minmax(0, 1fr);
		min-height: 0;
		overflow: hidden;
	}

	.sidebar {
		border-right: 1px solid var(--line);
		background: color-mix(in srgb, var(--paper-deep) 55%, var(--surface));
		display: flex;
		flex-direction: column;
		min-height: 0;
		overflow: hidden;
		align-self: stretch;
	}

	.sidebar-top {
		flex: 0 0 auto;
		padding: 0.9rem 0.85rem 0.55rem;
		border-bottom: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
		display: grid;
		gap: 0.85rem;
	}

	.branch-select {
		display: grid;
		gap: 0.35rem;
		font-size: 0.78rem;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--ink-muted);
		font-weight: 600;
	}

	.branch-select select {
		width: 100%;
		border: 1px solid var(--line);
		border-radius: 10px;
		padding: 0.55rem 0.7rem;
		background: #fffdf8;
		color: var(--ink);
		text-transform: none;
		letter-spacing: normal;
		font-size: 0.95rem;
		font-weight: 500;
	}

	.sidebar-tabs {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.25rem;
		padding: 0.15rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: color-mix(in srgb, white 55%, transparent);
	}

	.sidebar-tabs button {
		border: 0;
		background: transparent;
		border-radius: 8px;
		padding: 0.45rem 0.35rem;
		cursor: pointer;
		font-size: 0.78rem;
		font-weight: 600;
		color: var(--ink-muted);
	}

	.sidebar-tabs button.active {
		background: #fffdf8;
		color: var(--ink);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 35%, var(--line));
	}

	.sidebar-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}

	.sidebar-head h2 {
		margin: 0;
		font-size: 0.78rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--ink-muted);
		font-weight: 600;
	}

	.add {
		width: 1.7rem;
		height: 1.7rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: #fffdf8;
		cursor: pointer;
		font-size: 1.1rem;
		line-height: 1;
		padding: 0;
	}

	.sidebar-body {
		flex: 1 1 auto;
		min-height: 0;
		overflow: auto;
		padding: 0.65rem 0.55rem 1.25rem;
	}

	.project-list,
	.folder-list {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.project-list {
		display: grid;
		gap: 0.2rem;
	}

	.project-row,
	.folder-row {
		display: grid;
		grid-template-columns: auto 1fr auto;
		align-items: center;
		border-radius: 10px;
	}

	.folder-row {
		grid-template-columns: 1fr auto;
		margin-left: 1.35rem;
	}

	.project-row.active,
	.folder-row.active {
		background: #fffdf8;
		box-shadow: inset 0 0 0 1px var(--accent);
	}

	.chevron {
		border: 0;
		background: transparent;
		width: 1.5rem;
		cursor: pointer;
		color: var(--ink-muted);
		padding: 0.4rem 0;
	}

	.project-btn,
	.folder-btn {
		text-align: left;
		border: 0;
		background: transparent;
		padding: 0.55rem 0.35rem;
		cursor: pointer;
		font-weight: 500;
		color: var(--ink);
		min-width: 0;
	}

	.folder-btn {
		font-weight: 400;
		font-size: 0.92rem;
		padding-left: 0.55rem;
	}

	.dots {
		border: 0;
		background: transparent;
		cursor: pointer;
		padding: 0.35rem 0.5rem;
		font-size: 1.15rem;
		line-height: 1;
		color: var(--ink-muted);
		border-radius: 8px;
	}

	.dots:hover {
		background: color-mix(in srgb, white 65%, transparent);
		color: var(--ink);
	}

	.menu.floating {
		position: fixed;
		z-index: 50;
		min-width: 9.5rem;
		display: grid;
		background: #fffdf8;
		border: 1px solid var(--line);
		border-radius: 10px;
		box-shadow: var(--shadow);
		overflow: hidden;
	}

	.menu button {
		border: 0;
		background: transparent;
		text-align: left;
		padding: 0.6rem 0.8rem;
		cursor: pointer;
	}

	.menu button:hover {
		background: var(--paper-deep);
	}

	.menu button.danger {
		color: var(--danger);
	}

	.main {
		padding: 0;
		overflow: hidden;
		min-height: 0;
		display: flex;
		flex-direction: column;
	}

	.detail-layout {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(14rem, 18rem);
		overflow: hidden;
	}

	.detail-body {
		padding: 1.5rem clamp(1rem, 3vw, 2rem);
		overflow: auto;
		min-width: 0;
	}

	.connector-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}

	.connector-btn {
		width: 100%;
		display: grid;
		gap: 0.15rem;
		text-align: left;
		border: 1px solid transparent;
		border-radius: 10px;
		background: transparent;
		padding: 0.55rem 0.65rem;
		cursor: pointer;
		color: var(--ink);
	}

	.connector-btn span {
		color: var(--ink-muted);
		font-size: 0.78rem;
	}

	.connector-btn:hover,
	.connector-btn.active {
		background: #fffdf8;
		border-color: var(--line);
	}

	.connectors-main .detail-body {
		padding-right: 0.5rem;
	}

	.meta-panel {
		border-left: 1px solid var(--line);
		background: color-mix(in srgb, var(--paper-deep) 40%, var(--surface));
		padding: 1.25rem 1rem;
		overflow: auto;
		min-height: 0;
	}

	.meta-panel h2 {
		margin: 0 0 1rem;
		font-family: var(--font-display);
		font-size: 1rem;
		letter-spacing: -0.02em;
	}

	.meta-panel dl {
		margin: 0;
		display: grid;
		gap: 0.95rem;
	}

	.meta-panel dt {
		margin: 0 0 0.2rem;
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--ink-muted);
		font-weight: 600;
	}

	.meta-panel dd {
		margin: 0;
		font-size: 0.95rem;
		line-height: 1.4;
		word-break: break-word;
	}

	.folder-cards {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.55rem;
	}

	.list-card {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		align-items: center;
		gap: 0.25rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: #fffdf8;
		padding: 0.55rem 0.55rem 0.55rem 0.85rem;
	}

	.list-card.writeable {
		grid-template-columns: minmax(0, 1fr) auto;
	}

	.list-card:hover {
		border-color: color-mix(in srgb, var(--accent) 35%, var(--line));
		background: color-mix(in srgb, var(--accent) 6%, #fffdf8);
	}

	.list-card-main {
		width: 100%;
		display: grid;
		gap: 0.25rem;
		text-align: left;
		border: 0;
		background: transparent;
		padding: 0.3rem 0.25rem;
		cursor: pointer;
	}

	.pub-tag {
		font-weight: 500;
		opacity: 0.7;
		font-size: 0.85em;
	}

	.list-card-main strong {
		font-size: 1rem;
	}

	.list-card-main span {
		color: var(--ink-muted);
		font-size: 0.88rem;
		line-height: 1.35;
	}

	.list-card .dots {
		margin-right: 0.15rem;
	}

	.main-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 1.25rem;
	}

	.crumb {
		margin: 0 0 0.2rem;
		color: var(--ink-muted);
		font-size: 0.88rem;
	}

	.main-head h1 {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.75rem;
		letter-spacing: -0.03em;
	}

	.muted {
		color: var(--ink-muted);
	}

	.empty-block {
		display: grid;
		gap: 0.65rem;
		padding: 0.35rem 0 0.5rem;
	}

	.empty-cta {
		justify-self: start;
		border: 1px solid var(--line);
		border-radius: 8px;
		padding: 0.4rem 0.75rem;
		background: #fffdf8;
		cursor: pointer;
		color: var(--ink);
		font: inherit;
		font-weight: 500;
	}

	.empty-cta:hover {
		border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
		color: var(--accent);
	}

	.board {
		padding: 1.25rem clamp(1rem, 2.5vw, 1.75rem);
		overflow: auto;
		min-height: 0;
		display: grid;
		align-content: start;
		gap: 1rem;
	}

	.board-grid {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
		gap: 0.75rem;
	}

	.board-card {
		display: grid;
		gap: 0.35rem;
		width: 100%;
		text-align: left;
		border: 1px solid var(--line);
		border-radius: 12px;
		padding: 1rem 1.05rem;
		background: #fffdf8;
		cursor: pointer;
		color: var(--ink);
		font: inherit;
		min-height: 5.5rem;
		align-content: start;
	}

	.board-card:hover {
		border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
	}

	.board-card strong {
		font-family: var(--font-display);
		font-size: 1.05rem;
		letter-spacing: -0.02em;
	}

	.board-card span {
		font-size: 0.82rem;
		color: var(--ink-muted);
	}

	.modal-backdrop {
		position: fixed;
		inset: 0;
		background: rgba(20, 32, 28, 0.45);
		display: grid;
		place-items: center;
		padding: 1rem;
		z-index: 60;
	}

	.modal {
		width: min(100%, 24rem);
		background: #fffdf8;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		padding: 1.35rem 1.25rem 1.2rem;
		box-shadow: var(--shadow);
	}

	.modal h2 {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.25rem;
		letter-spacing: -0.03em;
	}

	.modal-lead {
		margin: 0.35rem 0 1rem;
		color: var(--ink-muted);
		font-size: 0.92rem;
	}

	.modal form {
		display: grid;
		gap: 0.85rem;
	}

	.modal label {
		display: grid;
		gap: 0.35rem;
		font-size: 0.92rem;
		font-weight: 500;
	}

	.modal input,
	.modal textarea {
		border: 1px solid var(--line);
		border-radius: 10px;
		padding: 0.7rem 0.8rem;
		background: white;
		font: inherit;
		resize: vertical;
	}

	.modal-actions {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
	}

	.modal-actions button[type='submit'] {
		border: 0;
		background: var(--accent);
		color: #f7fff9;
		font-weight: 600;
	}

	.error {
		margin: 0;
		color: var(--danger);
		font-size: 0.9rem;
	}
</style>
