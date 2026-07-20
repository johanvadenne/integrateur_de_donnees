-- Retour test : identité visuelle — logo par organisation (data URL,
-- plafonné côté API) et couleur par workspace (#rrggbb).

ALTER TABLE organizations ADD COLUMN logo TEXT;
ALTER TABLE workspaces ADD COLUMN color TEXT;
