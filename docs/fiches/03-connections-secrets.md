# FT-03 — Connexions & secrets

- Statut: ready
- Owner: Backend
- Liens archive: spec §13–14, analyse S1/S2/S11–S13

## Objectif

Gérer les connexions au niveau workspace, chiffrer les credentials, permettre
test et introspection de schéma sans fuite de secrets.

## Périmètre / Non-objectifs

**In**

- Connexions workspace (types : SQL, HTTP, fichiers, …)
- Chiffrement AES-256-GCM des credentials
- API : créer / lister (sans secrets) / mettre à jour / supprimer / tester / introspecter
- UX : préremplissage selon le type ; config fichier explicable

**Out**

- Vault externe (HashiCorp) en v0
- Partage de connexion hors workspace

## Concepts & modèle de données

- `connections` : id, workspace_id, type, config non secrète, `credentials_encrypted`, meta
- `has_credentials` exposé ; jamais le plaintext
- Test / introspect : API → engine (ou adaptateur) avec credentials déchiffrés en mémoire courte

## Contrats (API REST / gRPC / events UI)

```
GET/POST   /api/workspaces/:ws/connections
GET/PATCH/DELETE /api/connections/:id
POST /api/connections/:id/test
POST /api/connections/:id/introspect
```

Réponses liste/détail : pas de champs secrets.

## Règles métier & sécurité

- `ENCRYPTION_KEY` obligatoire hors dev explicite
- SSRF : filtrage egress (FT-09) aussi sur test/introspect
- TLS vers BDD/HTTP par défaut ; `NoTls` / `trust_cert` opt-in visible
- Nœuds pipeline référencent `connection_id` ; pas de credentials inline

## Critères d’acceptation

- [x] CRUD connexion ; secrets jamais renvoyés (v0 : FTP/SFTP, scope environnement)
- [x] Test connexion renvoie succès/échec + message
- [ ] Introspection renvoie tables/collections selon type
- [x] Rotation credentials possible (update) sans exposer l’ancien secret
- [ ] Absence de clé de chiffrement → démarrage refusé en prod (dev : clé par défaut)

## Décisions ouvertes

- Où tourne le test : toujours engine vs lib partagée API
- Allowlist domaines par workspace

## Références archive

- `archive/integrateur-api/src/crypto.rs`, `handlers/connections.rs`
- `archive/analyse/01-securite.md` S1, S2, S12, S13
- `archive/retour_test_02.md` (config fichier)
