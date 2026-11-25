use crate::types::*;

/// Default global settings (seeded on first start).
pub fn default_settings() -> GlobalSettings {
    let strong = RoleModel {
        model: "anthropic/claude-opus-5-5".into(),
        thinking: "high".into(),
    };
    GlobalSettings {
        roles: RoleModels {
            planner: strong.clone(),
            implementer: strong.clone(),
            reviewer: strong,
            pr_writer: RoleModel {
                model: "anthropic/claude-haiku-5-5".into(),
                thinking: "low".into(),
            },
        },
        max_concurrent_containers: 4,
        review_max_passes: 3,
        resources: Resources {
            cpus: 4.0,
            memory_mb: 8192,
        },
        pi_version: "1.6.0".into(),
        default_allowlist: [
            "api.anthropic.com",
            "platform.claude.com",
            "console.anthropic.com",
            "claude.ai",
            "registry.npmjs.org",
            "registry.yarnpkg.com",
            "crates.io",
            "index.crates.io",
            "static.crates.io",
            "static.rust-lang.org",
            "pypi.org",
            "files.pythonhosted.org",
            "proxy.golang.org",
            "sum.golang.org",
            "github.com",
            "codeload.github.com",
            "objects.githubusercontent.com",
            "rubygems.org",
            "repo.maven.apache.org",
            "repo1.maven.org",
            "dl-cdn.alpinelinux.org",
            "deb.debian.org",
        ]
        .map(String::from)
        .to_vec(),
        branch_pattern: "jobless-developer/{id}-{slug}".into(),
    }
}
