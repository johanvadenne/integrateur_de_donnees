/** Catalogue des modules de flux (studio). */

export type ModuleKind =
	| 'source'
	| 'target'
	| 'connection'
	| 'filter'
	| 'join'
	| 'transform'
	| 'script'
	| 'switch'
	| 'aggregate'
	| 'sort'
	| 'deduplicate'
	| 'if_else';

export type ModuleFamily = 'io' | 'transform' | 'control' | 'script';

/** Mode I/O du nœud Connexion (FT-06). */
export type ConnectionMode = 'read' | 'write';

/** Propagation de schéma déclarée (FT-11). */
export type SchemaOut = 'passthrough' | 'extend' | 'replace' | 'branch';

export type ModuleDef = {
	type: ModuleKind;
	label: string;
	description: string;
	accent: string;
	inputs: string[];
	outputs: string[];
	family: ModuleFamily;
	/** Onglets de config (shell). */
	tabs: string[];
	schemaOut: SchemaOut;
	/** Hauteur canvas indicative (sockets multiples). */
	height?: number;
	/** Masqué de la palette (compat graphes legacy). */
	legacy?: boolean;
};

export const MODULES: Record<ModuleKind, ModuleDef> = {
	source: {
		type: 'source',
		label: 'Source',
		description: 'Point d’entrée des données',
		accent: '#0f6e56',
		inputs: [],
		outputs: ['output'],
		family: 'io',
		tabs: ['Connexion', 'Champs', 'Test'],
		schemaOut: 'replace'
	},
	target: {
		type: 'target',
		label: 'Cible',
		description: 'Destination des données',
		accent: '#c45c26',
		inputs: ['input'],
		outputs: [],
		family: 'io',
		tabs: ['Connexion', 'Colonnes', 'Assignation', 'Test'],
		schemaOut: 'replace'
	},
	connection: {
		type: 'connection',
		label: 'Connexion',
		description: 'Lecture ou écriture via un connecteur',
		accent: '#0f6e56',
		inputs: [],
		outputs: ['output'],
		family: 'io',
		tabs: ['Connexion', 'Champs', 'Test'],
		schemaOut: 'replace',
		/** Hors palette : préférer Source / Cible ; conservé pour graphes existants. */
		legacy: true
	},
	filter: {
		type: 'filter',
		label: 'Filtre',
		description: 'Conserve les lignes selon une condition',
		accent: '#2f6fed',
		inputs: ['input'],
		outputs: ['output'],
		family: 'transform',
		tabs: ['Entrants', 'Filtre', 'Test'],
		schemaOut: 'passthrough'
	},
	join: {
		type: 'join',
		label: 'Jointure',
		description: 'Combine deux flux sur une clé',
		accent: '#7c3aed',
		inputs: ['left', 'right'],
		outputs: ['output'],
		family: 'transform',
		tabs: ['Entrants', 'Clés', 'Test'],
		schemaOut: 'extend',
		height: 128
	},
	transform: {
		type: 'transform',
		label: 'Transforme',
		description: 'Renomme, calcule ou reformate les champs',
		accent: '#0e7490',
		inputs: ['input'],
		outputs: ['output'],
		family: 'transform',
		tabs: ['Entrants', 'Variables', 'Test'],
		schemaOut: 'extend'
	},
	script: {
		type: 'script',
		label: 'Script',
		description: 'Logique personnalisée (sandbox)',
		accent: '#4b5563',
		inputs: ['input'],
		outputs: ['output'],
		family: 'script',
		tabs: ['Entrants', 'Code', 'Test'],
		schemaOut: 'replace'
	},
	switch: {
		type: 'switch',
		label: 'Switch',
		description: 'Aiguillage selon une valeur',
		accent: '#b45309',
		inputs: ['input'],
		outputs: ['default'],
		family: 'control',
		tabs: ['Entrants', 'Branches', 'Test'],
		schemaOut: 'branch',
		height: 128
	},
	aggregate: {
		type: 'aggregate',
		label: 'Agrégat',
		description: 'Regroupe et calcule des métriques',
		accent: '#0f766e',
		inputs: ['input'],
		outputs: ['output'],
		family: 'transform',
		tabs: ['Entrants', 'Métriques', 'Test'],
		schemaOut: 'replace'
	},
	sort: {
		type: 'sort',
		label: 'Tri',
		description: 'Ordonne les lignes',
		accent: '#1d4ed8',
		inputs: ['input'],
		outputs: ['output'],
		family: 'transform',
		tabs: ['Entrants', 'Tri', 'Test'],
		schemaOut: 'passthrough'
	},
	deduplicate: {
		type: 'deduplicate',
		label: 'Dédup',
		description: 'Supprime les doublons',
		accent: '#a16207',
		inputs: ['input'],
		outputs: ['output'],
		family: 'transform',
		tabs: ['Entrants', 'Clés', 'Test'],
		schemaOut: 'passthrough'
	},
	if_else: {
		type: 'if_else',
		label: 'Si/Sinon',
		description: 'Bifurcation selon une expression',
		accent: '#be123c',
		inputs: ['input'],
		outputs: ['true', 'false'],
		family: 'control',
		tabs: ['Entrants', 'Branches', 'Test'],
		schemaOut: 'branch',
		height: 128
	}
};

export const MODULE_LIST = Object.values(MODULES);

/** Entrées bibliothèque (hors legacy, ex. `connection`). */
export const PALETTE_MODULES = MODULE_LIST.filter((m) => !m.legacy);

const KIND_SET = new Set<string>(Object.keys(MODULES));

export function isModuleKind(type: string): type is ModuleKind {
	return KIND_SET.has(type);
}

export function moduleDef(type: string): ModuleDef {
	if (isModuleKind(type)) return MODULES[type];
	return MODULES.connection;
}

export function isIoModule(type: string): boolean {
	return type === 'source' || type === 'target' || type === 'connection';
}

/** `mode` (FT-06) ou `operation` legacy source/cible. */
export function connectionMode(config?: Record<string, unknown> | null): ConnectionMode {
	const raw = String(config?.mode ?? config?.operation ?? 'read')
		.trim()
		.toLowerCase();
	if (raw === 'write' || raw === 'target') return 'write';
	return 'read';
}

export function isReadOnlyNode(
	type: string,
	config?: Record<string, unknown> | null
): boolean {
	if (type === 'source') return true;
	if (type === 'connection') return connectionMode(config) === 'read';
	return false;
}

export function isWriteOnlyNode(
	type: string,
	config?: Record<string, unknown> | null
): boolean {
	if (type === 'target') return true;
	if (type === 'connection') return connectionMode(config) === 'write';
	return false;
}

export function connectionPorts(mode: ConnectionMode): { inputs: string[]; outputs: string[] } {
	return mode === 'write'
		? { inputs: ['input'], outputs: [] }
		: { inputs: [], outputs: ['output'] };
}

export function isProcessModule(type: string | null | undefined): boolean {
	return (
		type === 'filter' ||
		type === 'join' ||
		type === 'transform' ||
		type === 'script' ||
		type === 'switch' ||
		type === 'aggregate' ||
		type === 'sort' ||
		type === 'deduplicate' ||
		type === 'if_else'
	);
}

/** Ports de sortie switch : un par case + default. */
export function switchOutputPorts(cases: unknown): string[] {
	const n = Array.isArray(cases) ? cases.length : 0;
	const ports: string[] = [];
	for (let i = 0; i < n; i++) ports.push(`case_${i}`);
	ports.push('default');
	return ports;
}

/** Noms de feuilles sélectionnées (config `sheets`). */
export function normalizeSheetNames(sheets: unknown): string[] {
	if (!Array.isArray(sheets)) return [];
	return sheets
		.map((s) => String(s ?? '').trim())
		.filter((s) => s.length > 0);
}

/**
 * Ports de sortie xlsx multi-feuilles (≥ 2) : `sheet_0`…
 * Sinon `null` → port unique `output`.
 */
export function xlsxSheetOutputPorts(sheets: unknown): string[] | null {
	const names = normalizeSheetNames(sheets);
	if (names.length < 2) return null;
	return names.map((_, i) => `sheet_${i}`);
}

/** Sorties dynamiques d’un nœud lecture xlsx (source / connection read). */
export function ioReadOutputPorts(
	type: string,
	config?: Record<string, unknown> | null
): string[] | null {
	if (!isReadOnlyNode(type, config)) return null;
	const fmt = String(config?.format ?? '').toLowerCase();
	if (fmt !== 'xlsx' && fmt !== 'xls' && fmt !== 'ods') return null;
	return xlsxSheetOutputPorts(config?.sheets);
}

export function configTabLabel(type: ModuleKind): string {
	const tabs = moduleDef(type).tabs;
	return tabs[1] ?? 'Config';
}
