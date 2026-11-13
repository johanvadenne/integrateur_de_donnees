<script lang="ts">
	import { apiFetch } from '#lib/api/client.js';
	import type { BrowseResult, DirEntry } from '#lib/api/types.js';

	type Mode = 'connection' | 'host-dirs';

	type Props = {
		open: boolean;
		environmentId: string;
		mode: Mode;
		/** Requis si mode = connection */
		connectionId?: string;
		title?: string;
		/** Fichiers sélectionnables (sinon dossiers seulement pour host-dirs). */
		allowFiles?: boolean;
		onselect: (path: string) => void;
		onclose: () => void;
	};

	let {
		open,
		environmentId,
		mode,
		connectionId = '',
		title = 'Parcourir',
		allowFiles = true,
		onselect,
		onclose
	}: Props = $props();

	let childrenByPath = $state<Record<string, DirEntry[]>>({});
	let absoluteByPath = $state<Record<string, string>>({});
	let expanded = $state<Record<string, boolean>>({});
	let loadingPath = $state<string | null>(null);
	let absoluteRoot = $state('');
	let typedPath = $state('');
	let error = $state<string | null>(null);
	let selectedPath = $state('');

	$effect(() => {
		if (open) {
			childrenByPath = {};
			absoluteByPath = {};
			expanded = { '': true };
			absoluteRoot = '';
			typedPath = '';
			selectedPath = '';
			error = null;
			void loadChildren('');
		}
	});

	async function loadChildren(path: string) {
		loadingPath = path;
		error = null;
		try {
			const q = encodeURIComponent(path);
			const result =
				mode === 'host-dirs'
					? await apiFetch<BrowseResult>(
							`/api/environments/${environmentId}/fs/browse?path=${q}`
						)
					: await apiFetch<BrowseResult>(
							`/api/environments/${environmentId}/connections/${connectionId}/browse?path=${q}`
						);
			if (result.absolute_path) {
				absoluteByPath = { ...absoluteByPath, [path]: result.absolute_path };
				if (path === '') absoluteRoot = result.absolute_path;
			}
			let entries = result.entries ?? [];
			if (mode === 'host-dirs' || !allowFiles) {
				entries = entries.filter((e) => e.is_dir);
			}
			entries = [...entries].sort((a, b) => {
				if (a.is_dir !== b.is_dir) return a.is_dir ? -1 : 1;
				return a.name.localeCompare(b.name, 'fr');
			});
			childrenByPath = { ...childrenByPath, [path]: entries };
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			childrenByPath = { ...childrenByPath, [path]: [] };
		} finally {
			loadingPath = null;
		}
	}

	async function toggleDir(entry: DirEntry) {
		const key = entry.path;
		if (!allowFiles) selectedPath = key;
		const next = !expanded[key];
		expanded = { ...expanded, [key]: next };
		if (next && !(key in childrenByPath)) {
			await loadChildren(key);
		}
	}

	function openEntry(entry: DirEntry) {
		if (entry.is_dir) {
			void toggleDir(entry);
			return;
		}
		if (!allowFiles) return;
		selectedPath = entry.path;
		typedPath = entry.path;
		onselect(entry.path);
		onclose();
	}

	function confirmCurrentDir() {
		const abs =
			absoluteByPath[selectedPath] ||
			(selectedPath
				? `${absoluteRoot.replace(/\/$/, '')}/${selectedPath}`
				: absoluteRoot) ||
			'.';
		onselect(abs);
		onclose();
	}

	function confirmTyped() {
		const value = typedPath.trim();
		if (!value) return;
		onselect(value);
		onclose();
	}

	function depthOf(path: string): number {
		if (!path) return 0;
		return path.split('/').filter(Boolean).length;
	}
</script>

{#if open}
	<div class="backdrop" role="presentation" onclick={onclose}></div>
	<div class="dialog" role="dialog" aria-label={title}>
		<header>
			<strong>{title}</strong>
			<button type="button" class="x" aria-label="Fermer" onclick={onclose}>×</button>
		</header>
		<p class="crumb">{absoluteRoot || '/'}</p>
		{#if error}
			<p class="err">{error}</p>
		{/if}
		<div class="tree" role="tree">
			{#snippet branch(path: string)}
				{#if loadingPath === path && !(path in childrenByPath)}
					<p class="muted pad" style:padding-left="{0.55 + depthOf(path) * 0.85}rem">
						Chargement…
					</p>
				{:else}
					{#each childrenByPath[path] ?? [] as entry (entry.path)}
						{@const depth = depthOf(entry.path)}
						<div
							class="row"
							class:dir={entry.is_dir}
							class:file={!entry.is_dir}
							class:picked={selectedPath === entry.path}
							role="treeitem"
							aria-selected={selectedPath === entry.path}
							aria-expanded={entry.is_dir ? !!expanded[entry.path] : undefined}
							style:padding-left="{0.55 + depth * 0.85}rem"
						>
							{#if entry.is_dir}
								<button
									type="button"
									class="twist"
									aria-label={expanded[entry.path] ? 'Replier' : 'Déplier'}
									onclick={() => toggleDir(entry)}
								>
									{expanded[entry.path] ? '▾' : '▸'}
								</button>
								<button type="button" class="name" onclick={() => toggleDir(entry)}>
									<span class="ico folder" aria-hidden="true">
										<svg viewBox="0 0 24 24"
											><path
												fill="currentColor"
												d="M10 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-8l-2-2z"
											/></svg
										>
									</span>
									{entry.name}
								</button>
							{:else}
								<span class="twist spacer"></span>
								<button type="button" class="name" onclick={() => openEntry(entry)}>
									<span class="ico file" aria-hidden="true">
										<svg viewBox="0 0 24 24"
											><path
												fill="currentColor"
												d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zm0 2.5L17.5 8H14zM8 13h8v2H8zm0 4h5v2H8z"
											/></svg
										>
									</span>
									{entry.name}
								</button>
							{/if}
						</div>
						{#if entry.is_dir && expanded[entry.path]}
							{@render branch(entry.path)}
						{/if}
					{/each}
					{#if (childrenByPath[path] ?? []).length === 0 && loadingPath !== path}
						<p class="empty pad" style:padding-left="{0.55 + depthOf(path) * 0.85}rem">
							Aucun élément
						</p>
					{/if}
				{/if}
			{/snippet}
			{@render branch('')}
		</div>
		<footer>
			{#if allowFiles}
				<div class="typed">
					<input
						type="text"
						placeholder="Ou saisir le chemin…"
						bind:value={typedPath}
						onkeydown={(e) => {
							if (e.key === 'Enter') confirmTyped();
						}}
					/>
					<button type="button" class="primary" disabled={!typedPath.trim()} onclick={confirmTyped}
						>OK</button
					>
				</div>
			{:else}
				<button type="button" class="primary" onclick={confirmCurrentDir}
					>Choisir ce dossier</button
				>
			{/if}
			<button type="button" onclick={onclose}>Fermer</button>
		</footer>
	</div>
{/if}

<style>
	.backdrop {
		position: fixed;
		inset: 0;
		background: rgba(20, 32, 28, 0.35);
		z-index: 60;
	}

	.dialog {
		position: fixed;
		z-index: 61;
		top: 50%;
		left: 50%;
		transform: translate(-50%, -50%);
		width: min(30rem, calc(100vw - 2rem));
		max-height: min(34rem, calc(100vh - 2rem));
		display: grid;
		grid-template-rows: auto auto 1fr auto;
		gap: 0.55rem;
		padding: 0.9rem 1rem;
		border: 1px solid var(--line);
		border-radius: 14px;
		background: #fffdf8;
		box-shadow: var(--shadow);
	}

	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}

	.x {
		border: 0;
		background: transparent;
		font-size: 1.3rem;
		cursor: pointer;
		color: var(--ink-muted);
	}

	.crumb {
		margin: 0;
		font-size: 0.78rem;
		color: var(--ink-muted);
		word-break: break-all;
	}

	.err {
		margin: 0;
		color: var(--danger);
		font-size: 0.88rem;
	}

	.muted {
		color: var(--ink-muted);
		margin: 0;
		font-size: 0.85rem;
	}

	.tree {
		overflow: auto;
		border: 1px solid var(--line);
		border-radius: 10px;
		min-height: 12rem;
		background: white;
	}

	.row {
		display: flex;
		align-items: center;
		gap: 0.15rem;
		min-height: 2rem;
		border-bottom: 1px solid color-mix(in srgb, var(--line) 55%, transparent);
	}

	.row.picked {
		background: color-mix(in srgb, var(--accent) 12%, transparent);
	}

	.twist {
		border: 0;
		background: transparent;
		width: 1.35rem;
		height: 1.35rem;
		padding: 0;
		cursor: pointer;
		color: var(--ink-muted);
		font-size: 0.75rem;
		flex-shrink: 0;
	}

	.twist.spacer {
		display: inline-block;
		visibility: hidden;
	}

	.name {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 0.4rem;
		border: 0;
		background: transparent;
		text-align: left;
		padding: 0.35rem 0.4rem 0.35rem 0;
		cursor: pointer;
		font: inherit;
		color: var(--ink);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.name:hover {
		color: var(--accent-hover, var(--accent));
	}

	.ico {
		width: 1.05rem;
		height: 1.05rem;
		flex-shrink: 0;
		display: inline-flex;
		color: var(--ink-muted);
	}

	.ico svg {
		width: 100%;
		height: 100%;
	}

	.ico.folder {
		color: var(--accent);
	}

	.empty {
		margin: 0;
		color: var(--ink-muted);
		font-size: 0.85rem;
	}

	.pad {
		padding-top: 0.55rem;
		padding-bottom: 0.55rem;
	}

	footer {
		display: flex;
		flex-wrap: wrap;
		gap: 0.45rem;
		justify-content: flex-end;
		align-items: center;
	}

	.typed {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.35rem;
		flex: 1 1 100%;
	}

	.typed input {
		border: 1px solid var(--line);
		border-radius: 10px;
		padding: 0.45rem 0.65rem;
		font: inherit;
		width: 100%;
		box-sizing: border-box;
	}

	footer button {
		border: 1px solid var(--line);
		border-radius: 999px;
		padding: 0.45rem 0.85rem;
		background: transparent;
		cursor: pointer;
	}

	.primary {
		border: 0 !important;
		background: var(--accent) !important;
		color: #f7fff9;
		font-weight: 600;
	}
</style>
