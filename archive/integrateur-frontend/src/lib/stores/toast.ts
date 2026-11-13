/** Toasts (T-110) : notifications UI éphémères. */

import { writable } from 'svelte/store';

export interface Toast {
	id: number;
	kind: 'success' | 'error' | 'info' | 'warning';
	text: string;
}

export const toasts = writable<Toast[]>([]);

let counter = 0;

export function toast(kind: Toast['kind'], text: string, durationMs = 3500) {
	const id = ++counter;
	toasts.update((list) => [...list, { id, kind, text }]);
	setTimeout(() => dismiss(id), durationMs);
}

export function dismiss(id: number) {
	toasts.update((list) => list.filter((item) => item.id !== id));
}
