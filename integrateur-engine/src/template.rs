//! Parsing et validation des templates de pipeline (format spec §15.1).

use std::collections::{HashMap, HashSet, VecDeque};

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
pub struct Template {
    #[serde(default)]
    #[allow(dead_code)] // fait partie du format de template (spec §15.1)
    pub metadata: Value,
    #[serde(default)]
    pub variables: HashMap<String, VariableDef>,
    pub nodes: Vec<NodeDef>,
    #[serde(default)]
    pub edges: Vec<EdgeDef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VariableDef {
    #[serde(rename = "type", default)]
    #[allow(dead_code)] // validation de type des variables prévue en T-080
    pub var_type: Option<String>,
    #[serde(default)]
    pub default: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NodeDef {
    pub id: String,
    #[serde(rename = "type")]
    pub node_type: String,
    #[serde(default)]
    pub config: Value,
    #[serde(default)]
    pub error_handling: ErrorHandling,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ErrorHandling {
    #[serde(default)]
    pub on_error: OnError,
    /// Retry par nœud (T-046) : nombre de tentatives supplémentaires
    #[serde(default)]
    pub retry_count: u32,
    #[serde(default = "default_retry_delay")]
    pub retry_delay_ms: u64,
}

fn default_retry_delay() -> u64 {
    1000
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OnError {
    #[default]
    Stop,
    Continue,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EdgeDef {
    pub source: String,
    pub target: String,
    #[serde(default = "default_out_port")]
    pub source_port: String,
    #[serde(default = "default_in_port")]
    pub target_port: String,
}

fn default_out_port() -> String {
    "output".into()
}

fn default_in_port() -> String {
    "input".into()
}

impl Template {
    /// Parse et valide un template JSON.
    pub fn parse(json: &str) -> anyhow::Result<Self> {
        let template: Template =
            serde_json::from_str(json).map_err(|e| anyhow::anyhow!("template invalide : {e}"))?;
        template.validate()?;
        Ok(template)
    }

    fn validate(&self) -> anyhow::Result<()> {
        if self.nodes.is_empty() {
            anyhow::bail!("le template ne contient aucun nœud");
        }

        let mut ids = HashSet::new();
        for node in &self.nodes {
            if !ids.insert(node.id.as_str()) {
                anyhow::bail!("ID de nœud dupliqué : {}", node.id);
            }
        }

        for edge in &self.edges {
            for endpoint in [&edge.source, &edge.target] {
                if !ids.contains(endpoint.as_str()) {
                    anyhow::bail!("edge référence un nœud inexistant : {endpoint}");
                }
            }
            if edge.source == edge.target {
                anyhow::bail!("edge boucle sur le nœud {}", edge.source);
            }
        }

        self.check_acyclic()?;
        Ok(())
    }

    /// Détection de cycle par tri topologique (Kahn).
    fn check_acyclic(&self) -> anyhow::Result<()> {
        let mut indegree: HashMap<&str, usize> =
            self.nodes.iter().map(|n| (n.id.as_str(), 0)).collect();
        for edge in &self.edges {
            *indegree.get_mut(edge.target.as_str()).expect("validé") += 1;
        }
        let mut queue: VecDeque<&str> = indegree
            .iter()
            .filter(|(_, d)| **d == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut visited = 0usize;
        while let Some(id) = queue.pop_front() {
            visited += 1;
            for edge in self.edges.iter().filter(|e| e.source == id) {
                let d = indegree.get_mut(edge.target.as_str()).expect("validé");
                *d -= 1;
                if *d == 0 {
                    queue.push_back(edge.target.as_str());
                }
            }
        }
        if visited != self.nodes.len() {
            anyhow::bail!("le graphe contient un cycle");
        }
        Ok(())
    }

    pub fn node(&self, id: &str) -> Option<&NodeDef> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Exécution partielle : réduit le graphe aux ancêtres du nœud cible
    /// (transitifs) + le nœud lui-même. Les edges hors du sous-graphe tombent.
    pub fn prune_to(&mut self, target: &str) -> anyhow::Result<()> {
        if self.node(target).is_none() {
            anyhow::bail!("nœud cible inconnu : {target}");
        }
        let mut keep: HashSet<String> = HashSet::from([target.to_string()]);
        let mut queue: VecDeque<String> = VecDeque::from([target.to_string()]);
        while let Some(id) = queue.pop_front() {
            for edge in self.edges.iter().filter(|e| e.target == id) {
                if keep.insert(edge.source.clone()) {
                    queue.push_back(edge.source.clone());
                }
            }
        }
        self.nodes.retain(|n| keep.contains(&n.id));
        self.edges
            .retain(|e| keep.contains(&e.source) && keep.contains(&e.target));
        Ok(())
    }

    /// Exécution isolée : remplace le graphe par « jeu de données → cible ».
    /// Le nœud cible reçoit `rows` sur son port d'entrée standard.
    pub fn solo_with_input(&mut self, target: &str, rows: Vec<Value>) -> anyhow::Result<()> {
        let node = self
            .node(target)
            .ok_or_else(|| anyhow::anyhow!("nœud cible inconnu : {target}"))?
            .clone();
        self.nodes = vec![
            NodeDef {
                id: "__dataset__".into(),
                node_type: "input/inline".into(),
                config: serde_json::json!({ "rows": rows }),
                error_handling: ErrorHandling::default(),
            },
            node,
        ];
        self.edges = vec![EdgeDef {
            source: "__dataset__".into(),
            target: target.to_string(),
            source_port: default_out_port(),
            target_port: default_in_port(),
        }];
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tpl(nodes: Value, edges: Value) -> String {
        json!({ "nodes": nodes, "edges": edges }).to_string()
    }

    #[test]
    fn parse_minimal() {
        let t = Template::parse(&tpl(
            json!([{ "id": "a", "type": "input/inline" }]),
            json!([]),
        ))
        .unwrap();
        assert_eq!(t.nodes.len(), 1);
        assert_eq!(t.nodes[0].error_handling.on_error, OnError::Stop);
    }

    #[test]
    fn rejects_duplicate_ids() {
        let err = Template::parse(&tpl(
            json!([{ "id": "a", "type": "x" }, { "id": "a", "type": "y" }]),
            json!([]),
        ))
        .unwrap_err();
        assert!(err.to_string().contains("dupliqué"));
    }

    #[test]
    fn rejects_unknown_edge_target() {
        let err = Template::parse(&tpl(
            json!([{ "id": "a", "type": "x" }]),
            json!([{ "source": "a", "target": "fantome" }]),
        ))
        .unwrap_err();
        assert!(err.to_string().contains("inexistant"));
    }

    #[test]
    fn rejects_cycle() {
        let err = Template::parse(&tpl(
            json!([{ "id": "a", "type": "x" }, { "id": "b", "type": "y" }]),
            json!([
                { "source": "a", "target": "b" },
                { "source": "b", "target": "a" }
            ]),
        ))
        .unwrap_err();
        assert!(err.to_string().contains("cycle"));
    }

    #[test]
    fn prune_keeps_ancestors_only() {
        // a → b → c, d → c, e isolé, c → f (aval) : cible c ⇒ {a, b, c, d}
        let mut t = Template::parse(&tpl(
            json!([
                { "id": "a", "type": "x" }, { "id": "b", "type": "x" },
                { "id": "c", "type": "x" }, { "id": "d", "type": "x" },
                { "id": "e", "type": "x" }, { "id": "f", "type": "x" }
            ]),
            json!([
                { "source": "a", "target": "b" },
                { "source": "b", "target": "c" },
                { "source": "d", "target": "c" },
                { "source": "c", "target": "f" }
            ]),
        ))
        .unwrap();
        t.prune_to("c").unwrap();
        let mut ids: Vec<&str> = t.nodes.iter().map(|n| n.id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, vec!["a", "b", "c", "d"]);
        assert_eq!(t.edges.len(), 3, "l'edge aval c→f est retiré");

        let err = t.prune_to("fantome").unwrap_err();
        assert!(err.to_string().contains("inconnu"));
    }

    #[test]
    fn solo_replaces_graph_with_dataset() {
        let mut t = Template::parse(&tpl(
            json!([
                { "id": "src", "type": "input/inline", "config": { "rows": [] } },
                { "id": "maj", "type": "transform/filter", "config": { "condition": "x" } }
            ]),
            json!([{ "source": "src", "target": "maj" }]),
        ))
        .unwrap();
        t.solo_with_input("maj", vec![json!({ "age": 42 })]).unwrap();
        assert_eq!(t.nodes.len(), 2);
        assert_eq!(t.nodes[0].id, "__dataset__");
        assert_eq!(t.nodes[0].config["rows"][0]["age"], 42);
        assert_eq!(t.nodes[1].id, "maj", "config du nœud cible conservée");
        assert_eq!(t.edges.len(), 1);
        assert_eq!(t.edges[0].target_port, "input");
    }

    #[test]
    fn default_ports() {
        let t = Template::parse(&tpl(
            json!([{ "id": "a", "type": "x" }, { "id": "b", "type": "y" }]),
            json!([{ "source": "a", "target": "b" }]),
        ))
        .unwrap();
        assert_eq!(t.edges[0].source_port, "output");
        assert_eq!(t.edges[0].target_port, "input");
    }
}
