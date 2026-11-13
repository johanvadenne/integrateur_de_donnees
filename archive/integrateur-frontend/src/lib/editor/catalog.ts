/**
 * Catalogue des types de nœuds (T-088) : catégories, ports et champs de
 * configuration. Doit refléter le registre du moteur
 * (integrateur-engine/src/nodes.rs).
 */

export interface FieldDef {
	key: string;
	label: string;
	kind: 'text' | 'number' | 'boolean' | 'textarea' | 'code' | 'json' | 'select';
	options?: string[];
	placeholder?: string;
}

export interface NodeTypeDef {
	type: string;
	label: string;
	category: string;
	inputs: string[];
	outputs: string[];
	fields: FieldDef[];
	/** Logo affiché sur le nœud (retour test) — repli : icône de catégorie. */
	icon?: string;
	/** Absent de la bibliothèque (les services sont regroupés sous « Connexion »). */
	hidden?: boolean;
}

export const CATEGORIES: Record<string, { label: string; color: string; icon: string }> = {
	source: { label: 'Sources', color: '#0ea5e9', icon: '⇥' },
	control: { label: 'Contrôle', color: '#f59e0b', icon: '⑂' },
	transform: { label: 'Transformation', color: '#8b5cf6', icon: '⚙' },
	parser: { label: 'Parsers', color: '#10b981', icon: '{}' },
	script: { label: 'Scripts', color: '#ec4899', icon: '𝒇' },
	destination: { label: 'Destinations', color: '#64748b', icon: '⤓' }
};

export const NODE_TYPES: NodeTypeDef[] = [
	// --- Sources ---
	{
		type: 'input/inline',
		label: 'Données inline',
		category: 'source',
		inputs: [],
		outputs: ['output'],
		fields: [{ key: 'rows', label: 'Lignes (tableau JSON)', kind: 'json' }]
	},
	{
		type: 'input/upstream',
		label: 'Entrée du parent',
		category: 'source',
		inputs: [],
		outputs: ['output'],
		fields: []
	},
	{
		type: 'connector/file_read',
		label: 'Lire un fichier',
		category: 'source',
		inputs: [],
		outputs: ['output'],
		fields: [
			{ key: 'path', label: 'Chemin (dans DATA_DIR)', kind: 'text', placeholder: 'in/data.csv' },
			{
				key: 'format',
				label: 'Format',
				kind: 'select',
				options: ['', 'csv', 'json', 'jsonl', 'xlsx']
			},
			{ key: 'delimiter', label: 'Délimiteur CSV', kind: 'text', placeholder: ',' }
		]
	},
	{
		type: 'connector/http_request',
		label: 'Requête HTTP',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'url', label: 'URL', kind: 'text', placeholder: 'https://…' },
			{
				key: 'method',
				label: 'Méthode',
				kind: 'select',
				options: ['GET', 'POST', 'PUT', 'PATCH', 'DELETE']
			},
			{ key: 'headers', label: 'Headers (JSON)', kind: 'json' },
			{ key: 'body', label: 'Body (JSON)', kind: 'json' }
		]
	},
	{
		type: 'connector/postgresql',
		label: 'PostgreSQL',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{ key: 'query', label: 'Requête SQL (read)', kind: 'textarea' },
			{ key: 'table', label: 'Table', kind: 'text' },
			{ key: 'mode', label: 'Mode (write)', kind: 'select', options: ['', 'insert', 'upsert'] },
			{ key: 'conflict_key', label: 'Clé de conflit (upsert)', kind: 'text' }
		]
	},
	{
		type: 'connector/mysql',
		label: 'MySQL / MariaDB',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{ key: 'query', label: 'Requête SQL (read)', kind: 'textarea' },
			{ key: 'table', label: 'Table', kind: 'text' },
			{ key: 'mode', label: 'Mode (write)', kind: 'select', options: ['', 'insert', 'upsert'] },
			{ key: 'conflict_key', label: 'Clé de conflit (upsert)', kind: 'text' }
		]
	},
	{
		type: 'connector/sqlite',
		label: 'SQLite',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{
				key: 'path',
				label: 'Fichier (dans DATA_DIR)',
				kind: 'text',
				placeholder: 'db/data.sqlite'
			},
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{ key: 'query', label: 'Requête SQL (read)', kind: 'textarea' },
			{ key: 'table', label: 'Table', kind: 'text' },
			{ key: 'mode', label: 'Mode (write)', kind: 'select', options: ['', 'insert', 'upsert'] },
			{ key: 'conflict_key', label: 'Clé de conflit (upsert)', kind: 'text' }
		]
	},
	{
		type: 'connector/sqlserver',
		label: 'SQL Server',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{ key: 'query', label: 'Requête SQL (read)', kind: 'textarea' },
			{ key: 'table', label: 'Table', kind: 'text' }
		]
	},
	{
		type: 'connector/mongodb',
		label: 'MongoDB',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'database', label: 'Base', kind: 'text' },
			{ key: 'collection', label: 'Collection', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{ key: 'filter', label: 'Filtre (JSON, read)', kind: 'json' },
			{ key: 'mode', label: 'Mode (write)', kind: 'select', options: ['', 'insert', 'upsert'] },
			{ key: 'conflict_key', label: 'Clé de conflit (upsert)', kind: 'text' }
		]
	},
	{
		type: 'connector/redis',
		label: 'Redis',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{
				key: 'operation',
				label: 'Opération',
				kind: 'select',
				options: ['get', 'set', 'del', 'keys', 'hgetall', 'lrange', 'rpush', 'publish']
			},
			{ key: 'key', label: 'Clé', kind: 'text' },
			{ key: 'pattern', label: 'Motif (keys)', kind: 'text', placeholder: '*' },
			{ key: 'value', label: 'Valeur (set)', kind: 'text' },
			{ key: 'channel', label: 'Canal (publish)', kind: 'text' },
			{ key: 'message', label: 'Message (publish)', kind: 'text' }
		]
	},
	{
		type: 'connector/graphql',
		label: 'GraphQL',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'url', label: 'Endpoint', kind: 'text', placeholder: 'https://…/graphql' },
			{ key: 'query', label: 'Requête GraphQL', kind: 'textarea' },
			{ key: 'variables', label: 'Variables (JSON)', kind: 'json' },
			{ key: 'token', label: 'Jeton (bearer)', kind: 'text' }
		]
	},
	{
		type: 'connector/airtable',
		label: 'Airtable',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'base_id', label: 'Base', kind: 'text', placeholder: 'app…' },
			{ key: 'table', label: 'Table', kind: 'text' },
			{ key: 'api_key', label: 'Jeton (PAT)', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{ key: 'view', label: 'Vue (read)', kind: 'text' }
		]
	},
	{
		type: 'connector/supabase',
		label: 'Supabase',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'url', label: 'URL projet', kind: 'text', placeholder: 'https://xxx.supabase.co' },
			{ key: 'api_key', label: 'Clé API', kind: 'text' },
			{ key: 'table', label: 'Table', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{ key: 'select', label: 'Colonnes (read)', kind: 'text', placeholder: '*' },
			{ key: 'mode', label: 'Mode (write)', kind: 'select', options: ['', 'insert', 'upsert'] }
		]
	},
	{
		type: 'connector/baserow',
		label: 'Baserow',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'url', label: 'URL', kind: 'text', placeholder: 'https://api.baserow.io' },
			{ key: 'table_id', label: 'ID table', kind: 'text' },
			{ key: 'token', label: 'Jeton', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] }
		]
	},
	{
		type: 'connector/nocodb',
		label: 'NocoDB',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'url', label: 'URL', kind: 'text', placeholder: 'https://app.nocodb.com' },
			{ key: 'table', label: 'ID table', kind: 'text' },
			{ key: 'token', label: 'Jeton (xc-token)', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] }
		]
	},
	{
		type: 'connector/snowflake',
		label: 'Snowflake',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'account', label: 'Compte', kind: 'text', placeholder: 'org-account' },
			{ key: 'token', label: 'Jeton (OAuth/PAT)', kind: 'text' },
			{ key: 'statement', label: 'Requête SQL', kind: 'textarea' },
			{ key: 'database', label: 'Base', kind: 'text' },
			{ key: 'schema', label: 'Schéma', kind: 'text' },
			{ key: 'warehouse', label: 'Warehouse', kind: 'text' },
			{ key: 'role', label: 'Rôle', kind: 'text' }
		]
	},
	{
		type: 'connector/ftp',
		label: 'FTP',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'host', label: 'Hôte', kind: 'text' },
			{ key: 'port', label: 'Port', kind: 'number', placeholder: '21' },
			{ key: 'user', label: 'Utilisateur', kind: 'text' },
			{ key: 'password', label: 'Mot de passe', kind: 'text' },
			{ key: 'path', label: 'Chemin distant', kind: 'text', placeholder: '/data/clients.csv' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{
				key: 'format',
				label: 'Format',
				kind: 'select',
				options: ['', 'csv', 'json', 'jsonl', 'xlsx']
			}
		]
	},
	{
		type: 'connector/sftp',
		label: 'SFTP',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'host', label: 'Hôte', kind: 'text' },
			{ key: 'port', label: 'Port', kind: 'number', placeholder: '22' },
			{ key: 'user', label: 'Utilisateur', kind: 'text' },
			{ key: 'password', label: 'Mot de passe', kind: 'text' },
			{ key: 'path', label: 'Chemin distant', kind: 'text', placeholder: '/data/clients.csv' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{
				key: 'format',
				label: 'Format',
				kind: 'select',
				options: ['', 'csv', 'json', 'jsonl', 'xlsx']
			}
		]
	},
	{
		type: 'connector/telegram',
		label: 'Telegram',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'token', label: 'Jeton du bot', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['send', 'read'] },
			{ key: 'chat_id', label: 'Chat ID (send)', kind: 'text' },
			{ key: 'text', label: 'Texte (send)', kind: 'textarea' }
		]
	},
	{
		type: 'connector/discord',
		label: 'Discord',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['send', 'read'] },
			{ key: 'webhook_url', label: 'Webhook (send)', kind: 'text' },
			{ key: 'token', label: 'Jeton du bot', kind: 'text' },
			{ key: 'channel_id', label: 'Channel ID', kind: 'text' },
			{ key: 'content', label: 'Message (send)', kind: 'textarea' }
		]
	},
	{
		type: 'connector/imap',
		label: 'IMAP (mail)',
		category: 'source',
		inputs: [],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion (id)', kind: 'text' },
			{ key: 'host', label: 'Hôte', kind: 'text', placeholder: 'imap.gmail.com' },
			{ key: 'port', label: 'Port', kind: 'number', placeholder: '993' },
			{ key: 'user', label: 'Utilisateur', kind: 'text' },
			{ key: 'password', label: 'Mot de passe', kind: 'text' },
			{ key: 'mailbox', label: 'Boîte', kind: 'text', placeholder: 'INBOX' },
			{ key: 'limit', label: 'Nombre de mails', kind: 'number', placeholder: '20' }
		]
	},
	{
		type: 'connector/google_sheets',
		label: 'Google Sheets',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion Google (id)', kind: 'text' },
			{ key: 'spreadsheet_id', label: 'ID du classeur', kind: 'text' },
			{ key: 'range', label: 'Plage', kind: 'text', placeholder: 'Feuille1!A1:Z1000' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] }
		]
	},
	{
		type: 'connector/google_drive',
		label: 'Google Drive',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion Google (id)', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] },
			{ key: 'file_id', label: 'ID fichier (télécharger)', kind: 'text' },
			{
				key: 'query',
				label: 'Recherche (liste)',
				kind: 'text',
				placeholder: "mimeType='text/csv'"
			},
			{ key: 'name', label: 'Nom du fichier', kind: 'text', placeholder: 'export.json' },
			{
				key: 'format',
				label: 'Format',
				kind: 'select',
				options: ['', 'csv', 'json', 'jsonl', 'xlsx']
			}
		]
	},
	{
		type: 'connector/gmail',
		label: 'Gmail',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion Google (id)', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'send'] },
			{ key: 'query', label: 'Recherche (read)', kind: 'text', placeholder: 'is:unread' },
			{ key: 'limit', label: 'Nombre (read)', kind: 'number', placeholder: '20' },
			{ key: 'to', label: 'Destinataire (send)', kind: 'text' },
			{ key: 'subject', label: 'Objet (send)', kind: 'text' },
			{ key: 'body', label: 'Corps (send)', kind: 'textarea' }
		]
	},
	{
		type: 'connector/ms_excel',
		label: 'Excel (en ligne)',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion Microsoft (id)', kind: 'text' },
			{ key: 'item_id', label: 'ID fichier (drive)', kind: 'text' },
			{ key: 'worksheet', label: 'Feuille', kind: 'text', placeholder: 'Sheet1' },
			{ key: 'range', label: 'Plage', kind: 'text', placeholder: 'A1:Z1000' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'write'] }
		]
	},
	{
		type: 'connector/ms_outlook',
		label: 'Outlook',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion Microsoft (id)', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'send'] },
			{ key: 'query', label: 'Recherche (read)', kind: 'text' },
			{ key: 'limit', label: 'Nombre (read)', kind: 'number', placeholder: '20' },
			{ key: 'to', label: 'Destinataire (send)', kind: 'text' },
			{ key: 'subject', label: 'Objet (send)', kind: 'text' },
			{ key: 'body', label: 'Corps (send)', kind: 'textarea' }
		]
	},
	{
		type: 'connector/ms_teams',
		label: 'Teams',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion Microsoft (id)', kind: 'text' },
			{ key: 'team_id', label: 'ID équipe', kind: 'text' },
			{ key: 'channel_id', label: 'ID canal', kind: 'text' },
			{ key: 'operation', label: 'Opération', kind: 'select', options: ['read', 'send'] },
			{ key: 'content', label: 'Message (send)', kind: 'textarea' },
			{ key: 'limit', label: 'Nombre (read)', kind: 'number', placeholder: '20' }
		]
	},
	{
		type: 'connector/reddit',
		label: 'Reddit',
		category: 'source',
		inputs: [],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion Reddit (id)', kind: 'text' },
			{ key: 'subreddit', label: 'Subreddit', kind: 'text', placeholder: 'rust' },
			{ key: 'listing', label: 'Tri', kind: 'select', options: ['new', 'hot', 'top', 'rising'] },
			{ key: 'limit', label: 'Nombre', kind: 'number', placeholder: '25' }
		]
	},
	{
		type: 'connector/oauth_request',
		label: 'API OAuth (générique)',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'connection_id', label: 'Connexion OAuth (id)', kind: 'text' },
			{ key: 'url', label: 'URL', kind: 'text', placeholder: 'https://api.linkedin.com/v2/…' },
			{
				key: 'method',
				label: 'Méthode',
				kind: 'select',
				options: ['GET', 'POST', 'PUT', 'PATCH', 'DELETE']
			},
			{ key: 'headers', label: 'Headers (JSON)', kind: 'json' },
			{ key: 'body', label: 'Body (JSON)', kind: 'json' },
			{ key: 'json_path', label: 'Chemin des lignes', kind: 'text', placeholder: 'data.children' }
		]
	},

	// --- Contrôle ---
	{
		type: 'pipeline/call',
		label: 'Sous-pipeline',
		category: 'control',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'template_id', label: 'Template appelé (id)', kind: 'text' },
			{ key: 'version', label: 'Version (optionnel)', kind: 'number' }
		]
	},
	{
		type: 'control/if_else',
		label: 'If / Else',
		category: 'control',
		inputs: ['input'],
		outputs: ['true', 'false'],
		fields: [{ key: 'condition', label: 'Condition', kind: 'code', placeholder: 'row.age >= 18' }]
	},
	{
		type: 'control/switch',
		label: 'Switch',
		category: 'control',
		inputs: ['input'],
		outputs: ['case_0', 'case_1', 'case_2', 'default'],
		fields: [{ key: 'cases', label: 'Cas (JSON)', kind: 'json' }]
	},
	{
		type: 'control/wait',
		label: 'Attendre',
		category: 'control',
		inputs: ['input'],
		outputs: ['output'],
		fields: [{ key: 'duration_ms', label: 'Durée (ms)', kind: 'number' }]
	},
	{
		type: 'control/foreach',
		label: 'For Each',
		category: 'control',
		inputs: ['input'],
		outputs: ['output'],
		fields: [{ key: 'path', label: 'Chemin du tableau', kind: 'text', placeholder: 'items' }]
	},

	// --- Transformation ---
	{
		type: 'transform/filter',
		label: 'Filtrer',
		category: 'transform',
		inputs: ['input'],
		outputs: ['output'],
		fields: [{ key: 'condition', label: 'Condition', kind: 'code', placeholder: "row.email != ''" }]
	},
	{
		type: 'transform/map',
		label: 'Transformer',
		category: 'transform',
		inputs: ['input'],
		outputs: ['output'],
		fields: [{ key: 'operations', label: 'Opérations (JSON)', kind: 'json' }]
	},
	{
		type: 'transform/join',
		label: 'Jointure',
		category: 'transform',
		inputs: ['left', 'right'],
		outputs: ['output'],
		fields: [
			{ key: 'mode', label: 'Mode', kind: 'select', options: ['join', 'union'] },
			{
				key: 'join_type',
				label: 'Type de jointure',
				kind: 'select',
				options: ['inner', 'left', 'outer']
			},
			{ key: 'left_key', label: 'Clé gauche', kind: 'text' },
			{ key: 'right_key', label: 'Clé droite', kind: 'text' }
		]
	},
	{
		type: 'transform/aggregate',
		label: 'Agréger',
		category: 'transform',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'group_by', label: 'Group by (JSON)', kind: 'json' },
			{ key: 'aggregations', label: 'Agrégations (JSON)', kind: 'json' }
		]
	},
	{
		type: 'transform/sort',
		label: 'Trier',
		category: 'transform',
		inputs: ['input'],
		outputs: ['output'],
		fields: [{ key: 'by', label: 'Tri (JSON)', kind: 'json' }]
	},
	{
		type: 'transform/deduplicate',
		label: 'Dédupliquer',
		category: 'transform',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'keys', label: 'Clés (JSON)', kind: 'json' },
			{ key: 'keep', label: 'Garder', kind: 'select', options: ['first', 'last'] }
		]
	},

	// --- Parsers ---
	{
		type: 'parser/json',
		label: 'JSON',
		category: 'parser',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'mode', label: 'Mode', kind: 'select', options: ['parse', 'stringify'] },
			{ key: 'field', label: 'Champ', kind: 'text', placeholder: 'raw' }
		]
	},
	{
		type: 'parser/csv',
		label: 'CSV',
		category: 'parser',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'mode', label: 'Mode', kind: 'select', options: ['parse', 'stringify'] },
			{ key: 'field', label: 'Champ', kind: 'text', placeholder: 'raw' },
			{ key: 'delimiter', label: 'Délimiteur', kind: 'text', placeholder: ',' }
		]
	},
	{
		type: 'parser/xml',
		label: 'XML',
		category: 'parser',
		inputs: ['input'],
		outputs: ['output'],
		fields: [{ key: 'field', label: 'Champ', kind: 'text', placeholder: 'raw' }]
	},
	{
		type: 'parser/html',
		label: 'HTML',
		category: 'parser',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{ key: 'field', label: 'Champ', kind: 'text', placeholder: 'raw' },
			{ key: 'selectors', label: 'Sélecteurs (JSON)', kind: 'json' }
		]
	},
	{
		type: 'parser/yaml',
		label: 'YAML',
		category: 'parser',
		inputs: ['input'],
		outputs: ['output'],
		fields: [{ key: 'field', label: 'Champ', kind: 'text', placeholder: 'raw' }]
	},

	// --- Scripts ---
	{
		type: 'script/javascript',
		label: 'JavaScript',
		category: 'script',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{
				key: 'code',
				label: 'Code (input → dernière expression)',
				kind: 'code',
				placeholder: 'input.filter(r => r.age >= 18)'
			}
		]
	},
	{
		type: 'script/python',
		label: 'Python',
		category: 'script',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{
				key: 'code',
				label: 'Code (input → output)',
				kind: 'code',
				placeholder: "output = [r for r in input if r['age'] >= 18]"
			}
		]
	},

	// --- Destinations ---
	{
		type: 'connector/file_write',
		label: 'Écrire un fichier',
		category: 'destination',
		inputs: ['input'],
		outputs: ['output'],
		fields: [
			{
				key: 'path',
				label: 'Chemin (dans DATA_DIR)',
				kind: 'text',
				placeholder: 'out/resultat.json'
			},
			{
				key: 'format',
				label: 'Format',
				kind: 'select',
				options: ['', 'csv', 'json', 'jsonl', 'xlsx']
			},
			{ key: 'mode', label: 'Mode', kind: 'select', options: ['overwrite', 'append'] }
		]
	}
];

// ---------------------------------------------------------------------------
// Icônes par type (retour test) : identité visuelle de la fonction du nœud —
// pour un connecteur, celle du service lié. Les valeurs sont des NOMS de
// fichiers SVG de `$lib/icons/svg/` (rendus via le module $lib/icons).
// ---------------------------------------------------------------------------
const NODE_ICONS: Record<string, string> = {
	'input/inline': 'table',
	'input/upstream': 'corner-down',
	'pipeline/call': 'copy',
	'connector/file_read': 'file',
	'connector/file_write': 'save',
	'connector/http_request': 'globe',
	'connector/postgresql': 'database',
	'connector/mysql': 'database',
	'connector/sqlite': 'database',
	'connector/sqlserver': 'server',
	'connector/mongodb': 'leaf',
	'connector/redis': 'zap',
	'connector/graphql': 'share2',
	'connector/airtable': 'table',
	'connector/supabase': 'zap',
	'connector/baserow': 'table',
	'connector/nocodb': 'table',
	'connector/snowflake': 'snowflake',
	'connector/ftp': 'folder',
	'connector/sftp': 'lock',
	'connector/telegram': 'send',
	'connector/discord': 'message',
	'connector/imap': 'mail',
	'connector/google_sheets': 'table',
	'connector/google_drive': 'cloud',
	'connector/gmail': 'mail',
	'connector/ms_excel': 'table',
	'connector/ms_outlook': 'mail',
	'connector/ms_teams': 'message',
	'connector/reddit': 'message',
	'connector/oauth_request': 'key',
	'control/if_else': 'branch',
	'control/switch': 'branch',
	'control/wait': 'clock',
	'control/foreach': 'repeat',
	'transform/filter': 'filter',
	'transform/map': 'shuffle',
	'transform/join': 'merge',
	'transform/aggregate': 'chart',
	'transform/sort': 'sort',
	'transform/deduplicate': 'layers',
	'parser/json': 'braces',
	'parser/csv': 'list',
	'parser/xml': 'code',
	'parser/html': 'code',
	'parser/yaml': 'filetext',
	'script/javascript': 'terminal',
	'script/python': 'terminal'
};

/**
 * Types « service » regroupés sous l'unique nœud **Connexion** de la
 * bibliothèque (retour test) : le service se choisit ensuite dans
 * l'inspecteur. Les fichiers locaux et la requête HTTP restent des nœuds
 * à part entière.
 */
/**
 * Connecteurs « tabulaires » (tables/vues/colonnes) : profitent du panneau
 * de configuration guidé avec détection de schéma (retour test 03). Les autres
 * services (Gmail, Telegram…) gardent leurs champs dédiés.
 */
export const TABULAR_CONNECTORS = new Set([
	'connector/postgresql',
	'connector/mysql',
	'connector/sqlite',
	'connector/sqlserver',
	'connector/mongodb',
	'connector/airtable',
	'connector/supabase',
	'connector/baserow',
	'connector/nocodb',
	'connector/snowflake'
]);

export const CONNECTOR_SERVICES: string[] = NODE_TYPES.filter(
	(n) =>
		n.type.startsWith('connector/') &&
		!['connector/file_read', 'connector/file_write', 'connector/http_request'].includes(n.type)
).map((n) => n.type);

for (const def of NODE_TYPES) {
	def.icon = NODE_ICONS[def.type];
	if (CONNECTOR_SERVICES.includes(def.type)) def.hidden = true;
}

/** Entrées de la bibliothèque : types visibles + le nœud Connexion unique. */
export const LIBRARY_ENTRIES: NodeTypeDef[] = NODE_TYPES.filter((n) => !n.hidden);
LIBRARY_ENTRIES.splice(
	LIBRARY_ENTRIES.findIndex((n) => n.type === 'connector/http_request') + 1,
	0,
	{
		// Service par défaut — modifiable via le sélecteur de l'inspecteur.
		type: 'connector/postgresql',
		label: 'Connexion',
		category: 'source',
		inputs: ['input'],
		outputs: ['output'],
		fields: [],
		icon: 'plug'
	}
);

export function nodeDef(type: string): NodeTypeDef | undefined {
	return NODE_TYPES.find((n) => n.type === type);
}

/**
 * Résumé d'un nœud connexion (retour test 04) : la ressource visée — table,
 * collection, procédure ou requête — préfixée par le sens (→ pour l'écriture),
 * quel que soit le service. Affichée en sous-titre du nœud sur le canvas.
 */
function connectorSummary(c: Record<string, unknown>): string {
	const str = (k: string) =>
		typeof c[k] === 'string' && (c[k] as string).trim() ? (c[k] as string).trim() : '';
	const resource =
		(str('procedure') && `CALL ${str('procedure')}`) ||
		(str('statement') && '(requête)') ||
		str('table') ||
		str('collection') ||
		(c.table_id != null && c.table_id !== '' ? `table #${c.table_id}` : '') ||
		str('query') ||
		'';
	if (!resource) return '';
	return c.operation === 'write' ? `→ ${resource}` : resource;
}

/** Résumés spécifiques : la valeur « qui compte » pour chaque type de nœud. */
const SUMMARIZERS: Record<string, (c: Record<string, unknown>) => string> = {
	'input/inline': (c) => (Array.isArray(c.rows) ? `${c.rows.length} × lignes` : ''),
	'connector/http_request': (c) =>
		typeof c.url === 'string' && c.url ? `${c.method ?? 'GET'} ${c.url}` : '',
	'control/wait': (c) => (c.duration_ms ? `${c.duration_ms} ms` : ''),
	'transform/map': (c) =>
		Array.isArray(c.operations) ? `${c.operations.length} opération(s)` : '',
	'transform/join': (c) =>
		[
			typeof c.mode === 'string' ? c.mode : null,
			c.left_key && c.right_key ? `${c.left_key} = ${c.right_key}` : null
		]
			.filter(Boolean)
			.join(' · '),
	'transform/deduplicate': (c) => (Array.isArray(c.keys) ? c.keys.join(', ') : ''),
	// Audit UX : ces nœuds n'affichaient rien sur le canvas — impossible de savoir
	// ce qu'ils faisaient sans les ouvrir un par un.
	'transform/filter': (c) => String(c.condition ?? ''),
	'transform/sort': (c) => {
		if (!Array.isArray(c.by)) return '';
		return c.by
			.map((entry) => {
				if (typeof entry === 'string') return entry;
				const row = entry as Record<string, unknown>;
				return `${row?.field ?? ''} ${row?.direction ?? ''}`.trim();
			})
			.filter(Boolean)
			.join(', ');
	},
	'transform/aggregate': (c) => {
		const groups = Array.isArray(c.group_by) ? c.group_by.join(', ') : '';
		const count = Array.isArray(c.aggregations) ? c.aggregations.length : 0;
		return [groups ? `par ${groups}` : '', count ? `${count} agrégat(s)` : '']
			.filter(Boolean)
			.join(' · ');
	},
	'control/if_else': (c) => String(c.condition ?? ''),
	'control/switch': (c) => (Array.isArray(c.cases) ? `${c.cases.length} cas` : ''),
	'control/foreach': (c) => String(c.path ?? ''),
	'connector/file_read': (c) => String(c.path ?? ''),
	'connector/file_write': (c) => String(c.path ?? ''),
	'script/javascript': (c) => String(c.code ?? '').split('\n')[0],
	'script/python': (c) => String(c.code ?? '').split('\n')[0]
};

/**
 * Résumé d'une ligne de la configuration, affiché sur le nœud du canvas.
 * Repli générique : première valeur primitive non vide des champs déclarés.
 */
export function summarizeConfig(type: string, config: Record<string, unknown>): string {
	const custom = SUMMARIZERS[type];
	if (custom) {
		try {
			return custom(config).trim();
		} catch {
			return '';
		}
	}
	// Toute connexion (hors http_request, traité ci-dessus) : ressource visée.
	if (type.startsWith('connector/')) {
		try {
			return connectorSummary(config);
		} catch {
			return '';
		}
	}
	for (const field of nodeDef(type)?.fields ?? []) {
		const value = config[field.key];
		if (typeof value === 'string' && value.trim()) return value.trim();
		if (typeof value === 'number') return `${field.label} : ${value}`;
	}
	return '';
}

/** Définition de repli pour les types inconnus (plugins, versions futures). */
export function nodeDefOrFallback(type: string): NodeTypeDef {
	return (
		nodeDef(type) ?? {
			type,
			label: type,
			category: type.startsWith('plugin/') ? 'script' : 'transform',
			inputs: ['input'],
			outputs: ['output'],
			fields: []
		}
	);
}
