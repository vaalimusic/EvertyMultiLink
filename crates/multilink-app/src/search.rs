//! Display-only matching; never mutate node order, rules or networking settings.
use multilink_core::{rule_key, Node, Settings};
fn matches(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query
        .split_whitespace()
        .all(|word| text.contains(&word.to_lowercase()))
}
pub fn node_matches(node: &Node, query: &str) -> bool {
    if query.trim().is_empty() {
        return true;
    }
    let server = node
        .proxy
        .get("server")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let port = node.proxy.get("port").and_then(|v| v.as_u64()).unwrap_or(0);
    let protocol = node
        .proxy
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    matches(&format!("{} {server} {port} {protocol}", node.name), query)
}
pub fn rule_matches(settings: &Settings, rule: &str, query: &str) -> bool {
    if query.trim().is_empty() {
        return true;
    }
    let key = rule_key(rule);
    let members = settings
        .rule_groups
        .iter()
        .find(|g| g.first() == Some(&key));
    let clauses: Vec<&str> = if let Some(members) = members {
        let keys: std::collections::HashSet<&str> = members.iter().map(String::as_str).collect();
        settings
            .rules
            .iter()
            .filter(|r| keys.contains(rule_key(r).as_str()))
            .map(String::as_str)
            .collect()
    } else {
        vec![rule]
    };
    let mut text = String::new();
    for member in clauses {
        text.push_str(member);
        text.push(' ');
        if let Some(note) = settings.rule_notes.get(&rule_key(member)) {
            text.push_str(note);
            text.push(' ');
        }
        if member.split(',').nth(2) == Some("DIRECT") {
            text.push_str("напрямую direct ");
        } else if member.contains(",MULTILINK") {
            text.push_str("через VPN ");
        }
        match member.split(',').next().unwrap_or("") {
            "RULE-SET" => text.push_str("набор сайтов российские сайты russian sites "),
            "PROCESS-NAME" | "PROCESS-PATH" | "PROCESS-PATH-WILDCARD" => {
                text.push_str("приложение application process ")
            }
            "IP-CIDR" | "IP-CIDR6" => text.push_str("подсеть subnet "),
            _ => text.push_str("домен domain "),
        }
    }
    text.push_str(if settings.disabled_rules.contains(&key) {
        "выключено отключено disabled off"
    } else {
        "включено enabled on"
    });
    matches(&text, query)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nodes_match_names_addresses_and_protocols_without_changing_identity() {
        let nodes = multilink_core::parse_subscription(
            "vless://00000000-0000-4000-8000-000000000001@example.invalid:443#Германия%20DE",
        )
        .unwrap();
        assert!(node_matches(&nodes[0], "ГЕРМАНИЯ 443"));
        assert!(node_matches(&nodes[0], "example.invalid vless"));
        assert!(!node_matches(&nodes[0], "missing"));
        assert!(node_matches(&nodes[0], "  "));
    }
    #[test]
    fn groups_match_hidden_conditions_notes_routes_and_state() {
        let mut settings = Settings::default();
        settings.rules = vec![
            "DOMAIN-SUFFIX,one.invalid,DIRECT".into(),
            "DOMAIN-SUFFIX,two.invalid,DIRECT".into(),
        ];
        settings.rule_groups = vec![settings.rules.iter().map(|r| rule_key(r)).collect()];
        settings.disabled_rules.insert(rule_key(&settings.rules[0]));
        settings
            .rule_notes
            .insert(rule_key(&settings.rules[1]), "Рабочий сервис".into());
        assert!(rule_matches(
            &settings,
            &settings.rules[0],
            "TWO рабочий выключено"
        ));
        assert!(rule_matches(&settings, &settings.rules[0], "direct"));
        assert!(!rule_matches(&settings, &settings.rules[0], "enabled"));
    }
}
