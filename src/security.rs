//! `security_review`: routes review prompts by the changed paths. It never infers a
//! vulnerability from a name and never claims that a scan ran.

use serde::Serialize;

use crate::output::Shown;
use crate::paths::{self, RepoPath};
use crate::rules;

#[derive(Debug, Serialize)]
pub struct SecurityReview {
    pub status: &'static str,
    pub checks: Vec<&'static str>,
    pub dependency_changes: Shown<RepoPath>,
    pub deployment_changes: Shown<RepoPath>,
}

pub fn security_review(changed: &[RepoPath], limit: usize) -> SecurityReview {
    let mut dependencies = Vec::new();
    let mut deployment = Vec::new();
    for path in changed {
        let name = paths::name(path.as_bytes());
        if rules::is_manifest(name) || rules::is_lock(name) {
            dependencies.push(path.clone());
        }
        if rules::platform_hint(path.as_bytes()).is_some() {
            deployment.push(path.clone());
        }
    }
    let mut checks = vec!["access_control", "data_handling", "input_and_output"];
    if !dependencies.is_empty() {
        checks.push("dependency_advisories");
    }
    if !deployment.is_empty() {
        checks.push("deployment_permissions");
    }
    SecurityReview {
        status: "review_required",
        checks,
        dependency_changes: Shown::new(dependencies, limit),
        deployment_changes: Shown::new(deployment, limit),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn review(paths: &[&str], limit: usize) -> SecurityReview {
        let changed: Vec<RepoPath> = paths
            .iter()
            .map(|p| RepoPath::from_bytes(p.as_bytes()))
            .collect();
        security_review(&changed, limit)
    }

    fn listed(shown: &Shown<RepoPath>) -> Vec<String> {
        shown
            .items
            .iter()
            .map(|p| p.display().into_owned())
            .collect()
    }

    #[test]
    fn unknown_stack_keeps_the_baseline_checks_in_order() {
        let got = review(&["src/main.custom"], 24);
        assert_eq!(got.status, "review_required");
        assert_eq!(
            got.checks,
            ["access_control", "data_handling", "input_and_output"]
        );
        assert_eq!(
            (got.dependency_changes.total, got.deployment_changes.total),
            (0, 0)
        );
    }

    #[test]
    fn manifests_and_lockfiles_add_dependency_advisories() {
        let got = review(&["web/yarn.lock", "api/requirements.txt", "a.py"], 24);
        assert_eq!(
            got.checks,
            [
                "access_control",
                "data_handling",
                "input_and_output",
                "dependency_advisories"
            ]
        );
        assert_eq!(
            listed(&got.dependency_changes),
            ["web/yarn.lock", "api/requirements.txt"]
        );
    }

    #[test]
    fn ci_and_infrastructure_add_deployment_permissions_after_dependencies() {
        let got = review(
            &[".github/workflows/check.yml", "infra/main.tf", "go.sum"],
            24,
        );
        assert_eq!(
            got.checks,
            [
                "access_control",
                "data_handling",
                "input_and_output",
                "dependency_advisories",
                "deployment_permissions"
            ]
        );
        assert_eq!(
            listed(&got.deployment_changes),
            [".github/workflows/check.yml", "infra/main.tf"]
        );
        let only_ci = review(&["Dockerfile"], 24);
        assert_eq!(only_ci.checks.last(), Some(&"deployment_permissions"));
        assert_eq!(only_ci.checks.len(), 4);
    }

    #[test]
    fn manifest_rules_see_the_file_name_not_the_directory() {
        let got = review(&["package.json/readme.txt", "sub/Cargo.toml"], 24);
        assert_eq!(listed(&got.dependency_changes), ["sub/Cargo.toml"]);
    }

    #[test]
    fn lists_count_everything_and_show_the_limit() {
        let got = review(&["a.lock", "b.lock", "c.lock"], 2);
        assert_eq!(got.dependency_changes.total, 3);
        assert_eq!(listed(&got.dependency_changes), ["a.lock", "b.lock"]);
    }

    #[test]
    fn serialized_form_has_no_findings() {
        let json = serde_json::to_value(review(&["a.lock"], 24)).expect("json");
        let keys: Vec<&String> = json.as_object().expect("object").keys().collect();
        assert_eq!(
            keys,
            [
                "status",
                "checks",
                "dependency_changes",
                "deployment_changes"
            ]
        );
    }

    #[test]
    fn skipped_paths_still_count_because_changed_is_unfiltered() {
        // yarn.lock matches SKIP (".lock"), yet a lockfile-only change must still ask for advisories.
        assert!(
            review(&["yarn.lock"], 24)
                .checks
                .contains(&"dependency_advisories")
        );
    }
}
