/** Prefs UI FT-12 — hauteurs / replis / rect agrandi (pas de secrets). */

export type ModuleEditorPrefs = {
	editBandHeight: number;
	previewBandHeight: number;
	editBandCollapsed: boolean;
	previewBandCollapsed: boolean;
	expandedRect: { x: number; y: number; w: number; h: number } | null;
};

export const DEFAULT_EDIT_H = 260;
export const DEFAULT_PREVIEW_H = 150;

function key(flowId: string): string {
	return `borderflow.module-editor.v2.${flowId}`;
}

export function loadModuleEditorPrefs(flowId: string): ModuleEditorPrefs {
	const fallback: ModuleEditorPrefs = {
		editBandHeight: DEFAULT_EDIT_H,
		previewBandHeight: DEFAULT_PREVIEW_H,
		editBandCollapsed: false,
		previewBandCollapsed: true,
		expandedRect: null
	};
	if (typeof sessionStorage === 'undefined' || !flowId) return fallback;
	try {
		const raw = sessionStorage.getItem(key(flowId));
		if (!raw) return fallback;
		const parsed = JSON.parse(raw) as Partial<ModuleEditorPrefs>;
		return {
			editBandHeight: Number(parsed.editBandHeight) || DEFAULT_EDIT_H,
			previewBandHeight: Number(parsed.previewBandHeight) || DEFAULT_PREVIEW_H,
			editBandCollapsed: Boolean(parsed.editBandCollapsed),
			previewBandCollapsed: Boolean(parsed.previewBandCollapsed),
			expandedRect:
				parsed.expandedRect &&
				typeof parsed.expandedRect === 'object' &&
				typeof parsed.expandedRect.x === 'number'
					? parsed.expandedRect
					: null
		};
	} catch {
		return fallback;
	}
}

export function saveModuleEditorPrefs(flowId: string, prefs: ModuleEditorPrefs): void {
	if (typeof sessionStorage === 'undefined' || !flowId) return;
	try {
		sessionStorage.setItem(key(flowId), JSON.stringify(prefs));
	} catch {
		/* quota / private mode */
	}
}

export function clampEditHeight(px: number, stageH: number): number {
	const max = Math.max(160, Math.floor(stageH * 0.55));
	return Math.min(max, Math.max(140, Math.round(px)));
}

export function clampPreviewHeight(px: number, stageH: number): number {
	const max = Math.max(120, Math.floor(stageH * 0.4));
	return Math.min(max, Math.max(100, Math.round(px)));
}
