-- Ajoute le type de connecteur fichier local (sandbox).

ALTER TABLE connections DROP CONSTRAINT connections_type_check;
ALTER TABLE connections
    ADD CONSTRAINT connections_type_check
    CHECK (connector_type IN ('ftp', 'sftp', 'file'));
