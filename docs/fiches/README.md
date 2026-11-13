# Fiches techniques BorderFlow

Contrats modulaires pour le rebuild. Remplacent le monolithe
`archive/spec-integrateur-v2.md`.

## Convention

- Fichier : `NN-slug.md` — titre interne `FT-NN`
- Template : skill `fiche-technique`
- Statut `ready` = critères d’acceptation testables

## Index

| FT | Fichier | Domaine | Owner |
|----|---------|---------|-------|
| 00 | [00-architecture.md](00-architecture.md) | Architecture globale | Architecte |
| 01 | [01-auth-rbac.md](01-auth-rbac.md) | Auth & RBAC | Backend |
| 02 | [02-tenancy-hierarchy.md](02-tenancy-hierarchy.md) | Org / workspace / projet | Backend |
| 03 | [03-connections-secrets.md](03-connections-secrets.md) | Connexions & secrets | Backend |
| 04 | [04-pipelines-templates.md](04-pipelines-templates.md) | Pipelines / templates | Backend + Frontend |
| 05 | [05-engine-runtime.md](05-engine-runtime.md) | Moteur (**EvalUserCode + ExecutePipeline trivial**) | Engine |
| 06 | [06-nodes-connectors.md](06-nodes-connectors.md) | Nœuds & connecteurs | Engine + Frontend |
| 07 | [07-execution-ops.md](07-execution-ops.md) | Exécutions & ops (API + modèle) | Backend (+ Engine) |
| 08 | [08-studio-frontend.md](08-studio-frontend.md) | Studio web | Frontend |
| 09 | [09-security-baseline.md](09-security-baseline.md) | Baseline sécurité | Architecte |
| 10 | [10-deploy-dev.md](10-deploy-dev.md) | Deploy / dev local | Architecte |
| 11 | [11-modules-edition.md](11-modules-edition.md) | Édition & complétion modules | Frontend + Engine |
| 12 | [12-module-editor-shell.md](12-module-editor-shell.md) | Shell édition module (bandeaux + popup) | Frontend |
| 13 | [13-historique-flux-studio.md](13-historique-flux-studio.md) | Historique exécutions du flux (studio) | Frontend |
| 14 | [14-ops-historique-global.md](14-ops-historique-global.md) | Ops : historique global | Frontend |
| 15 | [15-campagne-tests-executions.md](15-campagne-tests-executions.md) | Campagne tests masse / erreurs / perf | QA |
| 16 | [16-campagne-durcie.md](16-campagne-durcie.md) | Campagne durcie + P3 multi-lang (**implemented**) | QA |
| 17 | [17-dettes-produit-studio.md](17-dettes-produit-studio.md) | Petites dettes produit studio (**implemented**) | Frontend |
| 18 | [18-studio-module-ux-pass.md](18-studio-module-ux-pass.md) | Passe UX édition modules (**implemented**) | Frontend |
| 19 | [19-filtre-langages-editeur.md](19-filtre-langages-editeur.md) | Filtre : langages + éditeur (**v0 expr+JS+Py**) | Frontend + Engine |
| 20 | [20-incoming-join-prefix.md](20-incoming-join-prefix.md) | Entrants run + préfixe join (**implemented**) | Backend + Frontend |
| 21 | [21-script-runtime.md](21-script-runtime.md) | Script row/batch (**v0 JS+Py engine**) | Engine + Backend |
| 22 | [22-io-formats-connecteur.md](22-io-formats-connecteur.md) | Formats I/O connecteur (**implemented**) | Frontend + Backend |
| 23 | [23-app-shell-onglets-flux.md](23-app-shell-onglets-flux.md) | Shell app : rail + onglets flux | Frontend |
| 24 | [24-backlog-prochaines-slices.md](24-backlog-prochaines-slices.md) | Backlog prochaines slices | Product + Archi |
| 25 | [25-rust-user-runtime.md](25-rust-user-runtime.md) | Runtime Rust utilisateur (**implemented**) | Engine + Backend |
| 26 | [26-audit-v0.md](26-audit-v0.md) | Audit v0 complet (rapport) | QA + Archi + Sécu |

## Ordre de lecture pour démarrer le dev

1. Vision : [`../vision.md`](../vision.md)
2. FT-00 → FT-09 → FT-10
3. Première slice : FT-01 (+ health de FT-00 / FT-10)
4. Studio modules : FT-06 → [FT-11](11-modules-edition.md) → [FT-12](12-module-editor-shell.md) → [FT-18](18-studio-module-ux-pass.md)
5. Complétion FT-18 runtime : [FT-20](20-incoming-join-prefix.md) → [FT-22](22-io-formats-connecteur.md) → [FT-19](19-filtre-langages-editeur.md) → [FT-21](21-script-runtime.md) — **v0 code livré** ; voir « État livré » / coches dans chaque fiche
6. Engine isolé : [FT-05](05-engine-runtime.md) — EvalUserCode + pipeline trivial ;
   reste = mTLS / connecteurs engine
7. Exécutions : [FT-07](07-execution-ops.md) → [FT-13](13-historique-flux-studio.md) + [FT-14](14-ops-historique-global.md)
8. Campagne : [FT-15](15-campagne-tests-executions.md) → [FT-16](16-campagne-durcie.md) (+ scénarios filter/script/formats restants)
9. Hygiene studio : [FT-17](17-dettes-produit-studio.md) (**done**)
10. Shell navigation : [FT-23](23-app-shell-onglets-flux.md)
11. Suite / priorisation : [FT-24](24-backlog-prochaines-slices.md) → P2
    ExecutePipeline ; Rust = [FT-25](25-rust-user-runtime.md) (**done**)
12. Audit v0 : [FT-26](26-audit-v0.md) + [`docs/audit/`](../audit/)

## Hors v0

Desktop Tauri, marketplace plugins, collab temps réel, facturation SaaS,
intégration « par intention » IA.

### Dette runtime / suite (détail → [FT-24](24-backlog-prochaines-slices.md))

- ~~Runtime **Rust** utilisateur~~ → [FT-25](25-rust-user-runtime.md) (**done**)
- ~~`ExecutePipeline` trivial + cancel mid-eval + mTLS~~ → [FT-05](05-engine-runtime.md)
- Campagne → [FT-16](16-campagne-durcie.md) (**done**)
- Builder assets `engine/guests/build.sh` si `.wasm` absents
- Polish P4 (CM6, versioning, …)
