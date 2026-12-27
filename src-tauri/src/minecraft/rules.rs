use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rule {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone)]
pub struct RuleContext {
    pub os_name: String,
    pub os_arch: String,
    pub os_version: String,
    pub features: HashMap<String, bool>,
}

impl RuleContext {
    pub fn windows_x64() -> Self {
        Self {
            os_name: "windows".into(),
            os_arch: "x86_64".into(),
            os_version: "10.0".into(),
            features: HashMap::new(),
        }
    }
}

fn arch_matches(rule_arch: &str, ctx_arch: &str) -> bool {
    let r = rule_arch.to_ascii_lowercase();
    let c = ctx_arch.to_ascii_lowercase();
    if r == c {
        return true;
    }
    matches!(
        (r.as_str(), c.as_str()),
        ("x64" | "amd64" | "x86_64", "x64" | "amd64" | "x86_64")
    )
}

fn rule_matches(rule: &Rule, ctx: &RuleContext) -> bool {
    if let Some(os) = &rule.os {
        if let Some(name) = &os.name {
            if !name.eq_ignore_ascii_case(&ctx.os_name) {
                return false;
            }
        }
        if let Some(arch) = &os.arch {
            if !arch_matches(arch, &ctx.os_arch) {
                return false;
            }
        }
        if let Some(ver_pattern) = &os.version {
            if let Ok(re) = Regex::new(ver_pattern) {
                if !re.is_match(&ctx.os_version) {
                    return false;
                }
            }
        }
    }
    if let Some(features) = &rule.features {
        for (k, expected) in features {
            let actual = ctx.features.get(k).copied().unwrap_or(false);
            if actual != *expected {
                return false;
            }
        }
    }
    true
}

pub fn evaluate_rules(rules: &[Rule], ctx: &RuleContext) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        if rule_matches(rule, ctx) {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_evaluate_windows_x64_and_features_correctly() {
        let ctx = RuleContext::windows_x64();
        let allow_non_osx = vec![
            Rule {
                action: "allow".into(),
                os: None,
                features: None,
            },
            Rule {
                action: "disallow".into(),
                os: Some(OsRule {
                    name: Some("osx".into()),
                    arch: None,
                    version: None,
                }),
                features: None,
            },
        ];
        assert!(evaluate_rules(&allow_non_osx, &ctx));

        let osx_only = vec![Rule {
            action: "allow".into(),
            os: Some(OsRule {
                name: Some("osx".into()),
                arch: None,
                version: None,
            }),
            features: None,
        }];
        assert!(!evaluate_rules(&osx_only, &ctx));

        let x86_only = vec![Rule {
            action: "allow".into(),
            os: Some(OsRule {
                name: Some("windows".into()),
                arch: Some("x86".into()),
                version: None,
            }),
            features: None,
        }];
        assert!(!evaluate_rules(&x86_only, &ctx));

        let mut f = HashMap::new();
        f.insert("has_custom_resolution".into(), true);
        let feat_rule = vec![Rule {
            action: "allow".into(),
            os: None,
            features: Some(f),
        }];
        assert!(!evaluate_rules(&feat_rule, &ctx));

        let mut ctx_with_res = ctx.clone();
        ctx_with_res
            .features
            .insert("has_custom_resolution".into(), true);
        assert!(evaluate_rules(&feat_rule, &ctx_with_res));
    }
}
