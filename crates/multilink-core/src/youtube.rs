use crate::{rule_key, Settings};

/// Shared, pinned service list for Desktop and Android, including regional
/// domains and the image hosts used by YouTube. See assets/README.md.
pub static YOUTUBE_DOMAINS: std::sync::LazyLock<Vec<&'static str>> =
    std::sync::LazyLock::new(|| {
        include_str!("../../../assets/youtube-domains.txt")
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect()
    });
pub const YOUTUBE_HEALTH_URL: &str = "https://www.youtube.com/generate_204";

pub fn is_youtube_rule(rule: &str) -> bool {
    let mut parts = rule.split(',');
    matches!(parts.next(), Some("DOMAIN" | "DOMAIN-SUFFIX"))
        && parts.next().is_some_and(|domain| {
            YOUTUBE_DOMAINS
                .iter()
                .any(|suffix| domain == *suffix || domain.ends_with(&format!(".{suffix}")))
        })
}

pub fn youtube_rules(target: &str) -> Vec<String> {
    YOUTUBE_DOMAINS
        .iter()
        .map(|domain| format!("DOMAIN-SUFFIX,{domain},{target}"))
        .collect()
}

/// Upgrade an existing root-domain binding once, preserving explicit media
/// routes, disabled clauses, notes and later user edits to the template.
pub fn migrate_youtube_routes(settings: &mut Settings) {
    if settings.youtube_routes_migrated {
        return;
    }
    settings.youtube_routes_migrated = true;
    let Some(index) = settings
        .rules
        .iter()
        .position(|rule| rule_key(rule) == "DOMAIN-SUFFIX,youtube.com")
    else {
        return;
    };
    let target = settings.rules[index]
        .split(',')
        .nth(2)
        .unwrap_or("MULTILINK")
        .to_owned();
    let anchor = rule_key(&settings.rules[index]);
    let disabled = settings.disabled_rules.contains(&anchor);
    let mut keys = vec![anchor.clone()];
    let mut additions = Vec::new();
    for rule in youtube_rules(&target) {
        let key = rule_key(&rule);
        if settings
            .rules
            .iter()
            .any(|existing| rule_key(existing) == key)
        {
            continue;
        }
        if disabled {
            settings.disabled_rules.insert(key.clone());
        }
        keys.push(key);
        additions.push(rule);
    }
    settings.rules.splice(index + 1..index + 1, additions);
    if let Some(group) = settings
        .rule_groups
        .iter_mut()
        .find(|g| g.contains(&anchor))
    {
        group.extend(keys.into_iter().skip(1));
    } else {
        settings.rule_groups.push(keys);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_preserves_overrides_disabled_state_and_later_edits() {
        let mut settings = Settings::default();
        settings.rules = vec![
            "DOMAIN-SUFFIX,youtube.com,SE-primary".into(),
            "DOMAIN-SUFFIX,googlevideo.com,DIRECT".into(),
        ];
        settings
            .disabled_rules
            .insert("DOMAIN-SUFFIX,youtube.com".into());
        migrate_youtube_routes(&mut settings);
        assert!(settings
            .rules
            .contains(&"DOMAIN-SUFFIX,googlevideo.com,DIRECT".into()));
        assert!(settings.disabled_rules.contains("DOMAIN-SUFFIX,ytimg.com"));
        settings.rules.retain(|rule| !rule.contains("ytimg.com"));
        migrate_youtube_routes(&mut settings);
        assert!(!settings.rules.iter().any(|rule| rule.contains("ytimg.com")));
        assert!(!is_youtube_rule("DOMAIN-SUFFIX,notyoutube.com,MULTILINK"));
    }
}
