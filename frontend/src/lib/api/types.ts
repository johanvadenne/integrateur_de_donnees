export type UserPublic = {
	id: string;
	email: string;
	display_name: string;
};

export type TokenResponse = {
	access_token: string;
	refresh_token: string;
	token_type: string;
	expires_in: number;
	user: UserPublic;
};

export type ApiErrorBody = {
	message?: string;
};

export type Environment = {
	id: string;
	name: string;
	role: string;
};

export type FolderNode = {
	id: string;
	name: string;
	description: string;
	created_at: string;
	created_by_id: string;
	created_by_name: string;
	can_read: boolean;
	can_write: boolean;
};

export type FlowNodeKind =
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
	| 'if_else'
	| string;

export type FlowGraphNode = {
	id: string;
	type: FlowNodeKind;
	position?: { x: number; y: number };
	config?: Record<string, unknown>;
};

export type FlowGraphEdge = {
	source: string;
	target: string;
	source_port?: string;
	target_port?: string;
};

export type FlowGraphSettings = {
	/** Nombre max de lignes de logs conservées pour ce flux. */
	max_archived_logs?: number;
};

export type FlowGraph = {
	nodes: FlowGraphNode[];
	edges: FlowGraphEdge[];
	settings?: FlowGraphSettings;
};

export type Flow = {
	id: string;
	folder_id: string;
	name: string;
	description: string;
	graph: FlowGraph;
	published?: boolean;
	published_at?: string | null;
	published_version?: number | null;
	created_at: string;
	created_by_id: string;
	created_by_name: string;
	updated_at: string;
};

export type FlowVersion = {
	id: string;
	flow_id: string;
	version: number;
	graph: FlowGraph;
	message: string;
	created_at: string;
	created_by_id: string;
	created_by_name: string;
};

export type ProjectNode = {
	id: string;
	name: string;
	description: string;
	created_at: string;
	created_by_id: string;
	created_by_name: string;
	folder_count: number;
	flow_count: number;
	can_read: boolean;
	can_write: boolean;
	folders: FolderNode[];
};

export type BranchNode = {
	id: string;
	name: string;
	can_read: boolean;
	can_write: boolean;
	projects: ProjectNode[];
};

export type EnvironmentTree = {
	environment_id: string;
	role: string;
	branches: BranchNode[];
};

export type EnvMember = {
	user_id: string;
	email: string;
	display_name: string;
	role: string;
};

export type ResourceRef = {
	kind: 'branch' | 'project' | 'folder';
	id: string;
	name: string;
	path: string;
	child_count?: number;
	child_label?: string;
};

export type PermissionGrant = {
	user_id: string;
	kind: string;
	resource_id: string;
	resource_name: string;
	can_read: boolean;
	can_write: boolean;
};

export type ConnectionType =
	| 'ftp'
	| 'sftp'
	| 'file'
	| 's3'
	| 'gcs'
	| 'postgresql'
	| 'mysql'
	| 'sqlite'
	| 'sqlserver'
	| 'duckdb'
	| 'oracle'
	| 'snowflake'
	| 'bigquery'
	| 'mongodb'
	| 'redis'
	| 'elasticsearch'
	| 'http'
	| 'azure_blob'
	| 'azure_sql'
	| 'imap'
	| 'smtp';

export type Connection = {
	id: string;
	environment_id: string;
	name: string;
	connector_type: ConnectionType;
	config: {
		host?: string;
		port?: number;
		host_fingerprint?: string;
		allow_insecure_host_key?: boolean;
		allow_plaintext?: boolean;
		root_path?: string;
		database?: string;
		ssl?: string;
		db?: number;
		path?: string;
		base_url?: string;
		auth?: string;
		test_path?: string;
		api_key_header?: string;
		token_url?: string;
		client_id?: string;
		scope?: string;
		bucket?: string;
		region?: string;
		endpoint?: string;
		force_path_style?: boolean;
		service_name?: string;
		sid?: string;
		project_id?: string;
		account?: string;
		warehouse?: string;
		schema?: string;
		dataset?: string;
		authorize_url?: string;
		redirect_uri?: string;
	};
	has_credentials: boolean;
	created_by: string | null;
	created_at: string;
	updated_at: string;
	last_tested_at: string | null;
	last_test_ok: boolean | null;
};

export type ConnectionTestResult = {
	ok: boolean;
	message: string;
	duration_ms: number;
};

export type ConnectionReadResult = {
	ok: boolean;
	message: string;
	byte_length: number;
	preview: unknown;
};

/** @deprecated sync run — remplacé par RunAccepted + polling FT-07 */
export type FlowRunResult = {
	ok: boolean;
	message: string;
	rows_read: number;
	rows_written: number;
	steps: string[];
};

export type ExecutionStatus =
	| 'queued'
	| 'running'
	| 'succeeded'
	| 'failed'
	| 'cancelled';

export type ExecutionTrigger = 'manual' | 'api' | 'schedule' | 'webhook';

export type RunAccepted = {
	id: string;
	status: ExecutionStatus;
};

export type ExecutionListItem = {
	id: string;
	flow_id: string;
	flow_name: string;
	status: ExecutionStatus;
	trigger: ExecutionTrigger | string;
	started_at: string | null;
	finished_at: string | null;
	error_summary: string | null;
	created_by: string | null;
	created_by_name?: string | null;
	created_at: string;
};

export type ExecutionListResponse = {
	items: ExecutionListItem[];
	next_cursor: string | null;
};

export type SchemaDrift = {
	added: string[];
	removed: string[];
};

export type ExecutionDetail = ExecutionListItem & {
	environment_id: string;
	rows_read: number;
	rows_written: number;
	params: Record<string, unknown>;
	graph: FlowGraph;
	schema_drift?: SchemaDrift | null;
};

export type ExecutionLogEvent = {
	at: string;
	level: string;
	message: string;
};

export type ExecutionNodeLog = {
	node_id: string;
	node_type: string;
	label: string;
	status: string;
	events: ExecutionLogEvent[];
};

export type ExecutionLogsResponse = {
	execution_id: string;
	status: ExecutionStatus;
	error_summary: string | null;
	nodes: ExecutionNodeLog[];
};

export type NodeTestResult = {
	ok: boolean;
	message: string;
	preview?: {
		fields: string[];
		rows: string[][];
	} | null;
	schema_drift?: {
		added: string[];
		removed: string[];
	} | null;
};

export type DirEntry = {
	name: string;
	path: string;
	is_dir: boolean;
};

export type BrowseResult = {
	path: string;
	absolute_path?: string;
	entries: DirEntry[];
};
