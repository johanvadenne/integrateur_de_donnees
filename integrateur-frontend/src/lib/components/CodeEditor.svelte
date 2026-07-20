<script lang="ts">
	/**
	 * Éditeur de code CodeMirror 6 (T-090) : coloration JS/JSON, validation
	 * visuelle. Commit sur blur pour rester cohérent avec les autres champs de
	 * l'inspecteur (onchange). Instancié uniquement côté navigateur.
	 */
	import { EditorState } from '@codemirror/state';
	import { json } from '@codemirror/lang-json';
	import { javascript } from '@codemirror/lang-javascript';
	import { EditorView, basicSetup } from 'codemirror';

	let {
		value = '',
		language = 'javascript',
		placeholder = '',
		invalid = false,
		onCommit
	}: {
		value?: string;
		language?: 'javascript' | 'json';
		placeholder?: string;
		invalid?: boolean;
		onCommit: (value: string) => void;
	} = $props();

	let host = $state<HTMLDivElement | null>(null);
	let view: EditorView | null = null;

	// Commit débouncé : la mutation doit se faire hors du flush réactif de Svelte
	// (sinon state_unsafe_mutation) et pendant que le bon nœud est sélectionné.
	// Un setTimeout y parvient. Le reliquat éventuel est vidé après destruction.
	let commitTimer: ReturnType<typeof setTimeout> | null = null;
	let pending: string | null = null;

	function scheduleCommit(doc: string) {
		pending = doc;
		if (commitTimer) clearTimeout(commitTimer);
		commitTimer = setTimeout(() => {
			commitTimer = null;
			if (pending !== null) {
				const value = pending;
				pending = null;
				onCommit(value);
			}
		}, 250);
	}

	const langExtension = () => (language === 'json' ? json() : javascript());

	$effect(() => {
		const element = host;
		if (!element || view) return;
		view = new EditorView({
			parent: element,
			state: EditorState.create({
				doc: value,
				extensions: [
					basicSetup,
					langExtension(),
					EditorView.lineWrapping,
					EditorView.theme({
						'&': {
							fontSize: '11px',
							backgroundColor: 'var(--color-white)',
							color: 'var(--color-neutral-900)'
						},
						'.cm-content': {
							fontFamily: 'ui-monospace, monospace',
							caretColor: 'var(--color-neutral-900)'
						},
						'.cm-cursor': { borderLeftColor: 'var(--color-neutral-900)' },
						'.cm-gutters': {
							backgroundColor: 'var(--color-neutral-50)',
							color: 'var(--color-neutral-400)',
							border: 'none'
						},
						'.cm-activeLine': { backgroundColor: 'transparent' },
						'.cm-activeLineGutter': { backgroundColor: 'transparent' },
						'&.cm-focused': { outline: 'none' }
					}),
					EditorView.updateListener.of((update) => {
						if (update.docChanged) scheduleCommit(update.state.doc.toString());
					})
				]
			})
		});
		return () => {
			if (commitTimer) clearTimeout(commitTimer);
			const leftover = pending;
			pending = null;
			view?.destroy();
			view = null;
			// Vider hors du flush en cours (téardown) ; le nœud parent est figé
			// par {#key} donc onCommit reste lié au bon nœud.
			if (leftover !== null) setTimeout(() => onCommit(leftover), 0);
		};
	});

	// Synchronise si la valeur change depuis l'extérieur (changement de nœud,
	// undo/redo) sans écraser une frappe en cours (éditeur focalisé).
	$effect(() => {
		const next = value;
		if (!view || view.hasFocus) return;
		if (view.state.doc.toString() !== next) {
			view.dispatch({
				changes: { from: 0, to: view.state.doc.length, insert: next }
			});
		}
	});
</script>

<div
	bind:this={host}
	class="cm-host overflow-hidden rounded-lg border {invalid
		? 'border-red-400'
		: 'border-neutral-200 focus-within:border-neutral-400'}"
	data-placeholder={placeholder}
></div>

<style>
	.cm-host :global(.cm-editor) {
		max-height: 220px;
	}
	.cm-host :global(.cm-scroller) {
		overflow: auto;
	}
</style>
