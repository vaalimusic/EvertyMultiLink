use super::{Engine, CONTROLLER};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

impl Engine {
    /// Observe the real service group, keeping its health independent of the
    /// general VPN indicator. Existing streams are retried only after a route
    /// actually changes, not after a single unsuccessful availability probe.
    pub fn route_health_updates(&mut self) -> Result<Vec<String>, String> {
        let probe_service = Instant::now() >= self.next_route_probe;
        if probe_service {
            self.next_route_probe = Instant::now() + Duration::from_secs(30);
        }
        let config: Value = serde_yaml::from_str(&super::config(&self.settings, &self.secret)?)
            .map_err(|_| "Не удалось прочитать маршруты YouTube")?;
        let youtube_targets: std::collections::BTreeSet<_> = config["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|rule| multilink_core::is_youtube_rule(rule))
            .filter_map(|rule| rule.split(',').nth(2))
            .filter(|target| *target != "DIRECT")
            .map(str::to_owned)
            .collect();
        let proxies = self.get("proxies")?;
        let mut targets = youtube_targets.clone();
        targets.extend(
            proxies["proxies"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(name, value)| {
                    name.starts_with("MULTILINK-PREFERRED-") && value.get("now").is_some()
                })
                .map(|(name, _)| name.clone()),
        );
        let mut messages = Vec::new();
        self.route_states
            .retain(|target, _| targets.contains(target));
        for target in targets {
            let youtube = youtube_targets.contains(&target);
            let label = if youtube { "YouTube" } else { "Маршрут" };
            let selected = proxies["proxies"][&target]["now"]
                .as_str()
                .unwrap_or(&target)
                .to_owned();
            let encoded: String = target.bytes().map(|b| format!("%{b:02X}")).collect();
            let route_changed = self
                .route_states
                .get(&target)
                .is_none_or(|(previous, _)| previous != &selected);
            let healthy = if youtube && (probe_service || route_changed) {
                self.client
                    .get(format!(
                        "http://127.0.0.1:{CONTROLLER}/proxies/{encoded}/delay"
                    ))
                    .bearer_auth(&self.secret)
                    .query(&[
                        ("url", multilink_core::YOUTUBE_HEALTH_URL),
                        ("timeout", "3500"),
                        ("expected", "204"),
                    ])
                    .timeout(Duration::from_secs(4))
                    .send()
                    .ok()
                    .filter(|r| r.status().is_success())
                    .and_then(|r| r.json::<Value>().ok())
                    .is_some_and(|v| v["delay"].as_u64().is_some())
            } else if youtube {
                self.route_states.get(&target).is_some_and(|(_, ok)| *ok)
            } else {
                proxies["proxies"][&selected]["alive"]
                    .as_bool()
                    .unwrap_or(true)
            };
            let previous = self
                .route_states
                .insert(target.clone(), (selected.clone(), healthy));
            if let Some((old_node, _)) = previous.as_ref().filter(|(node, _)| node != &selected) {
                let mut closed = 0;
                if let Ok(connections) = self.get("connections") {
                    for connection in connections["connections"].as_array().into_iter().flatten() {
                        let matches = uses_previous_route(connection, &target, old_node);
                        if let Some(id) = connection["id"].as_str().filter(|_| matches) {
                            if self
                                .client
                                .delete(format!("http://127.0.0.1:{CONTROLLER}/connections/{id}"))
                                .bearer_auth(&self.secret)
                                .send()
                                .is_ok_and(|r| r.status().is_success())
                            {
                                closed += 1;
                            }
                        }
                    }
                }
                messages.push(format!(
                    "{label} · сервер сменился на {selected} · соединений для повтора: {closed}"
                ));
            }
            if previous.as_ref().map(|(_, ok)| *ok) != Some(healthy)
                && (previous.is_some() || !healthy)
            {
                messages.push(if healthy {
                    format!("{label} · доступ восстановлен · {selected}")
                } else {
                    format!("{label} · проверка сервиса не прошла · {selected} · общий VPN проверяется отдельно")
                });
            }
        }
        Ok(messages)
    }
}

fn uses_previous_route(connection: &Value, group: &str, old_node: &str) -> bool {
    connection["chains"].as_array().is_some_and(|chain| {
        chain.iter().any(|name| name.as_str() == Some(group))
            && chain.iter().any(|name| name.as_str() == Some(old_node))
    })
}

pub(super) fn add_service_groups(
    rules: &mut [String],
    groups: &mut Vec<Value>,
    names: &HashMap<String, String>,
    backups: &[String],
    failover: bool,
) {
    let mut created: HashMap<(String, bool), String> = HashMap::new();
    for rule in rules {
        let Some(target) = rule.split(',').nth(2).map(str::to_owned) else {
            continue;
        };
        let youtube = multilink_core::is_youtube_rule(rule);
        let pinned = names.values().any(|name| name == &target);
        if target == "DIRECT" || (!youtube && !(pinned && failover)) {
            continue;
        }
        // A strict pin stays a direct proxy target, including YouTube.
        if pinned && !failover {
            continue;
        }
        if pinned && !youtube && !backups.iter().any(|name| name != &target) {
            continue;
        }
        let key = (target.clone(), youtube);
        if let Some(name) = created.get(&key) {
            *rule = format!("{},{name}", multilink_core::rule_key(rule));
            continue;
        }
        let mut group = if pinned {
            let mut candidates = vec![target.clone()];
            candidates.extend(backups.iter().filter(|name| **name != target).cloned());
            json!({"type":"fallback", "proxies":candidates})
        } else if let Some(group) = groups.iter().find(|group| group["name"] == target) {
            group.clone()
        } else {
            continue;
        };
        let prefix = if youtube {
            "MULTILINK-YOUTUBE"
        } else {
            "MULTILINK-PREFERRED"
        };
        let mut name = format!("{prefix}-{}", created.len());
        while names.values().any(|node| node == &name)
            || groups.iter().any(|group| group["name"] == name)
        {
            name.push('-');
        }
        group["name"] = json!(name);
        group["url"] = json!(if youtube {
            multilink_core::YOUTUBE_HEALTH_URL
        } else {
            "https://www.gstatic.com/generate_204"
        });
        group["interval"] = json!(15);
        group["timeout"] = json!(4500);
        group["max-failed-times"] = json!(1);
        group["expected-status"] = json!("204");
        group["lazy"] = json!(false);
        groups.push(group);
        *rule = format!("{},{name}", multilink_core::rule_key(rule));
        created.insert(key, name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use multilink_core::{Policy, Settings};

    #[test]
    fn retries_only_old_streams_and_preserves_new_backup_connections() {
        assert!(uses_previous_route(
            &json!({"chains":["primary","service"]}),
            "service",
            "primary"
        ));
        assert!(!uses_previous_route(
            &json!({"chains":["backup","service"]}),
            "service",
            "primary"
        ));
        assert!(!uses_previous_route(
            &json!({"chains":["primary","other-service"]}),
            "service",
            "primary"
        ));
    }

    fn settings() -> Settings {
        let mut settings = Settings::default();
        settings.policy = Policy::Smart;
        settings.nodes = multilink_core::parse_subscription(
            "vless://00000000-0000-4000-8000-000000000001@example.invalid:443#SE-primary\nvless://00000000-0000-4000-8000-000000000002@example.invalid:444#DE-backup\nvless://00000000-0000-4000-8000-000000000003@example.invalid:445#RU-local"
        ).unwrap();
        settings.rules = multilink_core::youtube_rules("SE-primary");
        settings
    }

    fn generated(settings: &Settings) -> Value {
        serde_yaml::from_str(&super::super::config(settings, "test-secret").unwrap()).unwrap()
    }

    #[test]
    fn youtube_domains_share_one_group_with_preferred_node_and_foreign_backup() {
        let value = generated(&settings());
        let groups: Vec<_> = value["proxy-groups"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| {
                g["name"]
                    .as_str()
                    .unwrap()
                    .starts_with("MULTILINK-YOUTUBE-")
            })
            .collect();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0]["type"], "fallback");
        assert_eq!(groups[0]["proxies"], json!(["SE-primary", "DE-backup"]));
        assert_eq!(groups[0]["expected-status"], "204");
        let rules: Vec<_> = value["rules"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .filter(|rule| multilink_core::is_youtube_rule(rule))
            .collect();
        assert_eq!(rules.len(), multilink_core::YOUTUBE_DOMAINS.len());
        assert!(rules
            .iter()
            .all(|rule| rule.split(',').nth(2) == groups[0]["name"].as_str()));
    }

    #[test]
    fn strict_pin_direct_override_and_single_node_remain_usable() {
        let mut settings = settings();
        settings.route_failover = false;
        assert!(generated(&settings)["rules"]
            .as_array()
            .unwrap()
            .iter()
            .all(|rule| !rule.as_str().unwrap().contains("MULTILINK-YOUTUBE")));
        settings.route_failover = true;
        settings.nodes.truncate(1);
        settings
            .rules
            .retain(|rule| !rule.contains("googlevideo.com"));
        settings
            .rules
            .push("DOMAIN-SUFFIX,googlevideo.com,DIRECT".into());
        let value = generated(&settings);
        let group = value["proxy-groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| {
                g["name"]
                    .as_str()
                    .unwrap()
                    .starts_with("MULTILINK-YOUTUBE-")
            })
            .unwrap();
        assert_eq!(group["proxies"], json!(["SE-primary"]));
        assert!(value["rules"]
            .as_array()
            .unwrap()
            .contains(&json!("DOMAIN-SUFFIX,googlevideo.com,DIRECT")));
    }

    #[test]
    fn disabled_preferred_uses_enabled_backup_and_keeps_saved_binding() {
        let mut settings = settings();
        settings.nodes[0].enabled = false;
        let value = generated(&settings);
        let group = value["proxy-groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| {
                g["name"]
                    .as_str()
                    .unwrap()
                    .starts_with("MULTILINK-YOUTUBE-")
            })
            .unwrap();
        assert_eq!(group["proxies"], json!(["DE-backup"]));
        assert!(settings.rules[0].ends_with(",SE-primary"));
    }
}
