-- Unicité du nom de flux dans un dossier (insensible à la casse)
-- Conserve le plus ancien en cas de doublons existants.

DELETE FROM flows f
USING flows d
WHERE f.folder_id = d.folder_id
  AND lower(f.name) = lower(d.name)
  AND f.created_at > d.created_at;

CREATE UNIQUE INDEX IF NOT EXISTS idx_flows_folder_name_unique
    ON flows (folder_id, lower(name));
