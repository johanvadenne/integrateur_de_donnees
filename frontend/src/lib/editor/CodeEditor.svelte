<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import { EditorState } from '@codemirror/state';
	import { EditorView, keymap, placeholder as cmPlaceholder } from '@codemirror/view';
	import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
	import { javascript } from '@codemirror/lang-javascript';
	import { python } from '@codemirror/lang-python';
	import { defaultHighlightStyle, syntaxHighlighting } from '@codemirror/language';
	import { expressionLanguage } from './exprLang';

	let {
		value = $bindable(''),
		language = 'expression',
		placeholder = '',
		rows = 8,
		onchange,
		onblur
	}: {
		value?: string;
		language?: string;
		placeholder?: string;
		rows?: number;
		onchange?: (next: string) => void;
		onblur?: () => void;
	} = $props();

	let host: HTMLDivElement | null = $state(null);
	let view: EditorView | null = null;
	let syncing = false;
	let lastLang = '';

	function langExtensions(lang: string) {
		const l = lang.trim().toLowerCase();
		if (l === 'javascript' || l === 'js') {
			return [javascript()];
		}
		if (l === 'python' || l === 'py') {
			return [python()];
		}
		// expression mini-lang + rust DSL (même coloration légère)
		if (l === 'expression' || l === 'rust' || l === '') {
			return [expressionLanguage, syntaxHighlighting(defaultHighlightStyle)];
		}
		return [syntaxHighlighting(defaultHighlightStyle)];
	}

	function buildState(doc: string, lang: string) {
		return EditorState.create({
			doc,
			extensions: [
				history(),
				keymap.of([...defaultKeymap, ...historyKeymap]),
				EditorView.lineWrapping,
				cmPlaceholder(placeholder || ''),
				...langExtensions(lang),
				EditorView.updateListener.of((u) => {
					if (!u.docChanged || syncing) return;
					const next = u.state.doc.toString();
					value = next;
					onchange?.(next);
				}),
				EditorView.domEventHandlers({
					blur: () => {
						onblur?.();
						return false;
					},
					dragover: (e) => {
						e.preventDefault();
						return true;
					},
					drop: (e) => {
						e.preventDefault();
						const name = e.dataTransfer?.getData('text/plain')?.trim();
						if (!name || !view) return true;
						insertAtCursor(name);
						return true;
					}
				}),
				EditorView.theme({
					'&': {
						fontSize: '12px',
						minHeight: `${Math.max(rows, 4) * 1.35}em`,
						backgroundColor: 'color-mix(in oklab, Canvas 92%, CanvasText)'
					},
					'.cm-content': { caretColor: 'CanvasText' },
					'.cm-scroller': {
						fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
						color: 'CanvasText'
					},
					'.cm-gutters': {
						backgroundColor: 'transparent',
						border: 'none'
					}
				})
			]
		});
	}

	export function insertAtCursor(token: string) {
		if (!view) {
			value = value ? `${value}${token}` : token;
			onchange?.(value);
			return;
		}
		const { from, to } = view.state.selection.main;
		view.dispatch({
			changes: { from, to, insert: token },
			selection: { anchor: from + token.length }
		});
		view.focus();
	}

	function remount(lang: string) {
		if (!host) return;
		const doc = view?.state.doc.toString() ?? value;
		view?.destroy();
		view = new EditorView({
			state: buildState(doc, lang),
			parent: host
		});
		lastLang = lang;
	}

	onMount(() => {
		remount(language);
	});

	onDestroy(() => {
		view?.destroy();
		view = null;
	});

	$effect(() => {
		const lang = language;
		if (!view) return;
		if (lang !== lastLang) {
			remount(lang);
		}
	});

	$effect(() => {
		const doc = value;
		if (!view || syncing) return;
		const cur = view.state.doc.toString();
		if (cur === doc) return;
		syncing = true;
		view.dispatch({
			changes: { from: 0, to: view.state.doc.length, insert: doc }
		});
		syncing = false;
	});
</script>

<div class="cm-host" bind:this={host} role="textbox" aria-label="Éditeur de code"></div>

<style>
	.cm-host {
		border: 1px solid color-mix(in oklab, CanvasText 18%, transparent);
		border-radius: 6px;
		overflow: hidden;
	}
	.cm-host:focus-within {
		outline: 2px solid color-mix(in srgb, var(--accent, #0f6e56) 45%, transparent);
		outline-offset: 1px;
	}
	.cm-host :global(.cm-editor) {
		outline: none;
	}
</style>
