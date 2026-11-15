-- Alignement CHECK DB avec validate_type (API) — tous les connecteurs livrés.
-- La validation métier reste côté API ; le CHECK historique (ftp|sftp|file) bloquait le seed.

ALTER TABLE connections DROP CONSTRAINT IF EXISTS connections_type_check;

ALTER TABLE connections
    ADD CONSTRAINT connections_type_check CHECK (
        connector_type IN (
            'ftp', 'sftp', 'file', 's3', 'gcs', 'azure_blob',
            'postgresql', 'mysql', 'sqlite', 'sqlserver', 'duckdb', 'oracle',
            'snowflake', 'bigquery', 'redshift', 'databricks', 'athena', 'azure_sql',
            'mongodb', 'redis', 'elasticsearch', 'opensearch', 'cassandra',
            'neo4j', 'dynamodb', 'gremlin',
            'http', 'graphql', 'kafka', 'rabbitmq',
            'salesforce', 'hubspot', 'slack', 'imap', 'smtp'
        )
    );
