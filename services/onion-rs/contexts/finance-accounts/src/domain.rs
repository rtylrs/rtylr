use crate::wire::ChartOfAccountsNode as Node;
use std::collections::HashMap;
pub fn tree(rows: Vec<(Node, i64)>) -> Vec<Node> {
    let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut nodes = rows
        .iter()
        .map(|(n, _)| (n.id, n.clone()))
        .collect::<HashMap<_, _>>();
    for (node, parent) in rows {
        children
            .entry(if nodes.contains_key(&parent) {
                parent
            } else {
                0
            })
            .or_default()
            .push(node.id);
    }
    fn build(
        parent: i64,
        nodes: &mut HashMap<i64, Node>,
        children: &mut HashMap<i64, Vec<i64>>,
    ) -> Vec<Node> {
        children
            .remove(&parent)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| {
                let mut node = nodes.remove(&id)?;
                node.children = build(id, nodes, children);
                Some(node)
            })
            .collect()
    }
    build(0, &mut nodes, &mut children)
}
pub fn current(kind: &str, opening: f64, net: f64) -> f64 {
    if matches!(kind, "asset" | "expense") {
        opening + net
    } else {
        opening - net
    }
}
