/** État UI Studio (sidebar) — survit à l’aller-retour éditeur de flux. */

export type StudioUiState = {
	branchId: string;
	projectId: string;
	folderId: string;
	expandedProjects: Record<string, boolean>;
	sidebarTab: 'projects' | 'connectors';
};

const KEY_PREFIX = 'borderflow.studio-ui.';

function key(environmentId: string): string {
	return `${KEY_PREFIX}${environmentId}`;
}

export function loadStudioUi(environmentId: string): StudioUiState | null {
	if (typeof sessionStorage === 'undefined' || !environmentId) return null;
	try {
		const raw = sessionStorage.getItem(key(environmentId));
		if (!raw) return null;
		const parsed = JSON.parse(raw) as Partial<StudioUiState>;
		return {
			branchId: typeof parsed.branchId === 'string' ? parsed.branchId : '',
			projectId: typeof parsed.projectId === 'string' ? parsed.projectId : '',
			folderId: typeof parsed.folderId === 'string' ? parsed.folderId : '',
			expandedProjects:
				parsed.expandedProjects && typeof parsed.expandedProjects === 'object'
					? parsed.expandedProjects
					: {},
			sidebarTab: parsed.sidebarTab === 'connectors' ? 'connectors' : 'projects'
		};
	} catch {
		sessionStorage.removeItem(key(environmentId));
		return null;
	}
}

export function saveStudioUi(environmentId: string, state: StudioUiState): void {
	if (typeof sessionStorage === 'undefined' || !environmentId) return;
	try {
		sessionStorage.setItem(key(environmentId), JSON.stringify(state));
	} catch {
		/* quota */
	}
}
