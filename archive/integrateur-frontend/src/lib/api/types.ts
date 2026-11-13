/** Types des réponses de integrateur-api. */

export interface UserPublic {
	id: string;
	email: string;
	display_name: string;
	avatar_url: string | null;
	locale: 'fr' | 'en';
	theme: 'light' | 'dark';
	created_at: string;
}

export interface TokenResponse {
	access_token: string;
	refresh_token: string;
	token_type: string;
	expires_in: number;
	user: UserPublic;
}

export interface Organization {
	id: string;
	name: string;
	slug: string;
	owner_id: string;
	/** Logo personnalisé (data URL) — retour test. */
	logo?: string | null;
	created_at: string;
}

export interface Workspace {
	id: string;
	name: string;
	slug: string;
	organization_id: string;
	/** Couleur d'identification (#rrggbb) — retour test. */
	color?: string | null;
	created_at: string;
}

export interface Project {
	id: string;
	name: string;
	description: string | null;
	workspace_id: string;
	tags: string[];
	created_at: string;
	updated_at: string;
}

export interface Template {
	id: string;
	name: string;
	description: string | null;
	project_id: string;
	owner_id: string | null;
	current_version: number;
	tags: string[];
	/** Publié sur l'API (webhook actif) — retour test. */
	published?: boolean;
	created_at: string;
	updated_at: string;
}

export interface TemplateVersion {
	id: string;
	template_id: string;
	version_number: number;
	content: unknown;
	commit_message: string | null;
	created_at: string;
}

export interface Execution {
	id: string;
	template_id: string;
	version_number: number | null;
	status: 'queued' | 'running' | 'success' | 'error' | 'cancelled';
	mode: 'dev' | 'prod';
	trigger_type: string;
	started_at: string | null;
	finished_at: string | null;
	duration_ms: number | null;
	rows_processed: number | null;
	error_message: string | null;
	created_at: string;
}

export interface ConnectionInfo {
	id: string;
	workspace_id: string;
	name: string;
	connector_type: string;
	config: Record<string, unknown>;
	capabilities: 'read' | 'write' | 'both';
	has_credentials: boolean;
	created_at: string;
	updated_at: string;
	/** Nombre de pipelines qui référencent cette connexion. */
	used_by_pipelines?: number;
	last_tested_at?: string | null;
	last_test_ok?: boolean | null;
}

export interface Plugin {
	id: string;
	workspace_id: string;
	name: string;
	version: string;
	plugin_type: string;
	interface: string;
	manifest: Record<string, unknown>;
	created_at: string;
}

export interface EffectiveSetting {
	value: unknown;
	source: string;
}

export type EffectiveSettings = Record<string, EffectiveSetting>;

export interface Member {
	user_id: string;
	email: string;
	display_name: string;
	role: string;
	joined_at: string;
}

/** Partage explicite d'un template (T-031). Additif au rôle workspace. */
export interface TemplateMember {
	user_id: string;
	email: string;
	display_name: string;
	permission: 'owner' | 'editor' | 'viewer';
}

export interface SessionInfo {
	id: string;
	ip: string | null;
	user_agent: string | null;
	created_at: string;
	expires_at: string;
}

export interface AuditEntry {
	id: string;
	user_id: string | null;
	user_email: string | null;
	action: string;
	resource_type: string;
	resource_id: string | null;
	details: Record<string, unknown>;
	created_at: string;
}

export interface Page<T> {
	items: T[];
	total: number;
	page: number;
	per_page: number;
}

export interface LogLine {
	ts?: number;
	type?: string;
	node_id?: string;
	level?: number;
	message?: string;
	error?: string;
	[key: string]: unknown;
}

export interface LogsResponse {
	lines: LogLine[];
	offset: number;
	count: number;
	total: number;
}
