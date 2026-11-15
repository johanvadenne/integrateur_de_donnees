/** Manifest formats I/O par connecteur (FT-22). */
export type FormatId =
	| 'csv'
	| 'tsv'
	| 'json'
	| 'jsonl'
	| 'raw'
	| 'xlsx'
	| 'xls'
	| 'ods'
	| 'xml'
	| 'yaml'
	| 'toml'
	| 'ini'
	| 'md'
	| 'fixed'
	| 'html'
	| 'parquet'
	| 'avro'
	| 'pdf'
	| 'delta'
	| 'iceberg';

const FILE_FAMILY: FormatId[] = [
	'csv',
	'tsv',
	'json',
	'jsonl',
	'raw',
	'xlsx',
	'xls',
	'ods',
	'xml',
	'yaml',
	'toml',
	'ini',
	'md',
	'fixed',
	'html',
	'parquet',
	'avro',
	'pdf',
	'delta',
	'iceberg'
];

export const FORMATS_BY_CONNECTOR: Record<string, FormatId[]> = {
	file: FILE_FAMILY,
	ftp: FILE_FAMILY,
	sftp: FILE_FAMILY,
	s3: FILE_FAMILY,
	gcs: FILE_FAMILY,
	azure_blob: FILE_FAMILY,
	postgresql: [],
	mysql: [],
	sqlite: [],
	sqlserver: [],
	duckdb: [],
	oracle: [],
	snowflake: [],
	bigquery: [],
	mongodb: [],
	redis: [],
	elasticsearch: [],
	opensearch: [],
	http: [],
	graphql: [],
	kafka: [],
	rabbitmq: [],
	cassandra: [],
	neo4j: [],
	dynamodb: [],
	gremlin: [],
	redshift: [],
	databricks: [],
	athena: [],
	salesforce: [],
	hubspot: [],
	slack: [],
	azure_sql: [],
	imap: [],
	smtp: []
};

export const FORMAT_LABELS: Record<FormatId, string> = {
	csv: 'CSV',
	tsv: 'TSV',
	json: 'JSON',
	jsonl: 'JSONL',
	raw: 'Texte',
	xlsx: 'Excel (xlsx)',
	xls: 'Excel (xls)',
	ods: 'OpenDocument (ods)',
	xml: 'XML',
	yaml: 'YAML',
	toml: 'TOML',
	ini: 'INI',
	md: 'Markdown',
	fixed: 'Largeur fixe',
	html: 'HTML (tables)',
	parquet: 'Parquet',
	avro: 'Avro',
	pdf: 'PDF',
	delta: 'Delta Lake',
	iceberg: 'Iceberg'
};

/** Formats lecture seule (pas d’écriture runner). */
export const READ_ONLY_FORMATS = new Set<string>(['xls', 'ods', 'html']);
/** Formats écriture seule (pas de Source). */
export const WRITE_ONLY_FORMATS = new Set<string>(['pdf']);

export function formatsForConnector(connectorType: string | null | undefined): FormatId[] {
	if (!connectorType) return [];
	return FORMATS_BY_CONNECTOR[connectorType] ?? [];
}

export function formatIsReadSupported(format: string): boolean {
	return !WRITE_ONLY_FORMATS.has(format);
}

export function formatNeedsSeparators(format: string): boolean {
	return format === 'csv' || format === 'raw';
}

export function formatNeedsSheet(format: string): boolean {
	return format === 'xlsx' || format === 'xls' || format === 'ods';
}

export function formatNeedsXmlRowTag(format: string): boolean {
	return format === 'xml';
}

export function formatNeedsFixedWidths(format: string): boolean {
	return format === 'fixed';
}

export function formatNeedsHtmlTableIndex(format: string): boolean {
	return format === 'html';
}

export function formatIsWriteSupported(format: string): boolean {
	return !READ_ONLY_FORMATS.has(format);
}

export function pathLooksSpreadsheet(path: string): boolean {
	return /\.(xlsx|xls|ods)$/i.test(path.trim());
}

export function formatFromSpreadsheetPath(path: string): 'xlsx' | 'xls' | 'ods' | null {
	const m = path.trim().match(/\.(xlsx|xls|ods)$/i);
	if (!m) return null;
	return m[1].toLowerCase() as 'xlsx' | 'xls' | 'ods';
}
