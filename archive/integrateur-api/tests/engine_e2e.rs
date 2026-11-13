//! Test de bout en bout API ↔ moteur (T-034/T-035/T-041/T-042).
//!
//! Nécessite un moteur démarré : `ENGINE_E2E_URL=http://127.0.0.1:50051 cargo test --test engine_e2e`
//! Sans la variable, le test est sauté.

use std::collections::HashMap;

use integrateur_api::grpc::{self, proto};
use serde_json::json;

#[tokio::test]
async fn pipeline_executes_end_to_end() {
    let Ok(url) = std::env::var("ENGINE_E2E_URL") else {
        eprintln!("ENGINE_E2E_URL absente : test e2e sauté");
        return;
    };

    let template = json!({
        "variables": { "min_age": { "default": 18 } },
        "nodes": [
            { "id": "src", "type": "input/inline",
              "config": { "rows": [
                  { "name": "Ada", "age": 36 },
                  { "name": "Tim", "age": 12 },
                  { "name": "Grace", "age": 45 }
              ] } },
            { "id": "majeurs", "type": "control/if_else",
              "config": { "condition": "row.age >= {{var.min_age}}" } },
            { "id": "sortie", "type": "transform/passthrough" }
        ],
        "edges": [
            { "source": "src", "target": "majeurs" },
            { "source": "majeurs", "target": "sortie", "source_port": "true" }
        ]
    });

    let request = proto::ExecuteRequest {
        execution_id: format!("e2e-{}", uuid::Uuid::new_v4().simple()),
        template_id: "tpl-e2e".into(),
        template_version: "1".into(),
        template_json: template.to_string(),
        mode: proto::ExecutionMode::DevJit as i32,
        variables: HashMap::new(),
        limits: Some(proto::ResourceLimits {
            max_memory_mb: 128,
            max_execution_time_s: 30,
            max_parallel_branches: 4,
            checkpoint_enabled: false,
        }),
        connections: HashMap::new(),
        plugins: HashMap::new(),
        sub_templates: HashMap::new(),
        target_node_id: String::new(),
        target_input_json: String::new(),
        dry_run: false,
        verbosity: 0,
        resume: false,
    };

    let mut stream = grpc::execute_pipeline(&url, request)
        .await
        .expect("soumission");

    let mut node_completed = 0;
    let mut pipeline_completed = None;
    while let Some(event) = stream.message().await.expect("flux") {
        match event.event {
            Some(proto::execution_event::Event::NodeCompleted(_)) => node_completed += 1,
            Some(proto::execution_event::Event::Completed(c)) => pipeline_completed = Some(c),
            Some(proto::execution_event::Event::Failed(f)) => {
                panic!(
                    "pipeline en échec : {} ({})",
                    f.error_message, f.failed_node_id
                )
            }
            _ => {}
        }
    }

    let done = pipeline_completed.expect("événement PipelineCompleted");
    assert_eq!(node_completed, 3, "src + majeurs + sortie");
    // src émet 3 lignes, majeurs en route 3, sortie en reçoit 2 (les majeurs)
    assert_eq!(done.rows_processed, 8, "3 + 3 + 2");

    // La santé reflète le moteur réel
    let health = grpc::engine_health(&url).await.expect("health");
    assert!(health.healthy);
}

/// Script JavaScript sandboxé (T-056) : le code utilisateur tourne dans
/// le module WASM Boa sous Wasmtime, sans accès système.
#[tokio::test]
async fn javascript_node_runs_sandboxed() {
    let Ok(url) = std::env::var("ENGINE_E2E_URL") else {
        eprintln!("ENGINE_E2E_URL absente : test e2e sauté");
        return;
    };

    let template = json!({
        "nodes": [
            { "id": "src", "type": "input/inline",
              "config": { "rows": [
                  { "prix_ht": 100 }, { "prix_ht": 250 }
              ] } },
            { "id": "tva", "type": "script/javascript",
              "config": { "code":
                  "input.map(r => ({ ...r, prix_ttc: Math.round(r.prix_ht * 1.20 * 100) / 100 }))"
              } }
        ],
        "edges": [{ "source": "src", "target": "tva" }]
    });

    let request = proto::ExecuteRequest {
        execution_id: format!("e2e-js-{}", uuid::Uuid::new_v4().simple()),
        template_id: "tpl-e2e-js".into(),
        template_version: "1".into(),
        template_json: template.to_string(),
        mode: proto::ExecutionMode::DevJit as i32,
        variables: HashMap::new(),
        limits: Some(proto::ResourceLimits {
            max_memory_mb: 256,
            max_execution_time_s: 30,
            max_parallel_branches: 4,
            checkpoint_enabled: false,
        }),
        connections: HashMap::new(),
        plugins: HashMap::new(),
        sub_templates: HashMap::new(),
        target_node_id: String::new(),
        target_input_json: String::new(),
        dry_run: false,
        verbosity: 0,
        resume: false,
    };

    let mut stream = grpc::execute_pipeline(&url, request)
        .await
        .expect("soumission");
    let mut completed = None;
    while let Some(event) = stream.message().await.expect("flux") {
        match event.event {
            Some(proto::execution_event::Event::Completed(c)) => completed = Some(c),
            Some(proto::execution_event::Event::Failed(f)) => {
                panic!(
                    "pipeline en échec : {} ({})",
                    f.error_message, f.failed_node_id
                )
            }
            _ => {}
        }
    }
    let done = completed.expect("PipelineCompleted");
    // src émet 2 lignes + tva émet 2 lignes
    assert_eq!(done.rows_processed, 4);
}

/// Script Python sandboxé (T-057) : RustPython dans Wasmtime, contrat `output = …`.
#[tokio::test]
async fn python_node_runs_sandboxed() {
    let Ok(url) = std::env::var("ENGINE_E2E_URL") else {
        eprintln!("ENGINE_E2E_URL absente : test e2e sauté");
        return;
    };

    let template = json!({
        "nodes": [
            { "id": "src", "type": "input/inline",
              "config": { "rows": [
                  { "email": "Ada@Example.COM " }, { "email": "  tim@test.fr" }
              ] } },
            { "id": "normalise", "type": "script/python",
              "config": { "code":
                  "output = [{ 'email': r['email'].strip().lower() } for r in input]"
              } }
        ],
        "edges": [{ "source": "src", "target": "normalise" }]
    });

    let request = proto::ExecuteRequest {
        execution_id: format!("e2e-py-{}", uuid::Uuid::new_v4().simple()),
        template_id: "tpl-e2e-py".into(),
        template_version: "1".into(),
        template_json: template.to_string(),
        mode: proto::ExecutionMode::DevJit as i32,
        variables: HashMap::new(),
        limits: Some(proto::ResourceLimits {
            max_memory_mb: 512,
            max_execution_time_s: 60,
            max_parallel_branches: 4,
            checkpoint_enabled: false,
        }),
        connections: HashMap::new(),
        plugins: HashMap::new(),
        sub_templates: HashMap::new(),
        target_node_id: String::new(),
        target_input_json: String::new(),
        dry_run: false,
        verbosity: 0,
        resume: false,
    };

    let mut stream = grpc::execute_pipeline(&url, request)
        .await
        .expect("soumission");
    let mut completed = false;
    while let Some(event) = stream.message().await.expect("flux") {
        match event.event {
            Some(proto::execution_event::Event::Completed(_)) => completed = true,
            Some(proto::execution_event::Event::Failed(f)) => {
                panic!(
                    "pipeline en échec : {} ({})",
                    f.error_message, f.failed_node_id
                )
            }
            _ => {}
        }
    }
    assert!(completed, "pipeline Python terminé");
}

/// Plugin WASM tiers (T-070) : le moteur charge le module depuis DATA_DIR
/// et l'exécute sandboxé avec le contrat transformer/v1.
#[tokio::test]
async fn plugin_node_runs_sandboxed() {
    let (Ok(url), Ok(data_dir)) = (
        std::env::var("ENGINE_E2E_URL"),
        std::env::var("ENGINE_E2E_DATA_DIR"),
    ) else {
        eprintln!("ENGINE_E2E_URL/ENGINE_E2E_DATA_DIR absentes : test e2e sauté");
        return;
    };
    // Le module d'exemple doit avoir été copié comme le ferait l'API à l'installation
    let plugin_rel = "plugins/e2e/uppercase/plugin.wasm";
    if !std::path::Path::new(&data_dir).join(plugin_rel).exists() {
        eprintln!("plugin d'exemple absent de DATA_DIR : test sauté");
        return;
    }

    let template = json!({
        "nodes": [
            { "id": "src", "type": "input/inline",
              "config": { "rows": [{ "ville": "paris" }, { "ville": "lyon" }] } },
            { "id": "majuscules", "type": "plugin/uppercase",
              "config": { "field": "ville" } },
            { "id": "sortie", "type": "connector/file_write",
              "config": { "path": "out/villes.json" } }
        ],
        "edges": [
            { "source": "src", "target": "majuscules" },
            { "source": "majuscules", "target": "sortie" }
        ]
    });

    let request = proto::ExecuteRequest {
        execution_id: format!("e2e-plugin-{}", uuid::Uuid::new_v4().simple()),
        template_id: "tpl-e2e-plugin".into(),
        template_version: "1".into(),
        template_json: template.to_string(),
        mode: proto::ExecutionMode::DevJit as i32,
        variables: HashMap::new(),
        limits: Some(proto::ResourceLimits {
            max_memory_mb: 128,
            max_execution_time_s: 30,
            max_parallel_branches: 4,
            checkpoint_enabled: false,
        }),
        connections: HashMap::new(),
        plugins: HashMap::from([("uppercase".to_string(), plugin_rel.to_string())]),
        sub_templates: HashMap::new(),
        target_node_id: String::new(),
        target_input_json: String::new(),
        dry_run: false,
        verbosity: 0,
        resume: false,
    };

    let mut stream = grpc::execute_pipeline(&url, request)
        .await
        .expect("soumission");
    let mut completed = false;
    while let Some(event) = stream.message().await.expect("flux") {
        match event.event {
            Some(proto::execution_event::Event::Completed(_)) => completed = true,
            Some(proto::execution_event::Event::Failed(f)) => {
                panic!(
                    "pipeline en échec : {} ({})",
                    f.error_message, f.failed_node_id
                )
            }
            _ => {}
        }
    }
    assert!(completed, "pipeline plugin terminé");

    let output = std::fs::read_to_string(std::path::Path::new(&data_dir).join("out/villes.json"))
        .expect("fichier produit");
    let rows: serde_json::Value = serde_json::from_str(&output).expect("JSON");
    assert_eq!(rows[0]["ville"], "PARIS");
    assert_eq!(rows[1]["ville"], "LYON");
}

/// Pipeline data réel : lit un CSV, filtre, agrège, écrit un JSON (Sprint 5).
/// Nécessite en plus ENGINE_E2E_DATA_DIR = DATA_DIR du moteur démarré.
#[tokio::test]
async fn csv_to_json_pipeline() {
    let (Ok(url), Ok(data_dir)) = (
        std::env::var("ENGINE_E2E_URL"),
        std::env::var("ENGINE_E2E_DATA_DIR"),
    ) else {
        eprintln!("ENGINE_E2E_URL/ENGINE_E2E_DATA_DIR absentes : test e2e sauté");
        return;
    };

    // Fichier source dans le DATA_DIR du moteur
    let input_dir = std::path::Path::new(&data_dir).join("in");
    std::fs::create_dir_all(&input_dir).expect("mkdir");
    std::fs::write(
        input_dir.join("ventes.csv"),
        "region,produit,montant\nnord,stylo,120\nnord,cahier,80\nsud,stylo,200\nsud,gomme,20\n",
    )
    .expect("écriture du CSV source");

    let template = json!({
        "nodes": [
            { "id": "lecture", "type": "connector/file_read",
              "config": { "path": "in/ventes.csv" } },
            { "id": "grosses_ventes", "type": "transform/filter",
              "config": { "condition": "row.montant >= 50" } },
            { "id": "par_region", "type": "transform/aggregate",
              "config": { "group_by": ["region"], "aggregations": [
                  { "op": "count", "as": "nb_ventes" }
              ] } },
            { "id": "tri", "type": "transform/sort",
              "config": { "by": [{ "field": "region" }] } },
            { "id": "ecriture", "type": "connector/file_write",
              "config": { "path": "out/rapport.json" } }
        ],
        "edges": [
            { "source": "lecture", "target": "grosses_ventes" },
            { "source": "grosses_ventes", "target": "par_region" },
            { "source": "par_region", "target": "tri" },
            { "source": "tri", "target": "ecriture" }
        ]
    });

    let request = proto::ExecuteRequest {
        execution_id: format!("e2e-data-{}", uuid::Uuid::new_v4().simple()),
        template_id: "tpl-e2e-data".into(),
        template_version: "1".into(),
        template_json: template.to_string(),
        mode: proto::ExecutionMode::DevJit as i32,
        variables: HashMap::new(),
        limits: Some(proto::ResourceLimits {
            max_memory_mb: 128,
            max_execution_time_s: 30,
            max_parallel_branches: 4,
            checkpoint_enabled: false,
        }),
        connections: HashMap::new(),
        plugins: HashMap::new(),
        sub_templates: HashMap::new(),
        target_node_id: String::new(),
        target_input_json: String::new(),
        dry_run: false,
        verbosity: 0,
        resume: false,
    };

    let mut stream = grpc::execute_pipeline(&url, request)
        .await
        .expect("soumission");
    let mut completed = false;
    while let Some(event) = stream.message().await.expect("flux") {
        match event.event {
            Some(proto::execution_event::Event::Completed(_)) => completed = true,
            Some(proto::execution_event::Event::Failed(f)) => {
                panic!(
                    "pipeline en échec : {} ({})",
                    f.error_message, f.failed_node_id
                )
            }
            _ => {}
        }
    }
    assert!(completed, "pipeline terminé");

    // Vérifie le fichier produit : CSV filtré (montants texte ≥ 50 en tri
    // lexicographique numérique via as_f64 — "80" et "120" passent) et agrégé
    let output = std::fs::read_to_string(std::path::Path::new(&data_dir).join("out/rapport.json"))
        .expect("rapport produit");
    let rows: serde_json::Value = serde_json::from_str(&output).expect("JSON valide");
    let rows = rows.as_array().expect("tableau");
    assert_eq!(rows.len(), 2, "deux régions : {output}");
    assert_eq!(rows[0]["region"], "nord");
    assert_eq!(rows[0]["nb_ventes"], 2);
    assert_eq!(rows[1]["region"], "sud");
    assert_eq!(rows[1]["nb_ventes"], 1, "la gomme (20) est filtrée");
}
